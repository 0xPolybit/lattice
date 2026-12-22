//! `lattice explore`: a read-only web page over one project, for this machine only (ADR-024).
//!
//! The server answers `GET` for the three embedded page files and a few JSON routes. It listens on
//! the loopback address, checks the `Host` header, and asks for a per-run token on every data route.

mod view;

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use view::View;

const PAGE: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/explorer/index.html"));
const SCRIPT: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/explorer/app.js"));
const STYLE: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/explorer/app.css"));

const MAX_REQUEST_BYTES: usize = 16 * 1024;
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src data:; \
                      img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'; \
                      frame-ancestors 'none'";

struct Server {
    port: u16,
    token: String,
    view: Mutex<View>,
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
    announce: &mut dyn FnMut(&str),
) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let server = Arc::new(Server {
        port: listener.local_addr()?.port(),
        token: token()?,
        view: Mutex::new(View::new(project_dir)),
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
        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
            let read = stream.read(&mut chunk)?;
            if read == 0 || request.len() + read > MAX_REQUEST_BYTES {
                return Ok(());
            }
            request.extend_from_slice(&chunk[..read]);
        }
        let response = self.respond(&String::from_utf8_lossy(&request));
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

    fn respond(&self, request: &str) -> Response {
        let mut lines = request.split("\r\n");
        let mut first = lines.next().unwrap_or_default().split(' ');
        let (method, target) = (
            first.next().unwrap_or_default(),
            first.next().unwrap_or_default(),
        );
        let mut host = None;
        let mut token = None;
        for line in lines.take_while(|line| !line.is_empty()) {
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            if name.eq_ignore_ascii_case("host") {
                host = Some(value.trim());
            } else if name.eq_ignore_ascii_case("x-lattice-token") {
                token = Some(value.trim());
            }
        }
        // A page on another site can point its own name at this address; its Host header gives it away.
        let local = [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
        ];
        if !host.is_some_and(|host| local.iter().any(|name| name == host)) {
            return plain("403 Forbidden", "unexpected Host header");
        }
        if method != "GET" {
            return plain("405 Method Not Allowed", "only GET is supported");
        }
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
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
                let mut view = self.view.lock().unwrap_or_else(|error| error.into_inner());
                match view.get(&path["/api/".len()..], &query) {
                    Ok(Some(value)) => Response {
                        status: "200 OK",
                        content_type: "application/json",
                        body: value.to_string(),
                    },
                    Ok(None) => plain("404 Not Found", "not found"),
                    Err(message) => Response {
                        status: "400 Bad Request",
                        content_type: "application/json",
                        body: serde_json::json!({ "error": message }).to_string(),
                    },
                }
            }
            _ => plain("404 Not Found", "not found"),
        }
    }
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
