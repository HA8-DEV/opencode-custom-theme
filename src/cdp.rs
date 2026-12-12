//! CDP discovery + minimal JSON-RPC calls for the OpenCode desktop app.
//!
//! When an Electron dev/custom build is launched with `--remote-debugging-port`,
//! it writes a `DevToolsActivePort` file (line 1 = port, line 2 = ws path) into
//! its user-data directory and serves `GET /json/list` with one
//! `webSocketDebuggerUrl` per target. `OPENCODE_CDP_PORT` can also override
//! discovery explicitly.

use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::ws::WsClient;

fn candidate_port_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for var in ["APPDATA", "LOCALAPPDATA"] {
        if let Some(mut base) = env::var_os(var).map(PathBuf::from) {
            for sub in [
                "ai.opencode.desktop",
                "OpenCode",
                "@opencode-aidesktop",
                "opencode",
            ] {
                base.push(sub);
                out.push(base.join("DevToolsActivePort"));
                base.pop();
            }
        }
    }
    out
}

/// Discover the CDP debugging port from `OPENCODE_CDP_PORT` or the app's
/// `DevToolsActivePort` file.
pub fn discover_port() -> Option<u16> {
    if let Ok(v) = env::var("OPENCODE_CDP_PORT") {
        if let Ok(port) = v.trim().parse::<u16>() {
            if port > 0 {
                return Some(port);
            }
        }
    }
    for file in candidate_port_files() {
        if let Ok(text) = fs::read_to_string(&file) {
            if let Some(first) = text.lines().next() {
                if let Ok(port) = first.trim().parse::<u16>() {
                    if port > 0 {
                        return Some(port);
                    }
                }
            }
        }
    }
    None
}

fn http_get(port: u16, path: &str) -> Option<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(2))).ok()?;
    write!(
        stream,
        "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
        path, port
    )
    .ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn extract_json_str<'a>(obj: &'a str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let idx = obj.find(&needle)?;
    let tail = &obj[idx + needle.len()..];
    let colon = tail.find(':')?;
    let after = tail[colon + 1..].trim_start();
    let rest = after.strip_prefix('"')?;
    let mut out = String::new();
    let mut esc = false;
    for ch in rest.chars() {
        if esc {
            match ch {
                '/' => out.push('/'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                'n' => out.push('\n'),
                other => out.push(other),
            }
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

/// Extract page target WebSocket URLs from a `/json/list` HTTP body,
/// skipping DevTools inspector windows and non-page targets.
pub fn extract_page_ws_urls(body: &str) -> Vec<String> {
    let json = body
        .split_once("\r\n\r\n")
        .map(|(_, b)| b)
        .unwrap_or(body);
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    let mut obj_start: Option<usize> = None;

    for (i, ch) in json.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => {
                if depth == 0 {
                    obj_start = Some(i);
                }
                depth += 1;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    if let Some(start) = obj_start.take() {
                        let obj = &json[start..=i];
                        let target_type = extract_json_str(obj, "type").unwrap_or_default();
                        let page_url = extract_json_str(obj, "url").unwrap_or_default();
                        let is_devtools = page_url.starts_with("devtools://");
                        if (target_type.is_empty() || target_type == "page") && !is_devtools {
                            if let Some(ws_url) = extract_json_str(obj, "webSocketDebuggerUrl") {
                                out.push(ws_url);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// All non-devtools page WebSocket URLs from `/json/list`.
pub fn list_ws_urls(port: u16) -> Vec<String> {
    let Some(body) = http_get(port, "/json/list") else {
        return Vec::new();
    };
    extract_page_ws_urls(&body)
}

pub fn connect(url: &str) -> io::Result<WsClient> {
    WsClient::connect(url)
}

/// JSON-escape a string into a quoted JSON string literal.
pub fn json_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn send_json(ws: &mut WsClient, id: u64, method: &str, params_json: &str) -> io::Result<()> {
    let msg = format!(
        "{{\"id\":{},\"method\":{},\"params\":{}}}",
        id,
        json_quote(method),
        params_json
    );
    ws.send_text(&msg)
}

/// Check whether a CDP JSON message carries exact response `"id": <id>`.
pub fn matches_rpc_id(msg: &str, id: u64) -> bool {
    let id_str = id.to_string();
    let mut search = msg;
    while let Some(pos) = search.find("\"id\"") {
        let after = &search[pos + 4..];
        let trimmed = after.trim_start();
        if let Some(rest) = trimmed.strip_prefix(':') {
            let digits = rest.trim_start();
            if let Some(tail) = digits.strip_prefix(&id_str) {
                let boundary_ok = tail
                    .chars()
                    .next()
                    .map(|c| !c.is_ascii_digit())
                    .unwrap_or(true);
                if boundary_ok {
                    return true;
                }
            }
        }
        search = &search[pos + 4..];
    }
    false
}

/// Read messages until the response for `id` arrives or the budget runs out.
pub fn read_until_id(ws: &mut WsClient, id: u64, total_ms: u64) -> Option<String> {
    let deadline = Instant::now() + Duration::from_millis(total_ms);
    ws.set_timeout(500);
    while Instant::now() < deadline {
        if let Some(msg) = ws.read_message() {
            if matches_rpc_id(&msg, id) {
                return Some(msg);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_exact_rpc_id_without_prefix_collision() {
        assert!(matches_rpc_id(r#"{"id":1,"result":{}}"#, 1));
        assert!(matches_rpc_id(r#"{"id": 1, "result":{}}"#, 1));
        assert!(!matches_rpc_id(r#"{"id":10,"result":{}}"#, 1));
        assert!(!matches_rpc_id(r#"{"id":123}"#, 12));
        assert!(matches_rpc_id(r#"{"id":42}"#, 42));
    }

    #[test]
    fn filters_page_targets_and_skips_devtools_and_workers() {
        let http = "HTTP/1.1 200 OK\r\n\r\n[\
            {\"type\":\"page\",\"url\":\"oc://renderer/index.html\",\"webSocketDebuggerUrl\":\"ws://127.0.0.1:9222/devtools/page/A\"},\
            {\"type\":\"page\",\"url\":\"devtools://devtools/bundled/inspector.html\",\"webSocketDebuggerUrl\":\"ws://127.0.0.1:9222/devtools/page/B\"},\
            {\"type\":\"service_worker\",\"url\":\"oc://renderer/sw.js\",\"webSocketDebuggerUrl\":\"ws://127.0.0.1:9222/devtools/page/C\"}\
        ]";
        assert_eq!(
            extract_page_ws_urls(http),
            vec!["ws://127.0.0.1:9222/devtools/page/A".to_string()]
        );
    }

    #[test]
    fn json_quote_escapes_control_chars() {
        assert_eq!(json_quote("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
    }
}
