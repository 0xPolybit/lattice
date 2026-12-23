//! `lattice explore`: a web page over one project, for this machine only (ADR-024).
//!
//! The server answers `GET` for the three embedded page files and a few JSON routes, and `POST` for
//! previewing and applying changes and for the chat panel. It listens on the loopback address, checks the `Host` header,
//! and asks for a per-run token on every data route. A `POST` must also come from its own page.

mod chat;
mod view;

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::change::{self, Change};
use crate::proposals;
use chat::Chat;
use view::View;

const PAGE: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/explorer/index.html"));
const SCRIPT: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/explorer/app.js"));
const STYLE: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/explorer/app.css"));

const MAX_REQUEST_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src data:; \
                      img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'; \
                      frame-ancestors 'none'";

struct Server {
    port: u16,
    token: String,
    project_dir: PathBuf,
    read_only: bool,
    view: Mutex<View>,
    chat: Chat,
}

/// The body of `POST /api/preview`, `/api/apply`, and `/api/discard`: a list of changes, or the
/// id of a suggestion, whose changes are read from disk.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    #[serde(default)]
    changes: Vec<Change>,
    #[serde(default)]
    proposal: Option<String>,
    /// The `base` of the preview that is applied.
    #[serde(default)]
    base: String,
}

struct Response {
    status: &'static str,
    content_type: &'static str,
    body: String,
}

/// Serves the project in `project_dir` until the process is stopped. `announce` receives the URL
/// once the port is open. `port` 0 takes any free port.
pub(crate) fn serve(
    project_dir: PathBuf,
    port: u16,
    open_browser: bool,
    read_only: bool,
    announce: &mut dyn FnMut(&str),
) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let run_token = token()?;
    let server = Arc::new(Server {
        port: listener.local_addr()?.port(),
        chat: Chat::new(project_dir.clone(), &token()?),
        token: run_token,
        view: Mutex::new(View::new(project_dir.clone())),
        project_dir,
        read_only,
    });
    // The token is in the fragment, which a browser never sends in a request.
    let url = format!("http://127.0.0.1:{}/#token={}", server.port, server.token);
    announce(&url);
    if open_browser {
        open(&url);
    }
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let server = Arc::clone(&server);
        // A browser may open a connection and send nothing, so no connection waits on another.
        std::thread::spawn(move || {
            let _ = server.answer(stream);
        });
    }
    Ok(())
}

fn token() -> io::Result<String> {
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Opening the browser is a convenience: the URL is already printed, so a failure is ignored.
fn open(url: &str) {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    let _ = command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

impl Server {
    fn answer(&self, mut stream: TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        stream.set_write_timeout(Some(Duration::from_secs(30)))?;
        let mut request = Vec::new();
        let mut chunk = [0_u8; 1024];
        let head_end = loop {
            if let Some(at) = request.windows(4).position(|window| window == b"\r\n\r\n") {
                break at + 4;
            }
            let read = stream.read(&mut chunk)?;
            if read == 0 || request.len() + read > MAX_REQUEST_BYTES {
                return Ok(());
            }
            request.extend_from_slice(&chunk[..read]);
        };
        let mut body = request.split_off(head_end);
        let head = String::from_utf8_lossy(&request).into_owned();
        let length = header(&head, "content-length").map_or(Some(0), |v| v.parse::<usize>().ok());
        let response = match length {
            Some(length) if length <= MAX_BODY_BYTES => {
                // The body is read before any answer: closing with some of it unread can lose the
                // answer.
                while body.len() < length {
                    let read = stream.read(&mut chunk)?;
                    if read == 0 {
                        return Ok(());
                    }
                    body.extend_from_slice(&chunk[..read]);
                }
                body.truncate(length);
                self.respond(&head, &body)
            }
            _ => plain("413 Content Too Large", "the request is too large"),
        };
        write!(
            stream,
            "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\
             Content-Security-Policy: {POLICY}\r\nX-Content-Type-Options: nosniff\r\n\
             Referrer-Policy: no-referrer\r\nCache-Control: no-store\r\n\r\n",
            response.status,
            response.content_type,
            response.body.len()
        )?;
        stream.write_all(response.body.as_bytes())
    }

    fn respond(&self, request: &str, body: &[u8]) -> Response {
        let mut first = request.split("\r\n").next().unwrap_or_default().split(' ');
        let (method, target) = (
            first.next().unwrap_or_default(),
            first.next().unwrap_or_default(),
        );
        let host = header(request, "host");
        let token = header(request, "x-lattice-token");
        // A page on another site can point its own name at this address; its Host header gives it away.
        let local = [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
        ];
        if !host.is_some_and(|host| local.iter().any(|name| name == host)) {
            return plain("403 Forbidden", "unexpected Host header");
        }
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let posts = [
            "/api/preview",
            "/api/apply",
            "/api/discard",
            "/api/chat/send",
            "/api/chat/stop",
            "/api/chat/new",
        ];
        if method == "POST" && posts.contains(&path) {
            // Another site's page can send a request here, but not with this origin.
            let own = header(request, "origin").is_some_and(|origin| {
                local
                    .iter()
                    .any(|name| origin.strip_prefix("http://") == Some(name))
            });
            if !own {
                return plain("403 Forbidden", "unexpected Origin header");
            }
            if token != Some(self.token.as_str()) {
                return plain("401 Unauthorized", "missing or wrong token");
            }
            if header(request, "content-type") != Some("application/json") {
                return plain("415 Unsupported Media Type", "send application/json");
            }
            if self.read_only {
                return plain("403 Forbidden", "editing is off");
            }
            return match path {
                "/api/chat/send" => self.send(body),
                "/api/chat/stop" => {
                    self.chat.stop();
                    json("200 OK", &serde_json::json!({}))
                }
                "/api/chat/new" => {
                    self.chat.start_over();
                    json("200 OK", &serde_json::json!({}))
                }
                _ => self.change(path, body),
            };
        }
        if method != "GET" {
            return plain("405 Method Not Allowed", "only GET is supported");
        }
        match path {
            "/" => file("text/html; charset=utf-8", PAGE),
            "/app.js" => file("text/javascript; charset=utf-8", SCRIPT),
            "/app.css" => file("text/css; charset=utf-8", STYLE),
            _ if path.starts_with("/api/") => {
                if token != Some(self.token.as_str()) {
                    return plain("401 Unauthorized", "missing or wrong token");
                }
                let query: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes())
                    .into_owned()
                    .collect();
                let route = &path["/api/".len()..];
                if matches!(route, "agents" | "chat") {
                    if self.read_only {
                        return plain("403 Forbidden", "chat is off");
                    }
                    let after = query
                        .iter()
                        .find(|(key, _)| key == "after")
                        .and_then(|(_, value)| value.parse().ok());
                    return json(
                        "200 OK",
                        &match route {
                            "agents" => self.chat.agents(),
                            _ => self.chat.read(after.unwrap_or(0)),
                        },
                    );
                }
                let mut view = self.view.lock().unwrap_or_else(|error| error.into_inner());
                match view.get(route, &query) {
                    Ok(Some(mut value)) => {
                        if route == "project" {
                            value["editable"] = (!self.read_only).into();
                        }
                        json("200 OK", &value)
                    }
                    Ok(None) => plain("404 Not Found", "not found"),
                    Err(message) => error(&message),
                }
            }
            _ => plain("404 Not Found", "not found"),
        }
    }
}

impl Server {
    fn send(&self, body: &[u8]) -> Response {
        let send: chat::Send = match serde_json::from_slice(body) {
            Ok(send) => send,
            Err(problem) => return error(&format!("not a message: {problem}")),
        };
        let context = if send.references.is_empty() {
            None
        } else {
            let mut view = self.view.lock().unwrap_or_else(|error| error.into_inner());
            match view.chat_context(&send.references) {
                Ok(context) => Some(context),
                Err(problem) => return error(&problem),
            }
        };
        match self.chat.send(send, context) {
            Ok(()) => json("200 OK", &serde_json::json!({})),
            Err(problem) => error(&problem),
        }
    }

    fn change(&self, path: &str, body: &[u8]) -> Response {
        let request: Request = match serde_json::from_slice(body) {
            Ok(request) => request,
            Err(problem) => return error(&format!("not a list of changes: {problem}")),
        };
        // Held throughout, so that the page is not read while files are replaced.
        let mut view = self.view.lock().unwrap_or_else(|error| error.into_inner());
        if path == "/api/discard" {
            let id = request.proposal.unwrap_or_default();
            return match proposals::remove(&self.project_dir, &id) {
                Ok(()) => json("200 OK", &serde_json::json!({})),
                Err(problem) => error(&problem),
            };
        }
        let changes = match &request.proposal {
            Some(id) => match proposals::load(&self.project_dir, id) {
                Ok(proposal) => proposal.changes,
                Err(problem) => return error(&problem),
            },
            None => request.changes,
        };
        let result = if path == "/api/apply" {
            let result = change::apply(&self.project_dir, &changes, &request.base);
            view.forget();
            if let (Ok(_), Some(id)) = (&result, &request.proposal) {
                // The changes are saved; a suggestion that stays behind can be discarded.
                let _ = proposals::remove(&self.project_dir, id);
            }
            result
        } else {
            change::preview(&self.project_dir, &changes)
        };
        match result {
            Ok(preview) => match serde_json::to_value(preview) {
                Ok(value) => json("200 OK", &value),
                Err(problem) => error(&problem.to_string()),
            },
            Err(problem) => error(&problem.0),
        }
    }
}

/// The value of a header, by its name in lowercase.
fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.split("\r\n")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim())
}

fn json(status: &'static str, value: &serde_json::Value) -> Response {
    Response {
        status,
        content_type: "application/json",
        body: value.to_string(),
    }
}

fn error(message: &str) -> Response {
    json("400 Bad Request", &serde_json::json!({ "error": message }))
}

fn file(content_type: &'static str, body: &str) -> Response {
    Response {
        status: "200 OK",
        content_type,
        body: body.to_string(),
    }
}

fn plain(status: &'static str, body: &str) -> Response {
    Response {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_string(),
    }
}
