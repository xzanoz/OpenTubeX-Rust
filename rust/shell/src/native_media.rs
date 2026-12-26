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
//! the shell at a different host. Casting serves the media through a
//! local proxy like the Electron shell (`dlnaMediaServer.js`): an
//! unguessable token path, only the discovered device's address may
//! fetch it, and GET/HEAD/Range are forwarded to the one validated
//! media URL (redirects revalidated per hop, non-public upstream
//! addresses refused, connects pinned to the validated addresses,
//! and googlevideo playback hops carry the youtube.com referrer
//! the Electron shell's cast relay sends).
//! `plan_cast_mux` decides when one stream is enough, when
//! split video/audio streams need muxing, and when to refuse,
//! so a video-only stream is never cast silent and called
//! success. `start_cast_media_proxy` acts on that decision: a
//! single stream goes through the proxy above, and a split
//! pair is stream-copied into one fragmented stream by FFmpeg
//! (the same spawn the Electron shell does in
//! `src/main/dlnaMux.js`), reading both inputs through loopback
//! relays so credentials and address checks stay scoped to
//! each source. Without an FFmpeg executable the split pair is
//! refused, never cast silent. A device that
//! was not discovered is an error, never a pretend success.
//! Chromecast and FCast discovery, the FCast socket, the CASTv2
//! codec, and the rustls Chromecast transport live at the end of
//! this file. The transport runs the device-authentication
//! challenge exchange and verifies it against the pinned Cast
//! roots before handing back a session (see
//! `ChromecastConnection::connect`); it has not been tested
//! against physical Chromecast hardware. `PresentationHost` at
//! the end of the cast code owns the Chromecast/FCast session
//! lifecycle and the status shapes the renderer consumes.

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{
    IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket,
};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_REDIRECTS: usize = 5;
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_FILE_NAME_CHARS: usize = 180;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_PROXY_HANDLERS: usize = 16;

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
    let (host, port, explicit_port, bracketed) = if let Some(rest) = authority.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        // A bracketed host is an IPv6 literal or it is nothing:
        // a loose hex/colon/dot check would hand the resolver
        // and the `Host` header a string that is no address.
        if host.parse::<Ipv6Addr>().is_err() {
            return None;
        }
        match tail {
            "" => (host, default_port, false, true),
            _ => (host, parse_port(tail.strip_prefix(':')?)?, true, true),
        }
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host, parse_port(port)?, true, false),
            None => (authority, default_port, false, false),
        }
    };
    // An unbracketed host is a name or an IPv4 literal, so a
    // colon in it (an unbracketed IPv6 address, a second port)
    // is invalid, not a reason to skip the character check.
    if host.is_empty()
        || (!bracketed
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
    // A fragment is client-side only and never sent on the wire.
    let reference = reference.trim().split('#').next().unwrap_or("");
    // Absolute only when the scheme leads: a relative reference
    // may carry "://" inside its path or query.
    let absolute = reference.split_once("://").is_some_and(|(scheme, _)| {
        scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    });
    if absolute {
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
    // Cap bytes too: a multibyte stem under the char cap can still
    // exceed the 255-byte component limit (the .part suffix and a
    // uniqueness suffix need room as well).
    let byte_budget = 240usize.saturating_sub(extension.len());
    let mut stem_bytes = 0usize;
    let stem: String = stem
        .chars()
        .take(budget)
        .take_while(|c| {
            stem_bytes += c.len_utf8();
            stem_bytes <= byte_budget
        })
        .collect();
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
/// `exists` rejects, or `None` when every variant is taken (the
/// caller must fail instead of retrying a taken name forever).
pub fn unique_file_name(name: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    if !exists(name) {
        return Some(name.to_string());
    }
    let (stem, extension) = split_extension(name);
    let extension = extension.map(|ext| format!(".{ext}")).unwrap_or_default();
    for number in 1..=10_000 {
        let suffix = format!(" ({number}){extension}");
        // Keep the variant inside the same byte cap as the name.
        let mut stem = stem;
        while stem.len() + suffix.len() > 240 {
            stem = &stem[..stem.char_indices().next_back().map(|(i, _)| i).unwrap_or(0)];
        }
        let candidate = format!("{stem}{suffix}");
        if !exists(&candidate) {
            return Some(candidate);
        }
    }
    None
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
            open_https(&current, "GET", &[], None)?
        } else {
            open_http(&current, "GET", &[], None, None)?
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

/// The codings one `Content-Encoding` / `Transfer-Encoding`
/// value names, lowercased. A coding may carry parameters
/// (`gzip;q=0` in a request); the name before `;` decides.
fn encoding_codings(value: &str) -> impl Iterator<Item = String> + '_ {
    value.split(',').map(|coding| {
        coding
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase()
    })
}

/// Whether the transfer coding is really chunked framing, as
/// a whole token: a substring check would dechunk a body
/// coded `xchunked` and corrupt it.
fn transfer_encoding_chunked(value: &str) -> bool {
    encoding_codings(value).any(|coding| coding == "chunked")
}

/// The first body coding neither client decodes, if the
/// response carries one. Identity encoding was requested;
/// a server that coded the body anyway (gzip and friends,
/// in either header) would leave coded bytes saved or
/// relayed as the media itself. Chunked is framing the
/// plain client already removed, not a body coding.
fn unsupported_body_encoding(response: &HttpResponse) -> Option<String> {
    for header in ["content-encoding", "transfer-encoding"] {
        if let Some(value) = response.header(header) {
            let framing = header == "transfer-encoding";
            if encoding_codings(value).any(|coding| {
                !coding.is_empty() && coding != "identity" && !(framing && coding == "chunked")
            }) {
                return Some(format!("{header}: {value}"));
            }
        }
    }
    None
}

fn write_download(
    response: HttpResponse,
    dir: &Path,
    file_name: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<Downloaded, String> {
    if let Some(encoding) = unsupported_body_encoding(&response) {
        return Err(format!("download arrived with unsupported {encoding}"));
    }
    // Chunked framing wins over a stray Content-Length, which
    // then describes nothing and must not fake a truncation.
    let chunked = response
        .header("transfer-encoding")
        .is_some_and(transfer_encoding_chunked);
    let total = if chunked {
        None
    } else {
        response.content_length()
    };
    let taken = |name: &str| dir.join(name).exists() || dir.join(format!(".{name}.part")).exists();
    let final_name = unique_file_name(file_name, taken)
        .ok_or_else(|| "no free file name for the download".to_string())?;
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
    // A cancel that landed after the last chunk (while the
    // file synced) was already reported to the caller as
    // accepted; honor it instead of linking the file into
    // place and reporting done.
    if cancel.load(Ordering::Relaxed) {
        let _ = std::fs::remove_file(&part_path);
        return Err("cancelled".to_string());
    }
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
                match unique_file_name(file_name, taken) {
                    Some(next) => candidate = next,
                    None => {
                        let _ = std::fs::remove_file(&part_path);
                        return Err("no free file name for the download".to_string());
                    }
                }
            }
            Err(_) => {
                // Filesystem without hard links: claim the name
                // atomically with create_new, then rename over
                // our own empty placeholder. Checking exists()
                // first would leave a window where a file created
                // in between is silently overwritten by rename.
                match OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&final_path)
                {
                    Ok(placeholder) => {
                        drop(placeholder);
                        if let Err(error) = std::fs::rename(&part_path, &final_path) {
                            let _ = std::fs::remove_file(&final_path);
                            let _ = std::fs::remove_file(&part_path);
                            return Err(format!("cannot finish download: {error}"));
                        }
                        return Ok(Downloaded {
                            path: final_path,
                            bytes,
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        match unique_file_name(file_name, taken) {
                            Some(next) => candidate = next,
                            None => {
                                let _ = std::fs::remove_file(&part_path);
                                return Err("no free file name for the download".to_string());
                            }
                        }
                    }
                    Err(error) => {
                        let _ = std::fs::remove_file(&part_path);
                        return Err(format!("cannot finish download: {error}"));
                    }
                }
            }
        }
    }
}

/// Hard ceiling for one native download. Media above this is
/// yt-dlp's job; an endless chunked body must not fill the disk.
const MAX_DOWNLOAD_BYTES: u64 = 32 * 1024 * 1024 * 1024;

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
        if written > MAX_DOWNLOAD_BYTES {
            return Err(format!(
                "download exceeds the {MAX_DOWNLOAD_BYTES} byte limit"
            ));
        }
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
    http_request_deadline(method, url, headers, body, max_body, READ_TIMEOUT)
}

/// `http_request` with a caller-chosen budget for the whole
/// exchange (connect, request, response head, and body), for
/// callers fanning out to many LAN devices or driving one
/// device action: a peer that trickles or never answers must
/// not hold the caller for the generic read timeout.
pub fn http_request_timeout(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    max_body: usize,
    timeout: Duration,
) -> Result<(u16, Vec<u8>), String> {
    http_request_deadline(method, url, headers, body, max_body, timeout)
}

fn http_request_deadline(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    max_body: usize,
    budget: Duration,
) -> Result<(u16, Vec<u8>), String> {
    let parsed = parse_http_url(url)?;
    if parsed.is_https() {
        return Err("device URLs must be plain http on the local network".to_string());
    }
    // One budget for the whole exchange: connect, response
    // head, and body. Device bodies are small (a description
    // or a SOAP reply), and a peer trickling bytes in any
    // phase must not hold the caller past the budget.
    let deadline = Instant::now() + budget;
    let mut response = open_http_deadline(&parsed, method, headers, body, None, Some(deadline))?;
    let mut out = Vec::new();
    let mut buffer = [0u8; 16 * 1024];
    loop {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            return Err("device response timed out".to_string());
        };
        // Shrink the socket wait to what is left, so a body
        // read started just before the deadline cannot block
        // for the timeout set when the exchange opened.
        if let Some(socket) = &response.socket {
            let _ = socket.set_read_timeout(Some(left));
        }
        let read = response.body.read(&mut buffer).map_err(|e| {
            // The shrunk socket timeout firing is the budget
            // ending, not an interruption.
            if Instant::now() >= deadline {
                "device response timed out".to_string()
            } else {
                format!("device response interrupted: {e}")
            }
        })?;
        if read == 0 {
            break;
        }
        if out.len() + read > max_body {
            return Err("device response is too large".to_string());
        }
        out.extend_from_slice(&buffer[..read]);
    }
    // A body that ends before its Content-Length is a
    // truncated description or SOAP reply, not a short
    // success: the caller would parse (or, for SOAP, trust
    // the status of) half an answer. Chunked framing errors
    // on truncation itself, and HEAD / no-body statuses
    // carry a length describing a body that is not sent.
    let chunked = response
        .header("transfer-encoding")
        .is_some_and(transfer_encoding_chunked);
    if !chunked && method != "HEAD" && !matches!(response.status, 204 | 304) {
        if let Some(length) = response.content_length() {
            if out.len() as u64 != length {
                return Err(format!(
                    "device response truncated: got {} of {length} bytes",
                    out.len()
                ));
            }
        }
    }
    Ok((response.status, out))
}

/// One candidate cast stream: its URL and MIME type, with the
/// `codecs=` parameter when the source declares one (adaptive
/// formats do: `video/mp4; codecs="avc1.640028"` is video-only,
/// `audio/webm; codecs="opus"` is audio-only, and a progressive
/// stream names both a video and an audio codec).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastStream<'a> {
    pub url: &'a str,
    pub mime_type: &'a str,
}

/// What a cast receiver should be handed for a set of streams.
/// `Mux` is an instruction to a muxer, not a muxed stream:
/// `start_cast_media_proxy` runs it through FFmpeg, and callers
/// without an FFmpeg executable pass `mux_available: false` and
/// get an honest `Reject` for split streams instead of a silent
/// video-only cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastMuxPlan<'a> {
    /// One stream already carries everything (progressive,
    /// manifest, or audio-only); serve it as-is.
    Single {
        url: &'a str,
        content_type: &'static str,
    },
    /// A video-only and an audio-only stream that a stream-copy
    /// mux can join into `content_type` without transcoding.
    Mux {
        video_url: &'a str,
        audio_url: &'a str,
        content_type: &'static str,
    },
    /// Refused, with the reason; never cast a partial stream and
    /// call it success.
    Reject(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CastContainer {
    Mp4,
    WebM,
    Manifest(&'static str),
}

/// A stream reduced to what the mux decision needs. Codec families
/// are the part before the first dot (`avc1`, `mp4a`, `opus`).
struct ClassifiedStream<'a> {
    container: CastContainer,
    /// The bare container MIME type, for the receiver.
    content_type: &'static str,
    /// `None` when no `codecs=` parameter declares the tracks.
    video_codec: Option<&'a str>,
    audio_codec: Option<&'a str>,
    declared: bool,
}

const VIDEO_CODECS: [&str; 9] = [
    "avc1", "avc3", "hev1", "hvc1", "vp08", "vp09", "vp9", "av01", "mp4v",
];
const AUDIO_CODECS: [&str; 7] = ["mp4a", "opus", "vorbis", "ac-3", "ec-3", "flac", "alac"];

fn classify_cast_stream<'a>(stream: CastStream<'a>) -> Result<ClassifiedStream<'a>, &'static str> {
    let mut parts = stream.mime_type.split(';');
    let base = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let (container, content_type) = match base.as_str() {
        "video/mp4" => (CastContainer::Mp4, "video/mp4"),
        "audio/mp4" => (CastContainer::Mp4, "audio/mp4"),
        "video/webm" => (CastContainer::WebM, "video/webm"),
        "audio/webm" => (CastContainer::WebM, "audio/webm"),
        "application/dash+xml" => (
            CastContainer::Manifest("application/dash+xml"),
            "application/dash+xml",
        ),
        "application/x-mpegurl" => (
            CastContainer::Manifest("application/x-mpegurl"),
            "application/x-mpegurl",
        ),
        "application/vnd.apple.mpegurl" => (
            CastContainer::Manifest("application/vnd.apple.mpegurl"),
            "application/vnd.apple.mpegurl",
        ),
        _ => return Err("unsupported cast stream type"),
    };
    let mut video_codec = None;
    let mut audio_codec = None;
    let mut declared = false;
    for part in parts {
        let Some((name, value)) = part.split_once('=') else {
            continue;
        };
        if !name.trim().eq_ignore_ascii_case("codecs") {
            continue;
        }
        for codec in value.trim().trim_matches('"').split(',') {
            let family = codec.trim().split('.').next().unwrap_or("");
            if family.is_empty() {
                continue;
            }
            declared = true;
            if VIDEO_CODECS.contains(&family) {
                video_codec = Some(family);
            } else if AUDIO_CODECS.contains(&family) {
                audio_codec = Some(family);
            } else {
                // A codec we cannot name is a codec we cannot
                // promise the receiver or a stream-copy mux.
                return Err("unsupported cast stream codec");
            }
        }
    }
    Ok(ClassifiedStream {
        container,
        content_type,
        video_codec,
        audio_codec,
        declared,
    })
}

/// Whether a stream-copy mux can join these codecs into the
/// container a receiver accepts, without transcoding. Cross-
/// container pairs (MP4 video with Opus, WebM video with AAC)
/// need a transcode this shell does not do, so they are refused.
fn mux_compatible(container: CastContainer, video: &str, audio: &str) -> bool {
    match container {
        CastContainer::Mp4 => {
            matches!(video, "avc1" | "avc3" | "hev1" | "hvc1" | "av01")
                && matches!(audio, "mp4a" | "ac-3" | "ec-3")
        }
        CastContainer::WebM => {
            matches!(video, "vp08" | "vp09" | "vp9" | "av01") && matches!(audio, "opus" | "vorbis")
        }
        CastContainer::Manifest(_) => false,
    }
}

/// Decides how `primary` (a progressive stream, a manifest, a
/// video-only stream, or an audio-only stream) and an optional
/// separate `audio` stream reach a cast receiver, which takes
/// exactly one URL. Pure: no I/O, and URLs get the same
/// validation as every other media URL in this file.
///
/// A bare `video/mp4` with no `codecs=` is treated as progressive
/// when it stands alone (that is what the shell has always cast),
/// but paired with a separate audio stream it is ambiguous (it
/// may already carry audio), so the pair is refused until the
/// caller declares the codecs.
pub fn plan_cast_mux<'a>(
    primary: Option<CastStream<'a>>,
    audio: Option<CastStream<'a>>,
    mux_available: bool,
) -> CastMuxPlan<'a> {
    let (primary, audio) = match (primary, audio) {
        (None, None) => return CastMuxPlan::Reject("no cast stream"),
        (None, Some(audio)) => (audio, None),
        (Some(primary), audio) => (primary, audio),
    };
    if parse_http_url(primary.url).is_err()
        || audio.is_some_and(|audio| parse_http_url(audio.url).is_err())
    {
        return CastMuxPlan::Reject("invalid cast stream URL");
    }
    if audio.is_some_and(|audio| audio.url == primary.url) {
        return CastMuxPlan::Reject("video and audio streams are the same URL");
    }
    let primary_kind = match classify_cast_stream(primary) {
        Ok(kind) => kind,
        Err(reason) => return CastMuxPlan::Reject(reason),
    };
    if let CastContainer::Manifest(content_type) = primary_kind.container {
        return if audio.is_some() {
            CastMuxPlan::Reject("a cast manifest already carries its audio")
        } else {
            CastMuxPlan::Single {
                url: primary.url,
                content_type,
            }
        };
    }
    let Some(audio) = audio else {
        // One stream: progressive and audio-only casts are fine,
        // a declared video-only stream would cast silent.
        if primary_kind.declared
            && primary_kind.video_codec.is_some()
            && primary_kind.audio_codec.is_none()
        {
            return CastMuxPlan::Reject("video-only stream needs a separate audio stream to mux");
        }
        // The declared tracks win over a mismatched container
        // label (`video/mp4` carrying only an audio codec).
        let content_type = if primary_kind.declared && primary_kind.video_codec.is_none() {
            match primary_kind.container {
                CastContainer::Mp4 => "audio/mp4",
                CastContainer::WebM => "audio/webm",
                CastContainer::Manifest(_) => primary_kind.content_type,
            }
        } else {
            primary_kind.content_type
        };
        return CastMuxPlan::Single {
            url: primary.url,
            content_type,
        };
    };
    let audio_kind = match classify_cast_stream(audio) {
        Ok(kind) => kind,
        Err(reason) => return CastMuxPlan::Reject(reason),
    };
    if matches!(audio_kind.container, CastContainer::Manifest(_))
        || audio_kind.video_codec.is_some()
        || (audio_kind.declared && audio_kind.audio_codec.is_none())
        || (!audio_kind.declared && !audio_kind.content_type.starts_with("audio/"))
    {
        return CastMuxPlan::Reject("separate cast stream is not audio-only");
    }
    if primary_kind.video_codec.is_none()
        && (primary_kind.declared || primary_kind.content_type.starts_with("audio/"))
    {
        return CastMuxPlan::Reject("cast streams carry no video");
    }
    if !primary_kind.declared {
        return CastMuxPlan::Reject(
            "video stream does not declare its codecs, so muxing is ambiguous",
        );
    }
    if primary_kind.audio_codec.is_some() {
        return CastMuxPlan::Reject("video stream already contains audio");
    }
    // Both tracks are declared and split; only a compatible
    // stream-copy pair may proceed, and only with a real muxer.
    let (Some(video_codec), Some(audio_codec)) = (primary_kind.video_codec, audio_kind.audio_codec)
    else {
        // Undeclared audio (`audio/mp4` with no codecs) names no
        // codec to check against the container.
        return CastMuxPlan::Reject("audio stream does not declare its codec");
    };
    if primary_kind.container != audio_kind.container
        || !mux_compatible(primary_kind.container, video_codec, audio_codec)
    {
        return CastMuxPlan::Reject("video and audio codecs cannot be muxed without transcoding");
    }
    if !mux_available {
        return CastMuxPlan::Reject(
            "separate video and audio streams need muxing, which is not available yet",
        );
    }
    CastMuxPlan::Mux {
        video_url: primary.url,
        audio_url: audio.url,
        // The declared tracks win over a mismatched container
        // label, as for a single stream above: an `audio/mp4`
        // label on a video-only stream must not make the mux
        // output `audio/mp4`, which `cast_mux_ffmpeg_args`
        // then refuses as an unsupported output type.
        content_type: match primary_kind.container {
            CastContainer::Mp4 => "video/mp4",
            CastContainer::WebM => "video/webm",
            CastContainer::Manifest(_) => primary_kind.content_type,
        },
    }
}

/// Container demuxers only, as in `dlnaMux.js`: playlist and
/// manifest demuxers would make FFmpeg fetch the addresses in
/// them itself, past the relay's address checks.
const CAST_MUX_DEMUXERS: &str = "mov,matroska,mp3,aac,ogg,flac,wav";

/// The FFmpeg argument list (without the executable) that
/// stream-copies a `Mux` plan's two tracks into one fragmented
/// stream on stdout, mirroring `createMuxedMediaServer` in
/// `src/main/dlnaMux.js`. Pure: nothing is spawned here.
///
/// The inputs are not the plan's upstream URLs. Like the
/// Electron shell, FFmpeg must read through local relays so
/// credentials and address checks stay scoped to each source,
/// so both relay URLs must be plain HTTP on a loopback address;
/// anything else is refused instead of letting FFmpeg fetch an
/// upstream (or a manifest's addresses) directly. The output
/// has no stable byte offsets, so the serving side must answer
/// ranges with 416 / `Accept-Ranges: none`, as `dlnaMux.js`
/// does. `start_seconds` seeks both inputs, so the output
/// begins at that position.
pub fn cast_mux_ffmpeg_args(
    plan: &CastMuxPlan<'_>,
    video_relay_url: &str,
    audio_relay_url: &str,
    start_seconds: f64,
) -> Result<Vec<String>, &'static str> {
    let CastMuxPlan::Mux { content_type, .. } = plan else {
        return Err("cast plan does not need muxing");
    };
    let format = match *content_type {
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        _ => return Err("unsupported cast mux output type"),
    };
    if !start_seconds.is_finite() || start_seconds < 0.0 {
        return Err("invalid cast mux start position");
    }
    if video_relay_url == audio_relay_url {
        return Err("video and audio relays are the same URL");
    }
    for relay_url in [video_relay_url, audio_relay_url] {
        let parsed = parse_http_url(relay_url).map_err(|_| "invalid cast mux relay URL")?;
        // IP literals only: a name would let DNS decide where
        // FFmpeg connects, which is what the relay exists to stop.
        let loopback = parsed
            .host
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
        if parsed.is_https() || !loopback {
            return Err("cast mux inputs must be loopback relays");
        }
    }
    let mut args: Vec<String> = ["-nostdin", "-hide_banner", "-loglevel", "error"]
        .iter()
        .map(|arg| arg.to_string())
        .collect();
    for relay_url in [video_relay_url, audio_relay_url] {
        if start_seconds > 0.0 {
            args.push("-ss".to_string());
            args.push(start_seconds.to_string());
        }
        args.push("-protocol_whitelist".to_string());
        args.push("http,tcp".to_string());
        args.push("-format_whitelist".to_string());
        args.push(CAST_MUX_DEMUXERS.to_string());
        args.push("-i".to_string());
        args.push(relay_url.to_string());
    }
    for arg in ["-map", "0:v:0", "-map", "1:a:0", "-c", "copy"] {
        args.push(arg.to_string());
    }
    if format == "mp4" {
        // Fragmented MP4 streams before the sources finish and
        // stays decodable if the cast stops mid-stream.
        args.push("-movflags".to_string());
        args.push("+frag_keyframe+empty_moov+default_base_moof".to_string());
    }
    args.push("-f".to_string());
    args.push(format.to_string());
    args.push("pipe:1".to_string());
    Ok(args)
}

#[cfg(test)]
mod cast_mux_tests {
    use super::*;

    fn stream<'a>(url: &'a str, mime_type: &'a str) -> CastStream<'a> {
        CastStream { url, mime_type }
    }

    #[test]
    fn single_streams_that_carry_everything_cast_as_is() {
        // Progressive with both codecs declared.
        assert_eq!(
            plan_cast_mux(
                Some(stream(
                    "https://example.com/v.mp4",
                    "video/mp4; codecs=\"avc1.42001E, mp4a.40.2\""
                )),
                None,
                false
            ),
            CastMuxPlan::Single {
                url: "https://example.com/v.mp4",
                content_type: "video/mp4"
            }
        );
        // Bare video/mp4, as the shell has always cast it.
        assert!(matches!(
            plan_cast_mux(
                Some(stream("https://example.com/v.mp4", "video/mp4")),
                None,
                false
            ),
            CastMuxPlan::Single { .. }
        ));
        // Manifests carry their own audio; audio-only is a cast.
        assert_eq!(
            plan_cast_mux(
                Some(stream("https://example.com/m.mpd", "application/dash+xml")),
                None,
                false
            ),
            CastMuxPlan::Single {
                url: "https://example.com/m.mpd",
                content_type: "application/dash+xml"
            }
        );
        assert!(matches!(
            plan_cast_mux(
                None,
                Some(stream(
                    "https://example.com/a.m4a",
                    "audio/mp4; codecs=\"mp4a.40.2\""
                )),
                false
            ),
            CastMuxPlan::Single {
                content_type: "audio/mp4",
                ..
            }
        ));
    }

    #[test]
    fn split_streams_mux_only_when_compatible_and_a_muxer_exists() {
        let video = stream(
            "https://example.com/v.mp4",
            "video/mp4; codecs=\"avc1.640028\"",
        );
        let audio = stream(
            "https://example.com/a.m4a",
            "audio/mp4; codecs=\"mp4a.40.2\"",
        );
        assert_eq!(
            plan_cast_mux(Some(video), Some(audio), true),
            CastMuxPlan::Mux {
                video_url: "https://example.com/v.mp4",
                audio_url: "https://example.com/a.m4a",
                content_type: "video/mp4"
            }
        );
        // No muxer yet: refuse instead of casting silent video.
        assert_eq!(
            plan_cast_mux(Some(video), Some(audio), false),
            CastMuxPlan::Reject(
                "separate video and audio streams need muxing, which is not available yet"
            )
        );
        // WebM pair: VP9 + Opus stream-copies into WebM.
        assert!(matches!(
            plan_cast_mux(
                Some(stream(
                    "https://example.com/v.webm",
                    "video/webm; codecs=\"vp09.00.10.08\""
                )),
                Some(stream(
                    "https://example.com/a.webm",
                    "audio/webm; codecs=\"opus\""
                )),
                true
            ),
            CastMuxPlan::Mux {
                content_type: "video/webm",
                ..
            }
        ));
        // A mismatched audio label on the video-only stream
        // does not leak into the mux output type: the plan
        // must stay consumable by `cast_mux_ffmpeg_args`.
        let mislabeled = plan_cast_mux(
            Some(stream(
                "https://example.com/v.mp4",
                "audio/mp4; codecs=\"avc1.640028\"",
            )),
            Some(audio),
            true,
        );
        assert_eq!(
            mislabeled,
            CastMuxPlan::Mux {
                video_url: "https://example.com/v.mp4",
                audio_url: "https://example.com/a.m4a",
                content_type: "video/mp4"
            }
        );
        assert!(cast_mux_ffmpeg_args(
            &mislabeled,
            "http://127.0.0.1:41001/token/video.mp4",
            "http://127.0.0.1:41002/token/video.mp4",
            0.0
        )
        .is_ok());
    }

    #[test]
    fn partial_or_mismatched_streams_are_refused_honestly() {
        let video_only = stream(
            "https://example.com/v.mp4",
            "video/mp4; codecs=\"avc1.640028\"",
        );
        // Video-only alone would cast silent.
        assert_eq!(
            plan_cast_mux(Some(video_only), None, true),
            CastMuxPlan::Reject("video-only stream needs a separate audio stream to mux")
        );
        // MP4 video + Opus needs a transcode, not a mux.
        assert_eq!(
            plan_cast_mux(
                Some(video_only),
                Some(stream(
                    "https://example.com/a.webm",
                    "audio/webm; codecs=\"opus\""
                )),
                true
            ),
            CastMuxPlan::Reject("video and audio codecs cannot be muxed without transcoding")
        );
        // Progressive plus separate audio: already has audio.
        assert_eq!(
            plan_cast_mux(
                Some(stream(
                    "https://example.com/v.mp4",
                    "video/mp4; codecs=\"avc1.42001E, mp4a.40.2\""
                )),
                Some(stream(
                    "https://example.com/a.m4a",
                    "audio/mp4; codecs=\"mp4a.40.2\""
                )),
                true
            ),
            CastMuxPlan::Reject("video stream already contains audio")
        );
        // Bare video/mp4 plus audio: tracks undeclared, ambiguous.
        assert!(matches!(
            plan_cast_mux(
                Some(stream("https://example.com/v.mp4", "video/mp4")),
                Some(stream(
                    "https://example.com/a.m4a",
                    "audio/mp4; codecs=\"mp4a.40.2\""
                )),
                true
            ),
            CastMuxPlan::Reject(_)
        ));
        // Manifest plus audio, two audios, same URL, nothing,
        // bad URL, unknown type and codec.
        for plan in [
            plan_cast_mux(
                Some(stream(
                    "https://example.com/m.m3u8",
                    "application/x-mpegurl",
                )),
                Some(stream("https://example.com/a.m4a", "audio/mp4")),
                true,
            ),
            plan_cast_mux(
                Some(stream(
                    "https://example.com/a.m4a",
                    "audio/mp4; codecs=\"mp4a.40.2\"",
                )),
                Some(stream(
                    "https://example.com/b.m4a",
                    "audio/mp4; codecs=\"mp4a.40.2\"",
                )),
                true,
            ),
            plan_cast_mux(Some(video_only), Some(video_only), true),
            plan_cast_mux(None, None, true),
            plan_cast_mux(
                Some(stream("ftp://example.com/v.mp4", "video/mp4")),
                None,
                true,
            ),
            plan_cast_mux(
                Some(stream("https://example.com/v.mkv", "video/x-matroska")),
                None,
                true,
            ),
            plan_cast_mux(
                Some(stream(
                    "https://example.com/v.mp4",
                    "video/mp4; codecs=\"xxxx.1\"",
                )),
                None,
                true,
            ),
        ] {
            assert!(matches!(plan, CastMuxPlan::Reject(_)), "{plan:?}");
        }
    }

    #[test]
    fn mux_plan_becomes_the_electron_ffmpeg_arguments() {
        let plan = plan_cast_mux(
            Some(stream(
                "https://example.com/v.mp4",
                "video/mp4; codecs=\"avc1.640028\"",
            )),
            Some(stream(
                "https://example.com/a.m4a",
                "audio/mp4; codecs=\"mp4a.40.2\"",
            )),
            true,
        );
        // Same list `dlnaMux.js` spawns, seek on both inputs,
        // upstream URLs nowhere in it: only the loopback relays.
        let args = cast_mux_ffmpeg_args(
            &plan,
            "http://127.0.0.1:41001/token/video.mp4",
            "http://127.0.0.1:41002/token/video.mp4",
            12.5,
        )
        .unwrap();
        assert_eq!(
            args,
            [
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-ss",
                "12.5",
                "-protocol_whitelist",
                "http,tcp",
                "-format_whitelist",
                "mov,matroska,mp3,aac,ogg,flac,wav",
                "-i",
                "http://127.0.0.1:41001/token/video.mp4",
                "-ss",
                "12.5",
                "-protocol_whitelist",
                "http,tcp",
                "-format_whitelist",
                "mov,matroska,mp3,aac,ogg,flac,wav",
                "-i",
                "http://127.0.0.1:41002/token/video.mp4",
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-c",
                "copy",
                "-movflags",
                "+frag_keyframe+empty_moov+default_base_moof",
                "-f",
                "mp4",
                "pipe:1",
            ]
        );
        // No seek at the start; WebM out for a WebM pair, with
        // no MP4 fragmentation flags.
        let webm = plan_cast_mux(
            Some(stream(
                "https://example.com/v.webm",
                "video/webm; codecs=\"vp09.00.10.08\"",
            )),
            Some(stream(
                "https://example.com/a.webm",
                "audio/webm; codecs=\"opus\"",
            )),
            true,
        );
        let args = cast_mux_ffmpeg_args(
            &webm,
            "http://[::1]:41001/token/video.mp4",
            "http://127.0.0.1:41002/token/video.mp4",
            0.0,
        )
        .unwrap();
        assert!(!args.iter().any(|arg| arg == "-ss" || arg == "-movflags"));
        assert_eq!(args[args.len() - 3..], ["-f", "webm", "pipe:1"]);
    }

    #[test]
    fn mux_arguments_refuse_anything_but_loopback_relays() {
        let plan = CastMuxPlan::Mux {
            video_url: "https://example.com/v.mp4",
            audio_url: "https://example.com/a.m4a",
            content_type: "video/mp4",
        };
        let relay = "http://127.0.0.1:41001/token/video.mp4";
        // FFmpeg must never fetch an upstream, a LAN address, or
        // an https URL itself; that would bypass the relay.
        for bad in [
            "https://example.com/v.mp4",
            "http://192.168.1.20:41001/token/video.mp4",
            "https://127.0.0.1:41001/token/video.mp4",
            "http://127.0.0.1.evil.example/token/video.mp4",
            "http://localhost:41001/token/video.mp4",
            "not a url",
        ] {
            assert!(
                cast_mux_ffmpeg_args(&plan, bad, relay, 0.0).is_err(),
                "{bad}"
            );
            assert!(
                cast_mux_ffmpeg_args(&plan, relay, bad, 0.0).is_err(),
                "{bad}"
            );
        }
        assert!(cast_mux_ffmpeg_args(&plan, relay, relay, 0.0).is_err());
        for start in [-1.0, f64::NAN, f64::INFINITY] {
            assert!(cast_mux_ffmpeg_args(
                &plan,
                relay,
                "http://127.0.0.1:41002/token/video.mp4",
                start
            )
            .is_err());
        }
        // Single and Reject plans have nothing to mux.
        for plan in [
            CastMuxPlan::Single {
                url: "https://example.com/v.mp4",
                content_type: "video/mp4",
            },
            CastMuxPlan::Reject("no cast stream"),
        ] {
            assert!(cast_mux_ffmpeg_args(
                &plan,
                relay,
                "http://127.0.0.1:41002/token/video.mp4",
                0.0
            )
            .is_err());
        }
    }
    fn mp4_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn mp4_header_duration_is_written_like_dlna_mux() {
        // mvhd/mdhd version 0: version+flags, ctime, mtime,
        // timescale, duration. tkhd: version+flags, ctime,
        // mtime, track id, reserved, duration.
        let mut mvhd = vec![0u8; 24];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        let mut mdhd = vec![0u8; 24];
        mdhd[12..16].copy_from_slice(&90_000u32.to_be_bytes());
        let tkhd = vec![0u8; 32];
        let trak = mp4_box(
            b"trak",
            &[
                mp4_box(b"tkhd", &tkhd),
                mp4_box(b"mdia", &mp4_box(b"mdhd", &mdhd)),
            ]
            .concat(),
        );
        let moov = mp4_box(
            b"moov",
            &[
                mp4_box(b"mvhd", &mvhd),
                trak,
                mp4_box(b"mvex", &mp4_box(b"trex", &[0u8; 16])),
            ]
            .concat(),
        );
        let header = [mp4_box(b"ftyp", b"isom\0\0\0\0isom"), moov].concat();
        assert!(matches!(
            mp4_header_end(&header),
            Mp4Header::Complete(end) if end == header.len()
        ));
        assert!(matches!(mp4_header_end(&header[..10]), Mp4Header::NeedMore));
        assert!(matches!(mp4_header_end(b"junkjunk"), Mp4Header::Invalid));

        let patched = set_mp4_header_duration(&header, 12.5);
        // The inserted mehd grows moov and mvex by 20 bytes and
        // the header still parses as one complete header.
        assert_eq!(patched.len(), header.len() + 20);
        assert!(matches!(
            mp4_header_end(&patched),
            Mp4Header::Complete(end) if end == patched.len()
        ));
        let read_u32 =
            |bytes: &[u8], at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        let find = |bytes: &[u8], kind: &[u8; 4]| {
            bytes.windows(4).position(|window| window == kind).unwrap() - 4
        };
        // mvhd duration at +24 (12.5s at timescale 1000), tkhd
        // at +28 in movie timescale, mdhd at +24 (timescale
        // 90000), mehd version 1 u64 at +12.
        assert_eq!(read_u32(&patched, find(&patched, b"mvhd") + 24), 12_500);
        assert_eq!(read_u32(&patched, find(&patched, b"tkhd") + 28), 12_500);
        assert_eq!(read_u32(&patched, find(&patched, b"mdhd") + 24), 1_125_000);
        let mehd = find(&patched, b"mehd");
        assert_eq!(patched[mehd + 8], 1);
        assert_eq!(
            u64::from_be_bytes(patched[mehd + 12..mehd + 20].try_into().unwrap()),
            12_500
        );
        // Box sizes stay consistent after the insertion.
        let moov_at = find(&patched, b"moov");
        assert_eq!(
            read_u32(&patched, moov_at) as usize,
            patched.len() - moov_at
        );
    }

    #[test]
    fn cast_media_proxy_refuses_split_streams_without_ffmpeg() {
        let loopback: IpAddr = "127.0.0.1".parse().unwrap();
        let video = stream(
            "https://example.com/v.mp4",
            "video/mp4; codecs=\"avc1.640028\"",
        );
        let audio = stream(
            "https://example.com/a.m4a",
            "audio/mp4; codecs=\"mp4a.40.2\"",
        );
        // No FFmpeg, and an FFmpeg path that does not exist:
        // both refuse instead of casting silent video.
        for ffmpeg in [None, Some(Path::new("/nonexistent/ffmpeg"))] {
            let error = start_cast_media_proxy_on(
                Some(video),
                Some(audio),
                ffmpeg,
                0.0,
                0.0,
                loopback,
                loopback,
                true,
            )
            .err()
            .expect("split streams without a muxer are refused");
            assert!(error.contains("need muxing"), "{error}");
        }
        // Video-only alone is refused even with a muxer.
        assert!(start_cast_media_proxy_on(
            Some(video),
            None,
            Some(Path::new("ffmpeg")),
            0.0,
            0.0,
            loopback,
            loopback,
            true,
        )
        .is_err());
        // A single stream carrying its audio needs no muxer.
        let proxy = start_cast_media_proxy_on(
            Some(stream(
                "https://example.com/v.mp4",
                "video/mp4; codecs=\"avc1.42001E, mp4a.40.2\"",
            )),
            None,
            None,
            0.0,
            0.0,
            loopback,
            loopback,
            true,
        )
        .unwrap();
        assert_eq!(proxy.content_type, "video/mp4");
        assert!(proxy.url.starts_with("http://127.0.0.1:"));
        assert!(!proxy.mux_failed());
        proxy.stop();
    }

    // The media proxies are LAN-only at their own boundary, not
    // just at discovery: a public (or otherwise non-LAN) device
    // address is refused before any socket binds, for the muxed
    // cast server and the plain proxy alike, while private,
    // link-local, unique-local, and loopback receivers pass.
    #[test]
    fn cast_proxies_refuse_non_lan_receivers() {
        for address in [
            "8.8.8.8",
            "100.64.0.1",
            "203.0.113.1",
            "224.0.0.1",
            "0.0.0.0",
            "::ffff:8.8.8.8",
            "2606:4700:4700::1111",
        ] {
            match start_media_proxy("https://example.com/v.mp4", address) {
                Err(error) => assert!(error.contains("not a LAN address"), "{error}"),
                Ok(proxy) => {
                    proxy.stop();
                    panic!("non-LAN receiver {address} was served");
                }
            }
            assert!(
                start_cast_media_proxy(
                    Some(stream(
                        "https://example.com/v.mp4",
                        "video/mp4; codecs=\"avc1.42001E, mp4a.40.2\"",
                    )),
                    None,
                    address,
                    None,
                    0.0,
                    0.0,
                )
                .is_err(),
                "non-LAN receiver {address} was served"
            );
        }
        for address in [
            "192.168.1.5",
            "10.0.0.5",
            "172.16.0.1",
            "169.254.1.1",
            "127.0.0.1",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:192.168.1.5",
        ] {
            assert!(
                is_lan_receiver(address.parse().unwrap()),
                "{address} refused"
            );
        }
    }

    /// Serves `files` by path on loopback with Range support,
    /// the way a googlevideo upstream answers the relays.
    fn serve_files(files: Vec<(&'static str, Vec<u8>)>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let files = files.clone();
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(match stream.try_clone() {
                        Ok(clone) => clone,
                        Err(_) => return,
                    });
                    let mut head = String::new();
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0
                            || line == "\r\n"
                            || line == "\n"
                        {
                            break;
                        }
                        head.push_str(&line);
                    }
                    let mut parts = head.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let path = parts.next().unwrap_or("").split('?').next().unwrap_or("");
                    let Some((_, body)) = files.iter().find(|(name, _)| *name == path) else {
                        let _ = stream
                            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                        return;
                    };
                    let range = head.lines().find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("range: bytes=")
                            .map(str::to_string)
                    });
                    let (status, slice, content_range) = match range
                        .as_deref()
                        .and_then(|range| range.split_once('-'))
                    {
                        Some((start, end)) => {
                            let start: usize = start.parse().unwrap_or(0);
                            let end: usize = if end.is_empty() {
                                body.len() - 1
                            } else {
                                end.parse().unwrap_or(body.len() - 1)
                            }
                            .min(body.len() - 1);
                            (
                                "206 Partial Content",
                                &body[start..=end],
                                format!("Content-Range: bytes {start}-{end}/{}\r\n", body.len()),
                            )
                        }
                        None => ("200 OK", &body[..], String::new()),
                    };
                    let head = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: video/mp4\r\n\
                         Accept-Ranges: bytes\r\n{content_range}\
                         Content-Length: {}\r\nConnection: close\r\n\r\n",
                        slice.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    if method != "HEAD" {
                        let _ = stream.write_all(slice);
                    }
                });
            }
        });
        port
    }

    #[test]
    fn split_streams_mux_through_ffmpeg_end_to_end() {
        if !ffmpeg_available(Path::new("ffmpeg")) {
            // No FFmpeg on this machine: the refusal path above
            // is the behavior, and there is nothing to mux with.
            return;
        }
        let dir =
            std::env::temp_dir().join(format!("opentubex-cast-mux-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video_path = dir.join("v.mp4");
        let audio_path = dir.join("a.m4a");
        for args in [
            vec![
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=64x64:r=5:d=1",
                "-c:v",
                "mpeg4",
                "-an",
                video_path.to_str().unwrap(),
            ],
            vec![
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:d=1",
                "-c:a",
                "aac",
                "-vn",
                audio_path.to_str().unwrap(),
            ],
        ] {
            let status = Command::new("ffmpeg").args(&args).status().unwrap();
            assert!(status.success(), "ffmpeg fixture failed: {args:?}");
        }
        let port = serve_files(vec![
            ("/v.mp4", std::fs::read(&video_path).unwrap()),
            ("/a.m4a", std::fs::read(&audio_path).unwrap()),
        ]);
        let loopback: IpAddr = "127.0.0.1".parse().unwrap();
        let video_url = format!("http://127.0.0.1:{port}/v.mp4");
        let audio_url = format!("http://127.0.0.1:{port}/a.m4a");
        let proxy = start_cast_media_proxy_on(
            Some(stream(&video_url, "video/mp4; codecs=\"avc1.640028\"")),
            Some(stream(&audio_url, "audio/mp4; codecs=\"mp4a.40.2\"")),
            Some(Path::new("ffmpeg")),
            0.0,
            1.0,
            loopback,
            loopback,
            true,
        )
        .unwrap();
        assert_eq!(proxy.content_type, "video/mp4");
        let url = parse_http_url(&proxy.url).unwrap();
        let request = |method: &str, path: &str, extra: &str| -> Vec<u8> {
            let mut stream = TcpStream::connect(("127.0.0.1", url.port)).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(30)))
                .unwrap();
            stream
                .write_all(format!("{method} {path} HTTP/1.1\r\nHost: x\r\n{extra}\r\n").as_bytes())
                .unwrap();
            let mut response = Vec::new();
            stream.read_to_end(&mut response).unwrap();
            response
        };

        // HEAD and a mid-stream range never spawn FFmpeg.
        let head = String::from_utf8(request("HEAD", &url.path_query, "")).unwrap();
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(head.contains("Content-Type: video/mp4"), "{head}");
        assert!(head.ends_with("\r\n\r\n"), "{head}");
        let ranged =
            String::from_utf8(request("GET", &url.path_query, "Range: bytes=10-\r\n")).unwrap();
        assert!(ranged.starts_with("HTTP/1.1 416"), "{ranged}");
        let wrong = String::from_utf8(request("GET", "/deadbeef/video.mp4", "")).unwrap();
        assert!(wrong.starts_with("HTTP/1.1 404"), "{wrong}");

        // The GET is one fragmented MP4 carrying both tracks,
        // with the duration patched into the header.
        let response = request("GET", &url.path_query, "");
        let split = response
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .unwrap()
            + 4;
        let head = String::from_utf8_lossy(&response[..split]).into_owned();
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        let body = &response[split..];
        assert_eq!(&body[4..8], b"ftyp");
        assert!(matches!(mp4_header_end(body), Mp4Header::Complete(_)));
        let tracks = body.windows(4).filter(|window| *window == b"trak").count();
        assert_eq!(tracks, 2, "muxed output must carry video and audio");
        let mvhd = body
            .windows(4)
            .position(|window| window == b"mvhd")
            .unwrap()
            - 4;
        let timescale = u32::from_be_bytes(body[mvhd + 20..mvhd + 24].try_into().unwrap());
        let duration = u32::from_be_bytes(body[mvhd + 24..mvhd + 28].try_into().unwrap());
        assert_eq!(duration, timescale, "1s duration patched into mvhd");
        assert!(!proxy.mux_failed());
        proxy.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A mux process that exits 0 without writing anything (a seek
    // past the end of both sources) is a failed cast, as in
    // `dlnaMux.js`: the receiver gets a 502 and `mux_failed` is
    // set, not an empty reply it cannot tell from a dropped cast.
    #[cfg(unix)]
    #[test]
    fn mux_that_produces_nothing_is_a_failure_not_an_empty_reply() {
        let loopback: IpAddr = "127.0.0.1".parse().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let failed = Arc::new(AtomicBool::new(false));
        let server = {
            let failed = Arc::clone(&failed);
            std::thread::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                let config = MuxConfig {
                    // Exits 0 at once, writing nothing: the empty mux.
                    ffmpeg: PathBuf::from("/bin/true"),
                    args: Vec::new(),
                    content_type: "video/mp4",
                    path: "/token/video.mp4".to_string(),
                    device_ip: loopback,
                    remaining_seconds: 0.0,
                };
                handle_mux_client(
                    stream,
                    loopback,
                    &config,
                    &AtomicBool::new(false),
                    &failed,
                    &AtomicUsize::new(0),
                );
            })
        };
        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        client
            .write_all(b"GET /token/video.mp4 HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        server.join().unwrap();
        assert!(response.starts_with("HTTP/1.1 502"), "{response:?}");
        assert!(failed.load(Ordering::Relaxed));
    }

    // Only GET and HEAD are answered, as in `dlnaMux.js` and
    // `dlnaMediaServer.js`: any other method on the token path
    // is a plain 404, never a spawned mux or a forwarded
    // upstream request carrying the shell's credentials.
    #[test]
    fn cast_proxies_answer_only_get_and_head() {
        fn respond<F: FnOnce(TcpStream) + Send + 'static>(handler: F, request: &[u8]) -> String {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = std::thread::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                handler(stream);
            });
            let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            client.write_all(request).unwrap();
            let mut response = String::new();
            client.read_to_string(&mut response).unwrap();
            server.join().unwrap();
            response
        }

        let loopback: IpAddr = "127.0.0.1".parse().unwrap();
        let failed = Arc::new(AtomicBool::new(false));
        let mux_failed = Arc::clone(&failed);
        let response = respond(
            move |stream| {
                let config = MuxConfig {
                    ffmpeg: PathBuf::from("/nonexistent/ffmpeg"),
                    args: Vec::new(),
                    content_type: "video/mp4",
                    path: "/token/video.mp4".to_string(),
                    device_ip: loopback,
                    remaining_seconds: 0.0,
                };
                handle_mux_client(
                    stream,
                    loopback,
                    &config,
                    &AtomicBool::new(false),
                    &mux_failed,
                    &AtomicUsize::new(0),
                );
            },
            b"POST /token/video.mp4 HTTP/1.1\r\nHost: x\r\n\r\n",
        );
        assert!(response.starts_with("HTTP/1.1 404"), "{response:?}");
        assert!(!failed.load(Ordering::Relaxed));

        let response = respond(
            move |stream| {
                handle_proxy_client(
                    stream,
                    loopback,
                    loopback,
                    "/token/video.mp4",
                    "http://127.0.0.1:1/v.mp4",
                    true,
                    &AtomicBool::new(false),
                );
            },
            b"DELETE /token/video.mp4 HTTP/1.1\r\nHost: x\r\n\r\n",
        );
        assert!(response.starts_with("HTTP/1.1 404"), "{response:?}");
    }

    // A peer that is not the casting device is dropped at accept
    // time, before it can hold a bounded handler slot with a
    // slow or silent request head and starve the real device.
    // It learns nothing: the connection just closes.
    #[cfg(unix)]
    #[test]
    fn cast_proxies_drop_non_device_peers_at_accept() {
        let loopback: IpAddr = "127.0.0.1".parse().unwrap();
        let other_device: IpAddr = "127.0.0.2".parse().unwrap();
        let expect_immediate_eof = |url: &str| {
            let port = parse_http_url(url).unwrap().port;
            let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            // Send nothing: a handler waiting on the request
            // head would hold this open past the read timeout.
            let mut byte = [0u8; 1];
            assert_eq!(client.read(&mut byte).unwrap(), 0, "{url}");
        };
        let single =
            start_media_proxy_on("https://example.com/v.mp4", loopback, other_device, true)
                .unwrap();
        expect_immediate_eof(&single.url);
        single.stop();
        let muxed = start_cast_media_proxy_on(
            Some(stream(
                "https://example.com/v.mp4",
                "video/mp4; codecs=\"avc1.640028\"",
            )),
            Some(stream(
                "https://example.com/a.m4a",
                "audio/mp4; codecs=\"mp4a.40.2\"",
            )),
            Some(Path::new("/bin/true")),
            0.0,
            0.0,
            loopback,
            other_device,
            true,
        )
        .unwrap();
        expect_immediate_eof(&muxed.url);
        muxed.stop();
    }

    // A bare FFmpeg name resolves to the checked file itself,
    // as an absolute path the mux can spawn directly: an empty
    // `PATH` entry ahead of it must not turn the working
    // directory into the muxer, and on its own it finds nothing.
    #[cfg(unix)]
    #[test]
    fn ffmpeg_bare_name_resolves_to_the_checked_path() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "opentubex-cast-ffmpeg-test-{}-{}",
            std::process::id(),
            media_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let ffmpeg = dir.join("ffmpeg");
        std::fs::write(&ffmpeg, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();
        let expected = std::fs::canonicalize(&ffmpeg).unwrap();
        let path_var = std::env::join_paths([Path::new(""), &dir]).unwrap();
        assert_eq!(
            resolve_ffmpeg_in(Path::new("ffmpeg"), Some(path_var)),
            Some(expected.clone())
        );
        assert_eq!(
            resolve_ffmpeg_in(Path::new("ffmpeg"), Some(std::ffi::OsString::new())),
            None
        );
        assert_eq!(resolve_ffmpeg_in(&ffmpeg, None), Some(expected));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A running cast media server for one cast, whichever shape
/// `plan_cast_mux` chose. Dropping it stops the server (and any
/// FFmpeg mux feeding it); `stop` does the same explicitly.
pub struct CastMediaProxy {
    /// `http://<local-ip>:<port>/<token>/video.mp4`, handed to
    /// the receiver.
    pub url: String,
    /// The MIME type the receiver should be told about.
    pub content_type: &'static str,
    inner: CastMediaInner,
}

enum CastMediaInner {
    Single(MediaProxy),
    Muxed(Box<MuxedMediaProxy>),
}

impl CastMediaProxy {
    pub fn stop(self) {
        match self.inner {
            CastMediaInner::Single(proxy) => proxy.stop(),
            CastMediaInner::Muxed(mut proxy) => proxy.shutdown(),
        }
    }

    /// Whether the FFmpeg mux behind this cast has failed (spawn
    /// error, stall, or a non-zero exit), as `dlnaMux.js` exposes
    /// `server.muxFailed` for DLNA recovery. Always false for a
    /// single-stream cast.
    pub fn mux_failed(&self) -> bool {
        match &self.inner {
            CastMediaInner::Single(_) => false,
            CastMediaInner::Muxed(proxy) => proxy.failed.load(Ordering::Relaxed),
        }
    }
}

/// Whether `ip` can be a cast receiver: a private or link-local
/// LAN address, or loopback for a receiver on this machine.
/// Discovery already refuses SSDP/mDNS senders outside the LAN
/// (`parse_ssdp_location`, `parse_mdns_response`); the media
/// proxies and the receiver connects check again at their own
/// boundary, so a device address that reached them some other
/// way (a stale or hand-built device record) cannot aim the
/// token URL's allowlist, the bind address chosen toward it, or
/// a session socket at a public host. A LAN numbered from
/// public space is refused here just as discovery refuses its
/// senders.
fn is_lan_receiver(ip: IpAddr) -> bool {
    match normalize_ip(ip) {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
        IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            // Loopback, unique-local fc00::/7, link-local fe80::/10.
            v6.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
        }
    }
}

/// Starts the cast media server for `primary` plus an optional
/// separate `audio` stream, bound to the local address that
/// routes toward `device_address`; only that device address may
/// fetch from it, and it must be a LAN (or loopback) address.
///
/// This is the caller `plan_cast_mux` was waiting for: a single
/// stream that already carries its audio is served through the
/// plain proxy, a compatible split pair is muxed by the FFmpeg
/// at `ffmpeg_path` (stream copy, no transcode), and everything
/// else is refused with the plan's reason. `ffmpeg_path: None`,
/// or a path that does not resolve to an executable, means no
/// muxer: split streams are then refused instead of cast
/// silent. `start_seconds` seeks the muxed output (a single
/// stream is served whole; the receiver seeks it with Range),
/// and `duration_seconds` (0 when unknown) is written into the
/// fragmented MP4 header, which FFmpeg leaves at 0.
pub fn start_cast_media_proxy(
    primary: Option<CastStream<'_>>,
    audio: Option<CastStream<'_>>,
    device_address: &str,
    ffmpeg_path: Option<&Path>,
    start_seconds: f64,
    duration_seconds: f64,
) -> Result<CastMediaProxy, String> {
    let device_ip: IpAddr = device_address
        .parse()
        .map_err(|_| "casting device address is not an IP address".to_string())?;
    if !is_lan_receiver(device_ip) {
        return Err("casting device address is not a LAN address".to_string());
    }
    let local_ip = local_address_toward(device_ip)?;
    start_cast_media_proxy_on(
        primary,
        audio,
        ffmpeg_path,
        start_seconds,
        duration_seconds,
        local_ip,
        device_ip,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn start_cast_media_proxy_on(
    primary: Option<CastStream<'_>>,
    audio: Option<CastStream<'_>>,
    ffmpeg_path: Option<&Path>,
    start_seconds: f64,
    duration_seconds: f64,
    bind_ip: IpAddr,
    device_ip: IpAddr,
    allow_private_upstream: bool,
) -> Result<CastMediaProxy, String> {
    if !start_seconds.is_finite()
        || start_seconds < 0.0
        || !duration_seconds.is_finite()
        || duration_seconds < 0.0
    {
        return Err("invalid cast start position or duration".to_string());
    }
    let ffmpeg = ffmpeg_path.and_then(resolve_ffmpeg);
    match plan_cast_mux(primary, audio, ffmpeg.is_some()) {
        CastMuxPlan::Single { url, content_type } => {
            let proxy = start_media_proxy_on(url, bind_ip, device_ip, allow_private_upstream)?;
            Ok(CastMediaProxy {
                url: proxy.url.clone(),
                content_type,
                inner: CastMediaInner::Single(proxy),
            })
        }
        CastMuxPlan::Reject(reason) => Err(reason.to_string()),
        plan @ CastMuxPlan::Mux { content_type, .. } => {
            // The plan only says Mux when a muxer exists.
            let ffmpeg = ffmpeg.expect("mux plan without a muxer");
            let proxy = start_muxed_media_proxy(
                &plan,
                &ffmpeg,
                start_seconds,
                duration_seconds,
                bind_ip,
                device_ip,
                allow_private_upstream,
            )?;
            Ok(CastMediaProxy {
                url: proxy.url.clone(),
                content_type,
                inner: CastMediaInner::Muxed(Box::new(proxy)),
            })
        }
    }
}

/// Whether `path` names an executable FFmpeg.
#[cfg(test)]
fn ffmpeg_available(path: &Path) -> bool {
    resolve_ffmpeg(path).is_some()
}

/// The executable FFmpeg `path` names, resolved once: a path
/// with a directory part must be an executable file, a bare
/// name is looked up on `PATH`. The mux spawns this resolved
/// path, never the bare name, so what was checked is what
/// runs: spawning a bare name searches again under different
/// rules (an empty `PATH` entry means the working directory
/// to `execvp`, and Windows searches the executable's own
/// directory before `PATH`), which could substitute a
/// different `ffmpeg` than the one that was verified.
fn resolve_ffmpeg(path: &Path) -> Option<PathBuf> {
    resolve_ffmpeg_in(path, std::env::var_os("PATH"))
}

fn resolve_ffmpeg_in(path: &Path, path_var: Option<std::ffi::OsString>) -> Option<PathBuf> {
    fn executable(file: &Path) -> bool {
        let Ok(metadata) = std::fs::metadata(file) else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
        }
        #[cfg(not(unix))]
        {
            metadata.is_file()
        }
    }
    let found = if path
        .parent()
        .is_some_and(|parent| !parent.as_os_str().is_empty())
    {
        executable(path).then(|| path.to_path_buf())
    } else {
        // Empty entries are skipped, never read as the working
        // directory, and a relative entry is pinned by the
        // canonicalization below.
        std::env::split_paths(&path_var?)
            .filter(|dir| !dir.as_os_str().is_empty())
            .find_map(|dir| {
                let candidate = dir.join(path);
                if executable(&candidate) {
                    Some(candidate)
                } else if cfg!(windows) {
                    let candidate = candidate.with_extension("exe");
                    executable(&candidate).then_some(candidate)
                } else {
                    None
                }
            })
    }?;
    Some(std::fs::canonicalize(&found).unwrap_or(found))
}

/// FFmpeg's header for two tracks is a few kilobytes; a header
/// that has not completed within this bound is passed through
/// unpatched, as in `dlnaMux.js`.
const MAX_MUX_HEADER_BYTES: usize = 1024 * 1024;
/// A mux that produces nothing for this long is killed and
/// marked failed, as in `dlnaMux.js`.
const MUX_STALL_TIMEOUT: Duration = Duration::from_secs(15);
/// Concurrent FFmpeg muxes per cast, as in `dlnaMux.js`: a
/// receiver probing plus playing is two; more is abuse.
const MAX_MUX_PROCESSES: usize = 2;

struct MuxedMediaProxy {
    url: String,
    stop: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
    clients: ProxyClients,
    accept_thread: Option<std::thread::JoinHandle<()>>,
    /// The loopback relays FFmpeg reads through; dropping them
    /// cuts its inputs, so it exits even mid-stream.
    relays: Option<(MediaProxy, MediaProxy)>,
}

impl MuxedMediaProxy {
    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(clients) = self.clients.lock() {
            for (client, _) in clients.iter() {
                let _ = client.shutdown(std::net::Shutdown::Both);
            }
        }
        if let Some(thread) = self.accept_thread.take() {
            let _ = thread.join();
        }
        self.relays = None;
    }
}

impl Drop for MuxedMediaProxy {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct MuxConfig {
    ffmpeg: PathBuf,
    args: Vec<String>,
    content_type: &'static str,
    path: String,
    device_ip: IpAddr,
    /// Seconds of media the output holds (duration minus start),
    /// 0 when unknown.
    remaining_seconds: f64,
}

/// The muxed server behind a `Mux` plan: two loopback relays
/// (one per upstream, each with the plain proxy's validation)
/// feeding one FFmpeg stream-copy per receiver GET.
fn start_muxed_media_proxy(
    plan: &CastMuxPlan<'_>,
    ffmpeg: &Path,
    start_seconds: f64,
    duration_seconds: f64,
    bind_ip: IpAddr,
    device_ip: IpAddr,
    allow_private_upstream: bool,
) -> Result<MuxedMediaProxy, String> {
    let CastMuxPlan::Mux {
        video_url,
        audio_url,
        content_type,
    } = plan
    else {
        return Err("cast plan does not need muxing".to_string());
    };
    let loopback: IpAddr = "127.0.0.1".parse().expect("loopback literal");
    let video_relay = start_media_proxy_on(video_url, loopback, loopback, allow_private_upstream)?;
    let audio_relay = start_media_proxy_on(audio_url, loopback, loopback, allow_private_upstream)?;
    let args = cast_mux_ffmpeg_args(plan, &video_relay.url, &audio_relay.url, start_seconds)
        .map_err(str::to_string)?;
    let listener = TcpListener::bind((bind_ip, 0))
        .map_err(|e| format!("cannot start the local media proxy: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("cannot start the local media proxy: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("cannot start the local media proxy: {e}"))?
        .port();
    let suffix = if *content_type == "video/webm" {
        "video.webm"
    } else {
        "video.mp4"
    };
    let path = format!("/{}/{suffix}", media_token());
    let url = format!("http://{}:{port}{path}", bracket_host(&bind_ip.to_string()));
    let config = Arc::new(MuxConfig {
        ffmpeg: ffmpeg.to_path_buf(),
        args,
        content_type,
        path,
        device_ip,
        remaining_seconds: (duration_seconds - start_seconds).max(0.0),
    });
    let stop = Arc::new(AtomicBool::new(false));
    let failed = Arc::new(AtomicBool::new(false));
    let clients: ProxyClients = Arc::new(Mutex::new(Vec::new()));
    let accept_thread = {
        let stop = Arc::clone(&stop);
        let failed = Arc::clone(&failed);
        let clients = Arc::clone(&clients);
        let handlers = Arc::new(AtomicUsize::new(0));
        let processes = Arc::new(AtomicUsize::new(0));
        let builder = std::thread::Builder::new();
        match builder.spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, peer)) => {
                        // Only the device may fetch: anyone else
                        // is dropped here, before a bounded
                        // handler slot and a request-head wait
                        // can be held against the real device.
                        if normalize_ip(peer.ip()) != normalize_ip(config.device_ip) {
                            continue;
                        }
                        if handlers.fetch_add(1, Ordering::Relaxed) >= MAX_PROXY_HANDLERS {
                            handlers.fetch_sub(1, Ordering::Relaxed);
                            continue;
                        }
                        let _ = stream.set_nonblocking(false);
                        let done = Arc::new(AtomicBool::new(false));
                        if let Ok(clone) = stream.try_clone() {
                            if let Ok(mut clients) = clients.lock() {
                                clients.retain(|(_, done)| !done.load(Ordering::Relaxed));
                                clients.push((clone, Arc::clone(&done)));
                            }
                        }
                        let stop = Arc::clone(&stop);
                        let failed = Arc::clone(&failed);
                        let handlers = Arc::clone(&handlers);
                        let processes = Arc::clone(&processes);
                        let config = Arc::clone(&config);
                        // A failed spawn drops this connection
                        // and frees its slot; panicking here
                        // would kill the accept thread and
                        // strand the cast on a dead proxy.
                        let cleanup_done = Arc::clone(&done);
                        let cleanup_handlers = Arc::clone(&handlers);
                        let builder = std::thread::Builder::new();
                        let spawned = builder.spawn(move || {
                            let closer = stream.try_clone().ok();
                            handle_mux_client(
                                stream,
                                peer.ip(),
                                &config,
                                &stop,
                                &failed,
                                &processes,
                            );
                            if let Some(closer) = closer {
                                let _ = closer.shutdown(std::net::Shutdown::Both);
                            }
                            done.store(true, Ordering::Relaxed);
                            handlers.fetch_sub(1, Ordering::Relaxed);
                        });
                        if spawned.is_err() {
                            cleanup_done.store(true, Ordering::Relaxed);
                            cleanup_handlers.fetch_sub(1, Ordering::Relaxed);
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    Err(_) => break,
                }
            }
        }) {
            Ok(thread) => thread,
            Err(error) => return Err(format!("cannot start the local media proxy: {error}")),
        }
    };
    Ok(MuxedMediaProxy {
        url,
        stop,
        failed,
        clients,
        accept_thread: Some(accept_thread),
        relays: Some((video_relay, audio_relay)),
    })
}

fn mux_response_head(content_type: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\n\
         Accept-Ranges: none\r\ntransferMode.dlna.org: Streaming\r\n\
         Connection: close\r\n\r\n"
    )
}

/// One muxed-server connection, mirroring `createMuxedMediaServer`
/// in `dlnaMux.js`: only GET/HEAD on the token path from the
/// device address, ranges refused (a fragmented stream has no
/// stable byte offsets), one FFmpeg per GET.
fn handle_mux_client(
    mut stream: TcpStream,
    peer_ip: IpAddr,
    config: &MuxConfig,
    stop: &AtomicBool,
    failed: &AtomicBool,
    processes: &AtomicUsize,
) {
    let _ = stream.set_read_timeout(Some(CONNECT_TIMEOUT));
    let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
    let Some((method, request_path, range)) = read_proxy_request(&stream) else {
        return;
    };
    if normalize_ip(peer_ip) != normalize_ip(config.device_ip)
        || request_path != config.path
        || (method != "GET" && method != "HEAD")
    {
        write_status(&mut stream, 404);
        return;
    }
    if range
        .as_deref()
        .is_some_and(|range| range.trim() != "bytes=0-")
    {
        let _ = stream.write_all(
            b"HTTP/1.1 416 Range Not Satisfiable\r\nAccept-Ranges: none\r\n\
              Content-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    if method == "HEAD" {
        let _ = stream.write_all(mux_response_head(config.content_type).as_bytes());
        return;
    }
    if processes.fetch_add(1, Ordering::Relaxed) >= MAX_MUX_PROCESSES {
        processes.fetch_sub(1, Ordering::Relaxed);
        let _ = stream.write_all(
            b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    // The slot frees however this handler ends.
    struct Slot<'a>(&'a AtomicUsize);
    impl Drop for Slot<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }
    let _slot = Slot(processes);

    let mut child = match Command::new(&config.ffmpeg)
        .args(&config.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => {
            failed.store(true, Ordering::Relaxed);
            write_status(&mut stream, 502);
            return;
        }
    };
    let Some(mut stdout) = child.stdout.take() else {
        failed.store(true, Ordering::Relaxed);
        let _ = child.kill();
        let _ = child.wait();
        write_status(&mut stream, 502);
        return;
    };
    // A reader thread feeds a bounded channel: the handler can
    // watch the stall clock and the stop flag while FFmpeg runs,
    // and a receiver that stops draining fills the channel, then
    // the pipe, pausing FFmpeg instead of buffering unboundedly
    // (and the stall clock only runs while output can flow,
    // because the handler is then blocked writing, not waiting).
    let (sender, receiver) = sync_channel::<Vec<u8>>(8);
    let reader = std::thread::Builder::new().spawn(move || {
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            match stdout.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(read) => {
                    if sender.send(buffer[..read].to_vec()).is_err() {
                        return;
                    }
                }
            }
        }
    });
    if reader.is_err() {
        failed.store(true, Ordering::Relaxed);
        let _ = child.kill();
        let _ = child.wait();
        write_status(&mut stream, 502);
        return;
    }

    let mut head_sent = false;
    // The fragmented MP4 header is held back until complete so
    // its duration can be patched; WebM and unknown durations
    // pass straight through.
    let mut header: Option<Vec<u8>> =
        (config.content_type == "video/mp4" && config.remaining_seconds > 0.0).then(Vec::new);
    let mut last_output = Instant::now();
    loop {
        match receiver.recv_timeout(Duration::from_millis(250)) {
            Ok(chunk) => {
                last_output = Instant::now();
                if !head_sent {
                    if stream
                        .write_all(mux_response_head(config.content_type).as_bytes())
                        .is_err()
                    {
                        let _ = child.kill();
                        let _ = child.wait();
                        return;
                    }
                    head_sent = true;
                }
                let bytes = match header.as_mut() {
                    None => chunk,
                    Some(buffered) => {
                        buffered.extend_from_slice(&chunk);
                        match mp4_header_end(buffered) {
                            Mp4Header::Complete(end) => {
                                let mut out = set_mp4_header_duration(
                                    &buffered[..end],
                                    config.remaining_seconds,
                                );
                                out.extend_from_slice(&buffered[end..]);
                                header = None;
                                out
                            }
                            Mp4Header::Invalid => header.take().expect("header present"),
                            Mp4Header::NeedMore if buffered.len() >= MAX_MUX_HEADER_BYTES => {
                                header.take().expect("header present")
                            }
                            Mp4Header::NeedMore => continue,
                        }
                    }
                };
                if stream.write_all(&bytes).is_err() {
                    // The receiver went away; FFmpeg has nowhere
                    // to write and must not linger.
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if stop.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                if last_output.elapsed() >= MUX_STALL_TIMEOUT {
                    if !stop.load(Ordering::Relaxed) {
                        failed.store(true, Ordering::Relaxed);
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    if !head_sent {
                        write_status(&mut stream, 502);
                    }
                    return;
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                // FFmpeg closed its output: flush any held-back
                // header, then judge the exit.
                if let Some(buffered) = header.take() {
                    if !buffered.is_empty() {
                        if !head_sent {
                            let _ =
                                stream.write_all(mux_response_head(config.content_type).as_bytes());
                            head_sent = true;
                        }
                        let _ = stream.write_all(&buffered);
                    }
                }
                let success = child.wait().is_ok_and(|status| status.success());
                // Exit 0 with nothing written (a seek past the
                // end of both sources) sent no head either: that
                // is a failed cast with a 502, as in
                // `dlnaMux.js`, not an empty reply.
                if !success || !head_sent {
                    if !stop.load(Ordering::Relaxed) {
                        failed.store(true, Ordering::Relaxed);
                    }
                    if !head_sent {
                        write_status(&mut stream, 502);
                    }
                }
                return;
            }
        }
    }
}

enum Mp4Header {
    NeedMore,
    Invalid,
    Complete(usize),
}

/// The end of the `moov` box FFmpeg writes after `ftyp`, ported
/// from `findMp4HeaderEnd` in `dlnaMux.js`.
fn mp4_header_end(bytes: &[u8]) -> Mp4Header {
    let mut offset = 0;
    while offset + 8 <= bytes.len() {
        let size =
            u32::from_be_bytes(bytes[offset..offset + 4].try_into().expect("4 bytes")) as usize;
        let kind = &bytes[offset + 4..offset + 8];
        if size < 8 || !(kind == b"ftyp" || kind == b"moov") {
            return Mp4Header::Invalid;
        }
        if offset + size > bytes.len() {
            return Mp4Header::NeedMore;
        }
        if kind == b"moov" {
            return Mp4Header::Complete(offset + size);
        }
        offset += size;
    }
    Mp4Header::NeedMore
}

/// The boxes directly inside `bytes[start..end]`, as
/// `(type, start, end)`; a malformed tail ends the walk, as in
/// `dlnaMux.js`.
fn mp4_boxes(bytes: &[u8], start: usize, end: usize) -> Vec<([u8; 4], usize, usize)> {
    let mut boxes = Vec::new();
    let mut offset = start;
    while offset + 8 <= end && offset + 8 <= bytes.len() {
        let size =
            u32::from_be_bytes(bytes[offset..offset + 4].try_into().expect("4 bytes")) as usize;
        if size < 8 || offset + size > end {
            break;
        }
        let kind: [u8; 4] = bytes[offset + 4..offset + 8].try_into().expect("4 bytes");
        boxes.push((kind, offset, offset + size));
        offset += size;
    }
    boxes
}

/// Writes the presentation's duration into the header, which a
/// streamed fragmented MP4 leaves at 0, ported from
/// `setMp4HeaderDuration` in `dlnaMux.js`: renderers otherwise
/// show the length of the fragments received as the video's
/// length (FFmpeg-based ones read the track headers, GStreamer
/// ones `mehd`).
fn set_mp4_header_duration(header: &[u8], seconds: f64) -> Vec<u8> {
    let mut bytes = header.to_vec();
    let field = |bytes: &[u8], start: usize, end: usize, offset: usize, size: usize| {
        start + offset + size <= end && start + offset + size <= bytes.len()
    };
    let version = |bytes: &[u8], start: usize, end: usize| -> i32 {
        if field(bytes, start, end, 8, 1) {
            i32::from(bytes[start + 8])
        } else {
            -1
        }
    };
    let timescale = |bytes: &[u8], start: usize, end: usize| -> u32 {
        let offset = if version(bytes, start, end) == 1 {
            28
        } else {
            20
        };
        if matches!(version(bytes, start, end), 0 | 1) && field(bytes, start, end, offset, 4) {
            u32::from_be_bytes(
                bytes[start + offset..start + offset + 4]
                    .try_into()
                    .expect("4 bytes"),
            )
        } else {
            0
        }
    };
    // A duration that does not fit stays unknown.
    let scaled = |scale: u32| -> Option<u64> {
        let value = (seconds * f64::from(scale)).round();
        (value.is_finite() && (0.0..=9_007_199_254_740_991.0).contains(&value))
            .then_some(value as u64)
    };
    let write_duration =
        |bytes: &mut [u8], start: usize, end: usize, scale: u32, offsets: (usize, usize)| {
            let Some(value) = scaled(scale) else {
                return;
            };
            if version(bytes, start, end) == 1 && field(bytes, start, end, offsets.1, 8) {
                bytes[start + offsets.1..start + offsets.1 + 8]
                    .copy_from_slice(&value.to_be_bytes());
            } else if version(bytes, start, end) == 0
                && value < 0xffff_ffff
                && field(bytes, start, end, offsets.0, 4)
            {
                bytes[start + offsets.0..start + offsets.0 + 4]
                    .copy_from_slice(&(value as u32).to_be_bytes());
            }
        };

    let Some((_, moov_start, moov_end)) = mp4_boxes(&bytes, 0, bytes.len())
        .into_iter()
        .find(|(kind, _, _)| kind == b"moov")
    else {
        return bytes;
    };
    let mut movie_scale = 0;
    let mut mvex = None;
    for (kind, start, end) in mp4_boxes(&bytes, moov_start + 8, moov_end) {
        if &kind == b"mvhd" {
            movie_scale = timescale(&bytes, start, end);
            if movie_scale != 0 {
                write_duration(&mut bytes, start, end, movie_scale, (24, 32));
            }
        }
        if &kind == b"mvex" {
            mvex = Some((start, end));
        }
        if &kind != b"trak" {
            continue;
        }
        for (part_kind, part_start, part_end) in mp4_boxes(&bytes, start + 8, end) {
            if &part_kind == b"tkhd" && movie_scale != 0 {
                write_duration(&mut bytes, part_start, part_end, movie_scale, (28, 36));
            }
            if &part_kind != b"mdia" {
                continue;
            }
            for (media_kind, media_start, media_end) in mp4_boxes(&bytes, part_start + 8, part_end)
            {
                if &media_kind == b"mdhd" {
                    let scale = timescale(&bytes, media_start, media_end);
                    if scale != 0 {
                        write_duration(&mut bytes, media_start, media_end, scale, (24, 32));
                    }
                }
            }
        }
    }
    let Some((mvex_start, mvex_end)) = mvex else {
        return bytes;
    };
    if movie_scale == 0 {
        return bytes;
    }
    let Some(value) = scaled(movie_scale) else {
        return bytes;
    };
    if let Some((_, start, end)) = mp4_boxes(&bytes, mvex_start + 8, mvex_end)
        .into_iter()
        .find(|(kind, _, _)| kind == b"mehd")
    {
        write_duration(&mut bytes, start, end, movie_scale, (12, 12));
        return bytes;
    }
    let mut added = vec![0u8; 20];
    added[..4].copy_from_slice(&20u32.to_be_bytes());
    added[4..8].copy_from_slice(b"mehd");
    added[8] = 1;
    added[12..20].copy_from_slice(&value.to_be_bytes());
    let mut result = bytes[..mvex_start + 8].to_vec();
    result.extend_from_slice(&added);
    result.extend_from_slice(&bytes[mvex_start + 8..]);
    for (start, end) in [(moov_start, moov_end), (mvex_start, mvex_end)] {
        let size = (end - start + added.len()) as u32;
        result[start..start + 4].copy_from_slice(&size.to_be_bytes());
    }
    result
}

type ProxyClients = Arc<Mutex<Vec<(TcpStream, Arc<AtomicBool>)>>>;

/// A running local media proxy for one cast. Dropping it stops the
/// server; `stop` does the same explicitly so the caller can order
/// it against the DLNA Stop action.
pub struct MediaProxy {
    /// `http://<local-ip>:<port>/<token>/video.mp4`, handed to DLNA.
    pub url: String,
    stop: Arc<AtomicBool>,
    /// Live client sockets with a done flag each, so `stop` can cut
    /// every handler still running (finished ones are pruned on the
    /// next accept instead of pushing live ones out of a capped vec).
    clients: ProxyClients,
    accept_thread: Option<std::thread::JoinHandle<()>>,
}

impl MediaProxy {
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(clients) = self.clients.lock() {
            for (client, _) in clients.iter() {
                let _ = client.shutdown(std::net::Shutdown::Both);
            }
        }
        if let Some(thread) = self.accept_thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for MediaProxy {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Starts the proxy for `media_url` (already validated by the
/// caller; revalidated here and on every redirect hop), bound to
/// the local address that routes toward `device_address`, and only
/// that device address may fetch from it. The device must be a
/// LAN (or loopback) address, as in `start_cast_media_proxy`.
pub fn start_media_proxy(media_url: &str, device_address: &str) -> Result<MediaProxy, String> {
    let device_ip: IpAddr = device_address
        .parse()
        .map_err(|_| "casting device address is not an IP address".to_string())?;
    if !is_lan_receiver(device_ip) {
        return Err("casting device address is not a LAN address".to_string());
    }
    let local_ip = local_address_toward(device_ip)?;
    start_media_proxy_on(media_url, local_ip, device_ip, false)
}

/// The local address the OS would use to reach `device`, found the
/// way the Electron shell does: connect a UDP socket (no packets
/// sent) and read its local address.
fn local_address_toward(device: IpAddr) -> Result<IpAddr, String> {
    let bind: &str = if device.is_ipv6() {
        "[::]:0"
    } else {
        "0.0.0.0:0"
    };
    let socket =
        UdpSocket::bind(bind).map_err(|e| format!("cannot find the local network address: {e}"))?;
    socket
        .connect((device, 1900))
        .map_err(|e| format!("cannot reach the casting device network: {e}"))?;
    socket
        .local_addr()
        .map(|address| address.ip())
        .map_err(|e| format!("cannot find the local network address: {e}"))
}

fn start_media_proxy_on(
    media_url: &str,
    bind_ip: IpAddr,
    device_ip: IpAddr,
    allow_private_upstream: bool,
) -> Result<MediaProxy, String> {
    parse_http_url(media_url)?;
    let listener = TcpListener::bind((bind_ip, 0))
        .map_err(|e| format!("cannot start the local media proxy: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("cannot start the local media proxy: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("cannot start the local media proxy: {e}"))?
        .port();
    let token = media_token();
    let path = format!("/{token}/video.mp4");
    let url = format!("http://{}:{port}{path}", bracket_host(&bind_ip.to_string()));
    let stop = Arc::new(AtomicBool::new(false));
    let clients: ProxyClients = Arc::new(Mutex::new(Vec::new()));
    let accept_thread = {
        let stop = Arc::clone(&stop);
        let clients = Arc::clone(&clients);
        let media_url = media_url.to_string();
        // Bounded handlers: anyone on the LAN can connect to this
        // port, and each connection costs a thread plus an upstream
        // fetch, so excess connections are dropped, not queued.
        // A peer that is not the device is dropped at accept
        // time, before it can hold a handler slot with a slow
        // or silent request head and starve the real device.
        let handlers = Arc::new(AtomicUsize::new(0));
        let builder = std::thread::Builder::new();
        match builder.spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, peer)) => {
                        if normalize_ip(peer.ip()) != normalize_ip(device_ip) {
                            continue;
                        }
                        if handlers.fetch_add(1, Ordering::Relaxed) >= MAX_PROXY_HANDLERS {
                            handlers.fetch_sub(1, Ordering::Relaxed);
                            continue;
                        }
                        // Accepted sockets inherit the listener's
                        // nonblocking mode on some platforms.
                        let _ = stream.set_nonblocking(false);
                        let done = Arc::new(AtomicBool::new(false));
                        if let Ok(clone) = stream.try_clone() {
                            if let Ok(mut clients) = clients.lock() {
                                clients.retain(|(_, done)| !done.load(Ordering::Relaxed));
                                clients.push((clone, Arc::clone(&done)));
                            }
                        }
                        let stop = Arc::clone(&stop);
                        let handlers = Arc::clone(&handlers);
                        let path = path.clone();
                        let media_url = media_url.clone();
                        // As in the muxed proxy: a failed
                        // spawn drops the connection and frees
                        // its slot instead of killing accept.
                        let cleanup_done = Arc::clone(&done);
                        let cleanup_handlers = Arc::clone(&handlers);
                        let builder = std::thread::Builder::new();
                        let spawned = builder.spawn(move || {
                            // The remembered clone in `clients`
                            // would otherwise keep the socket open
                            // past the handler, breaking the
                            // promised `Connection: close`.
                            let closer = stream.try_clone().ok();
                            handle_proxy_client(
                                stream,
                                peer.ip(),
                                device_ip,
                                &path,
                                &media_url,
                                allow_private_upstream,
                                &stop,
                            );
                            if let Some(closer) = closer {
                                let _ = closer.shutdown(std::net::Shutdown::Both);
                            }
                            done.store(true, Ordering::Relaxed);
                            handlers.fetch_sub(1, Ordering::Relaxed);
                        });
                        if spawned.is_err() {
                            cleanup_done.store(true, Ordering::Relaxed);
                            cleanup_handlers.fetch_sub(1, Ordering::Relaxed);
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    Err(_) => break,
                }
            }
        }) {
            Ok(thread) => thread,
            Err(error) => return Err(format!("cannot start the local media proxy: {error}")),
        }
    };
    Ok(MediaProxy {
        url,
        stop,
        clients,
        accept_thread: Some(accept_thread),
    })
}

/// 24 random bytes as hex, like the Electron shell's token, from
/// the OS random source via getrandom (BCryptGenRandom on Windows).
fn media_token() -> String {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).expect("OS random source unavailable");
    bytes
        .iter()
        .fold(String::with_capacity(48), |mut out, byte| {
            use std::fmt::Write as _;
            let _ = write!(out, "{byte:02x}");
            out
        })
}

/// One proxy connection: only GET/HEAD on the token path from the
/// device address, everything else is a plain 404 (the Electron
/// shell answers the same way, revealing nothing about the token).
fn handle_proxy_client(
    mut stream: TcpStream,
    peer_ip: IpAddr,
    device_ip: IpAddr,
    path: &str,
    media_url: &str,
    allow_private_upstream: bool,
    stop: &AtomicBool,
) {
    let _ = stream.set_read_timeout(Some(CONNECT_TIMEOUT));
    let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
    let Some((method, request_path, range)) = read_proxy_request(&stream) else {
        return;
    };
    if normalize_ip(peer_ip) != normalize_ip(device_ip)
        || request_path != path
        || (method != "GET" && method != "HEAD")
    {
        write_status(&mut stream, 404);
        return;
    }
    let range = match range.as_deref().map(parse_range) {
        None => None,
        Some(Some(range)) => Some(range),
        Some(None) => {
            let _ = stream.write_all(
                b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */*\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
            return;
        }
    };
    match fetch_upstream(
        media_url,
        &method,
        range.as_deref(),
        allow_private_upstream,
        stop,
    ) {
        Ok(mut upstream) => {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            // Coded bytes relayed as the media would play as
            // corruption on the receiver; refuse like any
            // other upstream failure.
            if unsupported_body_encoding(&upstream).is_some() {
                write_status(&mut stream, 502);
                return;
            }
            let head = proxy_response_head(upstream.status, &upstream.headers, &method);
            if stream.write_all(head.as_bytes()).is_err() || method == "HEAD" {
                return;
            }
            let mut buffer = [0u8; 64 * 1024];
            loop {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                match upstream.body.read(&mut buffer) {
                    Ok(0) | Err(_) => return,
                    Ok(read) => {
                        if stream.write_all(&buffer[..read]).is_err() {
                            return;
                        }
                    }
                }
            }
        }
        Err(_) => write_status(&mut stream, 502),
    }
}

fn normalize_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map(IpAddr::V4)
            .unwrap_or(IpAddr::V6(v6)),
        v4 => v4,
    }
}

/// Reads one line (through `\n`) into `line`, refusing to buffer
/// more than `max` bytes: `read_line` alone would grow without
/// bound on a peer that never sends a newline. With a `deadline`,
/// a peer trickling bytes to hold the connection open is cut off
/// too (the socket read timeout bounds each wait in between).
/// Returns the byte count, 0 at EOF before any byte.
fn read_line_bounded(
    reader: &mut (impl BufRead + ?Sized),
    line: &mut String,
    max: usize,
    deadline: Option<Instant>,
) -> std::io::Result<usize> {
    line.clear();
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "line read timed out",
            ));
        }
        let available = reader.fill_buf()?;
        if available.is_empty() {
            break;
        }
        let take = available
            .iter()
            .position(|byte| *byte == b'\n')
            .map(|index| index + 1)
            .unwrap_or(available.len());
        if bytes.len() + take > max {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "line is too long",
            ));
        }
        bytes.extend_from_slice(&available[..take]);
        let done = bytes.ends_with(b"\n");
        reader.consume(take);
        if done {
            break;
        }
    }
    let read = bytes.len();
    *line = String::from_utf8(bytes)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "line is not UTF-8"))?;
    Ok(read)
}

/// Reads one request head; returns method, path, and the raw Range
/// header. Anything malformed or oversized is `None` (close). The
/// whole head must arrive within `CONNECT_TIMEOUT`.
fn read_proxy_request(stream: &TcpStream) -> Option<(String, String, Option<String>)> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let deadline = Instant::now() + CONNECT_TIMEOUT;
    let mut total = 0usize;
    let mut line = String::new();
    let mut read_line = |reader: &mut BufReader<TcpStream>, line: &mut String| {
        let read = read_line_bounded(
            reader,
            line,
            MAX_HEADER_BYTES - total.min(MAX_HEADER_BYTES),
            Some(deadline),
        )
        .ok()?;
        total += read;
        (read > 0 && total <= MAX_HEADER_BYTES).then_some(())
    };
    read_line(&mut reader, &mut line)?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    if !matches!(method.as_str(), "GET" | "HEAD") || !parts.next()?.starts_with("HTTP/") {
        // Still drain the head so the 404 is not lost to a reset.
        while read_line(&mut reader, &mut line).is_some() && line != "\r\n" && line != "\n" {}
        return Some((method, String::new(), None));
    }
    let mut range = None;
    loop {
        read_line(&mut reader, &mut line)?;
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("range") {
                range = Some(value.trim().to_string());
            }
        }
    }
    Some((method, path, range))
}

/// A single `bytes=` range, normalized; multi-range and malformed
/// values are rejected instead of forwarded.
fn parse_range(value: &str) -> Option<String> {
    let spec = value.trim().strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start, end) = spec.split_once('-')?;
    let valid = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    match (valid(start), valid(end)) {
        (true, true) if start.parse::<u64>().ok()? <= end.parse::<u64>().ok()? => {}
        (true, false) if end.is_empty() => {}
        (false, true) if start.is_empty() => {}
        _ => return None,
    }
    Some(format!("bytes={start}-{end}"))
}

/// Fetches the media URL for the proxy, following at most five
/// redirects with the same validation as the first hop. Unless
/// `allow_private_upstream` (loopback tests), an upstream host that
/// is or resolves to a non-public address is refused, like the
/// Electron shell. The addresses are resolved once per hop and the
/// connect is pinned to them, so a DNS answer that changes between
/// the check and the connect (rebinding) cannot redirect the fetch
/// to a private address; the `Host` header and TLS name still use
/// the URL's host.
fn fetch_upstream(
    media_url: &str,
    method: &str,
    range: Option<&str>,
    allow_private_upstream: bool,
    stop: &AtomicBool,
) -> Result<HttpResponse, String> {
    let mut current = parse_http_url(media_url)?;
    for _ in 0..=MAX_REDIRECTS {
        if stop.load(Ordering::Relaxed) {
            return Err("casting stopped".to_string());
        }
        let addresses = resolve_upstream(&current, allow_private_upstream)?;
        let mut headers = Vec::new();
        if let Some(range) = range {
            headers.push(("Range", range));
        }
        push_youtube_media_headers(&current, &mut headers);
        let response = if current.is_https() {
            open_https(&current, method, &headers, Some(addresses))?
        } else {
            open_http(&current, method, &headers, None, Some(&addresses))?
        };
        if is_redirect(response.status) {
            let location = response
                .header("location")
                .ok_or_else(|| format!("HTTP {} without a Location header", response.status))?;
            current = parse_http_url(&resolve_url(&current, location)?)?;
            continue;
        }
        return Ok(response);
    }
    Err(format!("too many redirects (more than {MAX_REDIRECTS})"))
}

/// The headers the Electron shell adds per hop for YouTube media
/// (`castIpc.js`): googlevideo playback URLs are served for a
/// youtube.com referrer, so the relay must name one or the cast
/// gets refused upstream. Scoped to the exact host suffix and
/// path, so a redirect elsewhere never carries them.
fn push_youtube_media_headers<'a>(url: &ParsedUrl, headers: &mut Vec<(&'a str, &'a str)>) {
    let path = url.path_query.split('?').next().unwrap_or("");
    if url.host.to_ascii_lowercase().ends_with(".googlevideo.com") && path == "/videoplayback" {
        headers.push(("Referer", "https://www.youtube.com/"));
        headers.push(("Origin", "https://www.youtube.com"));
    }
}

/// Resolves the upstream host once, refusing non-public addresses
/// unless `allow_private_upstream`. At most 16 addresses are kept
/// (the ureq resolver's cap), but every resolved address is
/// checked, so a host answering with a mix is refused outright.
fn resolve_upstream(
    url: &ParsedUrl,
    allow_private_upstream: bool,
) -> Result<Vec<SocketAddr>, String> {
    let addresses: Vec<SocketAddr> = match url.host.parse::<IpAddr>() {
        Ok(ip) => vec![SocketAddr::new(ip, url.port)],
        Err(_) => (url.host.as_str(), url.port)
            .to_socket_addrs()
            .map_err(|e| format!("cannot resolve {}: {e}", url.host))?
            .collect(),
    };
    if addresses.is_empty()
        || (!allow_private_upstream && addresses.iter().any(|a| is_non_public(a.ip())))
    {
        return Err("media address is not allowed".to_string());
    }
    Ok(addresses.into_iter().take(16).collect())
}

fn is_non_public(ip: IpAddr) -> bool {
    match normalize_ip(ip) {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_documentation()
                // 0.0.0.0/8 ("this host"): connecting to 0.x.y.z
                // reaches loopback on Linux, not just 0.0.0.0.
                || v4.octets()[0] == 0
                // CGNAT 100.64.0.0/10.
                || (v4.octets()[0] == 100 && (64..128).contains(&v4.octets()[1]))
                // Benchmarking 198.18.0.0/15 and reserved 240.0.0.0/4.
                || (v4.octets()[0] == 198 && (18..20).contains(&v4.octets()[1]))
                || v4.octets()[0] >= 240
                // IETF special 192.0.0.0/24 (incl. the NAT64/DNS64
                // discovery addresses) and the deprecated 6to4
                // relay anycast 192.88.99.0/24.
                || (v4.octets()[0] == 192 && v4.octets()[1] == 0 && v4.octets()[2] == 0)
                || v4.octets()[..3] == [192, 88, 99]
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            // Transition addresses embed an IPv4 that decides
            // where the packet really goes: NAT64 well-known
            // 64:ff9b::/96, 6to4 2002::/16, and IPv4-translated
            // ::ffff:0:0/96. A public embedded address stays
            // allowed (DNS64 synthesizes NAT64 for public hosts
            // on IPv6-only networks); a private one is refused
            // like the plain IPv4.
            let embedded = if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                Some((s[6], s[7]))
            } else if s[0] == 0x2002 {
                Some((s[1], s[2]))
            } else if s[..6] == [0, 0, 0, 0, 0xffff, 0] {
                Some((s[6], s[7]))
            } else {
                None
            };
            if let Some((hi, lo)) = embedded {
                let v4 =
                    std::net::Ipv4Addr::new((hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8);
                return is_non_public(IpAddr::V4(v4));
            }
            v6.is_loopback()
                || v6.is_multicast()
                || v6.is_unspecified()
                // Unique-local fc00::/7, link-local fe80::/10, and
                // the deprecated site-local fec0::/10.
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || (s[0] & 0xffc0) == 0xfec0
                // Documentation 2001:db8::/32 and 3fff::/20,
                // discard 100::/64, SRv6 SIDs 5f00::/16.
                || (s[0] == 0x2001 && s[1] == 0x0db8)
                || (s[0] == 0x3fff && s[1] >> 12 == 0)
                || s[0] == 0x5f00
                || (s[0] == 0x0100 && s[1] == 0 && s[2] == 0 && s[3] == 0)
                // Local-use NAT64 64:ff9b:1::/48 (the embedded
                // IPv4 is not at a fixed offset), Teredo
                // 2001::/32, and IPv4-compatible ::/96: no
                // legitimate media host resolves to these.
                || s[..3] == [0x64, 0xff9b, 1]
                || (s[0] == 0x2001 && s[1] == 0)
                || s[..6] == [0; 6]
        }
    }
}

/// The response head sent to the device: upstream status and the
/// headers a player needs, nothing else forwarded. Values that do
/// not parse as what they claim are dropped rather than relayed,
/// and a chunked upstream body is dechunked here, so its
/// `Content-Length` (if any) no longer describes what is sent and
/// is dropped for GET (HEAD keeps it: it describes the body a GET
/// would have returned).
fn proxy_response_head(status: u16, headers: &HashMap<String, String>, method: &str) -> String {
    let reason = match status {
        200 => "OK",
        206 => "Partial Content",
        404 => "Not Found",
        416 => "Range Not Satisfiable",
        500..=599 => "Upstream Error",
        _ => "Status",
    };
    let mut head = format!("HTTP/1.1 {status} {reason}\r\n");
    let clean = |value: &str| !value.chars().any(|c| c.is_control());
    let mut push = |name: &str, value: &str| {
        if clean(value) {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
    };
    push(
        "Content-Type",
        headers
            .get("content-type")
            .map(String::as_str)
            .unwrap_or("video/mp4"),
    );
    let chunked = headers
        .get("transfer-encoding")
        .is_some_and(|v| transfer_encoding_chunked(v));
    if let Some(value) = headers.get("content-length") {
        if value.trim().parse::<u64>().is_ok() && !(chunked && method != "HEAD") {
            push("Content-Length", value.trim());
        }
    }
    if let Some(value) = headers.get("content-range") {
        if value.trim_start().starts_with("bytes ") {
            push("Content-Range", value);
        }
    }
    if let Some(value) = headers.get("content-encoding") {
        push("Content-Encoding", value);
    }
    push(
        "Accept-Ranges",
        headers
            .get("accept-ranges")
            .map(String::as_str)
            .unwrap_or("bytes"),
    );
    head.push_str("transferMode.dlna.org: Streaming\r\nConnection: close\r\n\r\n");
    head
}

fn write_status(stream: &mut TcpStream, status: u16) {
    let reason = if status == 404 {
        "Not Found"
    } else {
        "Bad Gateway"
    };
    let _ = stream.write_all(
        format!("HTTP/1.1 {status} {reason}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .as_bytes(),
    );
}

struct HttpResponse {
    status: u16,
    headers: HashMap<String, String>,
    body: Box<dyn Read + Send>,
    /// Clone of the plain-HTTP socket, so a caller with an
    /// overall budget can shrink the read timeout as the
    /// budget runs down. `None` for HTTPS (ureq owns it).
    socket: Option<TcpStream>,
}

impl HttpResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    fn content_length(&self) -> Option<u64> {
        self.header("content-length")?.trim().parse().ok()
    }
}

/// `pinned`, when given, is the already-validated address list to
/// connect to instead of resolving `url.host` again. Header names
/// and values are validated before anything is sent: a value
/// carrying CR/LF (a DLNA device can smuggle both into its service
/// type through XML entities, and it lands in the SOAPACTION
/// header) must never reach the wire as extra headers.
fn open_http(
    url: &ParsedUrl,
    method: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    pinned: Option<&[SocketAddr]>,
) -> Result<HttpResponse, String> {
    open_http_deadline(url, method, headers, body, pinned, None)
}

/// `open_http` bounded by an overall `deadline` when given:
/// each connect attempt, the socket timeouts, and the
/// response-head budget all shrink to what is left of it, so
/// no phase can stretch the exchange past the deadline by
/// more than the one socket wait already in flight.
fn open_http_deadline(
    url: &ParsedUrl,
    method: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    pinned: Option<&[SocketAddr]>,
    deadline: Option<Instant>,
) -> Result<HttpResponse, String> {
    let remaining = |cap: Duration| -> Result<Duration, String> {
        match deadline {
            None => Ok(cap),
            Some(deadline) => deadline
                .checked_duration_since(Instant::now())
                .filter(|left| !left.is_zero())
                .map(|left| left.min(cap))
                .ok_or_else(|| "device response timed out".to_string()),
        }
    };
    let token = |text: &str| {
        !text.is_empty()
            && text.bytes().all(|b| {
                b.is_ascii_alphanumeric()
                    || matches!(
                        b,
                        b'!' | b'#'
                            | b'$'
                            | b'%'
                            | b'&'
                            | b'\''
                            | b'*'
                            | b'+'
                            | b'-'
                            | b'.'
                            | b'^'
                            | b'_'
                            | b'`'
                            | b'|'
                            | b'~'
                    )
            })
    };
    if !token(method)
        || headers
            .iter()
            .any(|(name, value)| !token(name) || value.chars().any(|c| c.is_control() && c != '\t'))
    {
        return Err("invalid request header".to_string());
    }
    let resolved;
    let addresses: &[SocketAddr] = match pinned {
        Some(addresses) => addresses,
        None => {
            resolved = (url.host.as_str(), url.port)
                .to_socket_addrs()
                .map_err(|e| format!("cannot resolve {}: {e}", url.host))?
                .collect::<Vec<_>>();
            &resolved
        }
    };
    if addresses.is_empty() {
        return Err(format!("cannot resolve {}", url.host));
    }
    let mut last_error = String::new();
    let mut stream = None;
    for address in addresses {
        match TcpStream::connect_timeout(address, remaining(CONNECT_TIMEOUT)?) {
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
        .set_read_timeout(Some(remaining(READ_TIMEOUT)?))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(remaining(CONNECT_TIMEOUT)?))
        .map_err(|e| e.to_string())?;
    // Identity encoding, like the HTTPS client: a gzipped body
    // saved or relayed as-is would corrupt the media file.
    let mut request = format!(
        "{method} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: OpenTubeX\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n",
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

    let socket = stream.try_clone().ok();
    let mut reader = BufReader::new(stream);
    // The whole head within READ_TIMEOUT: the per-read socket
    // timeout alone lets a peer trickle one byte at a time and
    // hold a download or proxy handler open indefinitely.
    let head_deadline = match deadline {
        Some(deadline) => deadline.min(Instant::now() + READ_TIMEOUT),
        None => Instant::now() + READ_TIMEOUT,
    };
    let (status, response_headers) = read_headers(&mut reader, head_deadline)?;
    let chunked = response_headers
        .get("transfer-encoding")
        .is_some_and(|v| transfer_encoding_chunked(v));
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
        socket,
    })
}

/// A ureq resolver that only ever returns the addresses the caller
/// already validated, so the TLS connect cannot be rebound to a
/// different (private) address than the one that was checked. The
/// URI host still drives SNI and certificate verification.
#[derive(Debug)]
struct PinnedResolver(Vec<SocketAddr>);

impl ureq::unversioned::resolver::Resolver for PinnedResolver {
    fn resolve(
        &self,
        _uri: &ureq::http::Uri,
        _config: &ureq::config::Config,
        _timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let mut result = self.empty();
        for address in self.0.iter().take(16) {
            result.push(*address);
        }
        if result.is_empty() {
            Err(ureq::Error::HostNotFound)
        } else {
            Ok(result)
        }
    }
}

/// One HTTPS request via ureq/rustls, shaped like `open_http` so the
/// download and proxy loops cannot tell the schemes apart. Redirects
/// and error statuses come back as responses (the loop owns both),
/// no proxy is read from the environment (like the plain client),
/// and identity encoding keeps the content length exact. `pinned`
/// pins the connect to already-validated addresses, like
/// `open_http`.
fn open_https(
    url: &ParsedUrl,
    method: &str,
    headers: &[(&str, &str)],
    pinned: Option<Vec<SocketAddr>>,
) -> Result<HttpResponse, String> {
    let config = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .timeout_resolve(Some(CONNECT_TIMEOUT))
        .timeout_connect(Some(CONNECT_TIMEOUT))
        // Total budgets, not just per-read: a trickled request or
        // response head must end like the plain client's does.
        // No body budget: a large download may legitimately take
        // longer than READ_TIMEOUT in total.
        .timeout_send_request(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(READ_TIMEOUT))
        .timeout_per_read(Some(READ_TIMEOUT))
        .build();
    let agent = match pinned {
        Some(addresses) => ureq::Agent::with_parts(
            config,
            ureq::unversioned::transport::DefaultConnector::default(),
            PinnedResolver(addresses),
        ),
        None => ureq::Agent::new_with_config(config),
    };
    let mut request = match method {
        "HEAD" => agent.head(url.render()),
        _ => agent.get(url.render()),
    }
    .header("User-Agent", "OpenTubeX")
    .header("Accept", "*/*")
    .header("Accept-Encoding", "identity");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = request.call().map_err(|error| match error {
        // BadUri echoes the URL, which can carry a signed query.
        ureq::Error::BadUri(_) => "invalid URL".to_string(),
        ureq::Error::Timeout(_) => "request timed out".to_string(),
        other => format!("cannot fetch: {other}"),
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
        socket: None,
    })
}

fn read_headers(
    reader: &mut impl BufRead,
    deadline: Instant,
) -> Result<(u16, HashMap<String, String>), String> {
    let mut total = 0usize;
    let mut line = String::new();
    let read_line = |reader: &mut dyn BufRead, line: &mut String, total: &mut usize| {
        let read = read_line_bounded(
            reader,
            line,
            MAX_HEADER_BYTES - (*total).min(MAX_HEADER_BYTES),
            Some(deadline),
        )
        .map_err(|e| format!("cannot read response: {e}"))?;
        *total += read;
        if *total > MAX_HEADER_BYTES {
            return Err("response headers are too large".to_string());
        }
        Ok(read)
    };
    // Interim 1xx heads (100 Continue, 103 Early Hints) precede
    // the real response; treating one as final would fail a
    // download or relay an empty head to the receiver. 101 is
    // a protocol switch this client never asked for, so it
    // stays final and the caller rejects it. Every head
    // counts against the same byte cap and deadline.
    loop {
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
        if !(100..200).contains(&status) || status == 101 {
            return Ok((status, headers));
        }
    }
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
        // One deadline for the size line and any trailers, so a
        // trickling peer cannot stretch them past READ_TIMEOUT.
        let deadline = Instant::now() + READ_TIMEOUT;
        if read_line_bounded(&mut self.inner, &mut line, MAX_HEADER_BYTES, Some(deadline))? == 0 {
            return Err(truncated());
        }
        let size = line.trim().split(';').next().unwrap_or("");
        self.remaining = u64::from_str_radix(size, 16).map_err(|_| truncated())?;
        if self.remaining == 0 {
            // Trailers end at the first empty line; cap their total
            // so a peer cannot stream them forever.
            let mut trailer_bytes = 0usize;
            loop {
                let read = read_line_bounded(
                    &mut self.inner,
                    &mut line,
                    MAX_HEADER_BYTES - trailer_bytes.min(MAX_HEADER_BYTES),
                    Some(deadline),
                )?;
                trailer_bytes += read;
                if read == 0 || line == "\r\n" || line == "\n" {
                    break;
                }
                if trailer_bytes > MAX_HEADER_BYTES {
                    return Err(truncated());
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
/// shell only ever talks to the device that answered. The sender
/// itself must be a private or link-local LAN address, like the
/// Google Cast/FCast sanitize in `cast_discovery`: the discovery
/// socket is bound to all interfaces, so a spoofed reply from a
/// loopback or public source would otherwise aim the description
/// fetch (and later the SOAP control POST and media-proxy
/// allowlist) at a local service or internet host at the port the
/// reply named.
pub fn parse_ssdp_location(message: &str, sender_ip: &str) -> Option<String> {
    let sender: Ipv4Addr = sender_ip.parse().ok()?;
    if !(sender.is_private() || sender.is_link_local()) {
        return None;
    }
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
        // The service type lands in the SOAPACTION header and the
        // SOAP envelope, so it must be a plain URN: XML entities in
        // the description could otherwise decode to CR/LF or a
        // quote and inject headers or markup.
        (service_type.starts_with("urn:schemas-upnp-org:service:AVTransport:")
            && service_type
                .bytes()
                .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'<' | b'>' | b'&'))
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

/// Fetches the descriptions for `(location, sender_ip)` pairs in
/// parallel, one thread per location under a three-second
/// whole-exchange budget each: sequentially, locations that
/// accept and then trickle (or never answer) would hold
/// discovery for the generic read timeout apiece. A location
/// whose fetch fails or does not parse as a renderer is
/// dropped, as before; a thread that cannot be spawned at all
/// is an error naming the failure, not a panic the caller
/// surfaces as an opaque join error. Threads already started
/// are joined before that error returns, so no fetch outlives
/// the discovery round.
pub fn fetch_dlna_devices(locations: &[(String, String)]) -> Result<Vec<DlnaDevice>, String> {
    fetch_dlna_devices_with(
        locations,
        |location, sender_ip| {
            let (status, body) =
                http_request_timeout("GET", location, &[], None, 256_000, Duration::from_secs(3))
                    .ok()?;
            if !(200..300).contains(&status) {
                return None;
            }
            let description = String::from_utf8_lossy(&body);
            parse_dlna_device(&description, location, sender_ip)
        },
        |job| std::thread::Builder::new().spawn(job),
    )
}

fn fetch_dlna_devices_with(
    locations: &[(String, String)],
    fetch: impl Fn(&str, &str) -> Option<DlnaDevice> + Send + Sync + 'static,
    mut spawn: impl FnMut(
        Box<dyn FnOnce() -> Option<DlnaDevice> + Send>,
    ) -> std::io::Result<std::thread::JoinHandle<Option<DlnaDevice>>>,
) -> Result<Vec<DlnaDevice>, String> {
    let fetch = Arc::new(fetch);
    let mut fetches = Vec::with_capacity(locations.len());
    let mut spawn_error = None;
    for (location, sender_ip) in locations {
        let fetch = Arc::clone(&fetch);
        let location = location.clone();
        let sender_ip = sender_ip.clone();
        // `Builder::spawn` reports a failed thread creation
        // where `thread::scope`'s spawn panics on it. Stop
        // spawning more once creation fails; the threads
        // already running are joined below either way.
        match spawn(Box::new(move || fetch(&location, &sender_ip))) {
            Ok(fetch) => fetches.push(fetch),
            Err(error) => {
                spawn_error = Some(error);
                break;
            }
        }
    }
    let mut devices = Vec::new();
    for fetch in fetches {
        if let Ok(Some(device)) = fetch.join() {
            devices.push(device);
        }
    }
    match spawn_error {
        Some(error) => Err(format!(
            "cannot start a DLNA discovery fetch thread: {error}"
        )),
        None => Ok(devices),
    }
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
    let arguments: String = fields.iter().fold(String::new(), |mut out, (name, value)| {
        use std::fmt::Write as _;
        let _ = write!(out, "<{name}>{}</{name}>", escape_xml(value));
        out
    });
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
        .map(decode_xml_text)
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
        // A real entity is short (`&quot;`, `&#x10FFFF;`, even
        // with leading zeros), so only look for the `;` in a
        // bounded window: work per `&` stays bounded however
        // the description is shaped, and no `;` within the
        // bound means this `&` is literal text.
        let Some(end) = rest.as_bytes()[index..]
            .iter()
            .take(33)
            .position(|byte| *byte == b';')
        else {
            out.push('&');
            rest = &rest[index + 1..];
            continue;
        };
        let entity = &rest[index + 1..index + end];
        if entity.is_empty()
            || !entity
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'#')
        {
            // Not entity-shaped (a bare `&` in text, with some
            // later `;`): literal, and the later entity still
            // gets its own decode.
            out.push('&');
            rest = &rest[index + 1..];
            continue;
        }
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

// ---------------------------------------------------------------------
// Chromecast (Google Cast) and FCast.
//
// Discovery mirrors the Electron shell's Go helper
// (`_scripts/go/cast-sender/main.go`): DNS-SD over mDNS (RFC 6762 /
// 6763) for `_googlecast._tcp` and `_fcast._tcp`, IPv4 only because
// the media relay listens on the IPv4 interface that reaches the
// receiver. The helper browses through zeroconf; here the DNS wire
// format is parsed directly, so no new crate is needed. Queries set
// the QU bit, asking for a unicast reply to the ephemeral socket:
// receivers that only answer by multicast to port 5353 will not be
// seen, which is the one discovery gap against the helper.
//
// FCast is plain TCP with the framing already ported to
// `opentubex_core::fcast`; this file adds the socket and JSON layer
// of `src/main/fcast.js`.
//
// CASTv2 framing and the `CastMessage` protobuf are hand-rolled
// below (field numbers from the cast_channel protocol the helper
// uses). The live Chromecast transport is rustls to the device's
// self-signed TLS certificate plus the device-authentication
// challenge exchange, mirroring the helper: TLS itself cannot
// authenticate the device, so `ChromecastConnection::connect`
// captures the peer certificate and refuses to hand back a session
// until the challenge response verifies against it: the device
// certificate chains to one of the two pinned Cast roots in
// `_scripts/go/cast-sender/cast_roots.pem` (the same file the Go
// helper embeds), audio-only certificates are refused, and the
// RSA signature covers the nonce plus the peer certificate DER,
// mirroring `_scripts/go/cast-sender/auth.go`. There is no
// caller-supplied authenticator to weaken that gate. The
// transport is proven only against a local rustls server in the
// unit tests, not against physical Chromecast hardware.

/// Which receiver protocol a discovered device speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CastKind {
    Chromecast,
    Fcast,
}

impl CastKind {
    /// The DNS-SD service type browsed for this kind.
    pub fn service(self) -> &'static str {
        match self {
            Self::Chromecast => "_googlecast._tcp",
            Self::Fcast => "_fcast._tcp",
        }
    }
}

/// One discovered receiver, the shape the Go helper prints and
/// `discoverCastDevices` validates (id and name at most 256
/// characters, IPv4 address, usable port), plus the Chromecast
/// model from the TXT `md` field when the device sends one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastDevice {
    pub kind: CastKind,
    pub id: String,
    pub name: String,
    pub address: Ipv4Addr,
    pub port: u16,
    pub model: Option<String>,
}

/// Most receivers one browse collects. The picker boundary in
/// `cast_discovery` scans at most this many answers and keeps
/// 64, but that cleaning runs only after the browse ends:
/// without a cap here, a LAN flood of unique ids grows the
/// collected list (and the per-answer duplicate scan) for the
/// whole browse window before the boundary ever sees it.
const MAX_DISCOVERED_DEVICES: usize = 512;
/// Most receivers remembered and listed per protocol, the same
/// cap the picker boundary applies, so a caller registering a
/// round directly cannot remember or list an unbounded flood
/// either.
const MAX_REGISTERED_DEVICES: usize = 64;
const MDNS_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const MDNS_PORT: u16 = 5353;
const DNS_TYPE_A: u16 = 1;
const DNS_TYPE_PTR: u16 = 12;
const DNS_TYPE_TXT: u16 = 16;
const DNS_TYPE_SRV: u16 = 33;

/// One mDNS PTR query for a cast service, with the QU bit set so the
/// answer comes back unicast to the querying socket.
pub fn mdns_query(kind: CastKind) -> Vec<u8> {
    let mut packet = Vec::with_capacity(64);
    packet.extend_from_slice(&[0, 0]); // id: mDNS queries use 0
    packet.extend_from_slice(&[0, 0]); // flags: standard query
    packet.extend_from_slice(&1u16.to_be_bytes()); // one question
    packet.extend_from_slice(&[0; 6]); // no answers/authorities/additionals
    for label in kind.service().split('.').chain(["local"]) {
        packet.push(label.len() as u8);
        packet.extend_from_slice(label.as_bytes());
    }
    packet.push(0);
    packet.extend_from_slice(&DNS_TYPE_PTR.to_be_bytes());
    // Class IN with the unicast-response (QU) bit.
    packet.extend_from_slice(&0x8001u16.to_be_bytes());
    packet
}

/// Browses one cast service for `timeout`, mirroring the helper's
/// three-second browse: send the PTR query, collect unicast replies,
/// keep the first device per id, sort by name as the sessions do.
pub fn discover_cast_devices(kind: CastKind, timeout: Duration) -> Result<Vec<CastDevice>, String> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .map_err(|e| format!("cannot open mDNS socket: {e}"))?;
    socket
        .send_to(&mdns_query(kind), (MDNS_GROUP, MDNS_PORT))
        .map_err(|e| format!("cannot send mDNS query: {e}"))?;
    let deadline = Instant::now() + timeout;
    let mut devices: Vec<CastDevice> = Vec::new();
    let mut buffer = [0u8; 9000];
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        if socket.set_read_timeout(Some(remaining)).is_err() {
            break;
        }
        match socket.recv_from(&mut buffer) {
            Ok((len, SocketAddr::V4(sender))) => {
                collect_discovered(
                    &mut devices,
                    kind,
                    parse_mdns_response(&buffer[..len], *sender.ip()),
                );
            }
            Ok(_) => {}
            // A timeout ends the browse; other errors end it too,
            // with whatever answered, as a browse that found nothing
            // is a normal outcome on a LAN without receivers.
            Err(_) => break,
        }
    }
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(devices)
}

/// Adds one packet's receivers to the browse collection: this
/// protocol only, first answer per id, and never past
/// [`MAX_DISCOVERED_DEVICES`], so a flood costs bounded memory
/// and bounded duplicate scanning however long it runs.
fn collect_discovered(
    devices: &mut Vec<CastDevice>,
    kind: CastKind,
    found: impl IntoIterator<Item = CastDevice>,
) {
    for device in found {
        if devices.len() >= MAX_DISCOVERED_DEVICES {
            return;
        }
        if device.kind == kind && !devices.iter().any(|known| known.id == device.id) {
            devices.push(device);
        }
    }
}

/// Reads one DNS name at `offset`: length-prefixed labels, with
/// compression pointers followed (bounded, so a pointer loop ends
/// instead of spinning). Returns the labels and the offset just past
/// the name in the original stream.
fn read_dns_name(packet: &[u8], mut offset: usize) -> Option<(Vec<Vec<u8>>, usize)> {
    let mut labels = Vec::new();
    let mut next = None;
    for _ in 0..128 {
        let len = *packet.get(offset)? as usize;
        if len == 0 {
            return Some((labels, next.unwrap_or(offset + 1)));
        }
        if len & 0xC0 == 0xC0 {
            let target = ((len & 0x3F) << 8) | *packet.get(offset + 1)? as usize;
            if next.is_none() {
                next = Some(offset + 2);
            }
            offset = target;
            continue;
        }
        if len > 63 {
            return None;
        }
        let start = offset + 1;
        labels.push(packet.get(start..start + len)?.to_vec());
        offset = start + len;
    }
    None
}

fn labels_match(labels: &[Vec<u8>], expected: &[&str]) -> bool {
    labels.len() == expected.len()
        && labels
            .iter()
            .zip(expected)
            .all(|(label, want)| label.eq_ignore_ascii_case(want.as_bytes()))
}

/// The cast kind an instance name belongs to, from its
/// `<instance>._googlecast._tcp.local` shape.
fn instance_kind(labels: &[Vec<u8>]) -> Option<CastKind> {
    if labels.len() != 4 {
        return None;
    }
    for kind in [CastKind::Chromecast, CastKind::Fcast] {
        let mut parts = kind.service().split('.');
        let service = [parts.next()?, parts.next()?, "local"];
        if labels_match(&labels[1..], &service) {
            return Some(kind);
        }
    }
    None
}

#[derive(Default)]
struct CastInstance {
    kind: Option<CastKind>,
    label: Vec<u8>,
    port: Option<u16>,
    /// Raw TXT rdata, parsed by `opentubex_core::cast_mdns_txt`.
    txt: Vec<u8>,
}

/// Parses one mDNS response packet into the receivers it fully
/// describes (PTR/SRV/TXT assembled per instance; a packet carrying
/// only some records yields nothing for that instance, and the
/// querier keeps listening). The address is the packet sender, as
/// with DLNA: an A record naming a different host is not trusted to
/// redirect the shell. The sender itself must be a private or
/// link-local LAN address, like the SSDP sender in
/// `parse_ssdp_location`: the discovery socket is bound to all
/// interfaces, so a spoofed reply from a loopback or public source
/// would otherwise become a remembered receiver and aim a later
/// session connect (and the media-proxy allowlist) at a local
/// service or internet host at the SRV port the reply named.
/// Malformed packets parse to no devices.
pub fn parse_mdns_response(packet: &[u8], sender: Ipv4Addr) -> Vec<CastDevice> {
    if !(sender.is_private() || sender.is_link_local()) {
        return Vec::new();
    }
    let count = |at: usize| -> usize {
        packet
            .get(at..at + 2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]) as usize)
            .unwrap_or(0)
    };
    if packet.len() < 12 || packet[2] & 0x80 == 0 {
        return Vec::new(); // not a response
    }
    let (questions, answers) = (count(4), count(6) + count(8) + count(10));
    let mut offset = 12;
    for _ in 0..questions {
        let Some((_, next)) = read_dns_name(packet, offset) else {
            return Vec::new();
        };
        offset = next + 4;
        if offset > packet.len() {
            return Vec::new();
        }
    }
    let mut instances: HashMap<Vec<Vec<u8>>, CastInstance> = HashMap::new();
    for _ in 0..answers {
        let Some((name, next)) = read_dns_name(packet, offset) else {
            break;
        };
        let Some(head) = packet.get(next..next + 10) else {
            break;
        };
        let rtype = u16::from_be_bytes([head[0], head[1]]);
        let ttl = u32::from_be_bytes([head[4], head[5], head[6], head[7]]);
        let rdlen = u16::from_be_bytes([head[8], head[9]]) as usize;
        let rdata_at = next + 10;
        let Some(rdata) = packet.get(rdata_at..rdata_at + rdlen) else {
            break;
        };
        offset = rdata_at + rdlen;
        if ttl == 0 {
            continue; // goodbye record
        }
        match rtype {
            DNS_TYPE_PTR => {
                if let Some((instance, _)) = read_dns_name(packet, rdata_at) {
                    if let Some(kind) = instance_kind(&instance) {
                        let entry = instances.entry(instance.clone()).or_default();
                        entry.kind = Some(kind);
                        entry.label = instance[0].clone();
                    }
                }
            }
            DNS_TYPE_SRV if rdlen >= 7 => {
                if let Some(kind) = instance_kind(&name) {
                    let entry = instances.entry(name.clone()).or_default();
                    entry.kind = Some(kind);
                    entry.label = name[0].clone();
                    entry.port = Some(u16::from_be_bytes([rdata[4], rdata[5]]));
                }
            }
            DNS_TYPE_TXT => {
                if instance_kind(&name).is_some() {
                    instances.entry(name).or_default().txt = rdata.to_vec();
                }
            }
            // A records are read for completeness but never trusted
            // over the sender address (see the doc comment).
            DNS_TYPE_A => {}
            _ => {}
        }
    }
    instances
        .into_values()
        .filter_map(|instance| cast_device(instance, sender))
        .collect()
}

/// One assembled instance as a device, with the helper's rules:
/// Chromecast TXT fields and refusals come from
/// `opentubex_core::cast_mdns_txt::google_cast_txt`, FCast has no
/// TXT name and uses its instance label.
fn cast_device(instance: CastInstance, sender: Ipv4Addr) -> Option<CastDevice> {
    let kind = instance.kind?;
    let port = instance.port.filter(|port| *port > 0)?;
    let (id, name, model) = match kind {
        CastKind::Chromecast => {
            let txt = opentubex_core::cast_mdns_txt::google_cast_txt(&instance.txt)?;
            (txt.id, txt.name, txt.model)
        }
        CastKind::Fcast => {
            let name = String::from_utf8(instance.label).ok()?;
            if name.is_empty() {
                return None;
            }
            (name.clone(), name, None)
        }
    };
    if id.chars().count() > 256 || name.chars().count() > 256 {
        return None;
    }
    Some(CastDevice {
        kind,
        id,
        name,
        address: sender,
        port,
        model,
    })
}

/// A connected FCast receiver: the socket half of
/// `src/main/fcast.js`, with framing from `opentubex_core::fcast`
/// and JSON bodies as `serde_json` values. Session rules (version
/// handshake, heartbeat, playback state) stay with the caller, as
/// `fcastSession.js` owns them in the Electron shell.
pub struct FcastConnection {
    stream: TcpStream,
    reader: opentubex_core::fcast::FcastPacketReader,
    queued: std::collections::VecDeque<(u8, Option<serde_json::Value>)>,
}

impl FcastConnection {
    /// Connects with the JavaScript five-second deadline and returns
    /// the local address that reaches the receiver, which the media
    /// relay listens on. The device is checked at this boundary
    /// like the media proxy checks its allowlist: discovery only
    /// remembers private or link-local senders, but a stale or
    /// hand-built record must not aim this socket (opened before
    /// the proxy's own LAN check in a session start) at a public
    /// host, and a Chromecast record is not an FCast session.
    pub fn connect(device: &CastDevice) -> Result<(Self, IpAddr), String> {
        if device.kind != CastKind::Fcast
            || device.port == 0
            || !is_lan_receiver(IpAddr::V4(device.address))
        {
            return Err("invalid FCast address".to_string());
        }
        let target = SocketAddr::from((device.address, device.port));
        let stream = TcpStream::connect_timeout(&target, Duration::from_secs(5))
            .map_err(|_| "FCast receiver did not respond".to_string())?;
        let _ = stream.set_nodelay(true);
        let local = stream
            .local_addr()
            .map(|addr| addr.ip())
            .map_err(|e| format!("FCast receiver did not respond: {e}"))?;
        Ok((
            Self {
                stream,
                reader: opentubex_core::fcast::FcastPacketReader::new(),
                queued: std::collections::VecDeque::new(),
            },
            local,
        ))
    }

    /// Sends one packet; `body` is the JSON value `JSON.stringify`
    /// would have produced, or `None` for a bodyless opcode.
    pub fn send(&mut self, opcode: u8, body: Option<&serde_json::Value>) -> Result<(), String> {
        let encoded = body.map(|value| value.to_string());
        let packet = opentubex_core::fcast::encode_fcast_packet(
            opcode,
            encoded.as_deref().map(str::as_bytes),
        )
        .map_err(|e| e.to_string())?;
        self.stream
            .write_all(&packet)
            .map_err(|_| "FCast receiver disconnected".to_string())
    }

    /// The next packet from the receiver, waiting up to `timeout`.
    /// `Ok(None)` means the deadline passed with nothing complete;
    /// a closed or malformed stream is an error, as the JavaScript
    /// reader closing the connection is.
    pub fn recv(
        &mut self,
        timeout: Duration,
    ) -> Result<Option<(u8, Option<serde_json::Value>)>, String> {
        if let Some(packet) = self.queued.pop_front() {
            return Ok(Some(packet));
        }
        let deadline = std::time::Instant::now() + timeout;
        let mut buffer = [0u8; 8192];
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            let _ = self.stream.set_read_timeout(Some(remaining));
            match self.stream.read(&mut buffer) {
                Ok(0) => return Err("FCast receiver disconnected".to_string()),
                Ok(len) => {
                    let packets = self
                        .reader
                        .push(&buffer[..len])
                        .map_err(|e| e.to_string())?;
                    for (opcode, body) in packets {
                        let value = match body {
                            None => None,
                            Some(bytes) => Some(
                                serde_json::from_slice(&bytes)
                                    .map_err(|_| "FCast receiver disconnected".to_string())?,
                            ),
                        };
                        self.queued.push_back((opcode, value));
                    }
                    if let Some(packet) = self.queued.pop_front() {
                        return Ok(Some(packet));
                    }
                    // Partial packet: keep reading until the deadline.
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    return Ok(None);
                }
                Err(_) => return Err("FCast receiver disconnected".to_string()),
            }
        }
    }
}

/// One CASTv2 `CastMessage`, the fields the helper sets and reads.
/// Payloads are JSON text in practice; binary payloads (device
/// authentication) round-trip as bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastMessage {
    pub source_id: String,
    pub destination_id: String,
    pub namespace: String,
    /// `payload_utf8` for a STRING payload, `None` for BINARY.
    pub payload_utf8: Option<String>,
    /// `payload_binary` for a BINARY payload, `None` for STRING.
    pub payload_binary: Option<Vec<u8>>,
}

pub const CAST_NAMESPACE_CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
pub const CAST_NAMESPACE_HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
pub const CAST_NAMESPACE_RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
pub const CAST_NAMESPACE_MEDIA: &str = "urn:x-cast:com.google.cast.media";

/// The helper's frame bound: zero or over 1 MiB is invalid.
const MAX_CAST_FRAME: usize = 1024 * 1024;

fn push_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn push_len_field(out: &mut Vec<u8>, field: u64, bytes: &[u8]) {
    push_varint(out, (field << 3) | 2);
    push_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

impl CastMessage {
    /// The protobuf body, protocol version CASTV2_1_0 (0), as the
    /// helper marshals it.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        push_varint(&mut out, 1 << 3); // field 1, varint
        push_varint(&mut out, 0);
        push_len_field(&mut out, 2, self.source_id.as_bytes());
        push_len_field(&mut out, 3, self.destination_id.as_bytes());
        push_len_field(&mut out, 4, self.namespace.as_bytes());
        push_varint(&mut out, 5 << 3); // field 5, payload type
        push_varint(&mut out, u64::from(self.payload_binary.is_some()));
        if let Some(text) = &self.payload_utf8 {
            push_len_field(&mut out, 6, text.as_bytes());
        }
        if let Some(bytes) = &self.payload_binary {
            push_len_field(&mut out, 7, bytes);
        }
        out
    }

    /// The framed message: a big-endian length, then the protobuf.
    pub fn encode_frame(&self) -> Vec<u8> {
        let body = self.encode();
        let mut frame = Vec::with_capacity(body.len() + 4);
        frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
        frame.extend_from_slice(&body);
        frame
    }

    /// Parses a protobuf body, skipping fields this sender does not
    /// use. Malformed input is `None`, never a panic.
    pub fn decode(body: &[u8]) -> Option<Self> {
        let mut message = CastMessage {
            source_id: String::new(),
            destination_id: String::new(),
            namespace: String::new(),
            payload_utf8: None,
            payload_binary: None,
        };
        let mut at = 0;
        let read_varint = |at: &mut usize| -> Option<u64> {
            let mut value: u64 = 0;
            for shift in (0..64).step_by(7) {
                let byte = *body.get(*at)?;
                *at += 1;
                value |= u64::from(byte & 0x7F) << shift;
                if byte & 0x80 == 0 {
                    return Some(value);
                }
            }
            None
        };
        while at < body.len() {
            let tag = read_varint(&mut at)?;
            let (field, wire) = (tag >> 3, tag & 7);
            match wire {
                0 => {
                    read_varint(&mut at)?;
                }
                1 => at += 8,
                5 => at += 4,
                2 => {
                    let len = read_varint(&mut at)? as usize;
                    let bytes = body.get(at..at + len)?;
                    at += len;
                    match field {
                        2 => message.source_id = String::from_utf8(bytes.to_vec()).ok()?,
                        3 => message.destination_id = String::from_utf8(bytes.to_vec()).ok()?,
                        4 => message.namespace = String::from_utf8(bytes.to_vec()).ok()?,
                        6 => message.payload_utf8 = Some(String::from_utf8(bytes.to_vec()).ok()?),
                        7 => message.payload_binary = Some(bytes.to_vec()),
                        _ => {}
                    }
                }
                _ => return None,
            }
            if at > body.len() {
                return None;
            }
        }
        Some(message)
    }

    /// Splits one frame off the front of `stream`: `Ok(None)` needs
    /// more bytes, `Err` is the helper's invalid frame length.
    pub fn decode_frame(stream: &[u8]) -> Result<Option<(Self, usize)>, String> {
        if stream.len() < 4 {
            return Ok(None);
        }
        let len = u32::from_be_bytes([stream[0], stream[1], stream[2], stream[3]]) as usize;
        if len == 0 || len > MAX_CAST_FRAME {
            return Err("invalid Cast frame length".to_string());
        }
        if stream.len() < 4 + len {
            return Ok(None);
        }
        let message =
            Self::decode(&stream[4..4 + len]).ok_or("invalid Cast message".to_string())?;
        Ok(Some((message, 4 + len)))
    }

    /// A heartbeat PING the transport must answer with a PONG
    /// addressed back to the sender, as the helper does.
    pub fn is_heartbeat_ping(&self) -> bool {
        self.namespace == CAST_NAMESPACE_HEARTBEAT
            && self.payload_utf8.as_deref().is_some_and(|payload| {
                serde_json::from_str::<serde_json::Value>(payload)
                    .ok()
                    .is_some_and(|value| value["type"] == "PING")
            })
    }
}

pub const CAST_NAMESPACE_DEVICEAUTH: &str = "urn:x-cast:com.google.cast.tp.deviceauth";

/// One protobuf field value, enough to walk the device-auth
/// messages without a protobuf crate.
enum ProtoField<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

fn proto_fields(body: &[u8]) -> Option<Vec<(u64, ProtoField<'_>)>> {
    let mut fields = Vec::new();
    let mut at = 0;
    let read_varint = |at: &mut usize| -> Option<u64> {
        let mut value: u64 = 0;
        for shift in (0..64).step_by(7) {
            let byte = *body.get(*at)?;
            *at += 1;
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    };
    while at < body.len() {
        let tag = read_varint(&mut at)?;
        let (field, wire) = (tag >> 3, tag & 7);
        match wire {
            0 => fields.push((field, ProtoField::Varint(read_varint(&mut at)?))),
            1 => at += 8,
            5 => at += 4,
            2 => {
                let len = read_varint(&mut at)? as usize;
                let bytes = body.get(at..at.checked_add(len)?)?;
                at += len;
                fields.push((field, ProtoField::Bytes(bytes)));
            }
            _ => return None,
        }
        if at > body.len() {
            return None;
        }
    }
    Some(fields)
}

/// The receiver's device-authentication answer (OpenScreen
/// `cast_channel.proto` `AuthResponse`, as `_scripts/go/cast-sender/
/// auth.go` reads it). Parsing proves shape only; trust comes from
/// verifying `signature` and the certificate chain in
/// `verify_cast_device_auth`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastAuthResponse {
    pub signature: Vec<u8>,
    pub client_auth_certificate: Vec<u8>,
    pub intermediate_certificates: Vec<Vec<u8>>,
    pub signature_algorithm: Option<u32>,
    /// Echoed challenge nonce; older receivers omit it and sign
    /// only the TLS certificate.
    pub sender_nonce: Vec<u8>,
    pub hash_algorithm: Option<u32>,
}

impl CastAuthResponse {
    /// Parses an `AuthMessage` payload. An `error` field is the
    /// receiver declining authentication, as in the Go helper.
    pub fn parse(payload: &[u8]) -> Result<Self, String> {
        let fields = proto_fields(payload).ok_or("invalid Cast authentication reply")?;
        let mut response = None;
        for (field, value) in fields {
            match (field, value) {
                (2, ProtoField::Bytes(bytes)) => response = Some(bytes),
                (3, ProtoField::Bytes(_)) => {
                    return Err("Cast receiver did not authenticate".to_string())
                }
                _ => {}
            }
        }
        let body = response.ok_or("Cast receiver did not authenticate")?;
        let mut parsed = CastAuthResponse {
            signature: Vec::new(),
            client_auth_certificate: Vec::new(),
            intermediate_certificates: Vec::new(),
            signature_algorithm: None,
            sender_nonce: Vec::new(),
            hash_algorithm: None,
        };
        for (field, value) in proto_fields(body).ok_or("invalid Cast authentication reply")? {
            match (field, value) {
                (1, ProtoField::Bytes(bytes)) => parsed.signature = bytes.to_vec(),
                (2, ProtoField::Bytes(bytes)) => parsed.client_auth_certificate = bytes.to_vec(),
                (3, ProtoField::Bytes(bytes)) => {
                    parsed.intermediate_certificates.push(bytes.to_vec())
                }
                (4, ProtoField::Varint(value)) => parsed.signature_algorithm = Some(value as u32),
                (5, ProtoField::Bytes(bytes)) => parsed.sender_nonce = bytes.to_vec(),
                (6, ProtoField::Varint(value)) => parsed.hash_algorithm = Some(value as u32),
                _ => {}
            }
        }
        Ok(parsed)
    }
}

/// The structural checks `verifyReceiver` makes before the
/// cryptographic ones: a returned nonce must match the fresh
/// challenge, and only the known signature/hash algorithms pass.
fn validate_auth_response(response: &CastAuthResponse, nonce: &[u8]) -> Result<(), String> {
    if response.signature.is_empty() || response.client_auth_certificate.is_empty() {
        return Err("invalid Cast authentication challenge response".to_string());
    }
    if !response.sender_nonce.is_empty() && response.sender_nonce != nonce {
        return Err("invalid Cast authentication challenge response".to_string());
    }
    if response.hash_algorithm.is_some_and(|hash| hash > 1)
        || response
            .signature_algorithm
            .is_some_and(|algorithm| algorithm != 1)
    {
        return Err("invalid Cast authentication challenge response".to_string());
    }
    Ok(())
}

/// SHA-256, hand-rolled: no hash crate is a direct shell
/// dependency, and Cast verification needs SHA-1 as well (below).
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for block in padded.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h) = (
            state[0], state[1], state[2], state[3], state[4], state[5], state[6], state[7],
        );
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// SHA-1, only because the Cast PKI signs certificates with
/// SHA1WithRSA (both pinned roots are sha1WithRSAEncryption) and
/// legacy receivers sign the challenge with SHA-1; the Go helper
/// needs a certificate-transparency x509 fork for the same
/// reason. Never used for anything new.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut state: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let bit_len = (data.len() as u64) * 8;
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for block in padded.chunks(64) {
        let mut w = [0u32; 80];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) =
            (state[0], state[1], state[2], state[3], state[4]);
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5a827999),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e]) {
            *slot = slot.wrapping_add(value);
        }
    }
    let mut out = [0u8; 20];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Big-endian bytes to little-endian u32 limbs, `limbs` long.
fn to_limbs(bytes: &[u8], limbs: usize) -> Vec<u32> {
    let mut out = vec![0u32; limbs];
    for (i, byte) in bytes.iter().rev().enumerate() {
        out[i / 4] |= (*byte as u32) << (8 * (i % 4));
    }
    out
}

/// Montgomery multiplication: `a * b / 2^(32*limbs) mod modulus`,
/// all operands little-endian u32 limbs below the modulus.
fn mont_mul(a: &[u32], b: &[u32], modulus: &[u32], n0inv: u32) -> Vec<u32> {
    let n = modulus.len();
    let mut t = vec![0u32; n + 2];
    for &b_i in b {
        let mut carry = 0u64;
        for j in 0..n {
            let sum = t[j] as u64 + a[j] as u64 * b_i as u64 + carry;
            t[j] = sum as u32;
            carry = sum >> 32;
        }
        let mut at = n;
        while carry != 0 {
            let sum = t[at] as u64 + carry;
            t[at] = sum as u32;
            carry = sum >> 32;
            at += 1;
        }
        let u = t[0].wrapping_mul(n0inv);
        let mut carry = 0u64;
        for j in 0..n {
            let sum = t[j] as u64 + u as u64 * modulus[j] as u64 + carry;
            t[j] = sum as u32;
            carry = sum >> 32;
        }
        let mut at = n;
        while carry != 0 {
            let sum = t[at] as u64 + carry;
            t[at] = sum as u32;
            carry = sum >> 32;
            at += 1;
        }
        t.copy_within(1.., 0);
        t[n + 1] = 0;
    }
    let mut result = t[..n].to_vec();
    // t can reach 2*modulus; subtract once when at or above it.
    let mut borrow = 0i64;
    let mut diff = vec![0u32; n];
    for j in 0..n {
        let value = result[j] as i64 - modulus[j] as i64 - borrow;
        diff[j] = value as u32;
        borrow = if value < 0 { 1 } else { 0 };
    }
    if t[n] != 0 || borrow == 0 {
        result = diff;
    }
    result
}

/// `base^exponent mod modulus` on big-endian byte strings,
/// returned padded to the modulus length. `None` for an even or
/// trivial modulus or a base at or above it. Verification only:
/// the exponent is a public RSA exponent here (the test fixture
/// signer reuses it with its throwaway private exponent).
fn rsa_modpow(base: &[u8], exponent: &[u8], modulus: &[u8]) -> Option<Vec<u8>> {
    let modulus: &[u8] = &modulus[modulus.iter().position(|byte| *byte != 0)?..];
    if modulus.len() < 2 || modulus[modulus.len() - 1] & 1 == 0 {
        return None;
    }
    let base: &[u8] = match base.iter().position(|byte| *byte != 0) {
        Some(at) => &base[at..],
        None => &[],
    };
    if base.len() > modulus.len() || (base.len() == modulus.len() && base >= modulus) {
        return None;
    }
    let n = modulus.len().div_ceil(4);
    let m = to_limbs(modulus, n);
    // n0inv = -modulus^-1 mod 2^32, by Newton iteration.
    let mut inv = 1u32;
    for _ in 0..5 {
        inv = inv.wrapping_mul(2u32.wrapping_sub(m[0].wrapping_mul(inv)));
    }
    let n0inv = inv.wrapping_neg();
    // R^2 mod modulus, by doubling: R = 2^(32n).
    let mut r2 = vec![0u32; n];
    r2[0] = 1;
    for _ in 0..64 * n {
        let mut carry = 0u32;
        for limb in r2.iter_mut() {
            let next = *limb >> 31;
            *limb = (*limb << 1) | carry;
            carry = next;
        }
        let mut borrow = 0i64;
        let mut diff = vec![0u32; n];
        for j in 0..n {
            let value = r2[j] as i64 - m[j] as i64 - borrow;
            diff[j] = value as u32;
            borrow = if value < 0 { 1 } else { 0 };
        }
        if carry != 0 || borrow == 0 {
            r2 = diff;
        }
    }
    let mut result = mont_mul(&to_limbs(&[1], n), &r2, &m, n0inv);
    let base_mont = mont_mul(&to_limbs(base, n), &r2, &m, n0inv);
    for byte in exponent {
        for bit in (0..8).rev() {
            result = mont_mul(&result.clone(), &result, &m, n0inv);
            if (byte >> bit) & 1 == 1 {
                result = mont_mul(&result, &base_mont, &m, n0inv);
            }
        }
    }
    let result = mont_mul(&result, &to_limbs(&[1], n), &m, n0inv);
    let mut out = vec![0u8; modulus.len()];
    for (i, byte) in out.iter_mut().rev().enumerate() {
        *byte = (result[i / 4] >> (8 * (i % 4))) as u8;
    }
    Some(out)
}

/// RSASSA-PKCS1-v1_5 verification against an already-computed
/// digest, with the DigestInfo prefix for `sha256_digest`
/// selecting SHA-256 over SHA-1. The whole encoded message is
/// compared, so no padding-oracle shape leaks through early exit.
fn rsa_pkcs1_verify(
    modulus: &[u8],
    exponent: &[u8],
    signature: &[u8],
    digest: &[u8],
    sha256_digest: bool,
) -> bool {
    let prefix: &[u8] = if sha256_digest {
        &[
            0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02,
            0x01, 0x05, 0x00, 0x04, 0x20,
        ]
    } else {
        &[
            0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04,
            0x14,
        ]
    };
    if signature.len() != modulus.len() || modulus.len() < prefix.len() + digest.len() + 11 {
        return false;
    }
    let Some(encoded) = rsa_modpow(signature, exponent, modulus) else {
        return false;
    };
    let mut expected = vec![0xffu8; modulus.len()];
    expected[0] = 0;
    expected[1] = 1;
    let tail = modulus.len() - prefix.len() - digest.len();
    expected[tail - 1] = 0;
    expected[tail..tail + prefix.len()].copy_from_slice(prefix);
    expected[tail + prefix.len()..].copy_from_slice(digest);
    encoded
        .iter()
        .zip(&expected)
        .fold(0u8, |diff, (a, b)| diff | (a ^ b))
        == 0
}

/// One DER TLV: tag byte, content, and the whole encoding.
struct Der<'a> {
    tag: u8,
    content: &'a [u8],
    full: &'a [u8],
}

/// Reads one DER TLV with strict length encoding (no indefinite
/// or non-minimal lengths, no multi-byte tags: X.509 needs none).
fn der_read(input: &[u8]) -> Option<(Der<'_>, &[u8])> {
    let (&tag, rest) = input.split_first()?;
    if tag & 0x1f == 0x1f {
        return None;
    }
    let (&first_len, rest) = rest.split_first()?;
    let (len, rest) = if first_len < 0x80 {
        (first_len as usize, rest)
    } else {
        let count = (first_len & 0x7f) as usize;
        if count == 0 || count > 4 || rest.len() < count || rest[0] == 0 {
            return None;
        }
        let len = rest[..count]
            .iter()
            .fold(0usize, |len, byte| (len << 8) | *byte as usize);
        if len < 0x80 {
            return None;
        }
        (len, &rest[count..])
    };
    if rest.len() < len {
        return None;
    }
    let (content, tail) = rest.split_at(len);
    Some((
        Der {
            tag,
            content,
            full: &input[..input.len() - tail.len()],
        },
        tail,
    ))
}

fn der_children(content: &[u8]) -> Option<Vec<Der<'_>>> {
    let mut children = Vec::new();
    let mut rest = content;
    while !rest.is_empty() {
        let (child, tail) = der_read(rest)?;
        children.push(child);
        rest = tail;
    }
    Some(children)
}

/// OID content bytes (the encoding after the tag and length).
mod oid {
    pub const RSA_ENCRYPTION: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
    pub const SHA1_WITH_RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x05];
    pub const SHA256_WITH_RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
    pub const BASIC_CONSTRAINTS: &[u8] = &[0x55, 0x1d, 0x13];
    pub const KEY_USAGE: &[u8] = &[0x55, 0x1d, 0x0f];
    pub const CERT_POLICIES: &[u8] = &[0x55, 0x1d, 0x20];
    /// 1.3.6.1.4.1.11129.2.5.2, the audio-only restriction.
    pub const AUDIO_ONLY: &[u8] = &[0x2b, 0x06, 0x01, 0x04, 0x01, 0xd6, 0x79, 0x02, 0x05, 0x02];
}

/// Unix seconds for a UTCTime (`YYMMDDHHMMSS`) or GeneralizedTime
/// (`YYYYMMDDHHMMSS`) content, `Z` or a `±HHMM` offset.
fn der_time(tag: u8, content: &[u8]) -> Option<i64> {
    let text = std::str::from_utf8(content).ok()?;
    let digits = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, at) = match tag {
        0x17 => {
            let year = digits(0..2)?;
            (if year < 50 { 2000 + year } else { 1900 + year }, 2)
        }
        0x18 => (digits(0..4)?, 4),
        _ => return None,
    };
    let (month, day, hour, minute, second) = (
        digits(at..at + 2)?,
        digits(at + 2..at + 4)?,
        digits(at + 4..at + 6)?,
        digits(at + 6..at + 8)?,
        digits(at + 8..at + 10)?,
    );
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let offset = match text.get(at + 10..)? {
        "Z" => 0,
        zone if zone.len() == 5 && (zone.starts_with('+') || zone.starts_with('-')) => {
            let hours: i64 = zone[1..3].parse().ok()?;
            let minutes: i64 = zone[3..5].parse().ok()?;
            let total = hours * 3600 + minutes * 60;
            if zone.starts_with('-') {
                -total
            } else {
                total
            }
        }
        _ => return None,
    };
    // Days from civil (Howard Hinnant's algorithm).
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146097 + day_of_era - 719468;
    Some(days * 86400 + hour * 3600 + minute * 60 + second - offset)
}

/// The parts of an X.509 certificate Cast verification reads.
/// Parsing proves shape only; trust comes from the chain check.
struct CastCert<'a> {
    der: &'a [u8],
    tbs: &'a [u8],
    signature_algorithm: &'a [u8],
    signature: &'a [u8],
    issuer: &'a [u8],
    subject: &'a [u8],
    not_before: i64,
    not_after: i64,
    /// RSA modulus and exponent, leading zero bytes trimmed.
    rsa: Option<(Vec<u8>, Vec<u8>)>,
    is_ca: bool,
    path_len: Option<u32>,
    /// Key-usage bits, first byte first (bit 0 = digitalSignature
    /// is the 0x80 bit of the first byte).
    key_usage: Option<Vec<u8>>,
    policy_oids: Vec<&'a [u8]>,
    unknown_critical_extension: bool,
}

impl<'a> CastCert<'a> {
    fn parse(der: &'a [u8]) -> Option<Self> {
        let (outer, tail) = der_read(der)?;
        if outer.tag != 0x30 || !tail.is_empty() {
            return None;
        }
        let parts = der_children(outer.content)?;
        if parts.len() != 3 || parts[0].tag != 0x30 || parts[1].tag != 0x30 || parts[2].tag != 0x03
        {
            return None;
        }
        let signature = match parts[2].content.split_first() {
            Some((0, signature)) => signature,
            _ => return None,
        };
        let signature_algorithm = der_children(parts[1].content)?
            .into_iter()
            .next()
            .filter(|alg| alg.tag == 0x06)?
            .content;
        let fields = der_children(parts[0].content)?;
        let mut at = 0;
        if fields.first().is_some_and(|field| field.tag == 0xa0) {
            at = 1;
        }
        // serial, signature, issuer, validity, subject, SPKI.
        if fields.len() < at + 6 {
            return None;
        }
        let tbs_algorithm = der_children(fields[at + 1].content)?
            .into_iter()
            .next()
            .filter(|alg| alg.tag == 0x06)?
            .content;
        if tbs_algorithm != signature_algorithm {
            return None;
        }
        let validity = der_children(fields[at + 3].content)?;
        if validity.len() != 2 {
            return None;
        }
        let rsa = parse_rsa_spki(&fields[at + 5]);
        let mut cert = CastCert {
            der,
            tbs: parts[0].full,
            signature_algorithm,
            signature,
            issuer: fields[at + 2].full,
            subject: fields[at + 4].full,
            not_before: der_time(validity[0].tag, validity[0].content)?,
            not_after: der_time(validity[1].tag, validity[1].content)?,
            rsa,
            is_ca: false,
            path_len: None,
            key_usage: None,
            policy_oids: Vec::new(),
            unknown_critical_extension: false,
        };
        for field in &fields[at + 6..] {
            if field.tag != 0xa3 {
                continue;
            }
            let (extensions, tail) = der_read(field.content)?;
            if extensions.tag != 0x30 || !tail.is_empty() {
                return None;
            }
            for extension in der_children(extensions.content)? {
                cert.read_extension(&extension)?;
            }
        }
        Some(cert)
    }

    fn read_extension(&mut self, extension: &Der<'a>) -> Option<()> {
        let fields = der_children(extension.content)?;
        if fields.len() < 2 || fields[0].tag != 0x06 {
            return None;
        }
        let (critical, value) = if fields.len() == 3 && fields[1].tag == 0x01 {
            (fields[1].content != [0], &fields[2])
        } else if fields.len() == 2 {
            (false, &fields[1])
        } else {
            return None;
        };
        if value.tag != 0x04 {
            return None;
        }
        match fields[0].content {
            oid::BASIC_CONSTRAINTS => {
                let (seq, tail) = der_read(value.content)?;
                if seq.tag != 0x30 || !tail.is_empty() {
                    return None;
                }
                for field in der_children(seq.content)? {
                    match field.tag {
                        0x01 => self.is_ca = field.content != [0],
                        0x02 => {
                            self.path_len = Some(
                                field
                                    .content
                                    .iter()
                                    .fold(0u32, |len, byte| (len << 8) | *byte as u32),
                            )
                        }
                        _ => return None,
                    }
                }
            }
            oid::KEY_USAGE => {
                let (bits, tail) = der_read(value.content)?;
                if bits.tag != 0x03 || !tail.is_empty() || bits.content.is_empty() {
                    return None;
                }
                self.key_usage = Some(bits.content[1..].to_vec());
            }
            oid::CERT_POLICIES => {
                let (seq, tail) = der_read(value.content)?;
                if seq.tag != 0x30 || !tail.is_empty() {
                    return None;
                }
                for policy in der_children(seq.content)? {
                    let fields = der_children(policy.content)?;
                    if fields.first().is_some_and(|field| field.tag == 0x06) {
                        self.policy_oids.push(fields[0].content);
                    }
                }
            }
            // Recognized but not needed for this check: subject and
            // authority key ids, SAN, extended key usage (the Go
            // helper verifies with ExtKeyUsageAny), CRL distribution
            // points, authority information access. Name constraints
            // and policy constraints are deliberately absent: a
            // critical one must fail closed below, not be ignored.
            [0x55, 0x1d, 0x0e]
            | [0x55, 0x1d, 0x23]
            | [0x55, 0x1d, 0x11]
            | [0x55, 0x1d, 0x25]
            | [0x55, 0x1d, 0x1f]
            | [0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x01, 0x01] => {}
            _ if critical => self.unknown_critical_extension = true,
            _ => {}
        }
        Some(())
    }

    fn valid_at(&self, now: i64) -> bool {
        self.not_before <= now && now <= self.not_after
    }

    fn key_usage_bit(&self, bit: usize) -> Option<bool> {
        self.key_usage.as_ref().map(|usage| {
            usage
                .get(bit / 8)
                .is_some_and(|byte| byte & (0x80 >> (bit % 8)) != 0)
        })
    }

    /// Verifies this certificate's signature with the issuer's RSA
    /// key. Only SHA1WithRSA and SHA256WithRSA occur in the Cast
    /// PKI; anything else fails closed.
    fn signed_by(&self, issuer: &CastCert<'_>) -> bool {
        let Some((modulus, exponent)) = &issuer.rsa else {
            return false;
        };
        if modulus.len() < 256 {
            return false;
        }
        match self.signature_algorithm {
            oid::SHA256_WITH_RSA => {
                rsa_pkcs1_verify(modulus, exponent, self.signature, &sha256(self.tbs), true)
            }
            oid::SHA1_WITH_RSA => {
                rsa_pkcs1_verify(modulus, exponent, self.signature, &sha1(self.tbs), false)
            }
            _ => false,
        }
    }
}

/// RSA modulus and exponent from a subjectPublicKeyInfo, or `None`
/// for any other key type (the ephemeral TLS certificate is often
/// EC; only chain certificates must be RSA).
fn parse_rsa_spki(spki: &Der<'_>) -> Option<(Vec<u8>, Vec<u8>)> {
    let fields = der_children(spki.content)?;
    if fields.len() != 2 || fields[1].tag != 0x03 {
        return None;
    }
    let algorithm = der_children(fields[0].content)?;
    if algorithm
        .first()
        .is_none_or(|alg| alg.content != oid::RSA_ENCRYPTION)
    {
        return None;
    }
    let key = match fields[1].content.split_first() {
        Some((0, key)) => key,
        _ => return None,
    };
    let (seq, tail) = der_read(key)?;
    if seq.tag != 0x30 || !tail.is_empty() {
        return None;
    }
    let integers = der_children(seq.content)?;
    if integers.len() != 2 || integers.iter().any(|integer| integer.tag != 0x02) {
        return None;
    }
    let trim = |bytes: &[u8]| {
        bytes[bytes
            .iter()
            .position(|byte| *byte != 0)
            .unwrap_or(bytes.len())..]
            .to_vec()
    };
    let (modulus, exponent) = (trim(integers[0].content), trim(integers[1].content));
    if modulus.is_empty() || exponent.is_empty() || exponent == [1] {
        return None;
    }
    Some((modulus, exponent))
}

/// The two pinned Cast trust anchors, shared with the Go helper
/// so both senders pin the same roots: Cast Root CA and Eureka
/// Root CA, from OpenScreen's `cast/common/certificate` (see
/// `_scripts/go/cast-sender/auth.go` and its OpenScreen.LICENSE).
/// The pin is the exact DER below, not a name: a chain counts
/// only when it reaches one of these certificates byte for byte.
const CAST_ROOTS_PEM: &str = include_str!("../../../_scripts/go/cast-sender/cast_roots.pem");

fn pinned_cast_roots() -> Vec<Vec<u8>> {
    let mut roots = Vec::new();
    let mut rest = CAST_ROOTS_PEM;
    while let Some(start) = rest.find("-----BEGIN CERTIFICATE-----") {
        rest = &rest[start + "-----BEGIN CERTIFICATE-----".len()..];
        let Some(end) = rest.find("-----END CERTIFICATE-----") else {
            break;
        };
        let mut der = Vec::new();
        let mut accumulator = 0u32;
        let mut bits = 0u32;
        for byte in rest[..end].bytes() {
            let value = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => continue,
            };
            accumulator = (accumulator << 6) | value as u32;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                der.push((accumulator >> bits) as u8);
            }
        }
        roots.push(der);
        rest = &rest[end..];
    }
    roots
}

/// Builds a chain from `device` through `intermediates` to an
/// exact pinned root, checking validity windows, CA flags,
/// key usage, path length, unknown critical extensions, and
/// every signature on the way. Returns the chain leaf-first, or
/// `None` when no path to a pinned root verifies: a self-signed
/// or publicly rooted device certificate never counts.
fn verify_cast_chain<'a>(
    device: &'a CastCert<'a>,
    intermediates: &'a [CastCert<'a>],
    roots: &'a [CastCert<'a>],
    now: i64,
) -> Option<Vec<&'a CastCert<'a>>> {
    fn build<'a>(
        current: &'a CastCert<'a>,
        intermediates: &'a [CastCert<'a>],
        roots: &'a [CastCert<'a>],
        now: i64,
        ca_below: u32,
        visited: &mut Vec<&'a [u8]>,
    ) -> Option<Vec<&'a CastCert<'a>>> {
        if visited.len() > 6 || current.unknown_critical_extension || !current.valid_at(now) {
            return None;
        }
        // A receiver may present the pinned root itself as an
        // intermediate; reaching it byte for byte ends the chain.
        if !visited.is_empty() && roots.iter().any(|root| root.der == current.der) {
            return Some(vec![current]);
        }
        visited.push(current.der);
        let candidates = intermediates
            .iter()
            .map(|cert| (cert, false))
            .chain(roots.iter().map(|cert| (cert, true)));
        for (issuer, pinned) in candidates {
            if issuer.subject != current.issuer
                || visited.contains(&issuer.der)
                || !issuer.is_ca
                || issuer.unknown_critical_extension
                || !issuer.valid_at(now)
                // A pinned root is trusted by exact DER, so its own
                // key usage is not consulted (the Eureka root has
                // none); intermediates must allow certificate
                // signing when they state a key usage at all.
                || (!pinned && issuer.key_usage_bit(5) == Some(false))
                || issuer
                    .path_len
                    .is_some_and(|path_len| ca_below + u32::from(current.is_ca) > path_len)
                || !current.signed_by(issuer)
            {
                continue;
            }
            if pinned {
                return Some(vec![current, issuer]);
            }
            if let Some(mut chain) = build(
                issuer,
                intermediates,
                roots,
                now,
                ca_below + u32::from(current.is_ca),
                visited,
            ) {
                chain.insert(0, current);
                return Some(chain);
            }
        }
        visited.pop();
        None
    }
    build(device, intermediates, roots, now, 0, &mut Vec::new())
}

/// The device-authentication verification `_scripts/go/
/// cast-sender/auth.go` (`verifyReceiver` plus the peer-certificate
/// window in `authenticateReceiver`) performs, against explicit
/// roots and time so tests can use a fixture chain.
///
/// The peer TLS certificate gets no hostname or IP SAN check:
/// Cast receivers present an ephemeral self-signed certificate
/// for a LAN address discovered over mDNS, so there is no name to
/// check against. Identity comes from the signature over the
/// peer certificate DER by a device key chaining to a pinned
/// Cast root, which binds this exact TLS session to that device.
/// What the peer certificate does get is a validity window: it
/// must be current and expire within four days, as in the helper,
/// so a replayed response cannot outlive its TLS certificate by
/// more than that.
fn verify_cast_device_auth_with_roots(
    response: &CastAuthResponse,
    peer_certificate: &[u8],
    nonce: &[u8],
    root_ders: &[&[u8]],
    now: i64,
) -> Result<(), String> {
    let invalid = |what: &str| format!("invalid Cast authentication: {what}");
    validate_auth_response(response, nonce)?;
    if response.intermediate_certificates.len() > 8 {
        return Err(invalid("too many intermediate certificates"));
    }
    let peer = CastCert::parse(peer_certificate).ok_or_else(|| invalid("TLS certificate"))?;
    if !peer.valid_at(now) || peer.not_after > now + 4 * 24 * 3600 {
        return Err(invalid("TLS certificate validity"));
    }
    let device = CastCert::parse(&response.client_auth_certificate)
        .ok_or_else(|| invalid("device certificate"))?;
    // The helper's leaf rules: RSA at least 2048 bits, not a CA,
    // and digitalSignature key usage stated.
    let Some((modulus, exponent)) = &device.rsa else {
        return Err(invalid("device signing certificate"));
    };
    if modulus.len() < 256 || device.is_ca || device.key_usage_bit(0) != Some(true) {
        return Err(invalid("device signing certificate"));
    }
    let mut intermediates = Vec::new();
    for der in &response.intermediate_certificates {
        intermediates
            .push(CastCert::parse(der).ok_or_else(|| invalid("intermediate certificate"))?);
    }
    let mut roots = Vec::new();
    for der in root_ders {
        roots.push(CastCert::parse(der).ok_or_else(|| invalid("pinned Cast root"))?);
    }
    let chain = verify_cast_chain(&device, &intermediates, &roots, now)
        .ok_or_else(|| "untrusted Cast device certificate".to_string())?;
    if chain
        .iter()
        .any(|cert| cert.policy_oids.contains(&oid::AUDIO_ONLY))
    {
        return Err("Cast certificate is restricted to audio".to_string());
    }
    // Older receivers omit the nonce and sign only the TLS
    // certificate; a returned nonce was already matched against
    // the fresh challenge by `validate_auth_response`.
    let mut signed = response.sender_nonce.clone();
    signed.extend_from_slice(peer_certificate);
    // The protocol defaults an omitted hash algorithm to SHA-1.
    let verified = match response.hash_algorithm {
        Some(1) => rsa_pkcs1_verify(
            modulus,
            exponent,
            &response.signature,
            &sha256(&signed),
            true,
        ),
        None | Some(0) => rsa_pkcs1_verify(
            modulus,
            exponent,
            &response.signature,
            &sha1(&signed),
            false,
        ),
        _ => false,
    };
    if !verified {
        return Err(invalid("signature"));
    }
    Ok(())
}

/// Verifies a device-authentication response against the pinned
/// Cast roots at the current time. This is the gate
/// `ChromecastConnection::connect` applies before returning a
/// session; there is no accept-all path.
pub fn verify_cast_device_auth(
    response: &CastAuthResponse,
    peer_certificate: &[u8],
    nonce: &[u8],
) -> Result<(), String> {
    let roots = pinned_cast_roots();
    let root_ders: Vec<&[u8]> = roots.iter().map(Vec::as_slice).collect();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0);
    verify_cast_device_auth_with_roots(response, peer_certificate, nonce, &root_ders, now)
}

/// `AuthMessage{challenge{signature_algorithm: 1 (RSASSA_PKCS1v15),
/// sender_nonce, hash_algorithm: 1 (SHA256)}}`, as the helper sends.
fn cast_auth_challenge(nonce: &[u8]) -> Vec<u8> {
    let mut challenge = Vec::new();
    push_varint(&mut challenge, 1 << 3);
    push_varint(&mut challenge, 1);
    push_len_field(&mut challenge, 2, nonce);
    push_varint(&mut challenge, 3 << 3);
    push_varint(&mut challenge, 1);
    let mut message = Vec::new();
    push_len_field(&mut message, 1, &challenge);
    message
}

/// Captures the device's self-signed TLS certificate instead of
/// verifying it at the TLS layer: Cast devices chain to no public
/// root and present no name for the LAN address, so the
/// certificate is authenticated afterwards by the device-auth
/// signature over its DER, exactly like the Go helper's
/// `InsecureSkipVerify` plus `authenticateReceiver`. Accepting
/// the handshake here grants nothing by itself:
/// `ChromecastConnection::connect` returns no session until
/// `verify_cast_device_auth` passes. Handshake signatures are
/// still verified against the presented certificate, so the peer
/// must hold its private key.
#[derive(Debug)]
struct CastCertCapture {
    peer_certificate: Arc<Mutex<Option<Vec<u8>>>>,
    algorithms: rustls::crypto::WebPkiSupportedAlgorithms,
}

impl rustls::client::danger::ServerCertVerifier for CastCertCapture {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        *self.peer_certificate.lock().unwrap() = Some(end_entity.as_ref().to_vec());
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// A live Chromecast session over rustls: CASTv2 frames in both
/// directions, heartbeat PINGs answered with PONGs as the Go
/// helper's transport does. Session rules (CONNECT, receiver and
/// media namespaces, request ids) stay with the caller.
pub struct ChromecastConnection {
    stream: rustls::StreamOwned<rustls::ClientConnection, TcpStream>,
    buffer: Vec<u8>,
    peer_certificate: Vec<u8>,
}

impl ChromecastConnection {
    /// Connects to a discovered Chromecast, runs the TLS handshake
    /// and the device-authentication challenge exchange, verifies
    /// the response against the pinned Cast roots
    /// (`verify_cast_device_auth`), and only then returns the
    /// session plus the local address that reaches the receiver
    /// (which the media relay listens on). A LAN peer with a
    /// self-signed certificate and no Cast device key chaining to
    /// a pinned root is refused, never handed a session.
    pub fn connect(device: &CastDevice) -> Result<(Self, IpAddr), String> {
        let roots = pinned_cast_roots();
        let root_ders: Vec<&[u8]> = roots.iter().map(Vec::as_slice).collect();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs() as i64)
            .unwrap_or(0);
        Self::connect_with_roots(device, &root_ders, now)
    }

    /// `connect` against explicit roots and time, for the fixture
    /// chain in the unit tests. Private, so no caller can widen
    /// the trust anchors.
    fn connect_with_roots(
        device: &CastDevice,
        root_ders: &[&[u8]],
        now: i64,
    ) -> Result<(Self, IpAddr), String> {
        // LAN-only at this boundary too, as in
        // `FcastConnection::connect`: this socket opens before
        // the media proxy's LAN check in a session start, so a
        // stale or hand-built record must not aim the TLS
        // handshake and auth challenge at a public host.
        if device.kind != CastKind::Chromecast
            || device.port == 0
            || !is_lan_receiver(IpAddr::V4(device.address))
        {
            return Err("invalid Cast address".to_string());
        }
        // The helper's deadlines: 3 s to connect, 5 s per write and
        // for the whole authentication exchange.
        let target = SocketAddr::from((device.address, device.port));
        let tcp = TcpStream::connect_timeout(&target, Duration::from_secs(3))
            .map_err(|e| format!("Chromecast did not respond: {e}"))?;
        let _ = tcp.set_nodelay(true);
        let _ = tcp.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = tcp.set_write_timeout(Some(Duration::from_secs(5)));
        let local = tcp
            .local_addr()
            .map(|addr| addr.ip())
            .map_err(|e| format!("Chromecast did not respond: {e}"))?;

        let provider = rustls::crypto::aws_lc_rs::default_provider();
        let peer_certificate = Arc::new(Mutex::new(None));
        let verifier = CastCertCapture {
            peer_certificate: peer_certificate.clone(),
            algorithms: provider.signature_verification_algorithms,
        };
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .map_err(|e| format!("Chromecast TLS setup failed: {e}"))?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_no_client_auth();
        let server_name = rustls::pki_types::ServerName::from(IpAddr::V4(device.address));
        let connection = rustls::ClientConnection::new(Arc::new(config), server_name)
            .map_err(|e| format!("Chromecast TLS setup failed: {e}"))?;
        let mut stream = rustls::StreamOwned::new(connection, tcp);
        while stream.conn.is_handshaking() {
            stream
                .conn
                .complete_io(&mut stream.sock)
                .map_err(|e| format!("Chromecast TLS handshake failed: {e}"))?;
        }
        let peer_certificate = peer_certificate
            .lock()
            .unwrap()
            .clone()
            .ok_or("Chromecast TLS handshake failed: no peer certificate")?;

        let mut session = Self {
            stream,
            buffer: Vec::new(),
            peer_certificate,
        };
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).map_err(|_| "OS random source unavailable".to_string())?;
        session.send(&CastMessage {
            source_id: "sender-0".to_string(),
            destination_id: "receiver-0".to_string(),
            namespace: CAST_NAMESPACE_DEVICEAUTH.to_string(),
            payload_utf8: None,
            payload_binary: Some(cast_auth_challenge(&nonce)),
        })?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let response = loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("Cast device authentication failed: timed out".to_string());
            }
            let message = session
                .recv(remaining)?
                .ok_or("Cast device authentication failed: timed out")?;
            // Heartbeats are answered inside `recv`; they do not
            // extend the authentication deadline.
            if message.namespace == CAST_NAMESPACE_HEARTBEAT {
                continue;
            }
            if message.namespace != CAST_NAMESPACE_DEVICEAUTH
                || message.source_id != "receiver-0"
                || message.destination_id != "sender-0"
                || message.payload_binary.is_none()
            {
                return Err("invalid Cast authentication reply".to_string());
            }
            break CastAuthResponse::parse(message.payload_binary.as_deref().unwrap())?;
        };
        verify_cast_device_auth_with_roots(
            &response,
            &session.peer_certificate,
            &nonce,
            root_ders,
            now,
        )?;
        Ok((session, local))
    }

    /// The device's TLS certificate DER the challenge signature
    /// was verified against.
    pub fn peer_certificate_der(&self) -> &[u8] {
        &self.peer_certificate
    }

    /// Sends one framed message; the frame is written whole, as
    /// receiver heartbeats arrive independently of sender commands.
    pub fn send(&mut self, message: &CastMessage) -> Result<(), String> {
        self.stream
            .write_all(&message.encode_frame())
            .and_then(|()| self.stream.flush())
            .map_err(|_| "Chromecast disconnected".to_string())
    }

    /// Sends one JSON payload, the shape every session namespace
    /// after device authentication uses.
    pub fn send_json(
        &mut self,
        source_id: &str,
        destination_id: &str,
        namespace: &str,
        payload: &serde_json::Value,
    ) -> Result<(), String> {
        self.send(&CastMessage {
            source_id: source_id.to_string(),
            destination_id: destination_id.to_string(),
            namespace: namespace.to_string(),
            payload_utf8: Some(payload.to_string()),
            payload_binary: None,
        })
    }

    /// The next message from the receiver, waiting up to `timeout`.
    /// `Ok(None)` means the deadline passed with nothing complete;
    /// a closed or malformed stream is an error. Heartbeat PINGs
    /// are answered with a correctly addressed PONG before the
    /// PING itself is returned, as the Go transport does.
    pub fn recv(&mut self, timeout: Duration) -> Result<Option<CastMessage>, String> {
        let deadline = Instant::now() + timeout;
        let mut chunk = [0u8; 8192];
        loop {
            if let Some((message, used)) = CastMessage::decode_frame(&self.buffer)? {
                self.buffer.drain(..used);
                if message.is_heartbeat_ping() {
                    self.send_json(
                        &message.destination_id.clone(),
                        &message.source_id.clone(),
                        CAST_NAMESPACE_HEARTBEAT,
                        &serde_json::json!({"type": "PONG"}),
                    )?;
                }
                return Ok(Some(message));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            let _ = self.stream.sock.set_read_timeout(Some(remaining));
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err("Chromecast disconnected".to_string()),
                Ok(len) => self.buffer.extend_from_slice(&chunk[..len]),
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    return Ok(None);
                }
                Err(_) => return Err("Chromecast disconnected".to_string()),
            }
        }
    }
}

// Presentation host: the native cast session lifecycle.
//
// `PresentationHost` is the caller the transports above were waiting
// for: it mirrors `ChromecastSession` (`src/chromecastSession.js`)
// and `FcastSession` (`src/fcastSession.js`) as the Electron shell
// runs them through `castIpc.js`, one owned session per protocol.
// Every method returns the same JSON shape the renderer already
// consumes (`{castId, deviceName, status}`, the media state, or
// `{error, errorCode}`), so the Tauri layer in `lib.rs` only has to
// return or emit the value; this file stays free of Tauri types.
// Start progress is reported through the callback with the
// JavaScript stage names (`connecting`, `launching`, `loading`).
//
// Boundaries, stated plainly: the media relay is the single-URL
// proxy above, not the Electron cast media server, so manifest
// rewriting and subtitle registration are not here and a start
// carrying captions is refused instead of leaking caption URLs to
// the receiver. The power-save hold itself is not in this file
// either: `power_save_wanted` tells the shell when the JavaScript
// sessions would hold one, and `cast_discovery.rs` syncs the
// tray inhibitor from it after every session call. The host is
// synchronous, so receiver packets are pumped during
// start/status/control calls and the heartbeat
// checks run there too, instead of on JavaScript timers.

use opentubex_core::chromecast_session as chrome_session;
use opentubex_core::fcast::opcode as fcast_opcode;
use serde_json::{json, Value};

type CastFailure = (String, Option<&'static str>);

fn cast_error_value(message: &str, code: Option<&'static str>) -> Value {
    match code {
        Some(code) => json!({"error": message, "errorCode": code}),
        None => json!({"error": message}),
    }
}

fn disconnected_value() -> Value {
    json!({"connected": false})
}

/// The native presentation host: discovered Chromecast/FCast
/// receivers plus at most one owned session per protocol, as in
/// the JavaScript managers. DLNA keeps its existing shell slot.
pub struct PresentationHost {
    devices: HashMap<(CastKind, String), CastDevice>,
    active: [Option<PresentationSession>; 2],
    starting: [bool; 2],
    /// The last finished FCast session's playback error, so status
    /// can still report it (`finished` in `fcastSession.js`).
    finished_fcast: Option<(u64, String, String)>,
    app_version: Option<String>,
}

struct PresentationSession {
    owner_id: u64,
    cast_id: String,
    data: SessionData,
}

enum SessionData {
    Chrome(Box<ChromeSession>),
    Fcast(Box<FcastSession>),
}

impl PresentationSession {
    fn is_closed(&self) -> bool {
        match &self.data {
            SessionData::Chrome(session) => session.closed,
            SessionData::Fcast(session) => session.closed,
        }
    }
}

fn kind_index(kind: CastKind) -> usize {
    match kind {
        CastKind::Chromecast => 0,
        CastKind::Fcast => 1,
    }
}

impl Default for PresentationHost {
    fn default() -> Self {
        Self::new(None)
    }
}

impl PresentationHost {
    /// `app_version` is announced to FCast v3 receivers in the
    /// INITIAL packet, as `FcastManager` receives it in Electron.
    pub fn new(app_version: Option<String>) -> Self {
        Self {
            devices: HashMap::new(),
            active: [None, None],
            starting: [false, false],
            finished_fcast: None,
            app_version,
        }
    }

    /// Browses one protocol and replaces its remembered devices,
    /// returning `[{id, name}]` sorted by name for the renderer.
    pub fn discover(&mut self, kind: CastKind, timeout: Duration) -> Result<Value, String> {
        let devices = discover_cast_devices(kind, timeout)?;
        Ok(self.register_devices(kind, devices))
    }

    /// Remembers a discovery round done elsewhere, replacing the
    /// previous devices of that protocol. Returns the renderer
    /// list, `[{id, name}]` sorted by name.
    pub fn register_devices(&mut self, kind: CastKind, mut devices: Vec<CastDevice>) -> Value {
        self.devices.retain(|(known, _), _| *known != kind);
        devices.retain(|device| device.kind == kind);
        devices.sort_by(|a, b| a.name.cmp(&b.name));
        // One entry per id (the first in name order, as the
        // picker boundary's cleaning of a sorted browse keeps)
        // and at most the picker's cap: a duplicate id must not
        // list twice with the later address silently winning
        // the remembered map, and a flood must not be
        // remembered or listed whole.
        let mut seen = std::collections::HashSet::new();
        devices.retain(|device| seen.insert(device.id.clone()));
        devices.truncate(MAX_REGISTERED_DEVICES);
        let list: Vec<Value> = devices
            .iter()
            .map(|device| json!({"id": device.id, "name": device.name}))
            .collect();
        for device in devices {
            self.devices.insert((kind, device.id.clone()), device);
        }
        Value::Array(list)
    }

    /// Clears the starting marks after the host lock was
    /// poisoned by a panic mid-start: no start can still be
    /// running once that lock is free again, so a mark left
    /// set would report the protocol busy forever.
    pub fn clear_starting(&mut self) {
        self.starting = [false, false];
    }

    /// Whether any active session would hold the power-save
    /// blocker in the JavaScript sessions (playing or buffering).
    pub fn power_save_wanted(&self) -> bool {
        self.active
            .iter()
            .flatten()
            .any(|session| match &session.data {
                SessionData::Chrome(chrome) => {
                    chrome_session::should_block_power_save(&receiver_status(&chrome.status))
                }
                SessionData::Fcast(fcast) => fcast.state == FCAST_PLAYING,
            })
    }

    /// Starts presenting to a discovered receiver. The result is
    /// the JavaScript start shape; validation, busy, and receiver
    /// failures all come back as `{error, errorCode}` values.
    pub fn start(
        &mut self,
        owner_id: u64,
        kind: CastKind,
        payload: &chrome_session::CastStartRequest,
        on_progress: &mut dyn FnMut(&str),
    ) -> Value {
        let device = payload
            .device_id
            .as_ref()
            .and_then(|id| self.devices.get(&(kind, id.clone())))
            .cloned();
        if let Err(failure) = validate_presentation_start(kind, device.is_some(), payload) {
            return cast_error_value(&failure.0, failure.1);
        }
        let device = device.expect("validated device");
        let index = kind_index(kind);
        if self.active[index].is_some() || self.starting[index] {
            return cast_error_value("Another window is already casting", Some("CAST_BUSY"));
        }
        self.starting[index] = true;
        let started = match kind {
            CastKind::Chromecast => self
                .start_chrome(&device, payload, on_progress)
                .map(|(session, status)| (SessionData::Chrome(Box::new(session)), status)),
            CastKind::Fcast => self
                .start_fcast(&device, payload, on_progress)
                .map(|(session, status)| (SessionData::Fcast(Box::new(session)), status)),
        };
        self.starting[index] = false;
        match started {
            Ok((data, status)) => {
                let cast_id = media_token();
                self.active[index] = Some(PresentationSession {
                    owner_id,
                    cast_id: cast_id.clone(),
                    data,
                });
                json!({"castId": cast_id, "deviceName": device.name, "status": status})
            }
            Err(failure) => cast_error_value(&failure.0, failure.1),
        }
    }

    /// The renderer status for one owned session: the media state,
    /// `{connected: false}`, or a finished FCast playback error.
    pub fn status(&mut self, owner_id: u64, kind: CastKind, cast_id: &str) -> Value {
        let index = kind_index(kind);
        let Some(session) = self.owned_mut(index, owner_id, cast_id) else {
            if kind == CastKind::Fcast {
                if let Some((owner, finished_id, error)) = &self.finished_fcast {
                    if *owner == owner_id && finished_id == cast_id {
                        return json!({
                            "connected": false,
                            "error": error,
                            "errorCode": "CAST_LOAD_FAILED",
                        });
                    }
                }
            }
            return disconnected_value();
        };
        let value = match &mut session.data {
            SessionData::Chrome(chrome) => chrome.status(),
            SessionData::Fcast(fcast) => fcast.status(),
        };
        self.reap(index);
        value
    }

    /// One renderer control (`play`, `pause`, `seek`, `volume`,
    /// `mute`, `caption`), returning the media state or the
    /// JavaScript error shape.
    pub fn control(
        &mut self,
        owner_id: u64,
        kind: CastKind,
        cast_id: &str,
        action: &str,
        value: chrome_session::CastControlValue,
    ) -> Value {
        let index = kind_index(kind);
        let Some(session) = self.owned_mut(index, owner_id, cast_id) else {
            let message = match kind {
                CastKind::Chromecast => "Cast session is unavailable",
                CastKind::Fcast => "FCast session is unavailable",
            };
            return cast_error_value(message, Some("CAST_DISCONNECTED"));
        };
        let value = match &mut session.data {
            SessionData::Chrome(chrome) => chrome.control(action, value),
            SessionData::Fcast(fcast) => fcast.control(action, value),
        };
        self.reap(index);
        value
    }

    /// Stops one owned session and its media proxy, returning the
    /// last media state with `connected: false`.
    pub fn stop(&mut self, owner_id: u64, kind: CastKind, cast_id: &str) -> Value {
        let index = kind_index(kind);
        if self.owned_mut(index, owner_id, cast_id).is_none() {
            return disconnected_value();
        }
        let mut session = self.active[index].take().expect("owned session");
        let value = match &mut session.data {
            SessionData::Chrome(chrome) => chrome.stop(),
            SessionData::Fcast(fcast) => fcast.stop(),
        };
        self.remember_finished(session);
        value
    }

    /// Stops every session one owner holds, for a destroyed
    /// window, as `castIpc.js` does on `destroyed`.
    pub fn stop_owner(&mut self, owner_id: u64) -> Vec<Value> {
        let mut stopped = Vec::new();
        for kind in [CastKind::Chromecast, CastKind::Fcast] {
            let index = kind_index(kind);
            let cast_id = match &self.active[index] {
                Some(session) if session.owner_id == owner_id => session.cast_id.clone(),
                _ => continue,
            };
            stopped.push(self.stop(owner_id, kind, &cast_id));
        }
        stopped
    }

    fn owned_mut(
        &mut self,
        index: usize,
        owner_id: u64,
        cast_id: &str,
    ) -> Option<&mut PresentationSession> {
        self.active[index]
            .as_mut()
            .filter(|session| session.owner_id == owner_id && session.cast_id == cast_id)
    }

    /// Drops a session its receiver closed, keeping a finished
    /// FCast error for the next status call.
    fn reap(&mut self, index: usize) {
        if self.active[index]
            .as_ref()
            .is_some_and(PresentationSession::is_closed)
        {
            let session = self.active[index].take().expect("closed session");
            self.remember_finished(session);
        }
    }

    fn remember_finished(&mut self, session: PresentationSession) {
        if let SessionData::Fcast(fcast) = &session.data {
            if let Some(error) = &fcast.error {
                self.finished_fcast =
                    Some((session.owner_id, session.cast_id.clone(), error.clone()));
            }
        }
        // Dropping the session stops its media proxy and socket.
    }
}

/// The start validation both JavaScript sessions share, with the
/// FCast message and without its caption rules. The native relay
/// limits are checked here too, before any socket opens.
fn validate_presentation_start(
    kind: CastKind,
    device_known: bool,
    payload: &chrome_session::CastStartRequest,
) -> Result<(), CastFailure> {
    match kind {
        CastKind::Chromecast => {
            chrome_session::validate_cast_start(device_known, payload)
                .map_err(|error| (error.message().to_string(), Some(error.error_code())))?;
            if payload.captions.as_ref().is_some_and(|c| !c.is_empty()) {
                return Err((
                    "Cast subtitles are not available in the native shell yet".to_string(),
                    Some("CAST_INVALID_SUBTITLES"),
                ));
            }
        }
        CastKind::Fcast => {
            let title_ok = payload
                .title
                .as_deref()
                .is_some_and(|title| title.encode_utf16().count() <= 500);
            if !device_known
                || !chrome_session::cast_source_available(payload.source.as_ref())
                || !title_ok
                || !payload.start_seconds.is_finite()
                || payload.start_seconds < 0.0
                || payload.paused.is_none()
                || !payload.playback_rate.is_finite()
                || payload.playback_rate <= 0.0
            {
                return Err((
                    "Invalid FCast receiver or media".to_string(),
                    Some("CAST_INVALID_REQUEST"),
                ));
            }
        }
    }
    // The single-URL proxy cannot serve an inline manifest; refuse
    // it as an invalid request instead of failing mid-start.
    let source_url = payload
        .source
        .as_ref()
        .and_then(|source| source.url.as_deref())
        .unwrap_or("");
    if parse_http_url(source_url).is_err() {
        let message = match kind {
            CastKind::Chromecast => "Invalid Cast device or media",
            CastKind::Fcast => "Invalid FCast receiver or media",
        };
        return Err((message.to_string(), Some("CAST_INVALID_REQUEST")));
    }
    Ok(())
}

/// One live Chromecast presentation: the transport, its media
/// proxy, and the merged receiver status `chromecastSession.js`
/// keeps on the cast object.
struct ChromeSession {
    conn: ChromecastConnection,
    _proxy: MediaProxy,
    transport_id: Option<String>,
    receiver_session_id: Option<String>,
    media_session_id: Option<i64>,
    track_count: usize,
    status: Value,
    media_url: String,
    next_id: u64,
    last_heartbeat: Instant,
    closed: bool,
}

/// The core receiver-status view of the merged JSON status.
fn receiver_status(status: &Value) -> chrome_session::ReceiverStatus {
    chrome_session::ReceiverStatus {
        player_state: status["playerState"].as_str().map(str::to_string),
        extended_player_state: status["extendedStatus"]["playerState"]
            .as_str()
            .map(str::to_string),
        idle_reason: status["idleReason"].as_str().map(str::to_string),
        current_time: status["currentTime"].as_f64(),
        media_duration: status["media"]["duration"].as_f64(),
        volume_level: status["volume"]["level"].as_f64(),
        volume_muted: status["volume"]["muted"].as_bool(),
        active_track_ids: status["activeTrackIds"]
            .as_array()
            .map(|ids| ids.iter().filter_map(Value::as_i64).collect()),
    }
}

/// `mediaState` in `chromecastSession.js`, as the renderer JSON.
fn chrome_media_state(status: &Value, connected: bool) -> Value {
    let state = chrome_session::media_state(&receiver_status(status));
    json!({
        "connected": connected,
        "currentTime": state.current_time,
        "duration": state.duration,
        "paused": state.paused,
        "buffering": state.buffering,
        "ended": state.ended,
        "volume": state.volume,
        "muted": state.muted,
        "activeTrackIds": state.active_track_ids,
    })
}

/// Merges one MEDIA_STATUS entry into the kept status: the new
/// entry wins, `extendedStatus` is replaced outright (receivers
/// send it only while it applies), the receiver volume survives,
/// and media fields merge.
fn merge_chrome_status(status: &mut Value, entry: &Value) {
    let volume = status.get("volume").cloned();
    let mut media = status
        .get("media")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(new_media) = entry.get("media").and_then(Value::as_object) {
        for (key, value) in new_media {
            media.insert(key.clone(), value.clone());
        }
    }
    let mut merged = status.as_object().cloned().unwrap_or_default();
    if let Some(entry) = entry.as_object() {
        for (key, value) in entry {
            merged.insert(key.clone(), value.clone());
        }
    }
    match entry.get("extendedStatus") {
        Some(extended) => {
            merged.insert("extendedStatus".to_string(), extended.clone());
        }
        None => {
            merged.remove("extendedStatus");
        }
    }
    match volume {
        Some(volume) => {
            merged.insert("volume".to_string(), volume);
        }
        None => {
            merged.remove("volume");
        }
    }
    merged.insert("media".to_string(), Value::Object(media));
    *status = Value::Object(merged);
}

impl PresentationHost {
    fn start_chrome(
        &mut self,
        device: &CastDevice,
        payload: &chrome_session::CastStartRequest,
        on_progress: &mut dyn FnMut(&str),
    ) -> Result<(ChromeSession, Value), CastFailure> {
        let source = payload.source.as_ref().expect("validated source");
        let source_url = source.url.as_deref().expect("validated source URL");
        on_progress("connecting");
        let (conn, _local) =
            ChromecastConnection::connect(device).map_err(|error| (error, None))?;
        let proxy = start_media_proxy(source_url, &device.address.to_string())
            .map_err(|error| (error, None))?;
        let media_url = proxy.url.clone();
        let mut session = ChromeSession {
            conn,
            _proxy: proxy,
            transport_id: None,
            receiver_session_id: None,
            media_session_id: None,
            track_count: 0,
            status: json!({}),
            media_url,
            next_id: 1,
            last_heartbeat: Instant::now(),
            closed: false,
        };
        let started = session.launch(payload, on_progress);
        match started {
            Ok(status) => Ok((session, status)),
            Err(failure) => Err(failure),
        }
    }
}

impl ChromeSession {
    /// CONNECT, launch the Default Media Receiver if needed, and
    /// LOAD, in the JavaScript order. A LOAD the receiver answered
    /// but then rejected gets a STOP before the failure returns.
    fn launch(
        &mut self,
        payload: &chrome_session::CastStartRequest,
        on_progress: &mut dyn FnMut(&str),
    ) -> Result<Value, CastFailure> {
        let source = payload.source.as_ref().expect("validated source");
        self.send_nowait(
            CAST_NAMESPACE_CONNECTION,
            "receiver-0",
            json!({"type": "CONNECT"}),
        )?;
        on_progress("launching");
        let mut receiver = self.send_wait(
            CAST_NAMESPACE_RECEIVER,
            "receiver-0",
            json!({"type": "GET_STATUS"}),
        )?;
        let application = |receiver: &Value| {
            receiver["status"]["applications"]
                .as_array()
                .and_then(|apps| {
                    apps.iter()
                        .find(|app| app["appId"] == chrome_session::RECEIVER_APP)
                        .cloned()
                })
        };
        if application(&receiver).is_none() {
            receiver = self.send_wait(
                CAST_NAMESPACE_RECEIVER,
                "receiver-0",
                json!({"type": "LAUNCH", "appId": chrome_session::RECEIVER_APP}),
            )?;
        }
        let application = application(&receiver).ok_or_else(|| {
            (
                "Cast receiver could not launch".to_string(),
                Some("CAST_LAUNCH_FAILED"),
            )
        })?;
        let transport_id = application["transportId"].as_str().map(str::to_string);
        let receiver_session_id = application["sessionId"].as_str().map(str::to_string);
        let (Some(transport_id), Some(receiver_session_id)) = (transport_id, receiver_session_id)
        else {
            return Err((
                "Cast receiver could not launch".to_string(),
                Some("CAST_LAUNCH_FAILED"),
            ));
        };
        self.transport_id = Some(transport_id.clone());
        self.receiver_session_id = Some(receiver_session_id);
        self.send_nowait(
            CAST_NAMESPACE_CONNECTION,
            &transport_id,
            json!({"type": "CONNECT"}),
        )?;
        on_progress("loading");
        let result = self.send_wait(
            CAST_NAMESPACE_MEDIA,
            &transport_id,
            json!({
                "type": "LOAD",
                "currentTime": payload.start_seconds,
                "playbackRate": payload.playback_rate,
                "autoplay": !payload.paused.unwrap_or(false),
                "activeTrackIds": [],
                "media": {
                    "contentId": self.media_url,
                    "contentType": source.content_type,
                    "streamType": if payload.is_live { "LIVE" } else { "BUFFERED" },
                    "metadata": {"metadataType": 0, "title": payload.title},
                    "tracks": [],
                },
            }),
        )?;
        let entry = result["status"][0].clone();
        let media_session_id = entry["mediaSessionId"].as_i64();
        let idle =
            entry["playerState"] == "IDLE" && !chrome_session::is_loading(&receiver_status(&entry));
        if media_session_id.is_none() || idle {
            let _ = self.send_nowait(
                CAST_NAMESPACE_MEDIA,
                &transport_id,
                json!({"type": "STOP", "mediaSessionId": entry["mediaSessionId"]}),
            );
            return Err((
                "Cast media failed to load".to_string(),
                Some("CAST_LOAD_FAILED"),
            ));
        }
        if self.closed {
            return Err((
                "Cast device disconnected".to_string(),
                Some("CAST_DISCONNECTED"),
            ));
        }
        self.media_session_id = media_session_id;
        Ok(chrome_media_state(&self.status, true))
    }

    /// Folds one receiver message into the session, as the
    /// JavaScript `message` handler does. A CLOSE, an empty media
    /// status, or a status for another media session ends it.
    fn handle_message(&mut self, namespace: &str, payload: &Value) {
        if namespace == CAST_NAMESPACE_CONNECTION && payload["type"] == "CLOSE" {
            self.closed = true;
            return;
        }
        if namespace == CAST_NAMESPACE_RECEIVER
            && payload["type"] == "RECEIVER_STATUS"
            && !payload["status"]["volume"].is_null()
        {
            if let Some(status) = self.status.as_object_mut() {
                status.insert("volume".to_string(), payload["status"]["volume"].clone());
            }
        }
        if namespace != CAST_NAMESPACE_MEDIA || payload["type"] != "MEDIA_STATUS" {
            return;
        }
        let entry = &payload["status"][0];
        if entry.is_null() {
            if self.media_session_id.is_some() {
                self.closed = true;
            }
            return;
        }
        if let Some(media_session_id) = self.media_session_id {
            let content_id = entry["media"]["contentId"].as_str();
            if entry["mediaSessionId"].as_i64() != Some(media_session_id)
                || content_id.is_some_and(|id| id != self.media_url)
            {
                self.closed = true;
                return;
            }
        }
        merge_chrome_status(&mut self.status, entry);
    }

    /// Sends with the helper's request-id discipline and waits up
    /// to its eight seconds for the matching response, folding
    /// unsolicited status messages in on the way.
    fn send_wait(
        &mut self,
        namespace: &str,
        destination: &str,
        mut payload: Value,
    ) -> Result<Value, CastFailure> {
        let id = self.next_id;
        self.next_id += 1;
        payload["requestId"] = json!(id);
        self.conn
            .send_json("sender-0", destination, namespace, &payload)
            .map_err(|error| (error, Some("CAST_DISCONNECTED")))?;
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err((
                    "Cast device did not respond".to_string(),
                    Some("CAST_TIMEOUT"),
                ));
            }
            let message = match self.conn.recv(remaining) {
                Ok(Some(message)) => message,
                Ok(None) => {
                    return Err((
                        "Cast device did not respond".to_string(),
                        Some("CAST_TIMEOUT"),
                    ))
                }
                Err(error) => {
                    self.closed = true;
                    return Err((error, Some("CAST_DISCONNECTED")));
                }
            };
            let Some(payload) = message
                .payload_utf8
                .as_deref()
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
            else {
                self.closed = true;
                return Err((
                    "Cast device disconnected".to_string(),
                    Some("CAST_DISCONNECTED"),
                ));
            };
            self.handle_message(&message.namespace, &payload);
            if message.namespace == namespace && payload["requestId"].as_u64() == Some(id) {
                let code = match payload["type"].as_str() {
                    Some("INVALID_REQUEST") => Some("CAST_INVALID_REQUEST"),
                    Some("LOAD_FAILED") => Some("CAST_LOAD_FAILED"),
                    Some("LAUNCH_ERROR") => Some("CAST_LAUNCH_FAILED"),
                    _ => None,
                };
                if let Some(code) = code {
                    return Err((
                        format!("Cast {}", payload["type"].as_str().unwrap_or_default()),
                        Some(code),
                    ));
                }
                return Ok(payload);
            }
            if self.closed {
                return Err((
                    "Cast device disconnected".to_string(),
                    Some("CAST_DISCONNECTED"),
                ));
            }
        }
    }

    fn send_nowait(
        &mut self,
        namespace: &str,
        destination: &str,
        mut payload: Value,
    ) -> Result<(), CastFailure> {
        payload["requestId"] = json!(self.next_id);
        self.next_id += 1;
        self.conn
            .send_json("sender-0", destination, namespace, &payload)
            .map_err(|error| {
                self.closed = true;
                (error, Some("CAST_DISCONNECTED"))
            })
    }

    /// Reads whatever the receiver already sent. A zero timeout
    /// never reads the socket, so each pass waits briefly.
    fn drain(&mut self) {
        loop {
            match self.conn.recv(Duration::from_millis(5)) {
                Ok(Some(message)) => {
                    if let Some(payload) = message
                        .payload_utf8
                        .as_deref()
                        .and_then(|text| serde_json::from_str::<Value>(text).ok())
                    {
                        self.handle_message(&message.namespace, &payload);
                    } else {
                        self.closed = true;
                    }
                }
                Ok(None) => break,
                Err(_) => {
                    self.closed = true;
                    break;
                }
            }
            if self.closed {
                break;
            }
        }
    }

    /// The five-second JavaScript heartbeat, run from status and
    /// control calls: PING, then confirm our receiver session is
    /// still the running application.
    fn heartbeat(&mut self) {
        if self.closed || self.last_heartbeat.elapsed() < Duration::from_secs(5) {
            return;
        }
        self.last_heartbeat = Instant::now();
        if self
            .send_nowait(
                CAST_NAMESPACE_HEARTBEAT,
                "receiver-0",
                json!({"type": "PING"}),
            )
            .is_err()
        {
            return;
        }
        match self.send_wait(
            CAST_NAMESPACE_RECEIVER,
            "receiver-0",
            json!({"type": "GET_STATUS"}),
        ) {
            Ok(receiver) => {
                let alive = receiver["status"]["applications"]
                    .as_array()
                    .is_some_and(|apps| {
                        apps.iter().any(|app| {
                            app["sessionId"].as_str() == self.receiver_session_id.as_deref()
                        })
                    });
                if !alive {
                    self.closed = true;
                }
            }
            Err(_) => self.closed = true,
        }
    }

    fn status(&mut self) -> Value {
        self.drain();
        self.heartbeat();
        if self.closed {
            return chrome_media_state(&self.status, false);
        }
        let transport_id = self.transport_id.clone().unwrap_or_default();
        match self.send_wait(
            CAST_NAMESPACE_MEDIA,
            &transport_id,
            json!({"type": "GET_STATUS"}),
        ) {
            Ok(_) => {
                if chrome_session::status_means_disconnected(&receiver_status(&self.status)) {
                    self.closed = true;
                }
                chrome_media_state(&self.status, !self.closed)
            }
            Err(_) => {
                self.closed = true;
                chrome_media_state(&self.status, false)
            }
        }
    }

    fn control(&mut self, action: &str, value: chrome_session::CastControlValue) -> Value {
        self.drain();
        self.heartbeat();
        if self.closed {
            return cast_error_value("Cast session is unavailable", Some("CAST_DISCONNECTED"));
        }
        let payload = match chrome_session::cast_control_payload(
            action,
            value,
            self.media_session_id.unwrap_or(0),
            self.status["playerState"].as_str(),
            self.track_count,
        ) {
            Ok(payload) => payload,
            Err(error) => {
                return cast_error_value(
                    chrome_session::cast_control_error_message(action),
                    Some(error.error_code()),
                )
            }
        };
        let (namespace, destination, body) = match payload {
            chrome_session::CastControl::Media {
                message_type,
                media_session_id,
                current_time,
                resume_state,
                active_track_ids,
            } => {
                let mut body = json!({
                    "type": message_type,
                    "mediaSessionId": media_session_id,
                });
                if let Some(current_time) = current_time {
                    body["currentTime"] = json!(current_time);
                }
                if let Some(resume_state) = resume_state {
                    body["resumeState"] = json!(resume_state);
                }
                if let Some(active_track_ids) = active_track_ids {
                    body["activeTrackIds"] = json!(active_track_ids);
                }
                (
                    CAST_NAMESPACE_MEDIA,
                    self.transport_id.clone().unwrap_or_default(),
                    body,
                )
            }
            chrome_session::CastControl::ReceiverVolume { level, muted } => {
                let mut volume = json!({});
                if let Some(level) = level {
                    volume["level"] = json!(level);
                }
                if let Some(muted) = muted {
                    volume["muted"] = json!(muted);
                }
                (
                    CAST_NAMESPACE_RECEIVER,
                    "receiver-0".to_string(),
                    json!({"type": "SET_VOLUME", "volume": volume}),
                )
            }
        };
        match self.send_wait(namespace, &destination, body) {
            Ok(_) if !self.closed => chrome_media_state(&self.status, true),
            Ok(_) => cast_error_value("Cast session is unavailable", Some("CAST_DISCONNECTED")),
            Err(failure) => cast_error_value(&failure.0, failure.1),
        }
    }

    fn stop(&mut self) -> Value {
        let transport_id = self.transport_id.clone().unwrap_or_default();
        // A failed status request goes straight to cleanup instead
        // of waiting through another timeout, as in JavaScript.
        if self
            .send_wait(
                CAST_NAMESPACE_MEDIA,
                &transport_id,
                json!({"type": "GET_STATUS"}),
            )
            .is_ok()
            && !self.closed
        {
            let _ = self.send_wait(
                CAST_NAMESPACE_MEDIA,
                &transport_id,
                json!({"type": "STOP", "mediaSessionId": self.media_session_id}),
            );
        }
        self.closed = true;
        chrome_media_state(&self.status, false)
    }
}

const FCAST_IDLE: i64 = 0;
const FCAST_PLAYING: i64 = 1;
const FCAST_PAUSED: i64 = 2;

/// One live FCast presentation, the cast object of
/// `fcastSession.js` with its socket and media proxy.
struct FcastSession {
    conn: FcastConnection,
    _proxy: Option<MediaProxy>,
    media_url: Option<String>,
    version: i64,
    receiver_version: Option<i64>,
    state: i64,
    time: f64,
    duration: f64,
    volume: f64,
    muted: bool,
    unmuted_volume: f64,
    loading: bool,
    started: bool,
    ended: bool,
    error: Option<String>,
    last_packet: Instant,
    pinged: bool,
    closed: bool,
}

impl FcastSession {
    /// `mediaState` in `fcastSession.js`, as the renderer JSON.
    fn media_state(&self, connected: bool) -> Value {
        json!({
            "connected": connected,
            "currentTime": self.time,
            "duration": self.duration,
            "paused": self.state != FCAST_PLAYING,
            "buffering": false,
            "ended": self.ended,
            "volume": if self.muted { self.unmuted_volume } else { self.volume },
            "muted": self.muted,
            "activeTrackIds": [],
        })
    }

    /// `handlePacket` in `fcastSession.js`.
    fn handle_packet(&mut self, opcode: u8, body: Option<&Value>) {
        self.last_packet = Instant::now();
        self.pinged = false;
        match opcode {
            fcast_opcode::VERSION => {
                if self.receiver_version.is_none() {
                    if let Some(version) = body.and_then(|body| body["version"].as_i64()) {
                        if version > 0 {
                            self.receiver_version = Some(version);
                        }
                    }
                }
            }
            fcast_opcode::PING => {
                let _ = self.conn.send(fcast_opcode::PONG, None);
            }
            fcast_opcode::PLAYBACK_UPDATE => {
                let Some(body) = body else { return };
                let Some(state) = body["state"].as_i64() else {
                    return;
                };
                if ![FCAST_IDLE, FCAST_PLAYING, FCAST_PAUSED].contains(&state) {
                    return;
                }
                // Idle updates carry no position; keep the last one.
                if state != FCAST_IDLE {
                    if let Some(time) = body["time"].as_f64().filter(|t| t.is_finite() && *t >= 0.0)
                    {
                        self.time = time;
                    }
                    if let Some(duration) = body["duration"]
                        .as_f64()
                        .filter(|d| d.is_finite() && *d >= 0.0)
                    {
                        self.duration = duration;
                    }
                }
                self.state = state;
                // The Android receiver reports playing with no
                // position or duration while it buffers.
                if self.loading
                    && state != FCAST_IDLE
                    && (body["duration"].as_f64().unwrap_or(0.0) > 0.0
                        || body["time"].as_f64().unwrap_or(0.0) > 0.0)
                {
                    self.started = true;
                }
                if !self.started {
                    return;
                }
                // Receivers pause at the end; receivers without
                // events only report this.
                let finished = self.duration > 0.0 && self.time >= self.duration - 0.5;
                if state == FCAST_PAUSED && finished {
                    self.ended = true;
                } else if state == FCAST_IDLE && !self.ended && !finished {
                    self.closed = true;
                }
            }
            fcast_opcode::VOLUME_UPDATE => {
                if let Some(volume) = body
                    .and_then(|body| body["volume"].as_f64())
                    .filter(|v| v.is_finite())
                {
                    self.volume = volume.clamp(0.0, 1.0);
                    if self.volume > 0.0 {
                        self.muted = false;
                    }
                }
            }
            fcast_opcode::PLAYBACK_ERROR => {
                let message = body
                    .and_then(|body| body["message"].as_str())
                    .filter(|message| !message.is_empty())
                    .map(|message| message.chars().take(512).collect::<String>())
                    .unwrap_or_else(|| "FCast playback failed".to_string());
                self.error = Some(message);
                if self.started {
                    self.closed = true;
                }
            }
            fcast_opcode::PLAY_UPDATE => {
                // Another sender replaced this video.
                if self.started {
                    if let Some(url) = body.and_then(|body| body["playData"]["url"].as_str()) {
                        if Some(url) != self.media_url.as_deref() {
                            self.closed = true;
                        }
                    }
                }
            }
            fcast_opcode::EVENT if self.started => {
                if let Some(body) = body {
                    let item_url = body["event"]["item"]["url"].as_str();
                    if body["event"]["type"].as_i64() == Some(1)
                        && (item_url.is_none() || item_url == self.media_url.as_deref())
                    {
                        self.ended = true;
                    }
                }
            }
            _ => {}
        }
    }

    /// Reads whatever the receiver already sent. A zero timeout
    /// never reads the socket, so each pass waits briefly.
    fn pump(&mut self) {
        loop {
            match self.conn.recv(Duration::from_millis(5)) {
                Ok(Some((opcode, body))) => self.handle_packet(opcode, body.as_ref()),
                Ok(None) => break,
                Err(_) => {
                    self.closed = true;
                    break;
                }
            }
            if self.closed {
                break;
            }
        }
    }

    /// The one-second JavaScript heartbeat, run from status and
    /// control calls: ping after three quiet seconds, give up
    /// after nine. Version 1 receivers have no ping.
    fn heartbeat(&mut self) {
        if self.closed || self.version < 2 {
            return;
        }
        let idle = self.last_packet.elapsed();
        if idle >= Duration::from_secs(9) {
            self.closed = true;
        } else if idle >= Duration::from_secs(3) && !self.pinged {
            self.pinged = true;
            if self.conn.send(fcast_opcode::PING, None).is_err() {
                self.closed = true;
            }
        }
    }

    fn status(&mut self) -> Value {
        self.pump();
        self.heartbeat();
        if self.closed {
            return match &self.error {
                Some(error) => json!({
                    "connected": false,
                    "error": error,
                    "errorCode": "CAST_LOAD_FAILED",
                }),
                None => disconnected_value(),
            };
        }
        self.media_state(true)
    }

    fn control(&mut self, action: &str, value: chrome_session::CastControlValue) -> Value {
        self.pump();
        self.heartbeat();
        if self.closed {
            return cast_error_value("FCast session is unavailable", Some("CAST_DISCONNECTED"));
        }
        use chrome_session::CastControlValue as ControlValue;
        let sent = match (action, value) {
            ("play", _) => self.conn.send(fcast_opcode::RESUME, None).map(|()| {
                self.state = FCAST_PLAYING;
            }),
            ("pause", _) => self.conn.send(fcast_opcode::PAUSE, None).map(|()| {
                self.state = FCAST_PAUSED;
            }),
            ("seek", ControlValue::Number(seconds)) if seconds.is_finite() && seconds >= 0.0 => {
                self.conn
                    .send(fcast_opcode::SEEK, Some(&json!({"time": seconds})))
                    .map(|()| {
                        self.time = seconds;
                        self.ended = false;
                    })
            }
            ("seek", _) => {
                return cast_error_value(
                    "Invalid FCast seek position",
                    Some("CAST_INVALID_REQUEST"),
                )
            }
            ("volume", ControlValue::Number(level))
                if level.is_finite() && (0.0..=1.0).contains(&level) =>
            {
                self.conn
                    .send(fcast_opcode::SET_VOLUME, Some(&json!({"volume": level})))
                    .map(|()| {
                        self.volume = level;
                        self.muted = false;
                    })
            }
            ("volume", _) => {
                return cast_error_value("Invalid FCast volume", Some("CAST_INVALID_REQUEST"))
            }
            ("mute", ControlValue::Bool(muted)) => {
                if muted == self.muted {
                    Ok(())
                } else {
                    // FCast has no mute; restore the volume after.
                    if muted {
                        self.unmuted_volume = self.volume;
                    }
                    let level = if muted { 0.0 } else { self.unmuted_volume };
                    self.conn
                        .send(fcast_opcode::SET_VOLUME, Some(&json!({"volume": level})))
                        .map(|()| {
                            self.volume = level;
                            self.muted = muted;
                        })
                }
            }
            ("mute", _) => {
                return cast_error_value("Invalid FCast mute state", Some("CAST_INVALID_REQUEST"))
            }
            _ => {
                return cast_error_value("Unsupported FCast control", Some("CAST_INVALID_REQUEST"))
            }
        };
        if let Err(error) = sent {
            self.closed = true;
            return cast_error_value(&error, Some("CAST_DISCONNECTED"));
        }
        self.pump();
        if self.closed {
            return cast_error_value("FCast session is unavailable", Some("CAST_DISCONNECTED"));
        }
        self.media_state(true)
    }

    fn stop(&mut self) -> Value {
        let state = self.media_state(false);
        let _ = self.conn.send(fcast_opcode::STOP, None);
        self.closed = true;
        state
    }
}

impl PresentationHost {
    fn start_fcast(
        &mut self,
        device: &CastDevice,
        payload: &chrome_session::CastStartRequest,
        on_progress: &mut dyn FnMut(&str),
    ) -> Result<(FcastSession, Value), CastFailure> {
        let source = payload.source.as_ref().expect("validated source");
        let source_url = source.url.as_deref().expect("validated source URL");
        on_progress("connecting");
        let (conn, _local) =
            FcastConnection::connect(device).map_err(|error| (error, Some("CAST_TIMEOUT")))?;
        let mut session = FcastSession {
            conn,
            _proxy: None,
            media_url: None,
            version: 2,
            receiver_version: None,
            state: FCAST_IDLE,
            time: payload.start_seconds,
            duration: 0.0,
            volume: 1.0,
            muted: false,
            unmuted_volume: 1.0,
            loading: false,
            started: false,
            ended: false,
            error: None,
            last_packet: Instant::now(),
            pinged: false,
            closed: false,
        };
        let started = session.launch(device, payload, source_url, &self.app_version, on_progress);
        match started {
            Ok(status) => Ok((session, status)),
            Err(failure) => {
                if session.loading && !session.closed {
                    let _ = session.conn.send(fcast_opcode::STOP, None);
                }
                Err(failure)
            }
        }
    }
}

impl FcastSession {
    /// Version handshake, media proxy, PLAY, and the wait for the
    /// receiver to report playback, in the JavaScript order.
    fn launch(
        &mut self,
        device: &CastDevice,
        payload: &chrome_session::CastStartRequest,
        source_url: &str,
        app_version: &Option<String>,
        on_progress: &mut dyn FnMut(&str),
    ) -> Result<Value, CastFailure> {
        let source = payload.source.as_ref().expect("validated source");
        self.conn
            .send(fcast_opcode::VERSION, Some(&json!({"version": 3})))
            .map_err(|error| (error, Some("CAST_DISCONNECTED")))?;
        // Receivers announce their version on connect; early v2
        // receivers may not, so this wait may simply time out.
        let deadline = Instant::now() + Duration::from_secs(3);
        while self.receiver_version.is_none() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            match self.conn.recv(remaining) {
                Ok(Some((opcode, body))) => self.handle_packet(opcode, body.as_ref()),
                Ok(None) => break,
                Err(error) => {
                    self.closed = true;
                    return Err((error, Some("CAST_DISCONNECTED")));
                }
            }
            if let Some(error) = &self.error {
                return Err((error.clone(), Some("CAST_LOAD_FAILED")));
            }
        }
        self.version = 3.min(self.receiver_version.unwrap_or(2));
        if self.version >= 3 {
            let mut initial = json!({"appName": "OpenTubeX"});
            if let Some(app_version) = app_version {
                initial["appVersion"] = json!(app_version);
            }
            self.conn
                .send(fcast_opcode::INITIAL, Some(&initial))
                .map_err(|error| (error, Some("CAST_DISCONNECTED")))?;
            self.conn
                .send(
                    fcast_opcode::SUBSCRIBE_EVENT,
                    Some(&json!({"event": {"type": 1}})),
                )
                .map_err(|error| (error, Some("CAST_DISCONNECTED")))?;
        }
        let proxy = start_media_proxy(source_url, &device.address.to_string())
            .map_err(|error| (error, None))?;
        self.media_url = Some(proxy.url.clone());
        self._proxy = Some(proxy);
        on_progress("loading");
        self.loading = true;
        // The Android receiver only recognizes this HLS type with
        // its exact casing.
        let container = if source.content_type == "application/x-mpegurl" {
            "application/vnd.apple.mpegurl"
        } else {
            &source.content_type
        };
        let mut play = json!({
            "container": container,
            "url": self.media_url,
            "speed": payload.playback_rate,
        });
        // Live streams start at their live edge.
        if !payload.is_live {
            play["time"] = json!(payload.start_seconds);
        }
        if self.version >= 3 {
            play["metadata"] = json!({"type": 0, "title": payload.title});
        }
        self.conn
            .send(fcast_opcode::PLAY, Some(&play))
            .map_err(|error| (error, Some("CAST_DISCONNECTED")))?;
        // FCast has no load response: wait for the receiver to
        // report playback, up to the JavaScript thirty seconds.
        let deadline = Instant::now() + Duration::from_secs(30);
        while !self.started {
            if let Some(error) = &self.error {
                return Err((error.clone(), Some("CAST_LOAD_FAILED")));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err((
                    "FCast receiver did not start playback".to_string(),
                    Some("CAST_TIMEOUT"),
                ));
            }
            match self.conn.recv(remaining) {
                Ok(Some((opcode, body))) => self.handle_packet(opcode, body.as_ref()),
                Ok(None) => {
                    return Err((
                        "FCast receiver did not start playback".to_string(),
                        Some("CAST_TIMEOUT"),
                    ))
                }
                Err(error) => {
                    self.closed = true;
                    return Err((error, Some("CAST_DISCONNECTED")));
                }
            }
        }
        if payload.paused == Some(true) {
            self.conn
                .send(fcast_opcode::PAUSE, None)
                .map_err(|error| (error, Some("CAST_DISCONNECTED")))?;
            self.state = FCAST_PAUSED;
        }
        if self.closed {
            return Err((
                "FCast receiver disconnected".to_string(),
                Some("CAST_DISCONNECTED"),
            ));
        }
        Ok(self.media_state(true))
    }
}

#[cfg(test)]
mod presentation_tests {
    use super::*;
    use chrome_session::{CastControlValue, CastSource, CastStartRequest};

    fn request(device_id: &str) -> CastStartRequest {
        CastStartRequest {
            device_id: Some(device_id.to_string()),
            source: Some(CastSource {
                content_type: "video/mp4".to_string(),
                url: Some("http://127.0.0.1:9/video.mp4".to_string()),
            }),
            title: Some("A title".to_string()),
            start_seconds: 0.0,
            paused: Some(false),
            playback_rate: 1.0,
            captions: None,
            caption_index: None,
            is_live: false,
        }
    }

    fn device(kind: CastKind, port: u16) -> CastDevice {
        CastDevice {
            kind,
            id: "receiver-1".to_string(),
            name: "Living room".to_string(),
            address: Ipv4Addr::LOCALHOST,
            port,
            model: None,
        }
    }

    #[test]
    fn chrome_status_merge_keeps_volume_and_drops_stale_extended() {
        let mut status = json!({
            "playerState": "BUFFERING",
            "volume": {"level": 0.4, "muted": true},
            "media": {"duration": 90.0, "contentId": "http://x/v"},
            "extendedStatus": {"playerState": "LOADING"},
        });
        merge_chrome_status(
            &mut status,
            &json!({
                "playerState": "IDLE",
                "idleReason": "FINISHED",
                "currentTime": 90.0,
                "media": {"duration": 91.0},
            }),
        );
        assert!(status.get("extendedStatus").is_none());
        assert_eq!(status["volume"]["level"], json!(0.4));
        assert_eq!(status["media"]["contentId"], json!("http://x/v"));
        let state = chrome_media_state(&status, true);
        assert_eq!(state["ended"], json!(true));
        assert_eq!(state["paused"], json!(true));
        assert_eq!(state["duration"], json!(91.0));
        assert_eq!(state["muted"], json!(true));

        // Google TV loading: IDLE with an extended LOADING state
        // is buffering, not paused.
        let loading = json!({
            "playerState": "IDLE",
            "extendedStatus": {"playerState": "LOADING"},
        });
        let state = chrome_media_state(&loading, true);
        assert_eq!(state["buffering"], json!(true));
        assert_eq!(state["paused"], json!(false));
    }

    #[test]
    fn host_validation_and_owner_shapes_match_javascript() {
        let mut host = PresentationHost::default();
        let list = host.register_devices(CastKind::Fcast, vec![device(CastKind::Fcast, 9)]);
        assert_eq!(list, json!([{"id": "receiver-1", "name": "Living room"}]));

        // Unknown device, then a known device with a bad source:
        // both refuse before any socket opens.
        let mut stages = Vec::new();
        let result = host.start(1, CastKind::Fcast, &request("missing"), &mut |stage| {
            stages.push(stage.to_string())
        });
        assert_eq!(result["error"], json!("Invalid FCast receiver or media"));
        assert_eq!(result["errorCode"], json!("CAST_INVALID_REQUEST"));
        assert!(stages.is_empty());

        let mut bad = request("receiver-1");
        bad.source = Some(CastSource {
            content_type: "video/mp4".to_string(),
            url: Some("data:video/mp4;base64,AAAA".to_string()),
        });
        let result = host.start(1, CastKind::Fcast, &bad, &mut |_| {});
        assert_eq!(result["errorCode"], json!("CAST_INVALID_REQUEST"));

        // Captions are refused, not leaked to the receiver.
        host.register_devices(CastKind::Chromecast, vec![device(CastKind::Chromecast, 9)]);
        let mut captioned = request("receiver-1");
        captioned.captions = Some(vec![chrome_session::CastCaption {
            url: Some("https://example.com/en.vtt".to_string()),
            label: Some("English".to_string()),
            language: Some("en".to_string()),
        }]);
        let result = host.start(1, CastKind::Chromecast, &captioned, &mut |_| {});
        assert_eq!(result["errorCode"], json!("CAST_INVALID_SUBTITLES"));

        assert_eq!(
            host.status(1, CastKind::Fcast, "nope"),
            json!({"connected": false})
        );
        assert_eq!(
            host.control(1, CastKind::Fcast, "nope", "play", CastControlValue::None),
            json!({"error": "FCast session is unavailable", "errorCode": "CAST_DISCONNECTED"})
        );
        assert_eq!(
            host.stop(1, CastKind::Chromecast, "nope"),
            json!({"connected": false})
        );
        assert!(!host.power_save_wanted());
    }

    #[test]
    fn discovery_flood_is_capped_before_it_is_remembered_or_listed() {
        let named = |kind: CastKind, id: usize, name: String, port: u16| CastDevice {
            kind,
            id: format!("receiver-{id}"),
            name,
            address: Ipv4Addr::LOCALHOST,
            port,
            model: None,
        };

        // The browse collection itself stops at its cap, however
        // many unique ids the LAN floods it with, and still
        // dedupes and filters by protocol below the cap.
        let mut collected = Vec::new();
        collect_discovered(
            &mut collected,
            CastKind::Fcast,
            (0..MAX_DISCOVERED_DEVICES * 3)
                .map(|id| named(CastKind::Fcast, id, format!("Receiver {id:04}"), 46899)),
        );
        assert_eq!(collected.len(), MAX_DISCOVERED_DEVICES);
        collect_discovered(
            &mut collected,
            CastKind::Fcast,
            [
                named(CastKind::Fcast, 0, "Duplicate".to_string(), 1),
                named(CastKind::Chromecast, 9999, "Other".to_string(), 2),
            ],
        );
        assert_eq!(collected.len(), MAX_DISCOVERED_DEVICES);

        // Registering a round directly (past the picker
        // boundary's cleaning) still lists and remembers at
        // most the picker's cap, once per id, with the first
        // answer in name order winning a duplicate id instead
        // of the later address silently replacing it.
        let mut host = PresentationHost::default();
        let mut flood: Vec<CastDevice> = (0..MAX_REGISTERED_DEVICES * 3)
            .map(|id| named(CastKind::Fcast, id, format!("Receiver {id:04}"), 46899))
            .collect();
        flood.push(named(CastKind::Fcast, 0, "Aardvark".to_string(), 1111));
        flood.push(named(CastKind::Fcast, 0, "Zebra".to_string(), 2222));
        let list = host.register_devices(CastKind::Fcast, flood);
        let entries = list.as_array().expect("picker list");
        assert_eq!(entries.len(), MAX_REGISTERED_DEVICES);
        assert_eq!(entries[0], json!({"id": "receiver-0", "name": "Aardvark"}));
        let ids: Vec<&str> = entries
            .iter()
            .map(|entry| entry["id"].as_str().expect("id"))
            .collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
        assert_eq!(host.devices.len(), MAX_REGISTERED_DEVICES);
        assert_eq!(
            host.devices[&(CastKind::Fcast, "receiver-0".to_string())].port,
            1111
        );
    }

    /// A fake FCast receiver on loopback: answers the version
    /// handshake, reports playback after PLAY, and records the
    /// opcodes it receives. `fail_after_start` adds a playback
    /// error right after the first update.
    fn fake_fcast_receiver(fail_after_start: bool) -> (u16, Arc<Mutex<Vec<u8>>>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&seen);
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = opentubex_core::fcast::FcastPacketReader::new();
            let mut buffer = [0u8; 4096];
            loop {
                let read = match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => read,
                };
                let packets = reader.push(&buffer[..read]).unwrap();
                for (opcode, body) in packets {
                    recorded.lock().unwrap().push(opcode);
                    let send = |stream: &mut TcpStream, opcode: u8, body: Option<Value>| {
                        let encoded = body.map(|value| value.to_string());
                        let packet = opentubex_core::fcast::encode_fcast_packet(
                            opcode,
                            encoded.as_deref().map(str::as_bytes),
                        )
                        .unwrap();
                        stream.write_all(&packet).unwrap();
                    };
                    match opcode {
                        fcast_opcode::VERSION => send(
                            &mut stream,
                            fcast_opcode::VERSION,
                            Some(json!({"version": 3})),
                        ),
                        fcast_opcode::PLAY => {
                            let play: Value =
                                serde_json::from_slice(body.as_deref().unwrap()).unwrap();
                            assert_eq!(play["container"], json!("video/mp4"));
                            assert!(play["url"].as_str().unwrap().ends_with("/video.mp4"));
                            assert_eq!(play["metadata"]["title"], json!("A title"));
                            send(
                                &mut stream,
                                fcast_opcode::PLAYBACK_UPDATE,
                                Some(json!({"state": 1, "time": 5.0, "duration": 100.0})),
                            );
                            send(
                                &mut stream,
                                fcast_opcode::VOLUME_UPDATE,
                                Some(json!({"volume": 0.8})),
                            );
                            if fail_after_start {
                                send(
                                    &mut stream,
                                    fcast_opcode::PLAYBACK_ERROR,
                                    Some(json!({"message": "boom"})),
                                );
                            }
                        }
                        fcast_opcode::STOP => return,
                        _ => {}
                    }
                }
            }
        });
        (port, seen)
    }

    #[test]
    fn fcast_presentation_lifecycle_against_fake_receiver() {
        let (port, seen) = fake_fcast_receiver(false);
        let mut host = PresentationHost::new(Some("0.0.0-test".to_string()));
        host.register_devices(CastKind::Fcast, vec![device(CastKind::Fcast, port)]);
        let mut stages = Vec::new();
        let started = host.start(7, CastKind::Fcast, &request("receiver-1"), &mut |stage| {
            stages.push(stage.to_string())
        });
        assert_eq!(stages, ["connecting", "loading"]);
        assert_eq!(started["deviceName"], json!("Living room"));
        assert_eq!(started["status"]["connected"], json!(true));
        assert_eq!(started["status"]["currentTime"], json!(5.0));
        assert_eq!(started["status"]["duration"], json!(100.0));
        assert_eq!(started["status"]["paused"], json!(false));
        let cast_id = started["castId"].as_str().unwrap().to_string();
        assert!(host.power_save_wanted());

        // Another owner cannot see or control this session, and a
        // second start on the same protocol is busy.
        assert_eq!(
            host.status(8, CastKind::Fcast, &cast_id),
            json!({"connected": false})
        );
        let busy = host.start(7, CastKind::Fcast, &request("receiver-1"), &mut |_| {});
        assert_eq!(busy["errorCode"], json!("CAST_BUSY"));

        let paused = host.control(
            7,
            CastKind::Fcast,
            &cast_id,
            "pause",
            CastControlValue::None,
        );
        assert_eq!(paused["paused"], json!(true));
        assert!(!host.power_save_wanted());
        let sought = host.control(
            7,
            CastKind::Fcast,
            &cast_id,
            "seek",
            CastControlValue::Number(42.0),
        );
        assert_eq!(sought["currentTime"], json!(42.0));
        assert_eq!(sought["volume"], json!(0.8));
        let muted = host.control(
            7,
            CastKind::Fcast,
            &cast_id,
            "mute",
            CastControlValue::Bool(true),
        );
        assert_eq!(muted["muted"], json!(true));
        assert_eq!(muted["volume"], json!(0.8));
        let invalid = host.control(
            7,
            CastKind::Fcast,
            &cast_id,
            "seek",
            CastControlValue::Number(-1.0),
        );
        assert_eq!(invalid["error"], json!("Invalid FCast seek position"));

        let stopped = host.stop(7, CastKind::Fcast, &cast_id);
        assert_eq!(stopped["connected"], json!(false));
        assert_eq!(stopped["currentTime"], json!(42.0));
        assert_eq!(
            host.status(7, CastKind::Fcast, &cast_id),
            json!({"connected": false})
        );
        let seen = seen.lock().unwrap().clone();
        assert_eq!(
            seen,
            [
                fcast_opcode::VERSION,
                fcast_opcode::INITIAL,
                fcast_opcode::SUBSCRIBE_EVENT,
                fcast_opcode::PLAY,
                fcast_opcode::PAUSE,
                fcast_opcode::SEEK,
                fcast_opcode::SET_VOLUME,
                fcast_opcode::STOP,
            ]
        );
    }

    #[test]
    fn fcast_playback_error_is_reported_by_status_after_cleanup() {
        let (port, _seen) = fake_fcast_receiver(true);
        let mut host = PresentationHost::default();
        host.register_devices(CastKind::Fcast, vec![device(CastKind::Fcast, port)]);
        let started = host.start(3, CastKind::Fcast, &request("receiver-1"), &mut |_| {});
        let cast_id = started["castId"].as_str().unwrap().to_string();
        let mut status = host.status(3, CastKind::Fcast, &cast_id);
        for _ in 0..40 {
            if status["error"] == json!("boom") {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
            status = host.status(3, CastKind::Fcast, &cast_id);
        }
        assert_eq!(
            status,
            json!({
                "connected": false,
                "error": "boom",
                "errorCode": "CAST_LOAD_FAILED",
            })
        );
        // The finished error stays available to its owner only.
        assert_eq!(
            host.status(4, CastKind::Fcast, &cast_id),
            json!({"connected": false})
        );
    }
}

#[cfg(test)]
mod cast_tests {
    use super::*;

    // Fixture Cast chain generated with OpenSSL for these tests
    // only (throwaway keys): root and intermediate signed with
    // SHA1WithRSA like the real Cast PKI, device with
    // SHA256WithRSA, an audio-only variant of the device
    // certificate, and a two-day self-signed EC peer certificate
    // shaped like a receiver's ephemeral TLS certificate. The
    // anchor signatures below are OpenSSL's RSASSA-PKCS1-v1_5
    // over b"challenge nonce!" plus the peer certificate DER, so
    // the hand-rolled hash and RSA code is checked against an
    // outside implementation, not only against itself.
    // FIXTURE_NOW is one hour after the peer certificate's
    // notBefore (2026-12-23 07:25:42 UTC); chain certificates
    // run to 2046.
    const FIXTURE_NOW: i64 = 1_798_014_342;
    const FIXTURE_ROOT_HEX: &str = concat!(
        "30820305308201eda00302010202147e437f21fe20677329e4870261f3256e6ca70180300d06092a864886f70d010105",
        "050030193117301506035504030c0e54657374204361737420526f6f74301e170d3236313232333037323534375a170d",
        "3436313231383037323534375a30193117301506035504030c0e54657374204361737420526f6f7430820122300d0609",
        "2a864886f70d01010105000382010f003082010a02820101008ca9d852bbf994d34a82d966e741604e9dfb83d740d1f8",
        "088df4d915e80029795833fa7f08d1633847aa017f42cfe121a2f6ee0d7939e9febfae0868148cc553244bc8ad6ee127",
        "ecbf4327208923870fdac32f4589274267cecb9f629415bbf1fe1c28ad9757d9c2b02f159e90efa2a1b85292a91b8ced",
        "0bb3f077d1f39e5eaaf9abd79eaba4844330d5a0d5773425dfaad64c51b7e815a2b2f2dc868a77eb8910de0b753886fc",
        "8928ed639b60316ed5515fa5d49829658a2c3e071812599e493759e22baa5aad26416744f0803f8917e0865d6951aae2",
        "4672a7ced6fc8ffa7fa2ebe355a6c8b83a14004c70803cbfa925b810fa0f17bb406d3fa76bf16bbcef0203010001a345",
        "304330120603551d130101ff040830060101ff020102300e0603551d0f0101ff040403020106301d0603551d0e041604",
        "143291f828536ddec0002c40dbac75e0d08ff1b198300d06092a864886f70d010105050003820101000aa74e7f6a8809",
        "c552707aeeed15561dda23cb782b18800c783d88e90c4b6ce0edb5cab0dff788473c447708d98867fa0a869dde2100cb",
        "553e78a6e29e58a0fddc5431b9ff39b0902035b99f0a4cc87e7a890e1d26a4922bd93e18189af3f5c49683ecfc6d8049",
        "cce4d485879208dceb80e68c810c14d75fdb571d5eed78a5d337a513d1f9ec36eee76069ba2f42b3cfcc729197d8dcc7",
        "9cb58f40cdb58dd5884c67f511cafe7e341a055c8ede5e62cebbb29955bf9bfd3abc72f56c58f880035165fcdafb6162",
        "b335b83dd2373717928b576419f02063947ecaeac490b3aa8dab69e9c4150e5ceb44397778597cf5ddba4e621a145230",
        "fe5191ba570db17f6d",
    );
    const FIXTURE_INTERMEDIATE_HEX: &str = concat!(
        "3082031b30820203a003020102020102300d06092a864886f70d010105050030193117301506035504030c0e54657374",
        "204361737420526f6f74301e170d3236313232333037323534375a170d3436313231383037323534375a3021311f301d",
        "06035504030c1654657374204361737420496e7465726d65646961746530820122300d06092a864886f70d0101010500",
        "0382010f003082010a02820101009d2166004d6e4124bcd1af75b79e9e4d9feec360287f03a7461e1b5fa982a57dde94",
        "4248f521af3583791079643f25f825eda8b1d5440f61419468b274117b8e1ad44742e865f889cdf89804174a518ef222",
        "bb1f84b39d1f39cd646c9a998b60f9b55c15057e4a486f5131990a4930fe949d6ee2c344a26f5ba6351ba65512c8aedc",
        "215aabda56dac081e017c6dd038ad7c1be12de2ce1ba58c8912de771c764adb61157c9a3b0e3a04ec16736955d028cfe",
        "936da922c6013db326ee4b410c505ceddb4d5bc320a655fcaa6c14d748513a44dacb1a4e39df1f6c5a799193376fd0bb",
        "6d6253f930a1d3df8f41fe4177dc20d4260ad2d5846561fcb675f024c87f0203010001a366306430120603551d130101",
        "ff040830060101ff020100300e0603551d0f0101ff040403020106301d0603551d0e041604143ca607f0cdbede95b49b",
        "a0191fc388ae9000940d301f0603551d230418301680143291f828536ddec0002c40dbac75e0d08ff1b198300d06092a",
        "864886f70d0101050500038201010073b9ddf5cec52ae9a6bdadad30dd48f9c0823e322acdfa59776e660af8a0afd6af",
        "3b6b7a30183bb8d46d0e7ac2956cfe5d036b93a929a1343af4cbdf427f440dd3fcfabbb21154907da0181a7f85d6be2b",
        "740380ac5eb165429d11a14b6f3671a224eba29ba91a1d1d52bf6d413dec24f23bb506b672d13df595269cd230d0c5a9",
        "56c34b8a1127f499d8ba1afecfc3b2a20f7fc5c60029f1c54849aa0fad10edfb16c2d9d3a84a3330b258b54ef5d2fc73",
        "b1a327b53db223e9ac6a1107e78f9857ccf0828acb61ed1c2ca2ce3f4a75c229e7c2c4f0dbd3a8815b8c6e3ee08eb38c",
        "e49d95c376b4b90152f9b254bcde1ccefe17be21ed656d71f17d471e9ad271",
    );
    const FIXTURE_DEVICE_HEX: &str = concat!(
        "30820317308201ffa003020102020103300d06092a864886f70d01010b05003021311f301d06035504030c1654657374",
        "204361737420496e7465726d656469617465301e170d3236313232333037323534375a170d3436313231383037323534",
        "375a301b3119301706035504030c105465737420436173742044657669636530820122300d06092a864886f70d010101",
        "05000382010f003082010a02820101009efdc2dec00cba7810570c209b4cb6f79fefccda5a2e2e2a4a8e87e6422f3a9e",
        "505e5f2972da5962bb89c1719b6885ab85d06873f77bad8aed9ebbf3db8edf55f256d1fd1d8f47eb36a587d6758d8142",
        "b38f6537930888d519b50316041bca57a265d619d10a4f5b15fe3848d563ba57189bb969aa9c6a23cdaa7e6e18cf31c6",
        "e993b031e9471df460948a8ba4e496c8a3302bb3d99d66d14f2debd80976e8fc8c8cd89b915294a6fb57e543ec80f488",
        "ace94fab8b417345b2790a8b6a3bd71a65a0b9c5162db239fe16a4ad014d1a1c1f5044a0c450bdfe6ebfac7dcfc7b0b8",
        "f2393b68398b447f99f55fdd7f433911e4ad1c6941171a6da1438cbcc1b79df30203010001a360305e300c0603551d13",
        "0101ff04023000300e0603551d0f0101ff040403020780301d0603551d0e041604146c4d43cc71f37a436a22de0bbb83",
        "7d0181e1bbd3301f0603551d230418301680143ca607f0cdbede95b49ba0191fc388ae9000940d300d06092a864886f7",
        "0d01010b050003820101009bd9c718e736b71c6c75d9380dbb9140453dc3b7dd66a78c08dfedfcaa4f5fa27d41ce925d",
        "e6562d59cb681a5e8c5bd714de146c79febe1d55b5f6ed1af0beeface40692322981c42a0632677935a7e9b531739563",
        "372ca5f99f4cce1efbe30673272911f42e7e5052f4fabac9ca0da734e1e86392b8a8a092a3e536c97b6f8000364596c3",
        "4d279a67daa781dafddd27f11be7ae6d1d2ecb44923b0f01ac92cd1bd95aa007086e45e547be1efa62815829c6c47827",
        "e02b71830c85ecc67171b640751e90d9fb7276996ffc9d03d6605be1a3744b5965310c2c613c9e8bef440838c99a227f",
        "72bf96cbb0c6f1962ec7d96b00eb458698e343fb452b0593ce5980",
    );
    const FIXTURE_AUDIO_DEVICE_HEX: &str = concat!(
        "3082033030820218a003020102020104300d06092a864886f70d01010b05003021311f301d06035504030c1654657374",
        "204361737420496e7465726d656469617465301e170d3236313232333037323534375a170d3436313231383037323534",
        "375a301b3119301706035504030c105465737420436173742044657669636530820122300d06092a864886f70d010101",
        "05000382010f003082010a02820101009efdc2dec00cba7810570c209b4cb6f79fefccda5a2e2e2a4a8e87e6422f3a9e",
        "505e5f2972da5962bb89c1719b6885ab85d06873f77bad8aed9ebbf3db8edf55f256d1fd1d8f47eb36a587d6758d8142",
        "b38f6537930888d519b50316041bca57a265d619d10a4f5b15fe3848d563ba57189bb969aa9c6a23cdaa7e6e18cf31c6",
        "e993b031e9471df460948a8ba4e496c8a3302bb3d99d66d14f2debd80976e8fc8c8cd89b915294a6fb57e543ec80f488",
        "ace94fab8b417345b2790a8b6a3bd71a65a0b9c5162db239fe16a4ad014d1a1c1f5044a0c450bdfe6ebfac7dcfc7b0b8",
        "f2393b68398b447f99f55fdd7f433911e4ad1c6941171a6da1438cbcc1b79df30203010001a3793077300c0603551d13",
        "0101ff04023000300e0603551d0f0101ff04040302078030170603551d200410300e300c060a2b06010401d679020502",
        "301d0603551d0e041604146c4d43cc71f37a436a22de0bbb837d0181e1bbd3301f0603551d230418301680143ca607f0",
        "cdbede95b49ba0191fc388ae9000940d300d06092a864886f70d01010b0500038201010048d00f04dadb7e87d31af144",
        "674f6eb92fd4ecce66fd2bf1ed65f84a80a8df03a1d6a37528dff14737d803746ab1e7de8f71d172a7229f96c8209b61",
        "a7233c3ba7c3eec942ba4fd123204bcb6d97ca51f38a5834ee5f4269a124ecec34a538dede4860a1dc1a77970e137f9f",
        "0bf1076bf7c84920162048e72e1698d3c72ccb19f616058370c0aeafbf6f61679b1bcdf39a9d8bf5514c1eaefd50cd8a",
        "32313abe1c4c840550ce4bf4ce5a5eeb3fdd4b78eaf59565c9dd588f4094dcbd7331d64e629216a6b32116d091a731b1",
        "c332b7d3bd7eea661bf02665d00240d31d7d1b037a83ef0a70dc8d78ecc073099395885b091f55f02ad7c53b717ad3e7",
        "58135096",
    );
    const FIXTURE_DEVICE_KEY_HEX: &str = concat!(
        "308204bc020100300d06092a864886f70d0101010500048204a6308204a202010002820101009efdc2dec00cba781057",
        "0c209b4cb6f79fefccda5a2e2e2a4a8e87e6422f3a9e505e5f2972da5962bb89c1719b6885ab85d06873f77bad8aed9e",
        "bbf3db8edf55f256d1fd1d8f47eb36a587d6758d8142b38f6537930888d519b50316041bca57a265d619d10a4f5b15fe",
        "3848d563ba57189bb969aa9c6a23cdaa7e6e18cf31c6e993b031e9471df460948a8ba4e496c8a3302bb3d99d66d14f2d",
        "ebd80976e8fc8c8cd89b915294a6fb57e543ec80f488ace94fab8b417345b2790a8b6a3bd71a65a0b9c5162db239fe16",
        "a4ad014d1a1c1f5044a0c450bdfe6ebfac7dcfc7b0b8f2393b68398b447f99f55fdd7f433911e4ad1c6941171a6da143",
        "8cbcc1b79df30203010001028201002e43bc7572202210b6fc8588657884d378c46071778571a497ce72e8438117c722",
        "aedb7525b939027c7d00ffec8f953a0cb5d0f751e038e730ef1c55412209862a7f2e1ac003c6134173189c84d778f22e",
        "6aff3295440a012cba5a1c097506c3ca7b64ba5d74691421c9b89a25122092a0940bf79e1066e8653c040f4883de4144",
        "9ea14f0312cc2f16a739554f75a11339a386c7fbd896854f933631cf96258e854d853e8f879695ccaa472d010fe28c06",
        "e421c365583300a6700278c06fc041e2bd599b1349005a39fa9b1e8ebd51f3ca1aa41c5a18d04df52493fe19fc6c4b87",
        "c7053298990c9cc8045ec432c48cdfa15b6083940938e7dcfe11e6859ad36d02818100cd92ea01060ef0b4c258721e50",
        "145bee046a80258b945c641b0689ea8500e4f2d958d072b44d07fc851d3adf6051b0cc28907bb525e91fa6b133ee8865",
        "d28e446fbb0a45416755b1eabf7a13461e2f6f8b6354a320a2d5e74badfbd1ec69ca7ea85bf7ebb674d6948530d9d44d",
        "a201dc8443b6d4629b8021a5465af8e2fb707502818100c5fdac9a685390910af50cbc02ebff28f3cd63d344ad8b9e8a",
        "b95ec94bc93553ff0f9e757d687b5d2f169ac00aa1de94fc0838e56ef11b16a71b3a6819a946058a9fb57e7d7f9da417",
        "eb97c6520adb8b40974f7622d08aa1357e2e1851dd766f2d78dde64ef0cca720b30fe0c7e4ace9cf7e81f0a77606a057",
        "61326da97007c7028180691db147fab812feeacd5cf5010f97fe3a05d726db9b6e2ec5deef109b17dcfa0c872c772a98",
        "a4f7cb7d29c864b100cd3404c52cd888bee57680ce7cb24c1af1058cc770a843d57ed7413783b97bdfd79297a50490c0",
        "92cde555be8915f0f659136f8b72dce61b7ef0280d8a507401ada7781479bf3e322382265a881f5060ad02818009a7c1",
        "4f165f5ce175e35567a5ccd478aecb095f382e2e6ce0df015c57b1cc43f8604e9df42bb0386f1f6f14867036669593e1",
        "126f429acb9402a3ea87b5d590579e4a3f8ce7384cd44dcced02fb3c91a1e8bf1b47bf5bc358d47a72fd2b0ba7885428",
        "9e1ea367978ee4ac958da9fd34b9c5b59882d222a8971a4a5746b80be90281807460552244c98ed45c696c1aa2497a3d",
        "deadfc88f25ff6b3e5c479a9275f7379d6d9a6c30080d836743bb5df11e5c3a6cb3dbd0dd7d0342868ce54e07b95d623",
        "fa9140382fa66b6dc52d95856dd9253ceb66fd8b7fe57d3d872d7206d80007a5ea3d3daef276d763ebe22ea43a2e7865",
        "9d426c5e7f78e03fb89d0a31f99a0005",
    );
    const FIXTURE_PEER_CERT_HEX: &str = concat!(
        "3082018a3082012fa0030201020214288fb7ab68cb8954937053d25abea974a83735a4300a06082a8648ce3d04030230",
        "1a3118301606035504030c0f6368726f6d65636173742d74657374301e170d3236313232333037323534325a170d3236",
        "313232353037323534325a301a3118301606035504030c0f6368726f6d65636173742d746573743059301306072a8648",
        "ce3d020106082a8648ce3d0301070342000441a2cb3bd4f1da7ad9990c714805d4556bc28196766e77f296e0e319a30c",
        "d9a5fc6495c9a8aacb4b786a04fb11d225e9f49f1f37b59f326542261c47c58dd8d4a3533051301d0603551d0e041604",
        "14d8f2badb79173bdd1f56f96319143895949a6bfb301f0603551d23041830168014d8f2badb79173bdd1f56f9631914",
        "3895949a6bfb300f0603551d130101ff040530030101ff300a06082a8648ce3d04030203490030460221009a93abfee5",
        "cc753e5a6810197a1b4473d5f92353d8ac45e5ffdac4934cdb22f3022100b8a08db69a5817655591743485ad3a749c87",
        "354a704db281fb0180c5fdc3e6e1",
    );
    const FIXTURE_PEER_KEY_HEX: &str = concat!(
        "308187020100301306072a8648ce3d020106082a8648ce3d030107046d306b020101042087e6a29a9019baef5a8e0d59",
        "1ef61de5bbed85c7bc6126fd6002abce2919678da1440342000441a2cb3bd4f1da7ad9990c714805d4556bc28196766e",
        "77f296e0e319a30cd9a5fc6495c9a8aacb4b786a04fb11d225e9f49f1f37b59f326542261c47c58dd8d4",
    );
    const FIXTURE_SIGNATURE_SHA256_HEX: &str = concat!(
        "786bcaec7bdd8236d109fd5c9f9bc90231200120631751beaa13a5f582b0f7845d52b2d55ece01e20ca527da5d899703",
        "f13920af73856c6547f112b0cce43c8536a7d5a2d5f5e4f247223368c85260e37e580d3fa56402e00b57f2d88c9bf78f",
        "cb12a6eaf370ca894c3b16258b0093085b7004e57d1b0cb98cacd17ccf9e0dee37b800be64d2df22fb7ec3e8d4ae0a29",
        "4e576c6c385c2e4430d6d86710e6544cc25abeabe9ffc071ca3c87775279e9b483e83e3b02bdaa9130761f813e3ef8b2",
        "d50a9cc7750ab4a6ea80fb425c31c6236d0550f35457ba604cdc06550f8d025aee049f226f32bf98316b5acc45f9e9cd",
        "54fdaf4c00cdc0cddc0dca7b8a7405cd",
    );
    const FIXTURE_SIGNATURE_SHA1_HEX: &str = concat!(
        "2f4cfddba7fd4cd812a6215cdaca94a205e92496895305948edb1fc70b0d0963a9d4ed9409b6eba118fbd9084e2779c4",
        "35a6510060c262259d58ca9c6e47464600e5aad7d091cdd06bdc80c099258255b43edecfd84b0a6914e50b2f930e106b",
        "5cbaec9c062c13a9296aeed456db1d04a6126bab0985267740cdcdd401b0a807448c618bc37af6af8555ee196c8acd02",
        "1b3894c7e727262d17d830b3f6809122c73335a35f2ac05caaaeaf7038dd05b4872afe8897dbea89f9a4c22b889a1a89",
        "8f91c343318e4b4dcc4be908b8dd470f3539785a1d16682b66ee78161d1ea6802c5669588473089d468d2aa002e3aeeb",
        "1aeea23533acc23316df0b87c695e07e",
    );

    fn hex_bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
            .collect()
    }

    fn auth_response_payload(nonce: &[u8]) -> Vec<u8> {
        let mut response = Vec::new();
        push_len_field(&mut response, 1, b"test-signature");
        push_len_field(&mut response, 2, b"device-certificate");
        push_len_field(&mut response, 3, b"intermediate-certificate");
        push_varint(&mut response, 4 << 3);
        push_varint(&mut response, 1);
        push_len_field(&mut response, 5, nonce);
        push_varint(&mut response, 6 << 3);
        push_varint(&mut response, 1);
        let mut message = Vec::new();
        push_len_field(&mut message, 2, &response);
        message
    }

    /// Signs `nonce` plus the fixture peer certificate with the
    /// fixture device key (RSASSA-PKCS1-v1_5, SHA-256), the way a
    /// receiver answers a fresh challenge whose nonce the test
    /// cannot know in advance.
    fn sign_fixture_challenge(nonce: &[u8]) -> Vec<u8> {
        let key = hex_bytes(FIXTURE_DEVICE_KEY_HEX);
        let (outer, _) = der_read(&key).unwrap();
        let fields = der_children(outer.content).unwrap();
        let (seq, _) = der_read(fields[2].content).unwrap();
        let integers = der_children(seq.content).unwrap();
        let (modulus, private_exponent) = (integers[1].content, integers[3].content);
        let mut signed = nonce.to_vec();
        signed.extend_from_slice(&hex_bytes(FIXTURE_PEER_CERT_HEX));
        let digest = sha256(&signed);
        let prefix: &[u8] = &[
            0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02,
            0x01, 0x05, 0x00, 0x04, 0x20,
        ];
        let mut encoded = vec![0xffu8; 256];
        encoded[0] = 0;
        encoded[1] = 1;
        let tail = 256 - prefix.len() - digest.len();
        encoded[tail - 1] = 0;
        encoded[tail..tail + prefix.len()].copy_from_slice(prefix);
        encoded[tail + prefix.len()..].copy_from_slice(&digest);
        rsa_modpow(&encoded, private_exponent, modulus).unwrap()
    }

    /// A device-auth reply carrying the fixture chain and a real
    /// signature over the challenge nonce.
    fn signed_auth_response_payload(nonce: &[u8]) -> Vec<u8> {
        let mut response = Vec::new();
        push_len_field(&mut response, 1, &sign_fixture_challenge(nonce));
        push_len_field(&mut response, 2, &hex_bytes(FIXTURE_DEVICE_HEX));
        push_len_field(&mut response, 3, &hex_bytes(FIXTURE_INTERMEDIATE_HEX));
        push_varint(&mut response, 4 << 3);
        push_varint(&mut response, 1);
        push_len_field(&mut response, 5, nonce);
        push_varint(&mut response, 6 << 3);
        push_varint(&mut response, 1);
        let mut message = Vec::new();
        push_len_field(&mut message, 2, &response);
        message
    }

    #[test]
    fn cast_auth_challenge_and_response_round_trip() {
        let nonce = [7u8; 16];
        let challenge = cast_auth_challenge(&nonce);
        let fields = proto_fields(&challenge).unwrap();
        assert_eq!(fields.len(), 1);
        let ProtoField::Bytes(inner) = fields[0].1 else {
            panic!("challenge is not length-delimited");
        };
        assert_eq!(fields[0].0, 1);
        let inner = proto_fields(inner).unwrap();
        assert!(matches!(inner[0], (1, ProtoField::Varint(1))));
        assert!(matches!(inner[1], (2, ProtoField::Bytes(bytes)) if bytes == nonce));
        assert!(matches!(inner[2], (3, ProtoField::Varint(1))));

        let response = CastAuthResponse::parse(&auth_response_payload(&nonce)).unwrap();
        assert_eq!(response.signature, b"test-signature");
        assert_eq!(response.client_auth_certificate, b"device-certificate");
        assert_eq!(
            response.intermediate_certificates,
            vec![b"intermediate-certificate".to_vec()]
        );
        assert_eq!(response.signature_algorithm, Some(1));
        assert_eq!(response.sender_nonce, nonce);
        assert_eq!(response.hash_algorithm, Some(1));
        validate_auth_response(&response, &nonce).unwrap();

        // A nonce that is not the fresh challenge, unknown
        // algorithms, an error reply, and garbage are all refused.
        assert!(validate_auth_response(&response, &[9u8; 16]).is_err());
        let mut bad = response.clone();
        bad.hash_algorithm = Some(2);
        assert!(validate_auth_response(&bad, &nonce).is_err());
        let mut declined = Vec::new();
        push_len_field(&mut declined, 3, &[0x08, 0x01]);
        assert!(CastAuthResponse::parse(&declined)
            .unwrap_err()
            .contains("did not authenticate"));
        assert!(CastAuthResponse::parse(&[0x12, 0x05, b'a']).is_err());
    }

    /// A loopback receiver: rustls server with the self-signed
    /// test certificate, answering the device-auth challenge and,
    /// when `full_session`, one CONNECT plus a heartbeat PING whose
    /// PONG it verifies.
    fn spawn_cast_receiver(full_session: bool, signed: bool) -> (u16, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (tcp, _) = listener.accept().unwrap();
            let _ = tcp.set_read_timeout(Some(Duration::from_secs(10)));
            let _ = tcp.set_write_timeout(Some(Duration::from_secs(10)));
            let config = rustls::ServerConfig::builder_with_provider(Arc::new(
                rustls::crypto::aws_lc_rs::default_provider(),
            ))
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![rustls::pki_types::CertificateDer::from(hex_bytes(
                    FIXTURE_PEER_CERT_HEX,
                ))],
                rustls::pki_types::PrivateKeyDer::Pkcs8(
                    rustls::pki_types::PrivatePkcs8KeyDer::from(hex_bytes(FIXTURE_PEER_KEY_HEX)),
                ),
            )
            .unwrap();
            let connection = rustls::ServerConnection::new(Arc::new(config)).unwrap();
            let mut stream = rustls::StreamOwned::new(connection, tcp);
            let mut buffer: Vec<u8> = Vec::new();
            let mut read_message = |stream: &mut rustls::StreamOwned<
                rustls::ServerConnection,
                TcpStream,
            >|
             -> CastMessage {
                loop {
                    if let Some((message, used)) = CastMessage::decode_frame(&buffer).unwrap() {
                        buffer.drain(..used);
                        return message;
                    }
                    let mut chunk = [0u8; 8192];
                    let len = stream.read(&mut chunk).unwrap();
                    assert!(len > 0, "sender closed the connection");
                    buffer.extend_from_slice(&chunk[..len]);
                }
            };

            // Device-auth challenge: binary, fresh 16-byte nonce,
            // RSASSA_PKCS1v15 + SHA256 requested.
            let challenge = read_message(&mut stream);
            assert_eq!(challenge.namespace, CAST_NAMESPACE_DEVICEAUTH);
            assert_eq!(challenge.source_id, "sender-0");
            assert_eq!(challenge.destination_id, "receiver-0");
            let payload = challenge.payload_binary.unwrap();
            let fields = proto_fields(&payload).unwrap();
            let ProtoField::Bytes(inner) = fields[0].1 else {
                panic!("challenge is not length-delimited");
            };
            let nonce = proto_fields(inner)
                .unwrap()
                .into_iter()
                .find_map(|(field, value)| match (field, value) {
                    (2, ProtoField::Bytes(bytes)) => Some(bytes.to_vec()),
                    _ => None,
                })
                .unwrap();
            assert_eq!(nonce.len(), 16);
            let reply = CastMessage {
                source_id: "receiver-0".to_string(),
                destination_id: "sender-0".to_string(),
                namespace: CAST_NAMESPACE_DEVICEAUTH.to_string(),
                payload_utf8: None,
                payload_binary: Some(if signed {
                    signed_auth_response_payload(&nonce)
                } else {
                    auth_response_payload(&nonce)
                }),
            };
            stream.write_all(&reply.encode_frame()).unwrap();
            stream.flush().unwrap();
            if !full_session {
                return;
            }

            let connect = read_message(&mut stream);
            assert_eq!(connect.namespace, CAST_NAMESPACE_CONNECTION);
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(connect.payload_utf8.as_deref().unwrap())
                    .unwrap()["type"],
                "CONNECT"
            );
            for message in [
                CastMessage {
                    source_id: "receiver-0".to_string(),
                    destination_id: "sender-0".to_string(),
                    namespace: CAST_NAMESPACE_RECEIVER.to_string(),
                    payload_utf8: Some(r#"{"type":"RECEIVER_STATUS","requestId":1}"#.to_string()),
                    payload_binary: None,
                },
                CastMessage {
                    source_id: "receiver-0".to_string(),
                    destination_id: "sender-0".to_string(),
                    namespace: CAST_NAMESPACE_HEARTBEAT.to_string(),
                    payload_utf8: Some(r#"{"type":"PING"}"#.to_string()),
                    payload_binary: None,
                },
            ] {
                stream.write_all(&message.encode_frame()).unwrap();
            }
            stream.flush().unwrap();

            let pong = read_message(&mut stream);
            assert_eq!(pong.namespace, CAST_NAMESPACE_HEARTBEAT);
            assert_eq!(pong.source_id, "sender-0");
            assert_eq!(pong.destination_id, "receiver-0");
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(pong.payload_utf8.as_deref().unwrap())
                    .unwrap()["type"],
                "PONG"
            );
        });
        (port, handle)
    }

    fn loopback_chromecast(port: u16) -> CastDevice {
        CastDevice {
            kind: CastKind::Chromecast,
            id: "test".to_string(),
            name: "Test TV".to_string(),
            address: Ipv4Addr::LOCALHOST,
            port,
            model: None,
        }
    }

    #[test]
    fn chromecast_connection_speaks_castv2_over_rustls() {
        // The fixture chain verifies against the fixture root at
        // fixture time, so the session is handed back.
        let (port, receiver) = spawn_cast_receiver(true, true);
        let root = hex_bytes(FIXTURE_ROOT_HEX);
        let (mut connection, local) = ChromecastConnection::connect_with_roots(
            &loopback_chromecast(port),
            &[&root],
            FIXTURE_NOW,
        )
        .unwrap();
        assert_eq!(local, IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_eq!(
            connection.peer_certificate_der(),
            hex_bytes(FIXTURE_PEER_CERT_HEX).as_slice()
        );

        connection
            .send_json(
                "sender-0",
                "receiver-0",
                CAST_NAMESPACE_CONNECTION,
                &serde_json::json!({"type": "CONNECT"}),
            )
            .unwrap();
        let status = connection.recv(Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(status.namespace, CAST_NAMESPACE_RECEIVER);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(status.payload_utf8.as_deref().unwrap())
                .unwrap()["type"],
            "RECEIVER_STATUS"
        );
        // The PING is returned and its PONG already sent; the
        // receiver thread asserts the PONG's addressing.
        let ping = connection.recv(Duration::from_secs(5)).unwrap().unwrap();
        assert!(ping.is_heartbeat_ping());
        receiver.join().unwrap();
    }

    #[test]
    fn chromecast_connection_refuses_untrusted_receivers() {
        let root = hex_bytes(FIXTURE_ROOT_HEX);
        // A reply with no real device certificate or signature.
        let (port, receiver) = spawn_cast_receiver(false, false);
        let error = ChromecastConnection::connect_with_roots(
            &loopback_chromecast(port),
            &[&root],
            FIXTURE_NOW,
        )
        .err()
        .unwrap();
        assert!(error.contains("invalid Cast authentication"), "{error}");
        receiver.join().unwrap();

        // The fixture chain is self-made: the public entry point
        // pins the real Cast roots, so it refuses this receiver
        // even though its signature and chain are consistent.
        let (port, receiver) = spawn_cast_receiver(false, true);
        let error = ChromecastConnection::connect(&loopback_chromecast(port))
            .err()
            .unwrap();
        assert!(error.contains("Cast"), "{error}");
        receiver.join().unwrap();

        // An FCast device is not a Chromecast session.
        let mut fcast = loopback_chromecast(port);
        fcast.kind = CastKind::Fcast;
        assert!(ChromecastConnection::connect(&fcast).is_err());
    }

    #[test]
    fn receiver_connects_refuse_non_lan_devices_before_any_socket() {
        // Discovery only remembers private or link-local
        // senders, but the connects check again: a stale or
        // hand-built record naming a public, CGNAT,
        // documentation, 0.0.0.0/8, or multicast address must
        // not aim a session socket (opened before the media
        // proxy's LAN check) at that host and port. The
        // refusal is the invalid-address error, not a connect
        // timeout, so no socket was opened.
        for address in [
            Ipv4Addr::new(8, 8, 8, 8),
            Ipv4Addr::new(100, 64, 1, 1),
            Ipv4Addr::new(192, 0, 2, 1),
            Ipv4Addr::new(0, 1, 2, 3),
            Ipv4Addr::new(224, 0, 0, 251),
        ] {
            let mut chrome = loopback_chromecast(8009);
            chrome.address = address;
            assert_eq!(
                ChromecastConnection::connect(&chrome).err().unwrap(),
                "invalid Cast address",
                "{address}"
            );
            let fcast = CastDevice {
                kind: CastKind::Fcast,
                address,
                ..chrome
            };
            assert_eq!(
                FcastConnection::connect(&fcast).err().unwrap(),
                "invalid FCast address",
                "{address}"
            );
        }
        // A Chromecast record is not an FCast session, and a
        // zero port names no receiver, mirroring the
        // Chromecast connect's kind and port checks.
        assert_eq!(
            FcastConnection::connect(&loopback_chromecast(46899))
                .err()
                .unwrap(),
            "invalid FCast address"
        );
        let mut no_port = loopback_chromecast(0);
        no_port.kind = CastKind::Fcast;
        assert_eq!(
            FcastConnection::connect(&no_port).err().unwrap(),
            "invalid FCast address"
        );
    }

    #[test]
    fn cast_device_auth_verification() {
        // Hash known-answer vectors, so the hand-rolled SHA-1 and
        // SHA-256 cannot drift together with the RSA check.
        assert_eq!(
            sha256(b"abc"),
            hex_bytes("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
                .as_slice()
        );
        assert_eq!(
            sha1(b"abc"),
            hex_bytes("a9993e364706816aba3e25717850c26c9cd0d89d").as_slice()
        );

        let root = hex_bytes(FIXTURE_ROOT_HEX);
        let peer = hex_bytes(FIXTURE_PEER_CERT_HEX);
        let nonce = b"challenge nonce!";
        let response = |signature: Vec<u8>, hash_algorithm: Option<u32>| CastAuthResponse {
            signature,
            client_auth_certificate: hex_bytes(FIXTURE_DEVICE_HEX),
            intermediate_certificates: vec![hex_bytes(FIXTURE_INTERMEDIATE_HEX)],
            signature_algorithm: Some(1),
            sender_nonce: nonce.to_vec(),
            hash_algorithm,
        };
        let verify = |response: &CastAuthResponse, peer: &[u8], roots: &[&[u8]], now: i64| {
            verify_cast_device_auth_with_roots(response, peer, nonce, roots, now)
        };
        // OpenSSL anchor signatures: SHA-256, and legacy SHA-1 both
        // declared and defaulted by omission. The peer certificate
        // has no SAN for 127.0.0.1 and chains nowhere; it counts
        // because the device signature covers its DER.
        verify(
            &response(hex_bytes(FIXTURE_SIGNATURE_SHA256_HEX), Some(1)),
            &peer,
            &[&root],
            FIXTURE_NOW,
        )
        .unwrap();
        verify(
            &response(hex_bytes(FIXTURE_SIGNATURE_SHA1_HEX), Some(0)),
            &peer,
            &[&root],
            FIXTURE_NOW,
        )
        .unwrap();
        verify(
            &response(hex_bytes(FIXTURE_SIGNATURE_SHA1_HEX), None),
            &peer,
            &[&root],
            FIXTURE_NOW,
        )
        .unwrap();

        let valid = response(hex_bytes(FIXTURE_SIGNATURE_SHA256_HEX), Some(1));
        // The same consistent fixture chain against the real
        // pinned Cast roots is untrusted.
        let pinned = pinned_cast_roots();
        let pinned_refs: Vec<&[u8]> = pinned.iter().map(Vec::as_slice).collect();
        assert_eq!(
            verify(&valid, &peer, &pinned_refs, FIXTURE_NOW).unwrap_err(),
            "untrusted Cast device certificate"
        );
        // Missing intermediate: no path to the root.
        let mut missing = valid.clone();
        missing.intermediate_certificates.clear();
        assert_eq!(
            verify(&missing, &peer, &[&root], FIXTURE_NOW).unwrap_err(),
            "untrusted Cast device certificate"
        );
        // Audio-only device certificate, same key and signature.
        let mut audio = valid.clone();
        audio.client_auth_certificate = hex_bytes(FIXTURE_AUDIO_DEVICE_HEX);
        assert_eq!(
            verify(&audio, &peer, &[&root], FIXTURE_NOW).unwrap_err(),
            "Cast certificate is restricted to audio"
        );
        // Bad challenge signature, wrong nonce, changed TLS
        // certificate, malformed and empty credentials.
        let mut bad_signature = valid.clone();
        bad_signature.signature[0] ^= 1;
        assert!(verify(&bad_signature, &peer, &[&root], FIXTURE_NOW).is_err());
        let mut wrong_nonce = valid.clone();
        wrong_nonce.sender_nonce = b"a different nonce".to_vec();
        assert!(verify(&wrong_nonce, &peer, &[&root], FIXTURE_NOW).is_err());
        assert!(verify(
            &valid,
            &hex_bytes(FIXTURE_DEVICE_HEX),
            &[&root],
            FIXTURE_NOW
        )
        .is_err());
        let mut malformed = valid.clone();
        malformed.client_auth_certificate = b"invalid".to_vec();
        assert!(verify(&malformed, &peer, &[&root], FIXTURE_NOW).is_err());
        let mut empty = valid.clone();
        empty.signature.clear();
        empty.client_auth_certificate.clear();
        empty.intermediate_certificates.clear();
        assert!(verify(&empty, &peer, &[&root], FIXTURE_NOW).is_err());
        // Peer certificate expired, and peer certificate valid far
        // beyond the four-day ephemeral bound.
        assert!(verify(&valid, &peer, &[&root], FIXTURE_NOW + 3 * 24 * 3600)
            .unwrap_err()
            .contains("TLS certificate validity"));

        // Chain-level expiry and a flipped certificate signature,
        // checked directly because the peer window would mask
        // them through the full verification.
        let device_der = hex_bytes(FIXTURE_DEVICE_HEX);
        let intermediate_der = hex_bytes(FIXTURE_INTERMEDIATE_HEX);
        let device = CastCert::parse(&device_der).unwrap();
        let intermediate = CastCert::parse(&intermediate_der).unwrap();
        let root_cert = CastCert::parse(&root).unwrap();
        assert!(verify_cast_chain(
            &device,
            std::slice::from_ref(&intermediate),
            std::slice::from_ref(&root_cert),
            FIXTURE_NOW
        )
        .is_some());
        for now in [
            FIXTURE_NOW - 2 * 24 * 3600,
            FIXTURE_NOW + 21 * 365 * 24 * 3600,
        ] {
            assert!(verify_cast_chain(
                &device,
                std::slice::from_ref(&intermediate),
                std::slice::from_ref(&root_cert),
                now
            )
            .is_none());
        }
        let mut tampered_der = device_der.clone();
        *tampered_der.last_mut().unwrap() ^= 1;
        let tampered = CastCert::parse(&tampered_der).unwrap();
        assert!(verify_cast_chain(
            &tampered,
            std::slice::from_ref(&intermediate),
            std::slice::from_ref(&root_cert),
            FIXTURE_NOW
        )
        .is_none());
        // Presenting the root itself as an intermediate also
        // reaches the pin.
        assert!(verify_cast_chain(
            &device,
            &[intermediate, root_cert],
            std::slice::from_ref(&CastCert::parse(&root).unwrap()),
            FIXTURE_NOW
        )
        .is_some());
    }

    #[test]
    fn pinned_cast_roots_are_the_two_google_roots() {
        let roots = pinned_cast_roots();
        assert_eq!(roots.len(), 2);
        let subjects: Vec<String> = roots
            .iter()
            .map(|der| {
                let cert = CastCert::parse(der).unwrap();
                assert!(cert.is_ca);
                assert!(cert.valid_at(FIXTURE_NOW));
                assert_eq!(cert.signature_algorithm, oid::SHA1_WITH_RSA);
                String::from_utf8_lossy(cert.subject).into_owned()
            })
            .collect();
        assert!(subjects[0].contains("Cast Root CA"), "{subjects:?}");
        assert!(subjects[1].contains("Eureka Root CA"), "{subjects:?}");
    }

    fn dns_name(labels: &[&str]) -> Vec<u8> {
        let mut name = Vec::new();
        for label in labels {
            name.push(label.len() as u8);
            name.extend_from_slice(label.as_bytes());
        }
        name.push(0);
        name
    }

    fn record(name: &[u8], rtype: u16, ttl: u32, rdata: &[u8]) -> Vec<u8> {
        let mut out = name.to_vec();
        out.extend_from_slice(&rtype.to_be_bytes());
        out.extend_from_slice(&1u16.to_be_bytes());
        out.extend_from_slice(&ttl.to_be_bytes());
        out.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
        out.extend_from_slice(rdata);
        out
    }

    /// A response like a Chromecast's: PTR to the instance, then
    /// SRV/TXT/A for it, names compressed back to the PTR target.
    fn chromecast_response(txt: &[&str], port: u16) -> Vec<u8> {
        let service = dns_name(&["_googlecast", "_tcp", "local"]);
        let instance = dns_name(&["Chromecast-abc", "_googlecast", "_tcp", "local"]);
        let mut srv = vec![0, 0, 0, 0];
        srv.extend_from_slice(&port.to_be_bytes());
        srv.extend_from_slice(&dns_name(&["chromecast-abc", "local"]));
        let mut txt_rdata = Vec::new();
        for text in txt {
            txt_rdata.push(text.len() as u8);
            txt_rdata.extend_from_slice(text.as_bytes());
        }
        let mut packet = vec![0, 0, 0x84, 0, 0, 0, 0, 4, 0, 0, 0, 0];
        packet.extend(record(&service, DNS_TYPE_PTR, 120, &instance));
        // SRV/TXT/A owners point at the instance name inside the PTR
        // rdata: header 12 + service name + record head 10.
        let pointer = (12 + service.len() + 10) as u16;
        let owner = [0xC0 | (pointer >> 8) as u8, pointer as u8];
        packet.extend(record(&owner, DNS_TYPE_SRV, 120, &srv));
        packet.extend(record(&owner, DNS_TYPE_TXT, 120, &txt_rdata));
        packet.extend(record(
            &dns_name(&["chromecast-abc", "local"]),
            DNS_TYPE_A,
            120,
            &[192, 168, 1, 99],
        ));
        packet
    }

    #[test]
    fn mdns_query_asks_for_ptr_with_unicast_reply() {
        let query = mdns_query(CastKind::Fcast);
        assert_eq!(&query[4..6], &[0, 1]);
        assert!(query.windows(6).any(|w| w == b"_fcast"));
        assert_eq!(&query[query.len() - 4..], &[0, 12, 0x80, 1]);
    }

    #[test]
    fn chromecast_txt_yields_device_and_sender_address_wins() {
        let packet = chromecast_response(
            &[
                "id=abc123",
                "fn=Living Room TV",
                "md=Chromecast Ultra",
                "ca=4101",
                "ve=05",
            ],
            8009,
        );
        let devices = parse_mdns_response(&packet, Ipv4Addr::new(192, 168, 1, 20));
        assert_eq!(
            devices,
            [CastDevice {
                kind: CastKind::Chromecast,
                id: "abc123".to_string(),
                name: "Living Room TV".to_string(),
                // The A record said .99; the sender is trusted.
                address: Ipv4Addr::new(192, 168, 1, 20),
                port: 8009,
                model: Some("Chromecast Ultra".to_string()),
            }]
        );
    }

    #[test]
    fn mdns_sender_must_be_a_lan_address() {
        // A fully valid packet is still refused when the sender
        // is not private or link-local: the discovery socket is
        // bound to all interfaces, so a spoofed loopback or
        // public source must not become a receiver a session
        // later connects to at the SRV port it named.
        let packet = chromecast_response(&["id=abc", "fn=TV", "ca=4101"], 8009);
        for sender in [
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::UNSPECIFIED,
            Ipv4Addr::BROADCAST,
            Ipv4Addr::new(224, 0, 0, 251),
            Ipv4Addr::new(0, 1, 2, 3),
            Ipv4Addr::new(8, 8, 8, 8),
            Ipv4Addr::new(100, 64, 1, 1),
            Ipv4Addr::new(192, 0, 2, 1),
        ] {
            assert!(parse_mdns_response(&packet, sender).is_empty(), "{sender}");
        }
        // Private and link-local senders still parse.
        for sender in [
            Ipv4Addr::new(192, 168, 1, 20),
            Ipv4Addr::new(169, 254, 1, 20),
        ] {
            assert_eq!(parse_mdns_response(&packet, sender).len(), 1, "{sender}");
        }
    }

    #[test]
    fn chromecast_without_video_capability_or_name_is_refused() {
        for txt in [
            vec!["id=abc", "fn=Speaker", "ca=4100"], // audio only
            vec!["id=abc", "ca=4101"],               // no friendly name
            vec!["fn=TV", "ca=4101"],                // no id
            vec!["id=abc", "fn=TV"],                 // no capabilities
        ] {
            let packet = chromecast_response(&txt, 8009);
            assert!(
                parse_mdns_response(&packet, Ipv4Addr::LOCALHOST).is_empty(),
                "{txt:?}"
            );
        }
        let packet = chromecast_response(&["id=abc", "fn=TV", "ca=1"], 0);
        assert!(parse_mdns_response(&packet, Ipv4Addr::LOCALHOST).is_empty());
    }

    #[test]
    fn fcast_instance_label_is_the_name() {
        // Mirrors the Go helper test: a label with a dot, a space
        // and non-ASCII is the display name and the id.
        let service = dns_name(&["_fcast", "_tcp", "local"]);
        let instance = dns_name(&["Living Room.TV é", "_fcast", "_tcp", "local"]);
        let mut srv = vec![0, 0, 0, 0];
        srv.extend_from_slice(&46899u16.to_be_bytes());
        srv.extend_from_slice(&dns_name(&["tv", "local"]));
        let mut packet = vec![0, 0, 0x84, 0, 0, 0, 0, 2, 0, 0, 0, 0];
        packet.extend(record(&service, DNS_TYPE_PTR, 120, &instance));
        packet.extend(record(&instance, DNS_TYPE_SRV, 120, &srv));
        let devices = parse_mdns_response(&packet, Ipv4Addr::new(192, 168, 1, 20));
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].kind, CastKind::Fcast);
        assert_eq!(devices[0].id, "Living Room.TV é");
        assert_eq!(devices[0].name, devices[0].id);
        assert_eq!(devices[0].port, 46899);
    }

    #[test]
    fn malformed_mdns_never_panics_or_invents_devices() {
        let sender = Ipv4Addr::LOCALHOST;
        assert!(parse_mdns_response(&[], sender).is_empty());
        assert!(parse_mdns_response(&[0; 12], sender).is_empty()); // query, not response
        let packet = chromecast_response(&["id=abc", "fn=TV", "ca=1"], 8009);
        for cut in [13, 30, packet.len() - 1] {
            let _ = parse_mdns_response(&packet[..cut], sender);
        }
        // A compression pointer that points at itself.
        let mut looped = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 0];
        looped.extend(record(&[0xC0, 12], DNS_TYPE_PTR, 120, &[0xC0, 12]));
        assert!(parse_mdns_response(&looped, sender).is_empty());
    }

    #[test]
    fn fcast_connection_speaks_json_packets_over_tcp() {
        use opentubex_core::fcast::opcode;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = opentubex_core::fcast::FcastPacketReader::new();
            let mut buffer = [0u8; 1024];
            let len = stream.read(&mut buffer).unwrap();
            let packets = reader.push(&buffer[..len]).unwrap();
            assert_eq!(packets[0].0, opcode::VERSION);
            assert_eq!(
                packets[0].1.as_deref(),
                Some(br#"{"version":3}"#.as_slice())
            );
            // Reply in two chunks: a bodyless PING, then an update.
            let mut reply = opentubex_core::fcast::encode_fcast_packet(opcode::PING, None).unwrap();
            reply.extend(
                opentubex_core::fcast::encode_fcast_packet(
                    opcode::PLAYBACK_UPDATE,
                    Some(br#"{"state":1,"time":2.5}"#),
                )
                .unwrap(),
            );
            stream.write_all(&reply[..3]).unwrap();
            stream.write_all(&reply[3..]).unwrap();
        });
        let device = CastDevice {
            kind: CastKind::Fcast,
            id: "TV".to_string(),
            name: "TV".to_string(),
            address: Ipv4Addr::LOCALHOST,
            port,
            model: None,
        };
        let (mut connection, local) = FcastConnection::connect(&device).unwrap();
        assert_eq!(local, IpAddr::V4(Ipv4Addr::LOCALHOST));
        connection
            .send(opcode::VERSION, Some(&serde_json::json!({"version": 3})))
            .unwrap();
        let first = connection.recv(Duration::from_secs(2)).unwrap();
        assert_eq!(first, Some((opcode::PING, None)));
        let second = connection.recv(Duration::from_secs(2)).unwrap();
        assert_eq!(second.unwrap().1.unwrap()["time"], 2.5);
        server.join().unwrap();
    }

    #[test]
    fn cast_message_protobuf_round_trips_and_frames() {
        let message = CastMessage {
            source_id: "sender-0".to_string(),
            destination_id: "receiver-0".to_string(),
            namespace: CAST_NAMESPACE_HEARTBEAT.to_string(),
            payload_utf8: Some(r#"{"type":"PING"}"#.to_string()),
            payload_binary: None,
        };
        let body = message.encode();
        // Field 1 varint 0, field 2 length-delimited "sender-0".
        assert_eq!(
            &body[..12],
            &[0x08, 0x00, 0x12, 8, b's', b'e', b'n', b'd', b'e', b'r', b'-', b'0']
        );
        assert_eq!(CastMessage::decode(&body), Some(message.clone()));
        assert!(message.is_heartbeat_ping());

        let mut stream = message.encode_frame();
        let frame_len = stream.len();
        stream.extend_from_slice(&[0, 0]); // trailing bytes of the next frame
        let (decoded, used) = CastMessage::decode_frame(&stream).unwrap().unwrap();
        assert_eq!(decoded, message);
        assert_eq!(used, frame_len);
        assert_eq!(CastMessage::decode_frame(&stream[..6]), Ok(None));
        assert!(CastMessage::decode_frame(&[0, 0, 0, 0]).is_err());
        assert!(CastMessage::decode_frame(&[0x7F, 0xFF, 0xFF, 0xFF]).is_err());

        // Unknown fields are skipped, binary payloads round-trip.
        let mut with_unknown = body.clone();
        with_unknown.extend_from_slice(&[0x48, 0x96, 0x01]); // field 9 varint 150
        assert_eq!(CastMessage::decode(&with_unknown), Some(message));
        let auth = CastMessage {
            payload_utf8: None,
            payload_binary: Some(vec![1, 2, 3]),
            ..CastMessage {
                source_id: "sender-0".to_string(),
                destination_id: "receiver-0".to_string(),
                namespace: "urn:x-cast:com.google.cast.tp.deviceauth".to_string(),
                payload_utf8: None,
                payload_binary: None,
            }
        };
        assert_eq!(CastMessage::decode(&auth.encode()), Some(auth));
        assert_eq!(CastMessage::decode(&[0x12, 0x05, b'a']), None);
    }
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
            // An unbracketed IPv6 host is not a URL authority,
            // and a bracketed host must be a real IPv6 address:
            // neither may smuggle a colon (or worse) into the
            // host the fetcher resolves and sends as `Host`.
            "http://::1/a",
            "http://::ffff:127.0.0.1/a",
            "http://example.com:80:80/a",
            "http://[12345::]/a",
            "http://[::ffff:999.1.1.1]/a",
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
        // A relative reference whose query carries a URL is still
        // relative; a fragment is never sent to the server.
        assert_eq!(
            resolve_url(&base, "/redir?u=http://cdn.example/v.mp4#t=3").unwrap(),
            "http://192.168.1.5:8080/redir?u=http://cdn.example/v.mp4"
        );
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
        // Multibyte names must also fit a filesystem component
        // (255 bytes), with room for the .part suffix.
        let capped = sanitize_file_name(Some(&format!("{}.mp4", "é".repeat(300))), &url);
        assert!(capped.len() <= 240, "{} bytes", capped.len());
        assert!(capped.ends_with(".mp4"));
    }

    #[test]
    fn unique_names_never_collide() {
        let taken = ["a.mp4", "a (1).mp4"];
        assert_eq!(
            unique_file_name("a.mp4", |name| taken.contains(&name)).as_deref(),
            Some("a (2).mp4")
        );
        assert_eq!(unique_file_name("b", |_| false).as_deref(), Some("b"));
        assert_eq!(
            unique_file_name("b", |name| name == "b").as_deref(),
            Some("b (1)")
        );
        // Every variant taken is a failure, not a taken name the
        // caller would retry forever.
        assert_eq!(unique_file_name("b", |_| true), None);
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

        // Chunked wins over a stray Content-Length: the length
        // must not make a complete chunked body look truncated.
        let both = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\
                      Content-Length: 999\r\n\r\n5\r\nhello\r\n0\r\n\r\n"
            .to_vec();
        let base = serve(vec![both]);
        let mut totals = Vec::new();
        let done = download_http(
            &format!("{base}/both"),
            &dir,
            "both.txt",
            &cancel,
            &mut |_, total| totals.push(total),
        )
        .unwrap();
        assert_eq!(std::fs::read(&done.path).unwrap(), b"hello");
        assert_eq!(totals.last(), Some(&None));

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

        // An interim 103 head precedes the real response and
        // is not the download's status.
        let interim = b"HTTP/1.1 103 Early Hints\r\nLink: </a.css>; rel=preload\r\n\r\n\
                        HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello"
            .to_vec();
        let base = serve(vec![interim]);
        let done = download_http(
            &format!("{base}/interim"),
            &dir,
            "interim.txt",
            &cancel,
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(std::fs::read(&done.path).unwrap(), b"hello");

        // A coded body despite identity being requested is
        // refused, not saved as the media; an unknown transfer
        // coding is not chunked framing either.
        for (name, head) in [
            ("gzip.txt", "Content-Encoding: gzip\r\nContent-Length: 5"),
            (
                "xchunked.txt",
                "Transfer-Encoding: xchunked\r\nContent-Length: 5",
            ),
        ] {
            let coded = format!("HTTP/1.1 200 OK\r\n{head}\r\n\r\nhello").into_bytes();
            let base = serve(vec![coded]);
            let error = download_http(
                &format!("{base}/coded"),
                &dir,
                name,
                &cancel,
                &mut |_, _| {},
            )
            .unwrap_err();
            assert!(error.contains("unsupported"), "{error}");
            assert!(!dir.join(name).exists());
        }

        // A cancel landing after the last chunk is honored
        // instead of linking the file and reporting done.
        let base = serve(vec![ok_response(b"hello")]);
        let late_cancel = AtomicBool::new(false);
        let error = download_http(
            &format!("{base}/late"),
            &dir,
            "late.txt",
            &late_cancel,
            &mut |bytes, _| {
                if bytes == 5 {
                    late_cancel.store(true, Ordering::Relaxed);
                }
            },
        )
        .unwrap_err();
        assert_eq!(error, "cancelled");
        assert!(!dir.join("late.txt").exists());
        assert!(!dir.join(".late.txt.part").exists());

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
        // Only a LAN sender may aim the description fetch: a
        // spoofed reply from loopback, a public host, the
        // unspecified address, or CGNAT space is dropped even
        // when its LOCATION names the sender itself, while a
        // link-local receiver still answers.
        for sender in ["127.0.0.1", "203.0.113.7", "0.0.0.0", "100.64.0.7"] {
            let spoofed =
                format!("HTTP/1.1 200 OK\r\nLOCATION: http://{sender}:8080/desc.xml\r\n\r\n");
            assert_eq!(parse_ssdp_location(&spoofed, sender), None, "{sender}");
        }
        let link_local = "HTTP/1.1 200 OK\r\nLOCATION: http://169.254.1.5:8080/desc.xml\r\n\r\n";
        assert_eq!(
            parse_ssdp_location(link_local, "169.254.1.5").as_deref(),
            Some("http://169.254.1.5:8080/desc.xml")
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
    fn dlna_description_fetches_drop_failures_and_report_spawn_errors() {
        let locations = vec![
            (
                "http://192.168.1.5:8080/desc.xml".to_string(),
                "192.168.1.5".to_string(),
            ),
            (
                "http://192.168.1.6:8080/desc.xml".to_string(),
                "192.168.1.6".to_string(),
            ),
        ];
        let device = |location: &str, sender_ip: &str| DlnaDevice {
            id: location.to_string(),
            name: sender_ip.to_string(),
            address: sender_ip.to_string(),
            control_url: format!("http://{sender_ip}/avt/control"),
            service_type: "urn:schemas-upnp-org:service:AVTransport:1".to_string(),
        };
        // Success keeps location order and drops a location
        // whose description does not parse, as the scoped
        // fetches did.
        let devices = fetch_dlna_devices_with(
            &locations,
            move |location, sender_ip| {
                (sender_ip == "192.168.1.5").then(|| device(location, sender_ip))
            },
            |job| std::thread::Builder::new().spawn(job),
        )
        .unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].address, "192.168.1.5");

        // A spawn failure is a named error, not a panic, and
        // the fetch already started is joined before it
        // returns instead of running past the round.
        let fetched = Arc::new(AtomicBool::new(false));
        let fetch_flag = Arc::clone(&fetched);
        let mut spawns = 0;
        let error = fetch_dlna_devices_with(
            &locations,
            move |location, sender_ip| {
                fetch_flag.store(true, Ordering::Relaxed);
                Some(device(location, sender_ip))
            },
            move |job| {
                spawns += 1;
                if spawns == 1 {
                    std::thread::Builder::new().spawn(job)
                } else {
                    Err(std::io::Error::other("no threads left"))
                }
            },
        )
        .unwrap_err();
        assert!(
            error.contains("cannot start a DLNA discovery fetch thread"),
            "{error}"
        );
        assert!(error.contains("no threads left"), "{error}");
        assert!(fetched.load(Ordering::Relaxed));
    }

    #[test]
    fn xml_text_decoding_is_bounded_and_keeps_unknown_entities() {
        assert_eq!(decode_xml_text("a &amp; b &#x41; &#66;"), "a & b A B");
        // Unknown entities stay literal, and a bare `&` with no
        // nearby `;` is literal too instead of swallowing the
        // rest of the text into one unknown entity.
        assert_eq!(decode_xml_text("a &bogus; b"), "a &bogus; b");
        assert_eq!(
            decode_xml_text("fish & chips &amp; peas"),
            "fish & chips & peas"
        );
        let flood = "&".repeat(100_000);
        assert_eq!(decode_xml_text(&flood), flood);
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

        // A body ending before its Content-Length is an
        // error, not a short success a SOAP caller trusts.
        let base = serve(vec![
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nshort".to_vec()
        ]);
        let error = http_request("GET", &format!("{base}/d"), &[], None, 64).unwrap_err();
        assert!(error.contains("truncated"), "{error}");

        // A body trickled past its total budget is a timeout,
        // not a slow success.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 && line != "\r\n" && line != "\n"
                {
                    line.clear();
                }
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n0");
                std::thread::sleep(Duration::from_millis(300));
                let _ = stream.write_all(b"123456789");
            }
        });
        let error = http_request_deadline(
            "GET",
            &format!("http://127.0.0.1:{port}/d"),
            &[],
            None,
            64,
            Duration::from_millis(50),
        )
        .unwrap_err();
        assert!(error.contains("timed out"), "{error}");
    }

    #[test]
    fn http_request_timeout_bounds_the_response_head() {
        // A peer that accepts and then never sends the head
        // must hit the caller's budget, not the generic
        // 60-second read timeout.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                std::thread::sleep(Duration::from_millis(500));
                drop(stream);
            }
        });
        let started = Instant::now();
        let error = http_request_timeout(
            "GET",
            &format!("http://127.0.0.1:{port}/d"),
            &[],
            None,
            64,
            Duration::from_millis(50),
        )
        .unwrap_err();
        assert!(started.elapsed() < Duration::from_millis(400), "{error}");
    }

    #[test]
    fn media_token_is_unguessable_hex() {
        let first = media_token();
        assert_eq!(first.len(), 48);
        assert!(first.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(first, media_token());
    }

    #[test]
    fn range_parsing() {
        assert_eq!(parse_range("bytes=0-").as_deref(), Some("bytes=0-"));
        assert_eq!(parse_range("bytes=10-19").as_deref(), Some("bytes=10-19"));
        assert_eq!(parse_range("bytes=-500").as_deref(), Some("bytes=-500"));
        for bad in [
            "bytes=19-10",
            "bytes=0-1,5-6",
            "bytes=-",
            "bytes=a-b",
            "items=0-1",
            "bytes=0-1 ",
            "",
        ] {
            // Trailing space is trimmed by the header reader, so the
            // parser itself may accept it; everything else must not.
            if bad == "bytes=0-1 " {
                continue;
            }
            assert_eq!(parse_range(bad), None, "accepted {bad:?}");
        }
    }

    #[test]
    fn youtube_media_headers_match_cast_ipc_scope() {
        let headers_for = |url: &str| {
            let mut headers = Vec::new();
            push_youtube_media_headers(&parse_http_url(url).unwrap(), &mut headers);
            headers
        };
        // The Electron shell's cast relay names a youtube.com
        // referrer for googlevideo playback, query included.
        assert_eq!(
            headers_for("https://rr1---sn-a.googlevideo.com/videoplayback?itag=22&sig=x"),
            [
                ("Referer", "https://www.youtube.com/"),
                ("Origin", "https://www.youtube.com"),
            ]
        );
        // Host case does not matter; the apex, lookalike hosts,
        // and other paths get nothing, so a redirect away from
        // googlevideo never carries the headers with it.
        assert_eq!(
            headers_for("https://RR1.GOOGLEVIDEO.COM/videoplayback").len(),
            2
        );
        for url in [
            "https://googlevideo.com/videoplayback",
            "https://evilgooglevideo.com/videoplayback",
            "https://rr1.googlevideo.com.attacker.example/videoplayback",
            "https://rr1.googlevideo.com/videoplayback/extra",
            "https://rr1.googlevideo.com/other?next=/videoplayback",
            "https://example.com/videoplayback",
        ] {
            assert!(headers_for(url).is_empty(), "headers leaked to {url}");
        }
    }

    #[test]
    fn proxy_response_head_forwards_player_headers() {
        let mut headers = HashMap::new();
        headers.insert("content-type".to_string(), "video/webm".to_string());
        headers.insert("content-length".to_string(), "10".to_string());
        headers.insert("content-range".to_string(), "bytes 0-9/100".to_string());
        headers.insert("set-cookie".to_string(), "secret=1".to_string());
        let head = proxy_response_head(206, &headers, "GET");
        assert!(head.starts_with("HTTP/1.1 206 Partial Content\r\n"));
        assert!(head.contains("Content-Type: video/webm\r\n"));
        assert!(head.contains("Content-Length: 10\r\n"));
        assert!(head.contains("Content-Range: bytes 0-9/100\r\n"));
        assert!(head.contains("Accept-Ranges: bytes\r\n"));
        assert!(!head.contains("secret"));
        // No upstream type: the DLNA default, still well-formed.
        let head = proxy_response_head(200, &HashMap::new(), "GET");
        assert!(head.contains("Content-Type: video/mp4\r\n"));
        // A chunked body is dechunked here, so a GET must not relay
        // the upstream length; a HEAD keeps it. Garbage values are
        // dropped instead of relayed.
        let mut headers = HashMap::new();
        headers.insert("transfer-encoding".to_string(), "chunked".to_string());
        headers.insert("content-length".to_string(), "10".to_string());
        headers.insert("content-range".to_string(), "items 0-9/100".to_string());
        let head = proxy_response_head(200, &headers, "GET");
        assert!(!head.contains("Content-Length"), "{head}");
        assert!(!head.contains("Content-Range"), "{head}");
        let head = proxy_response_head(200, &headers, "HEAD");
        assert!(head.contains("Content-Length: 10\r\n"), "{head}");
        headers.insert("content-length".to_string(), "10; x".to_string());
        let head = proxy_response_head(200, &headers, "HEAD");
        assert!(!head.contains("Content-Length"), "{head}");
    }

    #[test]
    fn non_public_upstream_addresses() {
        for ip in [
            "127.0.0.1",
            "10.0.0.5",
            "192.168.1.5",
            "172.16.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            // 0.0.0.0/8 reaches loopback on Linux.
            "0.0.0.1",
            "198.18.0.1",
            "240.0.0.1",
            "::1",
            "fd00::1",
            "fe80::1",
            "fec0::1",
            "2001:db8::1",
            "100::1",
            "::ffff:127.0.0.1",
            "::ffff:0.0.0.1",
            // Transition addresses embedding a private IPv4:
            // NAT64 well-known and local-use, 6to4, Teredo,
            // IPv4-compatible, and IPv4-translated.
            "64:ff9b::7f00:1",
            "64:ff9b:1::7f00:1",
            "2002:7f00:1::",
            "2001:0:4136:e378:8000:63bf:3fff:fdd2",
            "::7f00:1",
            "::ffff:0:7f00:1",
            "192.0.0.170",
            "192.88.99.1",
            "5f00::1",
            "3fff::1",
        ] {
            assert!(is_non_public(ip.parse().unwrap()), "{ip} allowed");
        }
        for ip in [
            "8.8.8.8",
            "203.0.113.1",
            "2606:4700:4700::1111",
            // NAT64/6to4 embedding a public IPv4 stay reachable
            // (DNS64 on IPv6-only networks synthesizes the first).
            "64:ff9b::808:808",
            "2002:808:808::",
        ] {
            // 203.0.113.0/24 is documentation space and counts as
            // non-public; only the truly public ones must pass.
            if ip == "203.0.113.1" {
                continue;
            }
            assert!(!is_non_public(ip.parse().unwrap()), "{ip} blocked");
        }
        let local = parse_http_url("http://127.0.0.1:9/v.mp4").unwrap();
        assert!(resolve_upstream(&local, false).is_err());
        // The pinned addresses are the validated ones, port included.
        assert_eq!(
            resolve_upstream(&local, true).unwrap(),
            vec!["127.0.0.1:9".parse::<SocketAddr>().unwrap()]
        );
        let zero = parse_http_url("http://0.0.0.1:9/v.mp4").unwrap();
        assert!(resolve_upstream(&zero, false).is_err());
    }

    #[test]
    fn header_values_cannot_inject() {
        // Rejected before connecting, so the dead port is never hit.
        for headers in [
            vec![("SOAPACTION", "\"urn:x\"\r\nInjected: 1")],
            vec![("Bad Name", "x")],
            vec![("X-Test", "a\nb")],
        ] {
            let error =
                http_request("POST", "http://127.0.0.1:9/c", &headers, None, 64).unwrap_err();
            assert!(error.contains("header"), "{error}");
        }
        // A device description smuggling CR/LF into the service
        // type through XML entities is not a usable device.
        let smuggled = DESCRIPTION.replace(
            "AVTransport:1</serviceType>",
            "AVTransport:1&#13;&#10;Injected: 1</serviceType>",
        );
        assert_eq!(
            parse_dlna_device(&smuggled, "http://192.168.1.5:8080/desc.xml", "192.168.1.5"),
            None
        );
    }

    #[test]
    fn lines_are_bounded() {
        let mut reader = std::io::Cursor::new(vec![b'x'; MAX_HEADER_BYTES + 1]);
        let mut line = String::new();
        assert!(read_line_bounded(&mut reader, &mut line, MAX_HEADER_BYTES, None).is_err());
        assert!(line.len() <= MAX_HEADER_BYTES);
        // Response headers with one endless line fail the same way.
        let mut reader = std::io::BufReader::new(std::io::Cursor::new(
            format!(
                "HTTP/1.1 200 OK\r\nX: {}\r\n\r\n",
                "y".repeat(MAX_HEADER_BYTES)
            )
            .into_bytes(),
        ));
        assert!(read_headers(&mut reader, Instant::now() + READ_TIMEOUT).is_err());
        // A head that misses its deadline fails even when the
        // bytes are already there: trickling cannot stretch it.
        let mut reader =
            std::io::BufReader::new(std::io::Cursor::new(b"HTTP/1.1 200 OK\r\n\r\n".to_vec()));
        assert!(read_headers(&mut reader, Instant::now() - Duration::from_secs(1)).is_err());
        // And a chunk-size line that never ends.
        let mut chunked = ChunkedReader::new(std::io::BufReader::new(std::io::Cursor::new(vec![
                b'f';
                MAX_HEADER_BYTES
                    + 1
            ])));
        let mut buffer = [0u8; 8];
        assert!(chunked.read(&mut buffer).is_err());
    }

    /// One raw request to the proxy; returns the whole response.
    fn raw_request(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    #[test]
    fn proxy_serves_range_and_head_on_loopback() {
        // Upstream: capture each request head, answer 206 for the
        // range GET and headers-only for HEAD.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let upstream_port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_thread = Arc::clone(&seen);
        std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0
                        || line == "\r\n"
                        || line == "\n"
                    {
                        break;
                    }
                    head.push_str(&line);
                }
                let is_head = head.starts_with("HEAD ");
                seen_thread.lock().unwrap().push(head);
                let response = if is_head {
                    "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: 100\r\n\r\n"
                        .to_string()
                } else {
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp4\r\n\
                     Content-Length: 10\r\nContent-Range: bytes 10-19/100\r\n\r\n0123456789"
                        .to_string()
                };
                let _ = stream.write_all(response.as_bytes());
            }
        });
        let proxy = start_media_proxy_on(
            &format!("http://127.0.0.1:{upstream_port}/v.mp4?sig=1"),
            "127.0.0.1".parse().unwrap(),
            "127.0.0.1".parse().unwrap(),
            true,
        )
        .unwrap();
        let port: u16 = proxy
            .url
            .rsplit(':')
            .next()
            .unwrap()
            .split('/')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let path = proxy.url.splitn(4, '/').nth(3).unwrap().to_string();
        let path = format!("/{path}");
        assert!(path.ends_with("/video.mp4") && path.len() > 50);

        // Range GET is forwarded and the partial body comes back.
        let response = raw_request(
            port,
            &format!("GET {path} HTTP/1.1\r\nHost: x\r\nRange: bytes=10-19\r\n\r\n"),
        );
        assert!(response.starts_with("HTTP/1.1 206"), "{response}");
        assert!(response.contains("Content-Range: bytes 10-19/100"));
        assert!(response.ends_with("0123456789"), "{response}");

        // HEAD returns headers and no body.
        let response = raw_request(port, &format!("HEAD {path} HTTP/1.1\r\nHost: x\r\n\r\n"));
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(response.contains("Content-Length: 100"));
        assert!(response.ends_with("\r\n\r\n"), "{response}");

        // The upstream saw the signed path, the range, and identity.
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen[0].starts_with("GET /v.mp4?sig=1 "), "{}", seen[0]);
        assert!(seen[0].contains("Range: bytes=10-19"), "{}", seen[0]);
        assert!(seen[0].contains("Accept-Encoding: identity"), "{}", seen[0]);
        assert!(seen[1].starts_with("HEAD /v.mp4?sig=1 "), "{}", seen[1]);
        drop(seen);

        // Wrong token and wrong method are both a plain 404, and a
        // malformed range on the right path is a 416.
        let response = raw_request(port, "GET /deadbeef/video.mp4 HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(response.starts_with("HTTP/1.1 404"), "{response}");
        let response = raw_request(port, &format!("POST {path} HTTP/1.1\r\nHost: x\r\n\r\n"));
        assert!(response.starts_with("HTTP/1.1 404"), "{response}");
        let response = raw_request(
            port,
            &format!("GET {path} HTTP/1.1\r\nHost: x\r\nRange: bytes=9-1\r\n\r\n"),
        );
        assert!(response.starts_with("HTTP/1.1 416"), "{response}");

        // One endless request line is cut off, not buffered.
        let response = raw_request(
            port,
            &format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(MAX_HEADER_BYTES)),
        );
        assert!(response.is_empty(), "{response:.80}");

        // After stop, the port refuses new connections.
        proxy.stop();
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    }
}
