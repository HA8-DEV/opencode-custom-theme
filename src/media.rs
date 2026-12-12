//! Loopback HTTP media server (std::net only): serves theme assets, user media,
//! payload, `/themes`, and `/health` to the injected page, with RFC 7233 single-range
//! support, CORS headers, and canonical path-traversal protection.

use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::theme;

pub const DEFAULT_PORT: u16 = 47822;

pub fn port() -> u16 {
    env::var("OPENCODE_THEME_MEDIA_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_PORT)
}

pub fn spawn(root: PathBuf) {
    let bind_port = port();
    thread::spawn(move || {
        let Ok(listener) = TcpListener::bind(("127.0.0.1", bind_port)) else {
            return;
        };
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let root = root.clone();
            thread::spawn(move || handle(stream, root));
        }
    });
}

fn content_type(path: &str) -> &'static str {
    let lower = path.to_lowercase();
    if lower.ends_with(".mp4") {
        "video/mp4"
    } else if lower.ends_with(".webm") {
        "video/webm"
    } else if lower.ends_with(".js") || lower.ends_with(".cjs") || lower.ends_with(".mjs") {
        "text/javascript; charset=utf-8"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if lower.ends_with(".json") {
        "application/json; charset=utf-8"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".woff2") {
        "font/woff2"
    } else if lower.ends_with(".ttf") {
        "font/ttf"
    } else if lower.ends_with(".mp3") {
        "audio/mpeg"
    } else if lower.ends_with(".wav") {
        "audio/wav"
    } else {
        "application/octet-stream"
    }
}

pub fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            let val = u8::from_str_radix(hex, 16).ok()?;
            if val == 0 {
                return None;
            }
            out.push(val);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Resolve a URL subpath under `base`, rejecting `..`, backslashes, root prefixes,
/// and symlinks escaping `base`.
pub fn safe_subpath(base: &Path, raw_rel: &str) -> Option<PathBuf> {
    let decoded = percent_decode(raw_rel)?;
    if decoded.contains('\\') || decoded.contains('\0') {
        return None;
    }
    let rel = Path::new(&decoded);
    for comp in rel.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    let joined = base.join(rel);
    let canon_base = fs::canonicalize(base).ok()?;
    let canon_target = fs::canonicalize(&joined).ok()?;
    if !canon_target.starts_with(&canon_base) {
        return None;
    }
    Some(canon_target)
}

pub fn parse_range(header: &str, total: u64) -> Option<(u64, u64)> {
    if total == 0 {
        return None;
    }
    let spec = header.strip_prefix("bytes=")?.trim();
    if spec.contains(',') {
        return None;
    }
    let (start_s, end_s) = spec.split_once('-')?;
    if start_s.is_empty() {
        // Suffix byte range: bytes=-N
        let suffix: u64 = end_s.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
    }
    let start: u64 = start_s.parse().ok()?;
    let end: u64 = if end_s.is_empty() {
        total - 1
    } else {
        end_s.parse().ok()?
    };
    if start >= total || end < start {
        return None;
    }
    Some((start, end.min(total - 1)))
}

pub fn format_response_headers(
    status: u16,
    ctype: &str,
    content_len: usize,
    extra: &str,
    cache_control: &str,
) -> String {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        206 => "Partial Content",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        416 => "Range Not Satisfiable",
        _ => "Error",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\n\
Content-Type: {}\r\n\
Content-Length: {}\r\n\
Cache-Control: {}\r\n\
Accept-Ranges: bytes\r\n\
Access-Control-Allow-Origin: *\r\n\
Access-Control-Allow-Methods: GET, HEAD, OPTIONS\r\n\
Access-Control-Allow-Headers: Range, Content-Type\r\n",
        status, reason, ctype, content_len, cache_control
    );
    if !extra.is_empty() {
        head.push_str(extra);
        if !extra.ends_with("\r\n") {
            head.push_str("\r\n");
        }
    }
    head.push_str("Connection: close\r\n\r\n");
    head
}

fn respond(
    stream: &mut TcpStream,
    status: u16,
    ctype: &str,
    extra: &str,
    body: &[u8],
    head_only: bool,
    cache_control: &str,
) {
    let head = format_response_headers(status, ctype, body.len(), extra, cache_control);
    let _ = stream.write_all(head.as_bytes());
    if !head_only && !body.is_empty() {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

fn handle(mut stream: TcpStream, root: PathBuf) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    while buf.len() < 16384 {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let head = String::from_utf8_lossy(&buf).into_owned();
    let mut parts = head.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_path = parts.next().unwrap_or("/");

    if method == "OPTIONS" {
        respond(&mut stream, 204, "text/plain", "", b"", true, "no-store");
        return;
    }
    if method != "GET" && method != "HEAD" {
        respond(
            &mut stream,
            405,
            "application/json; charset=utf-8",
            "Allow: GET, HEAD, OPTIONS\r\n",
            b"{\"error\":\"method not allowed\"}",
            false,
            "no-store",
        );
        return;
    }

    let path_only = raw_path.split('?').next().unwrap_or("/");

    if path_only == "/health" {
        let body = format!("{{\"ok\":true,\"port\":{}}}", port());
        respond(
            &mut stream,
            200,
            "application/json; charset=utf-8",
            "",
            body.as_bytes(),
            method == "HEAD",
            "no-store",
        );
        return;
    }

    if path_only == "/themes" {
        let items: Vec<String> = theme::load_all_themes(&root)
            .iter()
            .map(|t| t.to_engine_json())
            .collect();
        let body = format!("{{\"themes\":[{}]}}", items.join(","));
        respond(
            &mut stream,
            200,
            "application/json; charset=utf-8",
            "",
            body.as_bytes(),
            method == "HEAD",
            "no-cache",
        );
        return;
    }

    let (file, cache_control): (PathBuf, &str) = if let Some(rel) = path_only.strip_prefix("/assets/") {
        if rel.contains("..") || rel.contains('\\') {
            respond(
                &mut stream,
                403,
                "application/json; charset=utf-8",
                "",
                b"{\"error\":\"forbidden\"}",
                false,
                "no-store",
            );
            return;
        }
        let base = root.join("themes").join("assets");
        match safe_subpath(&base, rel) {
            Some(p) => (p, "public, max-age=86400"),
            None => {
                respond(
                    &mut stream,
                    404,
                    "application/json; charset=utf-8",
                    "",
                    b"{\"error\":\"not found\"}",
                    false,
                    "no-store",
                );
                return;
            }
        }
    } else if let Some(rel) = path_only.strip_prefix("/user_media/") {
        if rel.contains("..") || rel.contains('\\') {
            respond(
                &mut stream,
                403,
                "application/json; charset=utf-8",
                "",
                b"{\"error\":\"forbidden\"}",
                false,
                "no-store",
            );
            return;
        }
        let base = root.join("themes").join("user_media");
        match safe_subpath(&base, rel) {
            Some(p) => (p, "public, max-age=86400"),
            None => {
                respond(
                    &mut stream,
                    404,
                    "application/json; charset=utf-8",
                    "",
                    b"{\"error\":\"not found\"}",
                    false,
                    "no-store",
                );
                return;
            }
        }
    } else if path_only == "/payload" {
        (root.join("dist").join("theme_payload.js"), "no-cache")
    } else if path_only == "/gui-plugin" {
        (root.join("dist").join("gui-experimental.cjs"), "no-cache")
    } else {
        respond(
            &mut stream,
            404,
            "application/json; charset=utf-8",
            "",
            b"{\"error\":\"not found\"}",
            false,
            "no-store",
        );
        return;
    };

    let Ok(bytes) = fs::read(&file) else {
        respond(
            &mut stream,
            404,
            "application/json; charset=utf-8",
            "",
            b"{\"error\":\"not found\"}",
            false,
            "no-store",
        );
        return;
    };
    let total = bytes.len() as u64;
    let ctype = if path_only == "/payload" || path_only == "/gui-plugin" {
        "text/javascript; charset=utf-8"
    } else {
        content_type(path_only)
    };

    let range_line = head
        .lines()
        .find(|l| l.to_ascii_lowercase().starts_with("range:"));
    if let Some(line) = range_line {
        let spec = line.splitn(2, ':').nth(1).unwrap_or("").trim();
        if let Some((start, end)) = parse_range(spec, total) {
            let slice = &bytes[start as usize..=(end as usize)];
            let extra = format!("Content-Range: bytes {}-{}/{}\r\n", start, end, total);
            respond(
                &mut stream,
                206,
                ctype,
                &extra,
                slice,
                method == "HEAD",
                cache_control,
            );
        } else {
            let extra = format!("Content-Range: bytes */{}\r\n", total);
            respond(
                &mut stream,
                416,
                "application/json; charset=utf-8",
                &extra,
                b"{\"error\":\"range not satisfiable\"}",
                method == "HEAD",
                "no-store",
            );
        }
    } else {
        respond(
            &mut stream,
            200,
            ctype,
            "",
            &bytes,
            method == "HEAD",
            cache_control,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_headers_have_single_terminator() {
        let h = format_response_headers(200, "application/json", 12, "", "no-store");
        let parts: Vec<&str> = h.split("\r\n\r\n").collect();
        assert_eq!(parts.len(), 2, "must have exactly one header terminator: {:?}", h);
        assert!(parts[1].is_empty());
        assert!(parts[0].contains("Connection: close"));
        assert!(parts[0].contains("Access-Control-Allow-Origin: *"));
    }

    #[test]
    fn response_headers_with_extra_have_single_terminator() {
        let h = format_response_headers(
            206,
            "video/mp4",
            100,
            "Content-Range: bytes 0-99/500\r\n",
            "public, max-age=86400",
        );
        let parts: Vec<&str> = h.split("\r\n\r\n").collect();
        assert_eq!(parts.len(), 2);
        assert!(parts[0].contains("Content-Range: bytes 0-99/500"));
        assert!(parts[0].contains("Connection: close"));
    }

    #[test]
    fn parses_ranges_including_suffix_and_rejects_bad() {
        assert_eq!(parse_range("bytes=0-9", 100), Some((0, 9)));
        assert_eq!(parse_range("bytes=90-", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=100-120", 100), None);
        assert_eq!(parse_range("bytes=50-20", 100), None);
    }

    #[test]
    fn percent_decode_handles_spaces_and_rejects_null() {
        assert_eq!(percent_decode("hello%20world.png").as_deref(), Some("hello world.png"));
        assert_eq!(percent_decode("bad%00file"), None);
    }
}
