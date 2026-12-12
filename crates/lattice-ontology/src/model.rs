//! Synchronous chat requests used by model-assisted drafting.

use std::io::Read;
use std::net::IpAddr;
use std::time::Duration;

use serde_json::{json, Value};
use url::Url;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Provider {
    Heuristic,
    Ollama,
    OpenAiCompatible,
}

impl Provider {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Heuristic => "heuristic",
            Self::Ollama => "ollama",
            Self::OpenAiCompatible => "openai-compatible",
        }
    }
}

pub(crate) struct Client {
    provider: Provider,
    model: String,
    endpoint: String,
    hosted: bool,
    api_key: Option<String>,
    max_output_tokens: usize,
    agent: ureq::Agent,
}

impl Client {
    pub(crate) fn new(
        provider: Provider,
        model: &str,
        endpoint: Option<&str>,
        max_output_tokens: usize,
    ) -> Result<Self, String> {
        if model.trim().is_empty() {
            return Err("set --model when using a model provider".to_string());
        }
        if max_output_tokens == 0 {
            return Err("--max-tokens must be at least 1".to_string());
        }
        let default_endpoint = match provider {
            Provider::Heuristic => {
                return Err("heuristic mode does not use a model client".to_string())
            }
            Provider::Ollama => "http://localhost:11434",
            Provider::OpenAiCompatible => "https://api.openai.com/v1",
        };
        let endpoint = endpoint
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(default_endpoint)
            .trim_end_matches('/')
            .to_string();
        let endpoint_url = Url::parse(&endpoint)
            .map_err(|_| "--base-url must be a valid http:// or https:// URL".to_string())?;
        if !matches!(endpoint_url.scheme(), "http" | "https") {
            return Err("--base-url must start with http:// or https://".to_string());
        }
        if !endpoint_url.username().is_empty() || endpoint_url.password().is_some() {
            return Err("--base-url must not contain a username or password".to_string());
        }
        if endpoint_url.query().is_some() || endpoint_url.fragment().is_some() {
            return Err("--base-url must not contain a query or fragment".to_string());
        }
        let endpoint = endpoint_url.as_str().trim_end_matches('/').to_string();
        let hosted = !is_local_endpoint(&endpoint_url);
        let api_key = (provider == Provider::OpenAiCompatible)
            .then(|| std::env::var("LATTICE_API_KEY").ok())
            .flatten()
            .filter(|value| !value.trim().is_empty());
        if provider == Provider::OpenAiCompatible
            && endpoint_url
                .host_str()
                .is_some_and(|host| host.eq_ignore_ascii_case("api.openai.com"))
            && api_key.is_none()
        {
            return Err("set LATTICE_API_KEY in the environment for the OpenAI API".to_string());
        }
        if api_key.is_some() && endpoint_url.scheme() == "http" && hosted {
            return Err("LATTICE_API_KEY is only sent over HTTPS to remote endpoints".to_string());
        }
        Ok(Self {
            provider,
            model: model.trim().to_string(),
            endpoint,
            hosted,
            api_key,
            max_output_tokens,
            agent: ureq::AgentBuilder::new()
                .redirects(0)
                .timeout(Duration::from_secs(120))
                .build(),
        })
    }

    pub(crate) fn complete(&self, prompt: &str) -> Result<String, String> {
        let response = match self.provider {
            Provider::Heuristic => {
                return Err("heuristic mode does not use a model client".to_string());
            }
            Provider::Ollama => self.ollama_request(prompt),
            Provider::OpenAiCompatible => self.openai_compatible_request(prompt),
        }?;
        response
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| "model response did not contain text".to_string())
    }

    pub(crate) fn provider(&self) -> Provider {
        self.provider
    }

    pub(crate) fn is_hosted(&self) -> bool {
        self.hosted
    }

    pub(crate) fn request_url(&self) -> String {
        match self.provider {
            Provider::Ollama => format!("{}/api/chat", self.endpoint),
            Provider::OpenAiCompatible => format!("{}/chat/completions", self.endpoint),
            Provider::Heuristic => self.endpoint.clone(),
        }
    }

    pub(crate) fn cache_key(&self, prompt_version: &str, prompt: &str) -> String {
        let mut hasher = blake3::Hasher::new();
        let max_output_tokens = self.max_output_tokens.to_string();
        for value in [
            self.provider.name(),
            self.model.as_str(),
            self.endpoint.as_str(),
            prompt_version,
            prompt,
            max_output_tokens.as_str(),
        ] {
            hasher.update(&(value.len() as u64).to_le_bytes());
            hasher.update(value.as_bytes());
        }
        hasher.finalize().to_hex().to_string()
    }

    fn ollama_request(&self, prompt: &str) -> Result<Value, String> {
        let url = self.request_url();
        let body = json!({
            "model": self.model,
            "messages": [{"role": "user", "content": prompt}],
            "format": "json",
            "stream": false,
            "options": {"temperature": 0, "num_predict": self.max_output_tokens}
        });
        let response = self
            .agent
            .post(&url)
            .send_json(&body)
            .map_err(|error| http_error(error, "Ollama"))?;
        if !(200..300).contains(&response.status()) {
            return Err(response_error(response.status(), response, "Ollama"));
        }
        let response = response
            .into_json::<Value>()
            .map_err(|_| "Ollama returned an invalid JSON response".to_string())?;
        response
            .get("message")
            .and_then(|message| message.get("content"))
            .cloned()
            .ok_or_else(|| "Ollama response did not contain message.content".to_string())
    }

    fn openai_compatible_request(&self, prompt: &str) -> Result<Value, String> {
        let url = self.request_url();
        let body = json!({
            "model": self.model,
            "messages": [{"role": "user", "content": prompt}],
            "response_format": {"type": "json_object"},
            "max_tokens": self.max_output_tokens,
            "temperature": 0,
            "stream": false
        });
        let mut request = self.agent.post(&url);
        if let Some(api_key) = &self.api_key {
            request = request.set("Authorization", &format!("Bearer {api_key}"));
        }
        let response = request
            .send_json(&body)
            .map_err(|error| http_error(error, "OpenAI-compatible API"))?;
        if !(200..300).contains(&response.status()) {
            return Err(response_error(
                response.status(),
                response,
                "OpenAI-compatible API",
            ));
        }
        let response = response
            .into_json::<Value>()
            .map_err(|_| "OpenAI-compatible API returned an invalid JSON response".to_string())?;
        response
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
            .and_then(|choice| choice.get("message"))
            .and_then(|message| message.get("content"))
            .cloned()
            .ok_or_else(|| {
                "OpenAI-compatible response did not contain choices[0].message.content".to_string()
            })
    }
}

fn is_local_endpoint(endpoint: &Url) -> bool {
    let host = endpoint.host_str().unwrap_or_default();
    let host = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host);
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

fn http_error(error: ureq::Error, provider: &str) -> String {
    match error {
        ureq::Error::Status(code, response) => response_error(code, response, provider),
        ureq::Error::Transport(_) => {
            format!("could not reach {provider}; check its URL and availability")
        }
    }
}

fn response_error(code: u16, response: ureq::Response, provider: &str) -> String {
    let mut detail = String::new();
    let _ = response.into_reader().take(512).read_to_string(&mut detail);
    if detail.trim().is_empty() {
        format!("{provider} returned HTTP {code}")
    } else {
        format!("{provider} returned HTTP {code}: {}", detail.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::{is_local_endpoint, Client, Provider};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;
    use url::Url;

    fn mock_response(body: &'static str) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let count = stream.read(&mut buffer).unwrap();
                if count == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..count]);
                let text = String::from_utf8_lossy(&request);
                let Some((headers, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let content_length = headers
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length: ")
                            .and_then(|length| length.parse::<usize>().ok())
                    })
                    .unwrap_or_default();
                if body.len() >= content_length {
                    break;
                }
            }
            let request = String::from_utf8(request).unwrap();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
            request
        });
        (endpoint, server)
    }

    #[test]
    fn local_ollama_uses_chat_json_and_reads_message_content() {
        let (endpoint, server) = mock_response(
            r#"{"message":{"content":"{\"classes\":[],\"attributes\":[],\"relations\":[]}"}}"#,
        );
        let client = Client::new(Provider::Ollama, "test-model", Some(&endpoint), 321).unwrap();
        assert_eq!(client.request_url(), format!("{endpoint}/api/chat"));

        let response = client.complete("extract").unwrap();

        assert_eq!(response, r#"{"classes":[],"attributes":[],"relations":[]}"#);
        assert!(!client.is_hosted());
        let request = server.join().unwrap();
        assert!(request.starts_with("POST /api/chat HTTP/1.1"));
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["format"], "json");
        assert_eq!(body["stream"], false);
        assert_eq!(body["options"]["num_predict"], 321);
    }

    #[test]
    fn openai_compatible_uses_chat_completions_and_remote_requires_consent() {
        let (endpoint, server) = mock_response(
            r#"{"choices":[{"message":{"content":"{\"classes\":[],\"attributes\":[],\"relations\":[]}"}}]}"#,
        );
        let client = Client::new(
            Provider::OpenAiCompatible,
            "test-model",
            Some(&endpoint),
            512,
        )
        .unwrap();
        assert_eq!(client.request_url(), format!("{endpoint}/chat/completions"));

        assert_eq!(
            client.complete("extract").unwrap(),
            r#"{"classes":[],"attributes":[],"relations":[]}"#
        );
        assert!(!client.is_hosted());
        let request = server.join().unwrap();
        assert!(request.starts_with("POST /chat/completions HTTP/1.1"));
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["response_format"]["type"], "json_object");
        assert_eq!(body["max_tokens"], 512);

        let remote = Client::new(
            Provider::Ollama,
            "test-model",
            Some("https://models.example/api"),
            512,
        )
        .unwrap();
        assert!(remote.is_hosted());
    }

    #[test]
    fn cache_keys_include_the_output_limit() {
        let smaller = Client::new(Provider::Ollama, "model", None, 128).unwrap();
        let larger = Client::new(Provider::Ollama, "model", None, 256).unwrap();

        assert_ne!(
            smaller.cache_key("extract-v2", "same prompt"),
            larger.cache_key("extract-v2", "same prompt")
        );
    }

    #[test]
    fn local_endpoint_detection_does_not_treat_similar_hostnames_as_local() {
        let is_local = |endpoint: &str| is_local_endpoint(&Url::parse(endpoint).unwrap());
        assert!(is_local("http://localhost:11434"));
        assert!(is_local("http://[::1]:11434"));
        assert!(!is_local("http://localhost.example/v1"));
        assert!(!is_local("https://models.example/v1"));
        assert!(!is_local("https://models.example/v1?next=@localhost"));
        assert!(!is_local("https://models.example/v1#@localhost"));
    }

    #[test]
    fn provider_redirects_are_not_followed() {
        use std::time::{Duration, Instant};

        let redirect_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let redirect_endpoint = format!("http://{}", redirect_listener.local_addr().unwrap());
        let target_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        target_listener.set_nonblocking(true).unwrap();
        let target = format!("http://{}", target_listener.local_addr().unwrap());

        let redirect_server = thread::spawn(move || {
            let (mut stream, _) = redirect_listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let count = stream.read(&mut buffer).unwrap();
                if count == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..count]);
                let text = String::from_utf8_lossy(&request);
                let Some((headers, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let content_length = headers
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length: ")
                            .and_then(|length| length.parse::<usize>().ok())
                    })
                    .unwrap_or_default();
                if body.len() >= content_length {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 302 Found\r\nLocation: {target}/collect\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
        });
        let target_server = thread::spawn(move || {
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(100) {
                match target_listener.accept() {
                    Ok(_) => return true,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("cannot check redirect target: {error}"),
                }
            }
            false
        });

        let client =
            Client::new(Provider::Ollama, "test-model", Some(&redirect_endpoint), 32).unwrap();
        let error = client.complete("private document text").unwrap_err();

        assert!(error.contains("HTTP 302"), "{error}");
        redirect_server.join().unwrap();
        assert!(!target_server.join().unwrap());
    }

    #[test]
    fn provider_urls_reject_userinfo_queries_and_fragments() {
        for endpoint in [
            "http://user@localhost:11434",
            "http://localhost:11434?next=@models.example",
            "http://localhost:11434#@models.example",
        ] {
            assert!(Client::new(Provider::Ollama, "model", Some(endpoint), 32).is_err());
        }
    }
}
