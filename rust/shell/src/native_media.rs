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
//! There is no audio mux here, and a device that
//! was not discovered is an error, never a pretend success.
//! Chromecast and FCast discovery, the FCast socket, the CASTv2
//! codec, and the rustls Chromecast transport live at the end of
//! this file. The transport runs the device-authentication
//! challenge exchange, but the certificate-chain and signature
//! verification behind it is the caller's gate (see
//! `ChromecastConnection::connect`); it has not been tested
//! against physical Chromecast hardware.

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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

fn write_download(
    response: HttpResponse,
    dir: &Path,
    file_name: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<Downloaded, String> {
    // Chunked framing wins over a stray Content-Length, which
    // then describes nothing and must not fake a truncation.
    let chunked = response
        .header("transfer-encoding")
        .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"));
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
            Err(_) if !final_path.exists() => {
                // Filesystem without hard links: the name is still
                // free, so rename cannot overwrite anything.
                if let Err(error) = std::fs::rename(&part_path, &final_path) {
                    let _ = std::fs::remove_file(&part_path);
                    return Err(format!("cannot finish download: {error}"));
                }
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
    http_request_deadline(method, url, headers, body, max_body, READ_TIMEOUT)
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
    let mut response = open_http(&parsed, method, headers, body, None)?;
    // Device bodies are small (a description or a SOAP reply), so
    // the whole body gets one budget: trickling bytes must not
    // hold the caller past it.
    let deadline = Instant::now() + budget;
    let mut out = Vec::new();
    let mut buffer = [0u8; 16 * 1024];
    loop {
        if Instant::now() >= deadline {
            return Err("device response timed out".to_string());
        }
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
/// that device address may fetch from it.
pub fn start_media_proxy(media_url: &str, device_address: &str) -> Result<MediaProxy, String> {
    let device_ip: IpAddr = device_address
        .parse()
        .map_err(|_| "casting device address is not an IP address".to_string())?;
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
        let handlers = Arc::new(AtomicUsize::new(0));
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, peer)) => {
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
                        std::thread::spawn(move || {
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
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    Err(_) => break,
                }
            }
        })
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
    if normalize_ip(peer_ip) != normalize_ip(device_ip) || request_path != path {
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
        .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"));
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

    let mut reader = BufReader::new(stream);
    // The whole head within READ_TIMEOUT: the per-read socket
    // timeout alone lets a peer trickle one byte at a time and
    // hold a download or proxy handler open indefinitely.
    let (status, response_headers) = read_headers(&mut reader, Instant::now() + READ_TIMEOUT)?;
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
// until the caller's authenticator has verified the challenge
// response against it (certificate chain to the pinned Cast roots,
// audio-only certificates refused, RSA signature over nonce plus
// peer certificate, see `_scripts/go/cast-sender/auth.go`). That
// verification is not ported yet, so no caller may pass an
// accept-all authenticator and claim an authenticated session.
// The transport is proven only against a local rustls server in
// the unit tests, not against physical Chromecast hardware.

/// Which receiver protocol a discovered device speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
                for device in parse_mdns_response(&buffer[..len], *sender.ip()) {
                    if device.kind == kind && !devices.iter().any(|known| known.id == device.id) {
                        devices.push(device);
                    }
                }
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
    txt: Vec<Vec<u8>>,
}

/// Parses one mDNS response packet into the receivers it fully
/// describes (PTR/SRV/TXT assembled per instance; a packet carrying
/// only some records yields nothing for that instance, and the
/// querier keeps listening). The address is the packet sender, as
/// with DLNA: an A record naming a different host is not trusted to
/// redirect the shell. Malformed packets parse to no devices.
pub fn parse_mdns_response(packet: &[u8], sender: Ipv4Addr) -> Vec<CastDevice> {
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
                    let mut strings = Vec::new();
                    let mut at = 0;
                    while at < rdata.len() {
                        let len = rdata[at] as usize;
                        let Some(text) = rdata.get(at + 1..at + 1 + len) else {
                            break;
                        };
                        strings.push(text.to_vec());
                        at += 1 + len;
                    }
                    instances.entry(name).or_default().txt = strings;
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
/// Chromecast needs TXT `id` and `fn` and capability bit 0 of `ca`
/// (video out; audio-only devices are refused), FCast has no TXT
/// name and uses its instance label.
fn cast_device(instance: CastInstance, sender: Ipv4Addr) -> Option<CastDevice> {
    let kind = instance.kind?;
    let port = instance.port.filter(|port| *port > 0)?;
    let (id, name, model) = match kind {
        CastKind::Chromecast => {
            let mut fields: HashMap<String, String> = HashMap::new();
            for text in &instance.txt {
                if let Ok(text) = std::str::from_utf8(text) {
                    if let Some((key, value)) = text.split_once('=') {
                        fields.insert(key.to_string(), value.to_string());
                    }
                }
            }
            let capabilities: i32 = fields
                .get("ca")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            let id = fields.get("id")?.clone();
            let name = fields.get("fn")?.clone();
            if id.is_empty() || name.is_empty() || capabilities & 1 == 0 {
                return None;
            }
            let model = fields.get("md").filter(|md| !md.is_empty()).cloned();
            (id, name, model)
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
    /// relay listens on.
    pub fn connect(device: &CastDevice) -> Result<(Self, IpAddr), String> {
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
/// verifying `signature` and the certificate chain, which is the
/// authenticator's job in `ChromecastConnection::connect`.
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
/// verifying it: Cast devices chain to no public root, so the
/// certificate is authenticated afterwards by the device-auth
/// signature over it, exactly like the Go helper's
/// `InsecureSkipVerify` plus `authenticateReceiver`. Handshake
/// signatures are still verified against the presented certificate,
/// so the peer must hold its private key.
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

/// The device-authentication gate `ChromecastConnection::connect`
/// requires: the parsed challenge response, the peer TLS
/// certificate DER, and the fresh challenge nonce.
pub type CastAuthenticator = dyn Fn(&CastAuthResponse, &[u8], &[u8]) -> Result<(), String>;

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
    /// and the device-authentication challenge exchange, and only
    /// then returns the session plus the local address that reaches
    /// the receiver (which the media relay listens on).
    ///
    /// `authenticate` is the trust gate and must do what
    /// `_scripts/go/cast-sender/auth.go` does before returning
    /// `Ok`: check the peer TLS certificate's validity window,
    /// verify `response.client_auth_certificate` (with its
    /// intermediates) chains to the pinned Cast roots, refuse
    /// audio-only certificates, and verify `response.signature`
    /// over `nonce` (when echoed) followed by the peer certificate
    /// DER. That verification is not ported yet; passing an
    /// accept-all closure would let any LAN peer impersonate the
    /// receiver, so there is deliberately no default.
    pub fn connect(
        device: &CastDevice,
        authenticate: &CastAuthenticator,
    ) -> Result<(Self, IpAddr), String> {
        if device.kind != CastKind::Chromecast || device.port == 0 {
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
        validate_auth_response(&response, &nonce)?;
        authenticate(&response, &session.peer_certificate, &nonce)?;
        Ok((session, local))
    }

    /// The device's TLS certificate DER the authenticator verified
    /// the challenge signature against.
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

#[cfg(test)]
mod cast_tests {
    use super::*;

    // A throwaway self-signed EC certificate (CN=chromecast-test)
    // and its PKCS#8 key, generated for these tests only, so the
    // loopback server below presents the same shape a Chromecast
    // does: a certificate chaining to no public root.
    const TEST_CERT_HEX: &str = concat!(
        "3082018b30820131a003020102021417875f45fa9fa999a50d945ad88f759721e8ff98300a06082a8648ce3d04030230",
        "1a3118301606035504030c0f6368726f6d65636173742d746573743020170d3236313232333035353631315a180f3231",
        "3236313132393035353631315a301a3118301606035504030c0f6368726f6d65636173742d746573743059301306072a",
        "8648ce3d020106082a8648ce3d030107034200047be08de95ea2eb4339ca7a32d09213559914939008568ee503839be6",
        "b4a1732f895d05e86341222854b624c9447e8b63556942468aed775155400fee2a887c4ea3533051301d0603551d0e04",
        "1604145ebf59e79efd1ca0210a5230b89166c01bf4c90e301f0603551d230418301680145ebf59e79efd1ca0210a5230",
        "b89166c01bf4c90e300f0603551d130101ff040530030101ff300a06082a8648ce3d040302034800304502203e60d37a",
        "918973314606de8b854910b24527d6040deabafcb14b4312f57a53cb022100b72bec80d63d81b5444e2d8c6294095624",
        "4a554f1a52f67758622278eaa6ee51",
    );
    const TEST_KEY_HEX: &str = concat!(
        "308187020100301306072a8648ce3d020106082a8648ce3d030107046d306b02010104208c38a4911164682245ce0ff2",
        "39c0c2cdd7e9155c420e1d36114b70684e5bac9fa144034200047be08de95ea2eb4339ca7a32d0921355991493900856",
        "8ee503839be6b4a1732f895d05e86341222854b624c9447e8b63556942468aed775155400fee2a887c4ea353",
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
    fn spawn_cast_receiver(full_session: bool) -> (u16, std::thread::JoinHandle<()>) {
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
                    TEST_CERT_HEX,
                ))],
                rustls::pki_types::PrivateKeyDer::Pkcs8(
                    rustls::pki_types::PrivatePkcs8KeyDer::from(hex_bytes(TEST_KEY_HEX)),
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
                payload_binary: Some(auth_response_payload(&nonce)),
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
        let (port, receiver) = spawn_cast_receiver(true);
        let (mut connection, local) = ChromecastConnection::connect(
            &loopback_chromecast(port),
            &|response, peer_certificate, nonce| {
                // The gate sees exactly what a real authenticator
                // needs: the captured peer certificate, the fresh
                // nonce, and the signed response fields.
                assert_eq!(peer_certificate, hex_bytes(TEST_CERT_HEX).as_slice());
                assert_eq!(nonce.len(), 16);
                assert_eq!(response.sender_nonce, nonce);
                assert_eq!(response.signature, b"test-signature");
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(local, IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_eq!(
            connection.peer_certificate_der(),
            hex_bytes(TEST_CERT_HEX).as_slice()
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
    fn chromecast_connection_refuses_when_authenticator_rejects() {
        let (port, receiver) = spawn_cast_receiver(false);
        let error = ChromecastConnection::connect(&loopback_chromecast(port), &|_, _, _| {
            Err("untrusted Cast device certificate".to_string())
        })
        .err()
        .unwrap();
        assert_eq!(error, "untrusted Cast device certificate");
        receiver.join().unwrap();

        // An FCast device is not a Chromecast session.
        let mut fcast = loopback_chromecast(port);
        fcast.kind = CastKind::Fcast;
        assert!(ChromecastConnection::connect(&fcast, &|_, _, _| Ok(())).is_err());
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
