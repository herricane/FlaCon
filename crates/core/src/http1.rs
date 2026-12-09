//! Minimal HTTP/1.1 message framing for the forward proxy: buffered head reading and
//! body relaying (Content-Length, chunked, or until close), so connections can be kept alive.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// How the end of a message body is determined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyLen {
    None,
    Length(u64),
    Chunked,
    /// The body ends when the sender closes the connection (responses only).
    UntilClose,
}

/// Header lookup helpers over httparse headers.
pub fn header<'a>(headers: &'a [httparse::Header<'_>], name: &str) -> Option<&'a [u8]> {
    headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value)
}

/// Whether a comma-separated header (e.g. Connection, Transfer-Encoding) contains `token`.
pub fn has_token(headers: &[httparse::Header<'_>], name: &str, token: &str) -> bool {
    headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case(name))
        .flat_map(|h| h.value.split(|&b| b == b','))
        .any(|t| t.trim_ascii().eq_ignore_ascii_case(token.as_bytes()))
}

fn content_length(headers: &[httparse::Header<'_>]) -> Result<Option<u64>> {
    match header(headers, "content-length") {
        None => Ok(None),
        Some(v) => {
            let s = std::str::from_utf8(v).ok().map(str::trim);
            let n = s.and_then(|s| s.parse().ok()).with_context(|| {
                format!("invalid Content-Length {:?}", String::from_utf8_lossy(v))
            })?;
            Ok(Some(n))
        }
    }
}

/// Body framing of a request (RFC 9112 §6.3): chunked, Content-Length, or no body.
pub fn request_body(headers: &[httparse::Header<'_>]) -> Result<BodyLen> {
    if header(headers, "transfer-encoding").is_some() {
        if has_token(headers, "transfer-encoding", "chunked") {
            return Ok(BodyLen::Chunked);
        }
        bail!("unsupported request Transfer-Encoding");
    }
    Ok(match content_length(headers)? {
        Some(0) | None => BodyLen::None,
        Some(n) => BodyLen::Length(n),
    })
}

/// Body framing of a response to `method` with status `code`.
pub fn response_body(method: &str, code: u16, headers: &[httparse::Header<'_>]) -> Result<BodyLen> {
    if method.eq_ignore_ascii_case("HEAD")
        || (100..200).contains(&code)
        || code == 204
        || code == 304
    {
        return Ok(BodyLen::None);
    }
    if header(headers, "transfer-encoding").is_some() {
        // Chunked must be the final encoding; otherwise the body runs until close
        return Ok(if has_token(headers, "transfer-encoding", "chunked") {
            BodyLen::Chunked
        } else {
            BodyLen::UntilClose
        });
    }
    Ok(match content_length(headers)? {
        Some(0) => BodyLen::None,
        Some(n) => BodyLen::Length(n),
        None => BodyLen::UntilClose,
    })
}

/// A reader with an internal buffer, so bytes read past a message head are not lost.
pub struct BufIo<R> {
    inner: R,
    buf: Vec<u8>,
    start: usize,
    end: usize,
    /// Per-read idle timeout.
    idle: Duration,
}

/// Result of [`BufIo::read_head`].
pub enum Head {
    /// A complete head, including the terminating blank line.
    Complete(Vec<u8>),
    /// The peer closed the connection before sending any byte.
    Eof,
}

impl<R: AsyncRead + Unpin> BufIo<R> {
    pub fn new(inner: R, capacity: usize, idle: Duration) -> Self {
        Self {
            inner,
            buf: vec![0; capacity],
            start: 0,
            end: 0,
            idle,
        }
    }

    fn buffered(&self) -> &[u8] {
        &self.buf[self.start..self.end]
    }

    /// Takes everything buffered (used when switching to a raw tunnel).
    pub fn take_buffered(&mut self) -> Vec<u8> {
        let out = self.buffered().to_vec();
        self.start = 0;
        self.end = 0;
        out
    }

    pub fn into_inner(self) -> R {
        self.inner
    }

    /// Reads more data into the buffer. Returns the number of new bytes (0 at EOF).
    async fn fill(&mut self) -> Result<usize> {
        if self.start == self.end {
            self.start = 0;
            self.end = 0;
        } else if self.end == self.buf.len() {
            self.buf.copy_within(self.start..self.end, 0);
            self.end -= self.start;
            self.start = 0;
        }
        if self.end == self.buf.len() {
            let len = self.buf.len();
            self.buf.resize(len * 2, 0);
        }
        let n = tokio::time::timeout(self.idle, self.inner.read(&mut self.buf[self.end..]))
            .await
            .context("timed out waiting for data")?
            .context("read failed")?;
        self.end += n;
        Ok(n)
    }

    /// Reads a message head (up to and including `\r\n\r\n`), at most `max` bytes.
    pub async fn read_head(&mut self, max: usize) -> Result<Head> {
        let mut scanned: usize = 0;
        loop {
            let data = self.buffered();
            let from = scanned.saturating_sub(3);
            if let Some(pos) = data[from..].windows(4).position(|w| w == b"\r\n\r\n") {
                let len = from + pos + 4;
                let head = data[..len].to_vec();
                self.start += len;
                return Ok(Head::Complete(head));
            }
            if data.len() > max {
                bail!("message head too large");
            }
            scanned = data.len();
            if self.fill().await? == 0 {
                if scanned == 0 {
                    return Ok(Head::Eof);
                }
                bail!("connection closed in the middle of a message head");
            }
        }
    }

    /// Reads one line including its CRLF, at most `max` bytes.
    async fn read_line(&mut self, max: usize) -> Result<Vec<u8>> {
        loop {
            if let Some(pos) = self.buffered().iter().position(|&b| b == b'\n') {
                let line = self.buffered()[..=pos].to_vec();
                self.start += pos + 1;
                return Ok(line);
            }
            if self.buffered().len() > max {
                bail!("line too long");
            }
            if self.fill().await? == 0 {
                bail!("connection closed in the middle of a chunked body");
            }
        }
    }

    /// Copies exactly `n` bytes to `w`.
    async fn copy_exact<W: AsyncWrite + Unpin>(
        &mut self,
        w: &mut W,
        mut n: u64,
        count: &mut impl FnMut(usize),
    ) -> Result<()> {
        while n > 0 {
            if self.start == self.end && self.fill().await? == 0 {
                bail!("connection closed before the end of the body");
            }
            let take = (self.end - self.start).min(usize::try_from(n).unwrap_or(usize::MAX));
            write(w, &self.buf[self.start..self.start + take], self.idle).await?;
            self.start += take;
            n -= take as u64;
            count(take);
        }
        Ok(())
    }

    /// Relays a message body framed as `len` to `w`, byte for byte. `count` is called with the
    /// number of bytes written each time. Returns the total body size.
    pub async fn copy_body<W: AsyncWrite + Unpin>(
        &mut self,
        w: &mut W,
        len: BodyLen,
        mut count: impl FnMut(usize),
    ) -> Result<u64> {
        let mut total = 0u64;
        let mut counted = |n: usize| {
            total += n as u64;
            count(n);
        };
        match len {
            BodyLen::None => {}
            BodyLen::Length(n) => self.copy_exact(w, n, &mut counted).await?,
            BodyLen::Chunked => loop {
                let line = self.read_line(4096).await?;
                write(w, &line, self.idle).await?;
                counted(line.len());
                let size = std::str::from_utf8(&line)
                    .ok()
                    .and_then(|s| s.split(';').next())
                    .and_then(|s| u64::from_str_radix(s.trim(), 16).ok())
                    .context("invalid chunk size")?;
                if size == 0 {
                    // Trailer section, ended by an empty line
                    loop {
                        let line = self.read_line(8192).await?;
                        write(w, &line, self.idle).await?;
                        counted(line.len());
                        if line == b"\r\n" || line == b"\n" {
                            break;
                        }
                    }
                    break;
                }
                // Chunk data plus its trailing CRLF
                self.copy_exact(w, size + 2, &mut counted).await?;
            },
            BodyLen::UntilClose => loop {
                if self.start == self.end && self.fill().await? == 0 {
                    break;
                }
                let n = self.end - self.start;
                write(w, &self.buf[self.start..self.end], self.idle).await?;
                self.start = self.end;
                counted(n);
            },
        }
        Ok(total)
    }
}

async fn write<W: AsyncWrite + Unpin>(w: &mut W, data: &[u8], idle: Duration) -> Result<()> {
    tokio::time::timeout(idle, w.write_all(data))
        .await
        .context("timed out writing")?
        .context("write failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Duration = Duration::from_secs(5);

    fn parse_resp(head: &[u8]) -> (u16, Vec<(String, Vec<u8>)>) {
        let mut h = [httparse::EMPTY_HEADER; 16];
        let mut r = httparse::Response::new(&mut h);
        r.parse(head).unwrap();
        let code = r.code.unwrap();
        (
            code,
            r.headers
                .iter()
                .map(|h| (h.name.to_owned(), h.value.to_vec()))
                .collect(),
        )
    }

    fn framing(method: &str, head: &[u8]) -> BodyLen {
        let mut h = [httparse::EMPTY_HEADER; 16];
        let mut r = httparse::Response::new(&mut h);
        r.parse(head).unwrap();
        response_body(method, r.code.unwrap(), r.headers).unwrap()
    }

    #[test]
    fn response_framing() {
        assert_eq!(
            framing("GET", b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n"),
            BodyLen::Length(5)
        );
        assert_eq!(
            framing("HEAD", b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n"),
            BodyLen::None
        );
        assert_eq!(
            framing("GET", b"HTTP/1.1 304 Not Modified\r\n\r\n"),
            BodyLen::None
        );
        assert_eq!(
            framing(
                "GET",
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, chunked\r\n\r\n"
            ),
            BodyLen::Chunked
        );
        assert_eq!(
            framing("GET", b"HTTP/1.1 200 OK\r\n\r\n"),
            BodyLen::UntilClose
        );
        let (code, headers) = parse_resp(b"HTTP/1.1 204 No Content\r\nX: y\r\n\r\n");
        assert_eq!(code, 204);
        assert_eq!(headers.len(), 1);
    }

    #[test]
    fn request_framing() {
        let mut h = [httparse::EMPTY_HEADER; 16];
        let mut r = httparse::Request::new(&mut h);
        r.parse(b"POST / HTTP/1.1\r\nContent-Length: 3\r\nConnection: keep-alive, Upgrade\r\n\r\n")
            .unwrap();
        assert_eq!(request_body(r.headers).unwrap(), BodyLen::Length(3));
        assert!(has_token(r.headers, "connection", "upgrade"));
        assert!(!has_token(r.headers, "connection", "close"));
    }

    #[tokio::test]
    async fn heads_and_bodies_keep_message_boundaries() {
        // Two pipelined messages: a chunked one and a fixed-length one
        let data: &[u8] = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\
4;ext=1\r\nWiki\r\n5\r\npedia\r\n0\r\nTrailer: x\r\n\r\n\
HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabcEXTRA";
        // A tiny buffer forces many refills and buffer growth
        let mut r = BufIo::new(data, 7, T);
        let Head::Complete(h) = r.read_head(1024).await.unwrap() else {
            panic!("expected a head");
        };
        assert!(h.ends_with(b"chunked\r\n\r\n"));
        let mut out = Vec::new();
        let n = r
            .copy_body(&mut out, BodyLen::Chunked, |_| {})
            .await
            .unwrap();
        assert_eq!(
            out,
            b"4;ext=1\r\nWiki\r\n5\r\npedia\r\n0\r\nTrailer: x\r\n\r\n"
        );
        assert_eq!(n, out.len() as u64);

        let Head::Complete(h) = r.read_head(1024).await.unwrap() else {
            panic!("expected a head");
        };
        assert!(h.starts_with(b"HTTP/1.1 200 OK\r\nContent-Length: 3"));
        let mut out = Vec::new();
        r.copy_body(&mut out, BodyLen::Length(3), |_| {})
            .await
            .unwrap();
        assert_eq!(out, b"abc");
        assert_eq!(r.take_buffered(), b"EXTRA");
        assert!(matches!(r.read_head(1024).await.unwrap(), Head::Eof));
    }

    #[tokio::test]
    async fn truncated_bodies_are_errors() {
        let mut r = BufIo::new(&b"ab"[..], 16, T);
        let mut out = Vec::new();
        assert!(
            r.copy_body(&mut out, BodyLen::Length(5), |_| {})
                .await
                .is_err()
        );
        let mut r = BufIo::new(&b"zz\r\n"[..], 16, T);
        assert!(
            r.copy_body(&mut out, BodyLen::Chunked, |_| {})
                .await
                .is_err()
        );
        let mut r = BufIo::new(&b"GET / HT"[..], 16, T);
        assert!(r.read_head(1024).await.is_err());
        let mut r = BufIo::new(&b"until close"[..], 4, T);
        let mut out = Vec::new();
        r.copy_body(&mut out, BodyLen::UntilClose, |_| {})
            .await
            .unwrap();
        assert_eq!(out, b"until close");
    }
}
