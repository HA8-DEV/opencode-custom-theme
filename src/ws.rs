//! Minimal RFC 6455 WebSocket client (std-only): handshake, masked
//! client frames, fragmented message reassembly, ping/pong handling,
//! and a bounded drain used by the CDP layer.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct WsClient {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    counter: u64,
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        out.push(TABLE[(b[0] >> 2) as usize] as char);
        out.push(TABLE[(((b[0] & 0x3) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(((b[1] & 0xf) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(b[2] & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn parse_ws_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("ws://")?;
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = hostport.rsplit_once(':')?;
    Some((host.to_string(), port.parse().ok()?, path))
}

impl WsClient {
    pub fn connect(url: &str) -> io::Result<Self> {
        let (host, port, path) = parse_ws_url(url)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bad ws url"))?;
        let stream = TcpStream::connect((host.as_str(), port))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        let mut writer = stream.try_clone()?;
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x2545_f491_4f6c_dd1d);
        let mut key_bytes = [0u8; 16];
        key_bytes[..8].copy_from_slice(&seed.to_le_bytes());
        key_bytes[8..].copy_from_slice(&(seed ^ 0xa5a5_9e37_79b9_7f4a).to_le_bytes());
        let key = base64_encode(&key_bytes);
        write!(
            writer,
            "GET {} HTTP/1.1\r\nHost: {}:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\r\n",
            path, host, port, key
        )?;
        writer.flush()?;
        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line)?;
        if !status_line.contains("101") {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionRefused,
                format!("ws handshake rejected: {}", status_line.trim()),
            ));
        }
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line)?;
            if n == 0 || line == "\r\n" || line == "\n" {
                break;
            }
        }
        Ok(Self { reader, writer, counter: 0 })
    }

    fn send_frame(&mut self, opcode: u8, payload: &[u8]) -> io::Result<()> {
        self.counter = self.counter.wrapping_add(1).wrapping_mul(6364136223846793005).wrapping_add(1);
        let mask = (self.counter as u32).to_be_bytes();
        let mut frame = Vec::with_capacity(payload.len() + 14);
        frame.push(0x80 | opcode);
        let len = payload.len() as u64;
        if len < 126 {
            frame.push(0x80 | len as u8);
        } else if len <= u16::MAX as u64 {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&len.to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        for (i, b) in payload.iter().enumerate() {
            frame.push(b ^ mask[i % 4]);
        }
        self.writer.write_all(&frame)?;
        self.writer.flush()
    }

    pub fn send_text(&mut self, msg: &str) -> io::Result<()> {
        self.send_frame(0x1, msg.as_bytes())
    }

    fn send_pong(&mut self, payload: &[u8]) -> io::Result<()> {
        self.send_frame(0xA, payload)
    }

    /// Read one complete text message (reassembling fragments). Returns
    /// None on timeout, EOF, or a protocol error — callers treat that as
    /// "no more messages right now".
    pub fn read_message(&mut self) -> Option<String> {
        let mut acc: Vec<u8> = Vec::new();
        loop {
            let mut head = [0u8; 2];
            self.reader.read_exact(&mut head).ok()?;
            let fin = head[0] & 0x80 != 0;
            let opcode = head[0] & 0x0f;
            let masked = head[1] & 0x80 != 0;
            let mut len = (head[1] & 0x7f) as u64;
            match len {
                126 => {
                    let mut b = [0u8; 2];
                    self.reader.read_exact(&mut b).ok()?;
                    len = u16::from_be_bytes(b) as u64;
                }
                127 => {
                    let mut b = [0u8; 8];
                    self.reader.read_exact(&mut b).ok()?;
                    len = u64::from_be_bytes(b);
                }
                _ => {}
            }
            if len > 8_388_608 {
                return None;
            }
            let mut mask = [0u8; 4];
            if masked {
                self.reader.read_exact(&mut mask).ok()?;
            }
            let mut payload = vec![0u8; len as usize];
            self.reader.read_exact(&mut payload).ok()?;
            if masked {
                for (i, b) in payload.iter_mut().enumerate() {
                    *b ^= mask[i % 4];
                }
            }
            match opcode {
                0x9 => {
                    let _ = self.send_pong(&payload);
                    continue;
                }
                0x8 => return None,
                0x0 | 0x1 | 0x2 => {
                    acc.extend_from_slice(&payload);
                    if fin {
                        return String::from_utf8(acc).ok();
                    }
                }
                _ => continue,
            }
        }
    }

    pub fn set_timeout(&mut self, ms: u64) {
        let _ = self
            .reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_millis(ms)));
    }

    /// Collect every message that arrives within a short quiet window.
    pub fn drain(&mut self) -> Vec<String> {
        let _ = self.reader.get_ref().set_read_timeout(Some(Duration::from_millis(300)));
        let mut out = Vec::new();
        while let Some(msg) = self.read_message() {
            out.push(msg);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ws_urls() {
        assert_eq!(
            parse_ws_url("ws://127.0.0.1:9222/devtools/page/123"),
            Some(("127.0.0.1".into(), 9222, "/devtools/page/123".into()))
        );
        assert_eq!(
            parse_ws_url("ws://localhost:8080"),
            Some(("localhost".into(), 8080, "/".into()))
        );
        assert_eq!(parse_ws_url("http://127.0.0.1:9222/"), None);
    }

    #[test]
    fn base64_encodes_rfc_vectors() {
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }
}
