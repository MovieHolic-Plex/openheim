//! Browsers cannot open plain sockets. They knock on the same door with a WebSocket, whose frames are unwrapped here into the usual stream of bytes.
use crate::bad;
use sha1::{Digest, Sha1};
use std::{io::{self, Read, Write}, net::IpAddr};

/// Longest request accepted before the switch.
const REQUEST: usize = 8 << 10;

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    bytes.chunks(3).flat_map(|c| {
        let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
        (0..4).map(move |i| if i <= c.len() { LETTERS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' })
    }).collect()
}
fn answer(key: &str) -> String { base64(&Sha1::digest(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11"))) }

/// Read a request and switch to WebSocket. Returns the visitor's address as a proxy in front of us reports it.
pub(crate) fn accept(socket: &mut (impl Read + Write)) -> io::Result<Option<IpAddr>> {
    let (mut text, mut byte) = (vec![], [0]);
    while !text.ends_with(b"\r\n\r\n") {
        if text.len() > REQUEST { return Err(bad("the request is too long")); }
        socket.read_exact(&mut byte)?;
        text.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&text);
    let header = |name: &str| text.lines().skip(1).filter_map(|l| l.split_once(':')).find(|(n, _)| n.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_owned());
    let Some(key) = header("sec-websocket-key").filter(|_| header("upgrade").is_some_and(|u| u.eq_ignore_ascii_case("websocket"))) else {
        socket.write_all(b"HTTP/1.1 426 Upgrade Required\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")?;
        return Err(bad("an ordinary web request"));
    };
    socket.write_all(format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n", answer(&key)).as_bytes())?;
    Ok(header("x-real-ip").and_then(|a| a.parse().ok()))
}

/// What the browser sends, without the frames around it.
pub(crate) struct FromWeb<R> { inner: R, left: u64, mask: [u8; 4], at: usize }
impl<R: Read> FromWeb<R> { pub fn new(inner: R) -> Self { Self { inner, left: 0, mask: [0; 4], at: 0 } } }
impl<R: Read> Read for FromWeb<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() { return Ok(0); }
        while self.left == 0 {
            let mut head = [0; 2];
            self.inner.read_exact(&mut head)?;
            let len = match head[1] & 127 {
                126 => { let mut b = [0; 2]; self.inner.read_exact(&mut b)?; u64::from(u16::from_be_bytes(b)) }
                127 => { let mut b = [0; 8]; self.inner.read_exact(&mut b)?; u64::from_be_bytes(b) }
                n => u64::from(n),
            };
            if head[1] & 128 == 0 { return Err(bad("a browser always masks what it sends")); }
            self.inner.read_exact(&mut self.mask)?;
            self.at = 0;
            match head[0] & 15 {
                0..=2 => self.left = len,
                8 => return Ok(0),
                _ => { if len > 125 { return Err(bad("a control frame is too long")); } io::copy(&mut (&mut self.inner).take(len), &mut io::sink())?; }
            }
        }
        let most = out.len().min(usize::try_from(self.left).unwrap_or(usize::MAX));
        let n = self.inner.read(&mut out[..most])?;
        for b in &mut out[..n] { *b ^= self.mask[self.at % 4]; self.at += 1; }
        self.left -= n as u64;
        Ok(n)
    }
}

/// Wraps every write into a frame of its own.
pub(crate) struct ToWeb<W>(pub W);
impl<W: Write> Write for ToWeb<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut frame = Vec::with_capacity(bytes.len() + 10);
        frame.push(0x82);
        match bytes.len() {
            n @ 0..=125 => frame.push(n as u8),
            n @ 126..=65535 => { frame.push(126); frame.extend((n as u16).to_be_bytes()); }
            n => { frame.push(127); frame.extend((n as u64).to_be_bytes()); }
        }
        frame.extend(bytes);
        self.0.write_all(&frame)?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> { self.0.flush() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_handshake_is_the_one_from_the_standard() { assert_eq!(answer("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="); }
    #[test]
    fn frames_come_out_as_one_stream() {
        // "Hel" and "lo" with a ping in between, then the end.
        let mask = [1u8, 2, 3, 4];
        let frame = |op: u8, body: &[u8]| { let mut f = vec![op, 128 | body.len() as u8]; f.extend(mask); f.extend(body.iter().enumerate().map(|(i, b)| b ^ mask[i % 4])); f };
        let sent = [frame(0x02, b"Hel"), frame(0x89, b"ping"), frame(0x80, b"lo"), frame(0x88, b"")].concat();
        let mut got = String::new();
        FromWeb::new(&sent[..]).read_to_string(&mut got).unwrap();
        assert_eq!(got, "Hello");
        let mut out = vec![];
        ToWeb(&mut out).write_all(&[7; 300]).unwrap();
        assert_eq!((&out[..4], out.len()), (&[0x82, 126, 1, 44][..], 304));
    }
}
