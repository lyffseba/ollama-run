//! The small part of the Ollama API that running a file needs.

use std::env;
use std::io::{self, BufRead, BufReader, ErrorKind, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;

use crate::{Result, Stop, problem};

pub const NUM_CTX: u32 = 16_384;

/// Set by Ctrl+C during a chat. A reply in progress stops at the next read.
pub static INTERRUPTED: AtomicBool = AtomicBool::new(false);

pub type Reply = BufReader<TcpStream>;

/// Host and port from OLLAMA_HOST, read the way ollama reads it.
fn host() -> Result<String> {
    let setting = env::var("OLLAMA_HOST").unwrap_or_default();
    parse_host(setting.trim())
}

fn parse_host(setting: &str) -> Result<String> {
    if setting.starts_with("https://") {
        return Err(problem("running a file needs an http:// OLLAMA_HOST"));
    }
    let (rest, default_port) = match setting.strip_prefix("http://") {
        Some(rest) => (rest, "80"),
        None => (setting, "11434"),
    };
    let rest = rest.split('/').next().unwrap_or_default();
    let (name, port) = match rest.rsplit_once(':') {
        Some((name, port)) if !port.ends_with(']') => (name, port),
        _ => (rest, default_port),
    };
    let name = if matches!(name, "" | "0.0.0.0" | "[::]") {
        "127.0.0.1"
    } else {
        name
    };
    Ok(format!("{name}:{port}"))
}

/// Send one request and return the reply, positioned at its body.
///
/// HTTP/1.0 keeps this simple: the body is plain bytes until the connection
/// closes, and closing it early makes Ollama stop generating.
pub fn call(path: &str, body: Option<&Value>) -> Result<Reply> {
    let host = host()?;
    let method = if body.is_some() { "POST" } else { "GET" };
    let payload = body.map(Value::to_string).unwrap_or_default();
    let request = format!(
        "{method} {path} HTTP/1.0\r\nHost: {host}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{payload}",
        payload.len()
    );
    let unreachable = |error: io::Error| problem(format!("cannot reach Ollama at {host}: {error}"));
    let mut stream = TcpStream::connect(&host).map_err(unreachable)?;
    stream.write_all(request.as_bytes()).map_err(unreachable)?;
    // Wake up regularly so that Ctrl+C works while the model is still reading.
    stream
        .set_read_timeout(Some(Duration::from_millis(100)))
        .map_err(unreachable)?;

    let mut reply = BufReader::new(stream);
    let status = next_line(&mut reply)?.unwrap_or_default();
    while next_line(&mut reply)?.is_some_and(|header| !header.trim().is_empty()) {}
    let code = status.split(' ').nth(1).unwrap_or_default();
    if code == "200" {
        return Ok(reply);
    }
    let mut message = read_json(reply)
        .ok()
        .and_then(|reply| reply["error"].as_str().map(String::from))
        .unwrap_or_else(|| format!("unexpected reply from Ollama: {}", status.trim()));
    if code == "404"
        && let Some(model) = body.and_then(|body| body["model"].as_str())
    {
        message += &format!(". Get it with: ollama pull {model}");
    }
    Err(problem(message))
}

/// The next line of a reply, or None at the end.
pub fn next_line(reply: &mut Reply) -> Result<Option<String>> {
    let mut line = Vec::new();
    loop {
        if INTERRUPTED.load(Ordering::Relaxed) {
            return Err(Stop::Interrupted);
        }
        match reply.read_until(b'\n', &mut line) {
            Ok(_) if line.is_empty() => return Ok(None),
            Ok(_) => return Ok(Some(String::from_utf8_lossy(&line).into_owned())),
            // Nothing yet. What was read so far stays in `line`.
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) => return Err(problem(format!("lost the connection to Ollama: {error}"))),
        }
    }
}

/// The whole body of a reply that is a single JSON value.
pub fn read_json(mut reply: Reply) -> Result<Value> {
    let mut text = String::new();
    while let Some(line) = next_line(&mut reply)? {
        text += &line;
    }
    serde_json::from_str(&text).map_err(|_| problem("Ollama sent a reply that is not JSON"))
}

pub fn is_installed(name: &str) -> bool {
    let Ok(tags) = call("/api/tags", None).and_then(read_json) else {
        return false;
    };
    tags["models"].as_array().is_some_and(|models| {
        models
            .iter()
            .filter_map(|model| model["name"].as_str())
            .any(|model| model == name || model.strip_suffix(":latest") == Some(name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_read_like_ollama_reads_them() {
        for (setting, expected) in [
            ("", "127.0.0.1:11434"),
            ("0.0.0.0", "127.0.0.1:11434"),
            ("0.0.0.0:8080", "127.0.0.1:8080"),
            (":8080", "127.0.0.1:8080"),
            ("http://box", "box:80"),
            ("http://box:11434/", "box:11434"),
            ("[::1]", "[::1]:11434"),
            ("[::1]:8080", "[::1]:8080"),
        ] {
            assert_eq!(
                parse_host(setting).ok().as_deref(),
                Some(expected),
                "OLLAMA_HOST={setting}"
            );
        }
        assert!(parse_host("https://box").is_err());
    }
}
