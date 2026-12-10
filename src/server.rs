//! Local HTTP server for the explorer (docs/SPEC.md §7). Serves the
//! compiled explorer from `web/` and a small JSON API. Only answers
//! requests addressed to a loopback host, and only from pages it served.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::gen::workloads::{BOM_PROGRAM, POINTSTO_PROGRAM, REACH_PROGRAM};
use crate::json::Json;

const MAX_HEADER_BYTES: usize = 16 * 1024;

pub fn serve(addr: &str, web: &Path) -> Result<()> {
    let listener = TcpListener::bind(addr)?;
    eprintln!("factmere explorer on http://{addr}/");
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let web = web.to_path_buf();
        std::thread::spawn(move || {
            if let Err(e) = handle(stream, &web) {
                eprintln!("request failed: {e}");
            }
        });
    }
    Ok(())
}

struct Request {
    method: String,
    path: String,
    host: String,
    origin: Option<String>,
}

fn read_request(stream: &TcpStream) -> std::io::Result<Option<Request>> {
    let mut reader = BufReader::new(stream.take(MAX_HEADER_BYTES as u64));
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut parts = line.split_whitespace();
    let (Some(method), Some(path)) = (parts.next(), parts.next()) else { return Ok(None) };
    let mut req = Request { method: method.into(), path: path.into(), host: String::new(), origin: None };
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "host" => req.host = v.trim().to_string(),
                "origin" => req.origin = Some(v.trim().to_string()),
                _ => {}
            }
        }
    }
    Ok(Some(req))
}

fn is_loopback(hostport: &str) -> bool {
    let host = match hostport.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => h,
        _ => hostport,
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<std::net::IpAddr>().map(|ip| ip.is_loopback()).unwrap_or(false)
}

fn respond(mut s: &TcpStream, status: u16, ctype: &str, body: &[u8]) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        501 => "Not Implemented",
        _ => "Error",
    };
    write!(
        s,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(body)
}

fn json(s: &TcpStream, status: u16, v: Json) -> std::io::Result<()> {
    respond(s, status, "application/json", v.pretty().as_bytes())
}

fn error(s: &TcpStream, status: u16, code: &str, msg: &str) -> std::io::Result<()> {
    json(s, status, Json::obj(vec![("error", Json::obj(vec![("code", Json::str(code)), ("message", Json::str(msg))]))]))
}

fn handle(stream: TcpStream, web: &Path) -> std::io::Result<()> {
    let Some(req) = read_request(&stream)? else { return Ok(()) };
    if !is_loopback(&req.host) {
        return error(&stream, 403, "FORBIDDEN_HOST", "host not allowed");
    }
    if let Some(o) = &req.origin {
        let ok = o.strip_prefix("http://").is_some_and(|h| h == req.host);
        if !ok {
            return error(&stream, 403, "FORBIDDEN_ORIGIN", "origin not allowed");
        }
    }
    let path = req.path.split('?').next().unwrap_or("/");
    match (req.method.as_str(), path) {
        ("GET", "/api/workloads") => {
            let items = [("reach", REACH_PROGRAM), ("pointsto", POINTSTO_PROGRAM), ("bom", BOM_PROGRAM)]
                .iter()
                .map(|(n, p)| Json::obj(vec![("name", Json::str(*n)), ("program", Json::str(*p))]))
                .collect();
            json(&stream, 200, Json::obj(vec![("workloads", Json::Arr(items))]))
        }
        (_, "/api/workloads") => error(&stream, 405, "METHOD", "use GET"),
        (_, p) if p.starts_with("/api/sessions") => {
            error(&stream, 501, "NOT_IMPLEMENTED", "live sessions are pending (FM-1203)")
        }
        (_, p) if p.starts_with("/api/") => error(&stream, 404, "NOT_FOUND", "unknown endpoint"),
        ("GET", p) => static_file(&stream, web, p),
        _ => error(&stream, 405, "METHOD", "use GET"),
    }
}

fn static_file(s: &TcpStream, web: &Path, path: &str) -> std::io::Result<()> {
    let rel = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
    if rel.split('/').any(|seg| seg == ".." || seg.is_empty() || seg.starts_with('.')) {
        return error(s, 404, "NOT_FOUND", "not found");
    }
    let full: PathBuf = web.join(rel);
    let ctype = match full.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("map") | Some("json") => "application/json",
        _ => "application/octet-stream",
    };
    match std::fs::read(&full) {
        Ok(body) => respond(s, 200, ctype, &body),
        Err(_) => error(s, 404, "NOT_FOUND", "not found"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_hosts() {
        for h in ["localhost:7340", "127.0.0.1:1", "[::1]:80", "LOCALHOST"] {
            assert!(is_loopback(h), "{h}");
        }
        for h in ["evil.example:7340", "10.0.0.1", "", "localhost.evil.example"] {
            assert!(!is_loopback(h), "{h}");
        }
    }
}
