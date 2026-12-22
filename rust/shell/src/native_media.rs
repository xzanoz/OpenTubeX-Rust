//! Native downloads and DLNA casting for the shell, kept free of
//! Tauri types so the parsing and file handling can be unit-tested
//! without the platform webview libraries (same split as
//! `invidious_route`).
//!
//! Downloads stream over a small HTTP/1.1 client for `http://` and
//! over `ureq` with rustls for `https://` (the `opentubex-net`
//! transport reads bodies as lossy UTF-8 text, which would corrupt
//! a binary file). Redirects are followed by hand for both schemes,
//! so every hop gets the same URL validation, streaming,
//! cancellation, and no-overwrite rules.
//!
//! Casting mirrors `src/main/dlnaCast.js` and `src/dlnaProtocol.js`:
//! SSDP discovery for MediaRenderer devices, the device description
//! fetched over plain HTTP on the LAN, and AVTransport SOAP actions.
//! A numeric host in a device-supplied URL must match the SSDP sender
//! and is rewritten to the sender address, so a device cannot point
//! the shell at a different host. Unlike the Electron shell there is
//! no local media proxy or mux here: the renderer-supplied media URL
//! is handed to the device as-is, and a device that was not
//! discovered is an error, never a pretend success.

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const MAX_REDIRECTS: usize = 5;
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_FILE_NAME_CHARS: usize = 180;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// A validated http(s) URL, split for the HTTP client and for
/// resolving device-supplied relative URLs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub explicit_port: bool,
    /// `host[:port]` as sent in the `Host` header (IPv6 bracketed).
    pub authority: String,
    /// Path plus optional `?query`, always starting with `/`.
    pub path_query: String,
}

impl ParsedUrl {
    pub fn is_https(&self) -> bool {
        self.scheme == "https"
    }

    fn render(&self) -> String {
        format!("{}://{}{}", self.scheme, self.authority, self.path_query)
    }
}

/// Validates a download/media URL: http or https, a host, no
/// userinfo, fragment, whitespace, control characters, or backslash.
/// The query string stays, since signed media URLs need it.
pub fn parse_http_url(url: &str) -> Result<ParsedUrl, String> {
    let url = url.trim();
    if url.is_empty()
        || url.contains(['#', '\\'])
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(format!("invalid URL: {url}"));
    }
    let (scheme, rest) = match url.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => ("http", rest),
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") => ("https", rest),
        _ => return Err(format!("only http and https URLs are allowed: {url}")),
    };
    let (authority, path_query) = match rest.find('/') {
        Some(index) => (&rest[..index], rest[index..].to_string()),
        None => match rest.find('?') {
            Some(index) => (&rest[..index], format!("/{}", &rest[index..])),
            None => (rest, "/".to_string()),
        },
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(format!("invalid URL: {url}"));
    }
    let (host, port, explicit_port) = parse_authority(authority, scheme == "https")
        .ok_or_else(|| format!("invalid URL: {url}"))?;
    let authority = if explicit_port {
        format!("{}:{port}", bracket_host(&host))
    } else {
        bracket_host(&host)
    };
    Ok(ParsedUrl {
        scheme: scheme.to_string(),
        host,
        port,
        explicit_port,
        authority,
        path_query,
    })
}

fn bracket_host(host: &str) -> String {
    if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    }
}

fn parse_authority(authority: &str, https: bool) -> Option<(String, u16, bool)> {
    let default_port = if https { 443 } else { 80 };
    let (host, port, explicit_port) = if let Some(rest) = authority.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        // IPv6 literal: hex, colons, and dots (IPv4-mapped) only.
        if host.is_empty()
            || !host
                .chars()
                .all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.')
        {
            return None;
        }
        match tail {
            "" => (host, default_port, false),
            _ => (host, parse_port(tail.strip_prefix(':')?)?, true),
        }
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host, parse_port(port)?, true),
            None => (authority, default_port, false),
        }
    };
    if host.is_empty()
        || (!host.contains(':')
            && !host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
    {
        return None;
    }
    Some((host.to_string(), port, explicit_port))
}

fn parse_port(text: &str) -> Option<u16> {
    if text.is_empty() || text.len() > 5 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match text.parse::<u16>() {
        Ok(0) | Err(_) => None,
        Ok(port) => Some(port),
    }
}

/// Resolves `reference` (absolute, scheme-relative, absolute-path, or
/// relative) against `base`, returning a validated absolute URL.
/// `..` segments clamp at the root instead of escaping it.
pub fn resolve_url(base: &ParsedUrl, reference: &str) -> Result<String, String> {
    let reference = reference.trim();
    if reference.contains("://") {
        return parse_http_url(reference).map(|url| url.render());
    }
    if let Some(rest) = reference.strip_prefix("//") {
        return parse_http_url(&format!("{}://{rest}", base.scheme)).map(|url| url.render());
    }
    let (ref_path, ref_query) = match reference.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (reference, None),
    };
    let merged = if ref_path.starts_with('/') {
        ref_path.to_string()
    } else if ref_path.is_empty() {
        base.path_query.split('?').next().unwrap_or("/").to_string()
    } else {
        let base_path = base.path_query.split('?').next().unwrap_or("/");
        let dir = &base_path[..base_path.rfind('/').map(|i| i + 1).unwrap_or(1)];
        format!("{dir}{ref_path}")
    };
    let mut segments: Vec<&str> = Vec::new();
    for segment in merged.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            segment => segments.push(segment),
        }
    }
    let mut path_query = format!("/{}", segments.join("/"));
    if merged.ends_with('/') && !path_query.ends_with('/') {
        path_query.push('/');
    }
    if let Some(query) = ref_query {
        path_query.push('?');
        path_query.push_str(query);
    }
    parse_http_url(&format!(
        "{}://{}{}",
        base.scheme, base.authority, path_query
    ))
    .map(|url| url.render())
}

/// A safe file name for a download: the requested name (or the URL's
/// last path segment) reduced to its basename, with path separators
/// and Windows-reserved characters replaced, leading/trailing dots
/// and spaces trimmed, reserved device names prefixed, and the
/// length capped while keeping the extension.
pub fn sanitize_file_name(requested: Option<&str>, url: &ParsedUrl) -> String {
    let from_url;
    let raw = match requested {
        Some(name) if !name.trim().is_empty() => name,
        _ => {
            let path = url.path_query.split('?').next().unwrap_or("/");
            from_url = percent_decode(path.rsplit('/').next().unwrap_or(""));
            &from_url
        }
    };
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    let name = if trimmed.is_empty() {
        "download"
    } else {
        trimmed
    };
    let (stem, extension) = split_extension(name);
    let stem = if is_reserved_name(stem) {
        format!("_{stem}")
    } else {
        stem.to_string()
    };
    let extension = extension.map(|ext| format!(".{ext}")).unwrap_or_default();
    let budget = MAX_FILE_NAME_CHARS.saturating_sub(extension.chars().count());
    let stem: String = stem.chars().take(budget).collect();
    let stem = stem.trim_end_matches(['.', ' ']);
    let stem = if stem.is_empty() { "download" } else { stem };
    format!("{stem}{extension}")
}

fn split_extension(name: &str) -> (&str, Option<&str>) {
    match name.rsplit_once('.') {
        Some((stem, extension))
            if !stem.is_empty()
                && !extension.is_empty()
                && extension.chars().count() <= 16
                && !extension.contains(' ') =>
        {
            (stem, Some(extension))
        }
        _ => (name, None),
    }
}

fn is_reserved_name(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.len() == 4
            && upper.as_bytes()[3].is_ascii_digit()
            && upper.as_bytes()[3] != b'0')
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let decoded = if bytes[index] == b'%' {
            bytes
                .get(index + 1..index + 3)
                .and_then(|hex| std::str::from_utf8(hex).ok())
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        } else {
            None
        };
        if let Some(byte) = decoded {
            out.push(byte);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `name`, or `stem (1).ext`, `stem (2).ext`, ... — the first variant
/// `exists` rejects. Never returns a taken name while one is free.
pub fn unique_file_name(name: &str, exists: impl Fn(&str) -> bool) -> String {
    if !exists(name) {
        return name.to_string();
    }
    let (stem, extension) = split_extension(name);
    let extension = extension.map(|ext| format!(".{ext}")).unwrap_or_default();
    for number in 1..10_000 {
        let candidate = format!("{stem} ({number}){extension}");
        if !exists(&candidate) {
            return candidate;
        }
    }
    format!("{stem} (10000){extension}")
}

#[derive(Debug)]
pub struct Downloaded {
    pub path: PathBuf,
    pub bytes: u64,
}

/// Streams `url` into `dir` under a unique variant of `file_name`
/// (already sanitized). Bytes land in a `.part` file first and are
/// linked into place without overwriting, so a cancelled, failed, or
/// truncated download never leaves a partial file under the final
/// name. `progress` receives bytes written and the total when the
/// server sent a content length. Redirects (at most five) may cross
/// between http and https; each hop is revalidated like the first.
pub fn download_http(
    url: &str,
    dir: &Path,
    file_name: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<Downloaded, String> {
    let mut current = parse_http_url(url)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create download folder: {e}"))?;
    for _ in 0..=MAX_REDIRECTS {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".to_string());
        }
        let response = if current.is_https() {
            open_https(&current)?
        } else {
            open_http(&current, "GET", &[], None)?
        };
        if is_redirect(response.status) {
            let location = response
                .header("location")
                .ok_or_else(|| format!("HTTP {} without a Location header", response.status))?;
            current = parse_http_url(&resolve_url(&current, location)?)?;
            continue;
        }
        if !(200..300).contains(&response.status) {
            return Err(format!("download failed with HTTP {}", response.status));
        }
        return write_download(response, dir, file_name, cancel, progress);
    }
    Err(format!("too many redirects (more than {MAX_REDIRECTS})"))
}

fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

fn write_download(
    response: HttpResponse,
    dir: &Path,
    file_name: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<Downloaded, String> {
    let total = response.content_length();
    let taken = |name: &str| dir.join(name).exists() || dir.join(format!(".{name}.part")).exists();
    let final_name = unique_file_name(file_name, taken);
    let part_path = dir.join(format!(".{final_name}.part"));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part_path)
        .map_err(|e| format!("cannot create download file: {e}"))?;
    let result = stream_body(response, &mut file, total, cancel, progress)
        .and_then(|bytes| file.sync_all().map(|()| bytes).map_err(|e| e.to_string()));
    drop(file);
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = std::fs::remove_file(&part_path);
            return Err(error);
        }
    };
    // Link into place: hard_link fails if the name was taken while we
    // downloaded, where rename would silently overwrite it.
    let mut candidate = final_name;
    loop {
        let final_path = dir.join(&candidate);
        match std::fs::hard_link(&part_path, &final_path) {
            Ok(()) => {
                let _ = std::fs::remove_file(&part_path);
                return Ok(Downloaded {
                    path: final_path,
                    bytes,
                });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                candidate = unique_file_name(file_name, taken);
            }
            Err(_) if !final_path.exists() => {
                // Filesystem without hard links: the name is still
                // free, so rename cannot overwrite anything.
                std::fs::rename(&part_path, &final_path)
                    .map_err(|e| format!("cannot finish download: {e}"))?;
                return Ok(Downloaded {
                    path: final_path,
                    bytes,
                });
            }
            Err(error) => {
                let _ = std::fs::remove_file(&part_path);
                return Err(format!("cannot finish download: {error}"));
            }
        }
    }
}

fn stream_body(
    mut response: HttpResponse,
    file: &mut std::fs::File,
    total: Option<u64>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<u64, String> {
    let mut buffer = [0u8; 64 * 1024];
    let mut written: u64 = 0;
    progress(0, total);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".to_string());
        }
        let read = response
            .body
            .read(&mut buffer)
            .map_err(|e| format!("download interrupted: {e}"))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|e| format!("cannot write download file: {e}"))?;
        written += read as u64;
        progress(written, total);
    }
    if total.is_some_and(|total| written != total) {
        let total = total.unwrap();
        return Err(format!(
            "download truncated: got {written} of {total} bytes"
        ));
    }
    Ok(written)
}

/// One plain-HTTP request for LAN device traffic (DLNA description
/// and SOAP). No redirects are followed, matching the Electron
/// shell's `redirect: 'error'`; the caller decides what a status
/// means. Bodies over `max_body` are an error, since a device can
/// leave out or misstate its content length.
pub fn http_request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    max_body: usize,
) -> Result<(u16, Vec<u8>), String> {
    let parsed = parse_http_url(url)?;
    if parsed.is_https() {
        return Err("device URLs must be plain http on the local network".to_string());
    }
    let mut response = open_http(&parsed, method, headers, body)?;
    let mut out = Vec::new();
    let mut buffer = [0u8; 16 * 1024];
    loop {
        let read = response
            .body
            .read(&mut buffer)
            .map_err(|e| format!("device response interrupted: {e}"))?;
        if read == 0 {
            break;
        }
        if out.len() + read > max_body {
            return Err("device response is too large".to_string());
        }
        out.extend_from_slice(&buffer[..read]);
    }
    Ok((response.status, out))
}

struct HttpResponse {
    status: u16,
    headers: HashMap<String, String>,
    body: Box<dyn Read + Send>,
}

impl HttpResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    fn content_length(&self) -> Option<u64> {
        self.header("content-length")?.trim().parse().ok()
    }
}

fn open_http(
    url: &ParsedUrl,
    method: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> Result<HttpResponse, String> {
    let addresses: Vec<_> = (url.host.as_str(), url.port)
        .to_socket_addrs()
        .map_err(|e| format!("cannot resolve {}: {e}", url.host))?
        .collect();
    if addresses.is_empty() {
        return Err(format!("cannot resolve {}", url.host));
    }
    let mut last_error = String::new();
    let mut stream = None;
    for address in &addresses {
        match TcpStream::connect_timeout(address, CONNECT_TIMEOUT) {
            Ok(connected) => {
                stream = Some(connected);
                break;
            }
            Err(error) => last_error = error.to_string(),
        }
    }
    let mut stream =
        stream.ok_or_else(|| format!("cannot connect to {}: {last_error}", url.host))?;
    stream
        .set_read_timeout(Some(READ_TIMEOUT))
        .and_then(|()| stream.set_write_timeout(Some(CONNECT_TIMEOUT)))
        .map_err(|e| e.to_string())?;
    let mut request = format!(
        "{method} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: OpenTubeX\r\nAccept: */*\r\nConnection: close\r\n",
        url.path_query, url.authority
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(body) = body {
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .and_then(|()| match body {
            Some(body) => stream.write_all(body),
            None => Ok(()),
        })
        .map_err(|e| format!("cannot send request: {e}"))?;

    let mut reader = BufReader::new(stream);
    let (status, response_headers) = read_headers(&mut reader)?;
    let chunked = response_headers
        .get("transfer-encoding")
        .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"));
    let body: Box<dyn Read + Send> = if chunked {
        Box::new(ChunkedReader::new(reader))
    } else if let Some(length) = response_headers
        .get("content-length")
        .and_then(|value| value.trim().parse::<u64>().ok())
    {
        Box::new(reader.take(length))
    } else {
        Box::new(reader)
    };
    Ok(HttpResponse {
        status,
        headers: response_headers,
        body,
    })
}

/// One HTTPS GET via ureq/rustls, shaped like `open_http` so the
/// download loop cannot tell the schemes apart. Redirects and error
/// statuses come back as responses (the loop owns both), no proxy is
/// read from the environment (like the plain client), and identity
/// encoding keeps the content length exact for progress.
fn open_https(url: &ParsedUrl) -> Result<HttpResponse, String> {
    let config = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_per_read(Some(READ_TIMEOUT))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let response = agent
        .get(url.render())
        .header("User-Agent", "OpenTubeX")
        .header("Accept", "*/*")
        .header("Accept-Encoding", "identity")
        .call()
        .map_err(|error| match error {
            // BadUri echoes the URL, which can carry a signed query.
            ureq::Error::BadUri(_) => "invalid URL".to_string(),
            ureq::Error::Timeout(_) => "download timed out".to_string(),
            other => format!("cannot download: {other}"),
        })?;
    let status = response.status().as_u16();
    let mut headers = HashMap::new();
    for (name, value) in response.headers() {
        if let Ok(value) = value.to_str() {
            headers
                .entry(name.as_str().to_ascii_lowercase())
                .or_insert_with(|| value.to_string());
        }
    }
    let (_, body) = response.into_parts();
    Ok(HttpResponse {
        status,
        headers,
        body: Box::new(body.into_reader()),
    })
}

fn read_headers(reader: &mut impl BufRead) -> Result<(u16, HashMap<String, String>), String> {
    let mut total = 0usize;
    let mut line = String::new();
    let read_line = |reader: &mut dyn BufRead, line: &mut String, total: &mut usize| {
        line.clear();
        let read = reader
            .read_line(line)
            .map_err(|e| format!("cannot read response: {e}"))?;
        *total += read;
        if *total > MAX_HEADER_BYTES {
            return Err("response headers are too large".to_string());
        }
        Ok(read)
    };
    if read_line(reader, &mut line, &mut total)? == 0 {
        return Err("server closed the connection without responding".to_string());
    }
    let status: u16 = line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .filter(|code| (100..600).contains(code))
        .ok_or_else(|| format!("invalid HTTP response: {}", line.trim()))?;
    let mut headers = HashMap::new();
    loop {
        if read_line(reader, &mut line, &mut total)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers
                .entry(name.trim().to_ascii_lowercase())
                .or_insert_with(|| value.trim().to_string());
        }
    }
    Ok((status, headers))
}

/// Decodes `Transfer-Encoding: chunked`, including trailers, and
/// errors on a truncated stream instead of ending it quietly.
struct ChunkedReader<R: BufRead> {
    inner: R,
    remaining: u64,
    finished: bool,
}

impl<R: BufRead> ChunkedReader<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            remaining: 0,
            finished: false,
        }
    }

    fn read_chunk_size(&mut self) -> std::io::Result<()> {
        let mut line = String::new();
        if self.inner.read_line(&mut line)? == 0 {
            return Err(truncated());
        }
        let size = line.trim().split(';').next().unwrap_or("");
        self.remaining = u64::from_str_radix(size, 16).map_err(|_| truncated())?;
        if self.remaining == 0 {
            // Trailers end at the first empty line.
            loop {
                line.clear();
                if self.inner.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
                    break;
                }
            }
            self.finished = true;
        }
        Ok(())
    }
}

fn truncated() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "truncated chunked body")
}

impl<R: BufRead> Read for ChunkedReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.finished {
            return Ok(0);
        }
        if self.remaining == 0 {
            self.read_chunk_size()?;
            if self.finished {
                return Ok(0);
            }
        }
        let wanted = (buffer.len() as u64).min(self.remaining) as usize;
        let read = self.inner.read(&mut buffer[..wanted])?;
        if read == 0 {
            return Err(truncated());
        }
        self.remaining -= read as u64;
        if self.remaining == 0 {
            // The CRLF after each chunk.
            let mut ending = [0u8; 2];
            self.inner.read_exact(&mut ending)?;
            if &ending != b"\r\n" {
                return Err(truncated());
            }
        }
        Ok(read)
    }
}

/// The SSDP search the Electron shell sends: MediaRenderer devices
/// only, two seconds for replies.
pub fn msearch_request() -> String {
    [
        "M-SEARCH * HTTP/1.1",
        "HOST: 239.255.255.250:1900",
        "MAN: \"ssdp:discover\"",
        "MX: 2",
        "ST: urn:schemas-upnp-org:device:MediaRenderer:1",
        "",
        "",
    ]
    .join("\r\n")
}

/// Extracts the description URL from an SSDP reply, mirroring
/// `parseSsdpLocation`: plain http only, a numeric host must be the
/// sender, and the host is rewritten to the sender address so the
/// shell only ever talks to the device that answered.
pub fn parse_ssdp_location(message: &str, sender_ip: &str) -> Option<String> {
    let location = message.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("location")
            .then(|| value.split_whitespace().next())
            .flatten()
    })?;
    let parsed = parse_http_url(location).ok()?;
    if parsed.is_https() || (is_numeric_host(&parsed.host) && parsed.host != sender_ip) {
        return None;
    }
    Some(rewrite_host(&parsed, sender_ip))
}

fn is_numeric_host(host: &str) -> bool {
    host.contains(':') || host.chars().all(|c| c.is_ascii_digit() || c == '.')
}

fn rewrite_host(url: &ParsedUrl, host: &str) -> String {
    let authority = if url.explicit_port {
        format!("{}:{}", bracket_host(host), url.port)
    } else {
        bracket_host(host)
    };
    format!("http://{authority}{}", url.path_query)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DlnaDevice {
    /// The description URL, as in the Electron shell.
    pub id: String,
    pub name: String,
    pub address: String,
    pub control_url: String,
    pub service_type: String,
}

/// Parses a device description, mirroring `parseDlnaDevice`: the
/// device must call itself a MediaRenderer and offer an AVTransport
/// service, and every device-supplied URL gets the same numeric-host
/// check and sender rewrite as the SSDP location.
pub fn parse_dlna_device(xml: &str, location: &str, sender_ip: &str) -> Option<DlnaDevice> {
    let name = tag_text(xml, "friendlyName")?.trim().to_string();
    let device_type = tag_text(xml, "deviceType")?;
    let is_renderer = device_type
        .trim()
        .rsplit_once(":device:MediaRenderer:")
        .is_some_and(|(_, version)| {
            !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit())
        });
    if name.is_empty() || !is_renderer {
        return None;
    }
    let (service_type, control_url) = tag_blocks(xml, "service").into_iter().find_map(|block| {
        let service_type = tag_text(block, "serviceType")?.trim().to_string();
        let control_url = tag_text(block, "controlURL")?.trim().to_string();
        (service_type.starts_with("urn:schemas-upnp-org:service:AVTransport:")
            && !control_url.is_empty())
        .then_some((service_type, control_url))
    })?;
    let base_text = tag_text(xml, "URLBase")
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| location.to_string());
    let base = parse_http_url(&base_text).ok()?;
    if base.is_https() || (is_numeric_host(&base.host) && base.host != sender_ip) {
        return None;
    }
    let control = parse_http_url(&resolve_url(&base, &control_url).ok()?).ok()?;
    if control.is_https() || (is_numeric_host(&control.host) && control.host != sender_ip) {
        return None;
    }
    Some(DlnaDevice {
        id: location.to_string(),
        name: name.chars().take(200).collect(),
        address: sender_ip.to_string(),
        control_url: rewrite_host(&control, sender_ip),
        service_type,
    })
}

pub fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// One AVTransport SOAP envelope, as `createAvTransportBody` builds.
pub fn avtransport_body(service_type: &str, action: &str, fields: &[(&str, &str)]) -> String {
    let arguments: String = fields
        .iter()
        .map(|(name, value)| format!("<{name}>{}</{name}>", escape_xml(value)))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
         s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">\
         <s:Body><u:{action} xmlns:u=\"{}\">{arguments}</u:{action}></s:Body></s:Envelope>",
        escape_xml(service_type)
    )
}

/// DIDL-Lite metadata for SetAVTransportURI, as `createDlnaMetadata`
/// builds for a non-merged stream.
pub fn dlna_metadata(title: &str, media_url: &str) -> String {
    format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
         xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\">\
         <item id=\"0\" parentID=\"-1\" restricted=\"1\">\
         <dc:title>{}</dc:title><upnp:class>object.item.videoItem</upnp:class>\
         <res protocolInfo=\"http-get:*:video/mp4:DLNA.ORG_OP=01\">{}</res>\
         </item></DIDL-Lite>",
        escape_xml(title),
        escape_xml(media_url)
    )
}

/// Text of the first `<name>` element (any namespace prefix), with
/// CDATA unwrapped and XML entities decoded. This is a tag scanner,
/// not an XML parser: enough for the flat fields of a device
/// description, and it never expands external entities.
fn tag_text(xml: &str, name: &str) -> Option<String> {
    tag_blocks(xml, name)
        .into_iter()
        .next()
        .map(|inner| decode_xml_text(inner))
}

/// Inner XML of every `<name>...</name>` element (any prefix).
fn tag_blocks<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let mut blocks = Vec::new();
    let mut rest = xml;
    while let Some(open) = find_open_tag(rest, name) {
        let after_open = &rest[open..];
        let Some(tag_end) = after_open.find('>') else {
            break;
        };
        if after_open[..tag_end].ends_with('/') {
            blocks.push("");
            rest = &after_open[tag_end + 1..];
            continue;
        }
        let inner_start = open + tag_end + 1;
        let Some(close) = find_close_tag(&rest[inner_start..], name) else {
            break;
        };
        blocks.push(&rest[inner_start..inner_start + close]);
        rest = &rest[inner_start + close..];
    }
    blocks
}

fn find_open_tag(xml: &str, name: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(index) = xml[offset..].find('<') {
        let start = offset + index;
        let tag = &xml[start + 1..];
        if !tag.starts_with(['/', '!', '?']) {
            let tag_name: String = tag
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_'))
                .collect();
            if tag_name.rsplit(':').next() == Some(name) {
                return Some(start);
            }
        }
        offset = start + 1;
    }
    None
}

fn find_close_tag(xml: &str, name: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(index) = xml[offset..].find("</") {
        let start = offset + index;
        let tag = &xml[start + 2..];
        let tag_name: String = tag
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_'))
            .collect();
        if tag_name.rsplit(':').next() == Some(name) {
            return Some(start);
        }
        offset = start + 2;
    }
    None
}

fn decode_xml_text(text: &str) -> String {
    let text = text.trim();
    let text = text
        .strip_prefix("<![CDATA[")
        .and_then(|rest| rest.strip_suffix("]]>"))
        .unwrap_or(text);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let Some(end) = rest[index..].find(';') else {
            break;
        };
        let entity = &rest[index + 1..index + end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => out.push(c),
            None => out.push_str(&rest[index..=index + end]),
        }
        rest = &rest[index + end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn url_validation() {
        let url = parse_http_url("https://cdn.example:8443/v/a.mp4?sig=1").unwrap();
        assert!(url.is_https());
        assert_eq!(url.host, "cdn.example");
        assert_eq!(url.port, 8443);
        assert_eq!(url.path_query, "/v/a.mp4?sig=1");
        assert_eq!(
            parse_http_url("http://192.168.1.5").unwrap().path_query,
            "/"
        );
        assert_eq!(
            parse_http_url("http://[::1]:8080/x").unwrap().authority,
            "[::1]:8080"
        );
        for bad in [
            "ftp://example.com/a",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://user@example.com/a",
            "https://example.com/a#frag",
            "https://example.com/a b",
            "https:\\\\example.com\\a",
            "https:///a",
            "https://example.com:0/a",
            "https://example.com:99999/a",
            "example.com/a",
            "",
        ] {
            assert!(parse_http_url(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn resolve_relative_urls() {
        let base = parse_http_url("http://192.168.1.5:8080/dlna/desc.xml").unwrap();
        assert_eq!(
            resolve_url(&base, "/control").unwrap(),
            "http://192.168.1.5:8080/control"
        );
        assert_eq!(
            resolve_url(&base, "control").unwrap(),
            "http://192.168.1.5:8080/dlna/control"
        );
        assert_eq!(
            resolve_url(&base, "../control").unwrap(),
            "http://192.168.1.5:8080/control"
        );
        assert_eq!(
            resolve_url(&base, "../../etc").unwrap(),
            "http://192.168.1.5:8080/etc"
        );
        assert_eq!(
            resolve_url(&base, "//192.168.1.5:9000/c").unwrap(),
            "http://192.168.1.5:9000/c"
        );
        assert!(resolve_url(&base, "ftp://evil.example/c").is_err());
    }

    #[test]
    fn file_names_are_sanitized() {
        let url = parse_http_url("https://cdn.example/v/My%20Video.mp4?sig=1").unwrap();
        assert_eq!(sanitize_file_name(None, &url), "My Video.mp4");
        assert_eq!(sanitize_file_name(Some("../../etc/passwd"), &url), "passwd");
        assert_eq!(
            sanitize_file_name(Some("a/b\\c:d*e?f\"g<h>i|j.mp4"), &url),
            "c_d_e_f_g_h_i_j.mp4"
        );
        assert_eq!(sanitize_file_name(Some("..."), &url), "download");
        assert_eq!(sanitize_file_name(Some(".hidden"), &url), "hidden");
        assert_eq!(sanitize_file_name(Some("CON.mp4"), &url), "_CON.mp4");
        assert_eq!(sanitize_file_name(Some("name. "), &url), "name");
        let long = format!("{}.mp4", "x".repeat(300));
        let capped = sanitize_file_name(Some(&long), &url);
        assert_eq!(capped.chars().count(), 180);
        assert!(capped.ends_with(".mp4"));
    }

    #[test]
    fn unique_names_never_collide() {
        let taken = ["a.mp4", "a (1).mp4"];
        assert_eq!(
            unique_file_name("a.mp4", |name| taken.contains(&name)),
            "a (2).mp4"
        );
        assert_eq!(unique_file_name("b", |_| false), "b");
        assert_eq!(unique_file_name("b", |name| name == "b"), "b (1)");
    }

    fn temp_dir(tag: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "opentubex-native-media-{}-{tag}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Serves `responses` one per connection, returns the base URL.
    fn serve(responses: Vec<Vec<u8>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for response in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let mut content_length = 0usize;
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap_or(0) == 0
                        || line == "\r\n"
                        || line == "\n"
                    {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':') {
                        if name.trim().eq_ignore_ascii_case("content-length") {
                            content_length = value.trim().parse().unwrap_or(0);
                        }
                    }
                }
                if content_length > 0 {
                    let mut body = vec![0u8; content_length];
                    let _ = reader.read_exact(&mut body);
                }
                let _ = stream.write_all(&response);
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    fn ok_response(body: &[u8]) -> Vec<u8> {
        let mut response =
            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
        response.extend_from_slice(body);
        response
    }

    #[test]
    fn download_streams_and_never_overwrites() {
        let base = serve(vec![ok_response(b"hello"), ok_response(b"world!")]);
        let dir = temp_dir("overwrite");
        let cancel = AtomicBool::new(false);
        let mut progress = Vec::new();
        let first = download_http(
            &format!("{base}/a.txt"),
            &dir,
            "a.txt",
            &cancel,
            &mut |bytes, total| progress.push((bytes, total)),
        )
        .unwrap();
        assert_eq!(first.bytes, 5);
        assert_eq!(std::fs::read(&first.path).unwrap(), b"hello");
        assert_eq!(progress.last(), Some(&(5, Some(5))));
        let second = download_http(
            &format!("{base}/a.txt"),
            &dir,
            "a.txt",
            &cancel,
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(second.path.file_name().unwrap(), "a (1).txt");
        assert_eq!(std::fs::read(&first.path).unwrap(), b"hello");
        assert_eq!(std::fs::read(&second.path).unwrap(), b"world!");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn download_chunked_redirect_and_errors() {
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\
                        5\r\nhello\r\n6\r\n world\r\n0\r\nX-Trailer: 1\r\n\r\n"
            .to_vec();
        let redirect =
            b"HTTP/1.1 302 Found\r\nLocation: /final\r\nContent-Length: 0\r\n\r\n".to_vec();
        let base = serve(vec![redirect, chunked]);
        let dir = temp_dir("chunked");
        let cancel = AtomicBool::new(false);
        let done = download_http(
            &format!("{base}/start"),
            &dir,
            "a.txt",
            &cancel,
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(std::fs::read(&done.path).unwrap(), b"hello world");

        // Error status: no file, no .part left behind.
        let base = serve(vec![
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 4\r\n\r\nnope".to_vec(),
        ]);
        let error = download_http(
            &format!("{base}/missing"),
            &dir,
            "b.txt",
            &cancel,
            &mut |_, _| {},
        )
        .unwrap_err();
        assert!(error.contains("404"), "{error}");
        assert!(!dir.join("b.txt").exists());
        assert!(!dir.join(".b.txt.part").exists());

        // Truncated body: error, nothing left behind.
        let base = serve(vec![
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nshort".to_vec()
        ]);
        let error = download_http(&format!("{base}/a"), &dir, "c.txt", &cancel, &mut |_, _| {})
            .unwrap_err();
        assert!(error.contains("truncated"), "{error}");
        assert!(!dir.join("c.txt").exists());
        assert!(!dir.join(".c.txt.part").exists());

        // Cancelled before it starts. An https URL reaches the same
        // cancel check instead of a scheme rejection; the cancelled
        // flag keeps the test off the real network.
        let cancelled = AtomicBool::new(true);
        for url in [format!("{base}/a"), "https://cdn.example/a.mp4".to_string()] {
            let error = download_http(&url, &dir, "d.txt", &cancelled, &mut |_, _| {}).unwrap_err();
            assert_eq!(error, "cancelled");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ssdp_location_checks_the_sender() {
        let message = "HTTP/1.1 200 OK\r\nLOCATION: http://192.168.1.5:8080/desc.xml\r\n\r\n";
        assert_eq!(
            parse_ssdp_location(message, "192.168.1.5").as_deref(),
            Some("http://192.168.1.5:8080/desc.xml")
        );
        // A reply pointing at another host is dropped, not followed.
        assert_eq!(parse_ssdp_location(message, "192.168.1.9"), None);
        // A named host is rewritten to the sender.
        let named = "HTTP/1.1 200 OK\r\nLocation: http://tv.local/desc.xml\r\n\r\n";
        assert_eq!(
            parse_ssdp_location(named, "192.168.1.5").as_deref(),
            Some("http://192.168.1.5/desc.xml")
        );
        let https = "HTTP/1.1 200 OK\r\nLocation: https://192.168.1.5/desc.xml\r\n\r\n";
        assert_eq!(parse_ssdp_location(https, "192.168.1.5"), None);
        assert_eq!(
            parse_ssdp_location("HTTP/1.1 200 OK\r\n\r\n", "192.168.1.5"),
            None
        );
        assert!(msearch_request().contains("MediaRenderer:1"));
    }

    const DESCRIPTION: &str = r#"<?xml version="1.0"?>
<root xmlns="urn:schemas-upnp-org:device-1-0">
  <URLBase>http://192.168.1.5:8080/</URLBase>
  <device>
    <deviceType>urn:schemas-upnp-org:device:MediaRenderer:1</deviceType>
    <friendlyName>Living &amp; Room TV</friendlyName>
    <serviceList>
      <service>
        <serviceType>urn:schemas-upnp-org:service:RenderingControl:1</serviceType>
        <controlURL>/render</controlURL>
      </service>
      <service>
        <serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType>
        <controlURL>/avt/control</controlURL>
      </service>
    </serviceList>
  </device>
</root>"#;

    #[test]
    fn dlna_device_parsing() {
        let location = "http://192.168.1.5:8080/desc.xml";
        let device = parse_dlna_device(DESCRIPTION, location, "192.168.1.5").unwrap();
        assert_eq!(device.name, "Living & Room TV");
        assert_eq!(device.control_url, "http://192.168.1.5:8080/avt/control");
        assert_eq!(
            device.service_type,
            "urn:schemas-upnp-org:service:AVTransport:1"
        );
        // Not a renderer, or a description from another host: rejected.
        let server = DESCRIPTION.replace("MediaRenderer", "MediaServer");
        assert_eq!(parse_dlna_device(&server, location, "192.168.1.5"), None);
        assert_eq!(
            parse_dlna_device(DESCRIPTION, location, "192.168.1.9"),
            None
        );
        let foreign = DESCRIPTION.replace("/avt/control", "http://10.0.0.1/avt");
        assert_eq!(parse_dlna_device(&foreign, location, "192.168.1.5"), None);
    }

    #[test]
    fn soap_bodies_escape_values() {
        let body = avtransport_body(
            "urn:schemas-upnp-org:service:AVTransport:1",
            "SetAVTransportURI",
            &[("InstanceID", "0"), ("CurrentURI", "http://x/?a=1&b=<2>")],
        );
        assert!(body.contains("<CurrentURI>http://x/?a=1&amp;b=&lt;2&gt;</CurrentURI>"));
        assert!(body.contains("xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\""));
        let metadata = dlna_metadata("A & B", "http://x/v.mp4");
        assert!(metadata.contains("<dc:title>A &amp; B</dc:title>"));
    }

    #[test]
    fn http_request_caps_the_body() {
        let base = serve(vec![ok_response(b"0123456789")]);
        let (status, body) = http_request("GET", &format!("{base}/d"), &[], None, 64).unwrap();
        assert_eq!(status, 200);
        assert_eq!(body, b"0123456789");
        let base = serve(vec![ok_response(b"0123456789")]);
        assert!(http_request("GET", &format!("{base}/d"), &[], None, 4).is_err());
    }
}
