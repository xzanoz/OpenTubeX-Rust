//! Port of `src/castManifestRewrite.js`.
//!
//! Rewrites DASH and HLS cast manifests so every resource URL goes through
//! the caller's `register` callback, which hands back the relay URL the
//! receiver should fetch instead.
//!
//! Caller boundary: `register` receives a [`RegisterRequest`] and returns
//! the replacement URL or an error message. URL resolution follows the WHATWG
//! rules the original gets from `new URL` for the shapes manifests contain
//! (absolute, protocol-relative, root-relative, and relative references with
//! dot segments, query, and fragment); scheme and host are lowercased and
//! default ports dropped, as `URL.href` does. The DASH parser is a small
//! strict XML reader standing in for `sax`: elements, attributes, text, and
//! CDATA are kept, comments and processing instructions are dropped (the
//! original sets no handlers for them), a doctype is rejected, and entity
//! references in text and attribute values are decoded.

use std::collections::HashMap;

pub const MAX_MANIFEST_SIZE: usize = 2_000_000;
pub const MAX_CAST_SUBTITLE_BYTES: usize = 8 * 1024 * 1024;
pub const MIN_RESOURCE_GRACE_MS: f64 = 120_000.0;
const MAX_RESOURCES: usize = 65_536;
// Variable contexts are retained in every registered resource key.
const MAX_HLS_VARIABLES_SIZE: usize = 8192;

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The context a DASH XLink registration carries: the element the imported
/// node replaces, and the bases its URLs resolve against.
#[derive(Clone, Debug, PartialEq)]
pub struct DashContext {
    pub root_name: String,
    pub bases: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegisterRequest {
    /// One URL, or several alternatives when a manifest lists multiple bases.
    pub urls: Vec<String>,
    pub content_type: Option<String>,
    /// HLS variable snapshot in scope for this resource.
    pub variables: Option<Vec<(String, String)>>,
    pub dash_context: Option<DashContext>,
}

pub type Register<'a> = &'a mut dyn FnMut(RegisterRequest) -> Result<String, String>;

fn register_urls(register: Register, urls: Vec<String>) -> Result<String, String> {
    register(RegisterRequest {
        urls,
        content_type: None,
        variables: None,
        dash_context: None,
    })
}

/// Resolves `value` against `base` like `new URL(value, base)`, rejecting
/// non-HTTP(S) schemes and embedded credentials.
fn http_url(value: &str, base: Option<&str>) -> Result<String, String> {
    let resolved = resolve_url(value.trim(), base)?;
    let (scheme, rest) = resolved
        .split_once("://")
        .ok_or_else(|| "Unsupported Cast resource URL".to_string())?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err("Unsupported Cast resource URL".to_string());
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.contains('@') || authority.is_empty() {
        return Err("Unsupported Cast resource URL".to_string());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) && !port.is_empty() => {
            (host, Some(port))
        }
        _ => (authority, None),
    };
    let default_port = if scheme == "http" { "80" } else { "443" };
    let authority = match port {
        Some(port) if port != default_port => {
            format!("{}:{}", host.to_ascii_lowercase(), port)
        }
        _ => host.to_ascii_lowercase(),
    };
    let mut path_and_rest = &rest[authority_end..];
    if path_and_rest.is_empty() {
        path_and_rest = "/";
    } else if !path_and_rest.starts_with('/') {
        // `URL.href` always has a path for http(s), even before ? or #.
        return Ok(format!("{scheme}://{authority}/{path_and_rest}"));
    }
    Ok(format!("{scheme}://{authority}{path_and_rest}"))
}

fn split_fragment(url: &str) -> (&str, &str) {
    match url.find('#') {
        Some(index) => (&url[..index], &url[index..]),
        None => (url, ""),
    }
}

fn has_scheme(value: &str) -> bool {
    let mut chars = value.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return false,
    }
    for c in chars {
        if c == ':' {
            return true;
        }
        if !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
            return false;
        }
    }
    false
}

fn resolve_url(value: &str, base: Option<&str>) -> Result<String, String> {
    if has_scheme(value) {
        // Normalize dot segments in an absolute URL's path too.
        if let Some((scheme_authority, path)) = split_authority(value) {
            let (path, suffix) = split_path_suffix(path);
            return Ok(format!(
                "{scheme_authority}{}{suffix}",
                remove_dot_segments(path)
            ));
        }
        return Ok(value.to_string());
    }
    let base = base.ok_or_else(|| "Unsupported Cast resource URL".to_string())?;
    let (base_no_fragment, _) = split_fragment(base);
    if let Some(rest) = value.strip_prefix("//") {
        let scheme = base_no_fragment.split(':').next().unwrap_or("https");
        return resolve_url(&format!("{scheme}://{rest}"), None);
    }
    let (base_authority, base_path) = split_authority(base_no_fragment)
        .ok_or_else(|| "Unsupported Cast resource URL".to_string())?;
    if value.is_empty() {
        return Ok(base_no_fragment.to_string());
    }
    if let Some(query) = value.strip_prefix('?') {
        let (path, _) = split_path_suffix(base_path);
        return Ok(format!("{base_authority}{path}?{query}"));
    }
    if value.starts_with('#') {
        return Ok(format!("{base_no_fragment}{value}"));
    }
    let (value_path, suffix) = split_path_suffix(value);
    let merged = if value_path.starts_with('/') {
        value_path.to_string()
    } else {
        let (base_path_only, _) = split_path_suffix(base_path);
        match base_path_only.rfind('/') {
            Some(index) => format!("{}{value_path}", &base_path_only[..=index]),
            None => format!("/{value_path}"),
        }
    };
    Ok(format!(
        "{base_authority}{}{suffix}",
        remove_dot_segments(&merged)
    ))
}

/// Splits `scheme://authority` from the path that follows it.
fn split_authority(url: &str) -> Option<(&str, &str)> {
    let after_scheme = url.find("://")? + 3;
    match url[after_scheme..].find(['/', '?', '#']) {
        Some(index) => Some((&url[..after_scheme + index], &url[after_scheme + index..])),
        None => Some((url, "")),
    }
}

fn split_path_suffix(path: &str) -> (&str, &str) {
    match path.find(['?', '#']) {
        Some(index) => (&path[..index], &path[index..]),
        None => (path, ""),
    }
}

fn remove_dot_segments(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    let trailing_slash = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            segment => segments.push(segment),
        }
    }
    let mut out = format!("/{}", segments.join("/"));
    if trailing_slash && !out.ends_with('/') {
        out.push('/');
    }
    out
}

fn url_pathname(url: &str) -> Option<String> {
    let (_, path) = split_authority(url)?;
    let (path, _) = split_path_suffix(path);
    Some(path.to_string())
}

/// HLS players such as Shaka, which Google Cast receivers use, infer the
/// segment format from the file extension. Without it, they treat the packed
/// AAC audio of YouTube live streams, named `seg.ts`, as MP4 and never play.
/// `hls_variables` mirrors the original's second argument: `None` for
/// `undefined`, which disables the extension.
pub fn hls_extension(url: &str, hls_variables: Option<&[(String, String)]>) -> String {
    if hls_variables.is_none() || url.to_ascii_lowercase().starts_with("data:") {
        return String::new();
    }
    let Some(pathname) = url_pathname(url) else {
        return String::new();
    };
    match pathname.rfind('.') {
        Some(index) => {
            let extension = &pathname[index..];
            let body = &extension[1..];
            if (1..=8).contains(&body.len())
                && body.chars().all(|c| c.is_ascii_alphanumeric())
                && !pathname[..index].ends_with('/')
            {
                extension.to_string()
            } else {
                String::new()
            }
        }
        None => String::new(),
    }
}

// --- DASH ---

#[derive(Clone, Debug)]
enum Node {
    Text(String),
    Element {
        name: String,
        attributes: Vec<(String, String)>,
        children: Vec<Node>,
    },
}

impl Node {
    fn local_name(&self) -> Option<&str> {
        match self {
            Node::Text(_) => None,
            Node::Element { name, .. } => Some(name.rsplit(':').next().unwrap_or(name)),
        }
    }

    fn attribute(&self, name: &str) -> Option<&str> {
        match self {
            Node::Element { attributes, .. } => attributes
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str()),
            Node::Text(_) => None,
        }
    }

    fn text_content(&self) -> String {
        match self {
            Node::Text(text) => text.clone(),
            Node::Element { children, .. } => children.iter().map(Node::text_content).collect(),
        }
    }
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let after = &rest[index + 1..];
        let Some(end) = after.find(';') else {
            out.push('&');
            rest = after;
            continue;
        };
        let entity = &after[..end];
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
            Some(c) => {
                out.push(c);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[allow(clippy::type_complexity)]
fn parse_xml(xml: &str) -> Result<Vec<Node>, String> {
    let mut stack: Vec<(String, Vec<(String, String)>, Vec<Node>)> =
        vec![(String::new(), Vec::new(), Vec::new())];
    let mut rest = xml;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("<!--") {
            let end = after.find("-->").ok_or("Invalid Cast DASH manifest")?;
            rest = &after[end + 3..];
        } else if rest.starts_with("<!DOCTYPE") || rest.starts_with("<!doctype") {
            return Err("Unsupported Cast manifest doctype".to_string());
        } else if let Some(after) = rest.strip_prefix("<![CDATA[") {
            let end = after.find("]]>").ok_or("Invalid Cast DASH manifest")?;
            stack
                .last_mut()
                .unwrap()
                .2
                .push(Node::Text(after[..end].to_string()));
            rest = &after[end + 3..];
        } else if let Some(after) = rest.strip_prefix("<?") {
            let end = after.find("?>").ok_or("Invalid Cast DASH manifest")?;
            rest = &after[end + 2..];
        } else if let Some(after) = rest.strip_prefix("</") {
            let end = after.find('>').ok_or("Invalid Cast DASH manifest")?;
            let name = after[..end].trim();
            if stack.len() < 2 || stack.last().unwrap().0 != name {
                return Err("Invalid Cast DASH manifest".to_string());
            }
            let (name, attributes, children) = stack.pop().unwrap();
            stack.last_mut().unwrap().2.push(Node::Element {
                name,
                attributes,
                children,
            });
            rest = &after[end + 1..];
        } else if let Some(after) = rest.strip_prefix('<') {
            let (name, attributes, self_closing, consumed) = parse_open_tag(after)?;
            if self_closing {
                stack.last_mut().unwrap().2.push(Node::Element {
                    name,
                    attributes,
                    children: Vec::new(),
                });
            } else {
                stack.push((name, attributes, Vec::new()));
            }
            rest = &after[consumed..];
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            let text = decode_entities(&rest[..end]);
            if !text.is_empty() {
                stack.last_mut().unwrap().2.push(Node::Text(text));
            }
            rest = &rest[end..];
        }
    }
    if stack.len() != 1 {
        return Err("Invalid Cast DASH manifest".to_string());
    }
    Ok(stack.pop().unwrap().2)
}

#[allow(clippy::type_complexity)]
fn parse_open_tag(after: &str) -> Result<(String, Vec<(String, String)>, bool, usize), String> {
    let invalid = || "Invalid Cast DASH manifest".to_string();
    let name_end = after
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .ok_or_else(invalid)?;
    let name = after[..name_end].to_string();
    if name.is_empty() {
        return Err(invalid());
    }
    let mut attributes = Vec::new();
    let mut pos = name_end;
    loop {
        while after[pos..].starts_with(|c: char| c.is_whitespace()) {
            pos += 1;
        }
        if after[pos..].starts_with("/>") {
            return Ok((name, attributes, true, pos + 2));
        }
        if after[pos..].starts_with('>') {
            return Ok((name, attributes, false, pos + 1));
        }
        let attr_rest = &after[pos..];
        let eq = attr_rest.find('=').ok_or_else(invalid)?;
        let attr_name = attr_rest[..eq].trim().to_string();
        let value_rest = attr_rest[eq + 1..].trim_start();
        let quote = value_rest.chars().next().ok_or_else(invalid)?;
        if quote != '"' && quote != '\'' {
            return Err(invalid());
        }
        let value_end = value_rest[1..].find(quote).ok_or_else(invalid)?;
        let value = decode_entities(&value_rest[1..1 + value_end]);
        attributes.push((attr_name, value));
        pos = after.len() - value_rest.len() + 1 + value_end + 1;
    }
}

/// The MIME type of a video AdaptationSet, which its Representations may
/// state instead.
fn adaptation_set_video_type(node: &Node) -> Option<String> {
    if node.local_name() != Some("AdaptationSet") {
        return None;
    }
    let mime_type = node.attribute("mimeType").or_else(|| match node {
        Node::Element { children, .. } => children
            .iter()
            .find(|child| child.local_name() == Some("Representation"))
            .and_then(|child| child.attribute("mimeType")),
        Node::Text(_) => None,
    })?;
    if mime_type.to_ascii_lowercase().starts_with("video/") {
        Some(mime_type.to_ascii_lowercase())
    } else {
        None
    }
}

struct DashRewriter<'a> {
    base: String,
    register: Register<'a>,
    single_video_container: bool,
}

impl DashRewriter<'_> {
    fn resolve_urls(&self, values: &[&str], bases: &[Option<&str>]) -> Result<Vec<String>, String> {
        let mut urls: Vec<String> = Vec::new();
        for value in values {
            for base in bases {
                let url = http_url(value, *base)?;
                if !urls.contains(&url) {
                    urls.push(url);
                }
                if urls.len() > MAX_RESOURCES {
                    return Err("Too many Cast resource alternatives".to_string());
                }
            }
        }
        Ok(urls)
    }

    fn element_xml_base(&self, node: &Node, inherited: &str) -> Result<String, String> {
        match node.attribute("xml:base") {
            Some(value) => http_url(value, Some(inherited)),
            None => Ok(inherited.to_string()),
        }
    }

    fn render_attributes(
        &mut self,
        node: &Node,
        bases: &[String],
        inherited_bases: &[String],
        xml_base: &str,
    ) -> Result<String, String> {
        let element = node.local_name().unwrap_or("");
        let Node::Element { attributes, .. } = node else {
            return Ok(String::new());
        };
        let mut out = String::new();
        for (name, original) in attributes {
            if name == "xml:base" {
                continue;
            }
            let attribute = name.rsplit(':').next().unwrap_or(name);
            let mut value = original.clone();
            // Resolve-to-zero tells the DASH client to remove an element
            // without fetching it.
            if attribute == "href"
                && ["Period", "AdaptationSet", "SegmentList"].contains(&element)
                && value != "urn:mpeg:dash:resolve-to-zero:2013"
            {
                // XLinks resolve against the element's XML base; imported
                // media inherits the containing DASH element's bases when
                // the receiver replaces the node.
                value = (self.register)(RegisterRequest {
                    urls: vec![http_url(&value, Some(xml_base))?],
                    content_type: Some("application/dash+xml".to_string()),
                    variables: None,
                    dash_context: Some(DashContext {
                        root_name: element.to_string(),
                        bases: inherited_bases.to_vec(),
                    }),
                })?;
            } else if element == "UTCTiming"
                && attribute == "value"
                && is_http_utc_scheme(node.attribute("schemeIdUri").unwrap_or(""))
            {
                let mut parts = Vec::new();
                for url in value.split_whitespace() {
                    let resolved = self.resolve_urls(
                        &[url],
                        &bases.iter().map(|b| Some(b.as_str())).collect::<Vec<_>>(),
                    )?;
                    parts.push(register_urls(self.register, resolved)?);
                }
                value = parts.join(" ");
            } else if ["media", "initialization", "sourceURL"].contains(&attribute)
                || (attribute == "href" && value != "urn:mpeg:dash:resolve-to-zero:2013")
                || (attribute == "index" && ["SegmentTemplate", "SegmentURL"].contains(&element))
                || (attribute == "bitstreamSwitching" && element == "SegmentTemplate")
            {
                let resolved = self.resolve_urls(
                    &[&value],
                    &bases.iter().map(|b| Some(b.as_str())).collect::<Vec<_>>(),
                )?;
                value = register_urls(self.register, resolved)?;
            }
            out.push_str(&format!(" {name}=\"{}\"", escape_xml(&value)));
        }
        Ok(out)
    }

    fn render(
        &mut self,
        node: &Node,
        inherited_bases: &[String],
        inherited_xml_base: &str,
    ) -> Result<String, String> {
        let Node::Element { name, children, .. } = node else {
            return Ok(match node {
                Node::Text(text) => escape_xml(text),
                Node::Element { .. } => unreachable!(),
            });
        };
        let local = node.local_name().unwrap_or("");
        // Patch operations need the original MPD context to resolve their
        // URLs. Use full MPD refreshes until the relay supports that context.
        if local == "PatchLocation" {
            return Ok(String::new());
        }
        let xml_base = self.element_xml_base(node, inherited_xml_base)?;
        let local_bases: Vec<String> = if node.attribute("xml:base").is_some() {
            vec![xml_base.clone()]
        } else {
            inherited_bases.to_vec()
        };
        if local == "Location" {
            // Manifest refreshes use the XML base, independently of media BaseURL.
            let url = (self.register)(RegisterRequest {
                urls: vec![http_url(&node.text_content(), Some(&xml_base))?],
                content_type: Some("application/dash+xml".to_string()),
                variables: None,
                dash_context: None,
            })?;
            let attributes =
                self.render_attributes(node, &[xml_base.clone()], &[xml_base.clone()], &xml_base)?;
            return Ok(format!("<{name}{attributes}>{}</{name}>", escape_xml(&url)));
        }
        let base_children: Vec<&Node> = children
            .iter()
            .filter(|child| child.local_name() == Some("BaseURL"))
            .collect();
        let mut base_urls: HashMap<*const Node, Vec<String>> = HashMap::new();
        for child in &base_children {
            let bases: Vec<Option<String>> = if child.attribute("xml:base").is_some() {
                vec![Some(self.element_xml_base(child, &xml_base)?)]
            } else {
                local_bases.iter().cloned().map(Some).collect()
            };
            let resolved = self.resolve_urls(
                &[child.text_content().trim()],
                &bases.iter().map(|b| b.as_deref()).collect::<Vec<_>>(),
            )?;
            base_urls.insert(*child as *const Node, resolved);
        }
        let effective_bases: Vec<String> = if base_children.is_empty() {
            local_bases.clone()
        } else {
            let flat: Vec<String> = base_children
                .iter()
                .flat_map(|child| base_urls[&(*child as *const Node)].clone())
                .collect();
            self.resolve_urls(
                &flat.iter().map(String::as_str).collect::<Vec<_>>(),
                &[None],
            )?
        };
        let attributes = self.render_attributes(node, &effective_bases, &local_bases, &xml_base)?;
        let is_webm = |child: &Node| {
            adaptation_set_video_type(child).is_some_and(|t| t.starts_with("video/webm"))
        };
        let drop_webm = self.single_video_container
            && local == "Period"
            && children
                .iter()
                .any(|child| adaptation_set_video_type(child).is_some() && !is_webm(child));
        let mut rendered_children = String::new();
        for child in children {
            if drop_webm && is_webm(child) {
                continue;
            }
            if let Some(urls) = base_urls.get(&(child as *const Node)) {
                let child_xml_base = self.element_xml_base(child, &xml_base)?;
                let child_attributes =
                    self.render_attributes(child, urls, &local_bases, &child_xml_base)?;
                let registered = register_urls(self.register, urls.clone())?;
                let Node::Element {
                    name: child_name, ..
                } = child
                else {
                    unreachable!()
                };
                rendered_children.push_str(&format!(
                    "<{child_name}{child_attributes}>{}</{child_name}>",
                    escape_xml(&registered)
                ));
            } else {
                rendered_children.push_str(&self.render(child, &effective_bases, &xml_base)?);
            }
        }
        Ok(format!("<{name}{attributes}>{rendered_children}</{name}>"))
    }
}

fn is_http_utc_scheme(scheme: &str) -> bool {
    let Some(rest) = scheme.strip_prefix("urn:mpeg:dash:utc:http-") else {
        return false;
    };
    let Some((kind, year)) = rest.rsplit_once(':') else {
        return false;
    };
    ["head", "xsdate", "iso", "ntp"].contains(&kind) && ["2012", "2014"].contains(&year)
}

/// Rewrites resource URLs while retaining DASH ranges and segment templates.
/// `single_video_container` drops WebM video when a period also has MP4
/// video: the GStreamer FCast desktop receiver then downloads two video
/// streams and no audio, and never starts playback. `on_root` receives the
/// root element's attributes.
#[allow(clippy::type_complexity)]
pub fn rewrite_cast_dash(
    xml: &str,
    base: &str,
    register: Register,
    dash_context: Option<&DashContext>,
    on_root: Option<&mut dyn FnMut(&[(String, String)])>,
    single_video_container: bool,
) -> Result<String, String> {
    if xml.len() > MAX_MANIFEST_SIZE {
        return Err("Cast manifest is too large".to_string());
    }
    let roots = parse_xml(xml)?;
    let document_root = roots
        .iter()
        .find(|node| matches!(node, Node::Element { .. }));
    let expected = dash_context.map_or("MPD", |context| context.root_name.as_str());
    if document_root.and_then(Node::local_name) != Some(expected) {
        return Err("Invalid Cast DASH manifest".to_string());
    }
    if let (Some(on_root), Some(Node::Element { attributes, .. })) = (on_root, document_root) {
        on_root(attributes);
    }
    let bases: Vec<String> =
        dash_context.map_or_else(|| vec![base.to_string()], |context| context.bases.clone());
    let mut rewriter = DashRewriter {
        base: base.to_string(),
        register,
        single_video_container,
    };
    let base = rewriter.base.clone();
    let mut out = String::new();
    for node in &roots {
        out.push_str(&rewriter.render(node, &bases, &base)?);
    }
    Ok(out)
}

// --- HLS ---

pub fn rewrite_cast_hls(
    text: &str,
    base: &str,
    register: Register,
    parent_variables: &[(String, String)],
) -> Result<String, String> {
    if text.len() > MAX_MANIFEST_SIZE || !text.trim_start().starts_with("#EXTM3U") {
        return Err("Invalid Cast HLS manifest".to_string());
    }
    let mut variables: Vec<(String, String)> = Vec::new();
    let mut variable_snapshot: Vec<(String, String)> = Vec::new();
    let mut variables_size = 0usize;
    let mut next_is_playlist = false;
    // Nested definitions can grow exponentially; bound all expansion per manifest.
    let mut expansion_budget = MAX_MANIFEST_SIZE as i64;

    fn substitute(
        value: &str,
        variables: &[(String, String)],
        expansion_budget: &mut i64,
    ) -> Result<String, String> {
        let mut out = String::new();
        let mut rest = value;
        while let Some(index) = rest.find("{$") {
            out.push_str(&rest[..index]);
            let after = &rest[index + 2..];
            let Some(end) = after.find('}') else {
                out.push_str(&rest[index..]);
                return Ok(out);
            };
            let name = &after[..end];
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                out.push_str(&rest[index..index + 2 + end + 1]);
                rest = &after[end + 1..];
                continue;
            }
            let Some((_, replacement)) = variables.iter().find(|(k, _)| k == name) else {
                return Err("Undefined HLS variable".to_string());
            };
            *expansion_budget -= replacement.len() as i64;
            if *expansion_budget < 0 {
                return Err("HLS variable expansion is too large".to_string());
            }
            out.push_str(replacement);
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }

    let mut lines_out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        if let Some(rest) = line.strip_prefix("#EXT-X-DEFINE:") {
            let mut attributes: Vec<(String, String)> = Vec::new();
            let mut scan = rest;
            while let Some(eq) = scan.find("=\"") {
                let name_start = scan[..eq]
                    .rfind(|c: char| !(c.is_ascii_uppercase()))
                    .map_or(0, |i| i + 1);
                let name = &scan[name_start..eq];
                let value_rest = &scan[eq + 2..];
                let Some(value_end) = value_rest.find('"') else {
                    break;
                };
                if !name.is_empty() {
                    attributes.push((
                        name.to_string(),
                        substitute(&value_rest[..value_end], &variables, &mut expansion_budget)?,
                    ));
                }
                scan = &value_rest[value_end + 1..];
            }
            let get = |name: &str| {
                attributes
                    .iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.clone())
            };
            let definitions: Vec<&str> = ["NAME", "IMPORT", "QUERYPARAM"]
                .into_iter()
                .filter(|name| get(name).is_some())
                .collect();
            if definitions.len() != 1 {
                return Err("Invalid HLS variable definition".to_string());
            }
            let name = get(definitions[0]).unwrap();
            let value = match definitions[0] {
                "NAME" => get("VALUE"),
                "IMPORT" => parent_variables
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| v.clone()),
                _ => query_param(base, &name),
            };
            variables_size += name.len() + value.as_ref().map_or(0, String::len);
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                || variables.iter().any(|(k, _)| *k == name)
                || value.is_none()
                || value
                    .as_ref()
                    .is_some_and(|v| v.contains(['"', '\r', '\n']))
                || variables_size > MAX_HLS_VARIABLES_SIZE
            {
                return Err("Invalid HLS variable definition".to_string());
            }
            variables.push((name, value.unwrap()));
            variable_snapshot = variables.clone();
            // Definitions, imports and query parameters have already been consumed.
            lines_out.push(String::new());
            continue;
        }
        if !line.trim().is_empty() && !line.starts_with('#') {
            let resolved = substitute(line.trim(), &variables, &mut expansion_budget)?;
            let result = register(RegisterRequest {
                urls: vec![http_url(&resolved, Some(base))?],
                content_type: next_is_playlist.then(|| "application/x-mpegurl".to_string()),
                variables: Some(variable_snapshot.clone()),
                dash_context: None,
            })?;
            next_is_playlist = false;
            lines_out.push(result);
            continue;
        }
        if line.starts_with("#EXT-X-STREAM-INF:") {
            next_is_playlist = true;
        }
        let playlist = [
            "#EXT-X-MEDIA:",
            "#EXT-X-I-FRAME-STREAM-INF:",
            "#EXT-X-RENDITION-REPORT:",
        ]
        .iter()
        .any(|prefix| line.starts_with(prefix));
        // Substitute inside every quoted value first, then register URI="…".
        let substituted = substitute_quoted(line, &variables, &mut expansion_budget)?;
        lines_out.push(rewrite_uri_attributes(
            &substituted,
            base,
            register,
            playlist,
            &variable_snapshot,
        )?);
    }
    Ok(lines_out.join("\n"))
}

fn query_param(url: &str, name: &str) -> Option<String> {
    let query = url.split('?').nth(1)?.split('#').next()?;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if percent_decode(key) == name {
            return Some(percent_decode(value));
        }
    }
    None
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let decoded = if bytes[i] == b'%' && i + 2 < bytes.len() {
            u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16).ok()
        } else {
            None
        };
        if let Some(byte) = decoded {
            out.push(byte);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn substitute_quoted(
    line: &str,
    variables: &[(String, String)],
    expansion_budget: &mut i64,
) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = line;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let Some(end) = after.find(['"', '\r', '\n']) else {
            break;
        };
        if !after[end..].starts_with('"') {
            break;
        }
        out.push_str(&rest[..=start]);
        // Reuse the same substitution as resource lines.
        let value = &after[..end];
        let mut substituted = String::new();
        let mut inner = value;
        loop {
            match inner.find("{$") {
                Some(index) => {
                    substituted.push_str(&inner[..index]);
                    let after_var = &inner[index + 2..];
                    let Some(var_end) = after_var.find('}') else {
                        substituted.push_str(&inner[index..]);
                        break;
                    };
                    let name = &after_var[..var_end];
                    if name.is_empty()
                        || !name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    {
                        substituted.push_str(&inner[index..index + 2 + var_end + 1]);
                        inner = &after_var[var_end + 1..];
                        continue;
                    }
                    let Some((_, replacement)) = variables.iter().find(|(k, _)| k == name) else {
                        return Err("Undefined HLS variable".to_string());
                    };
                    *expansion_budget -= replacement.len() as i64;
                    if *expansion_budget < 0 {
                        return Err("HLS variable expansion is too large".to_string());
                    }
                    substituted.push_str(replacement);
                    inner = &after_var[var_end + 1..];
                }
                None => {
                    substituted.push_str(inner);
                    break;
                }
            }
        }
        out.push_str(&substituted);
        out.push('"');
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn rewrite_uri_attributes(
    line: &str,
    base: &str,
    register: Register,
    playlist: bool,
    variable_snapshot: &[(String, String)],
) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = line;
    while let Some(index) = rest.find("URI=\"") {
        let after = &rest[index + 5..];
        let Some(end) = after.find('"') else {
            break;
        };
        if end == 0 {
            // The original's URI="([^"]+)" needs a non-empty value.
            out.push_str(&rest[..index + 5]);
            rest = after;
            continue;
        }
        out.push_str(&rest[..index + 5]);
        let registered = register(RegisterRequest {
            urls: vec![http_url(&after[..end], Some(base))?],
            content_type: playlist.then(|| "application/x-mpegurl".to_string()),
            variables: Some(variable_snapshot.to_vec()),
            dash_context: None,
        })?;
        out.push_str(&registered);
        out.push('"');
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

// --- Resource grace ---

fn js_number(text: &str) -> f64 {
    // Number("1.2.3") is NaN; a plain parse matches for manifest numbers.
    text.trim().parse().unwrap_or(f64::NAN)
}

fn leading_duration(line: &str, prefix: &str) -> Option<f64> {
    let rest = line.strip_prefix(prefix)?;
    let captured: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if captured.is_empty() {
        None
    } else {
        Some(js_number(&captured))
    }
}

pub fn hls_resource_grace(text: &str) -> Result<f64, String> {
    let mut duration = 0.0;
    let mut longest = 0.0f64;
    let mut target = 0.0;
    for line in text.split('\n') {
        let value = leading_duration(line, "#EXTINF:").or_else(|| {
            if line.starts_with("#EXT-X-PART:") {
                // Quoted values may hold a DURATION= lookalike; blank them.
                let mut blanked = String::new();
                let mut in_quotes = false;
                for c in line.chars() {
                    if c == '"' {
                        in_quotes = !in_quotes;
                        blanked.push('"');
                    } else if !in_quotes {
                        blanked.push(c);
                    }
                }
                let mut search = blanked.as_str();
                loop {
                    let index = search.find("DURATION=")?;
                    let before = &search[..index];
                    if before.ends_with(':') || before.ends_with(',') {
                        let rest = &search[index + "DURATION=".len()..];
                        let captured: String = rest
                            .chars()
                            .take_while(|c| c.is_ascii_digit() || *c == '.')
                            .collect();
                        return if captured.is_empty() {
                            None
                        } else {
                            Some(js_number(&captured))
                        };
                    }
                    search = &search[index + 1..];
                }
            } else {
                None
            }
        });
        if let Some(value) = value.filter(|v| v.is_finite()) {
            duration += value;
            longest = longest.max(value);
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
            let parsed = js_number(rest);
            target = if parsed == 0.0 || parsed.is_nan() {
                0.0
            } else {
                parsed
            };
        }
    }
    // Include a full playlist plus a segment, and at least three target
    // durations for partial segments. The minimum also covers delayed
    // receiver requests.
    let grace_ms = MIN_RESOURCE_GRACE_MS
        .max((duration + longest) * 1000.0)
        .max(target * 3000.0);
    if !grace_ms.is_finite() {
        return Err("Invalid Cast HLS duration".to_string());
    }
    Ok(grace_ms)
}

fn dash_duration(value: Option<&str>) -> f64 {
    let Some(value) = value else { return 0.0 };
    let Some(rest) = value.strip_prefix('P') else {
        return 0.0;
    };
    let (date, time) = match rest.split_once('T') {
        Some((date, time)) => (date, Some(time)),
        None => (rest, None),
    };
    // Calendar units use their longest duration to keep retirement conservative.
    let mut total_seconds = 0.0;
    let mut seen_any = false;
    let mut parse_part = |part: &str, units: &[(char, f64)], total: &mut f64| -> bool {
        let mut rest = part;
        let mut last_unit = usize::MAX;
        while !rest.is_empty() {
            let digit_end = rest
                .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                .unwrap_or(rest.len());
            if digit_end == 0 {
                return false;
            }
            let (number, after) = rest.split_at(digit_end);
            let Some(unit) = after.chars().next() else {
                return false;
            };
            let Some(position) = units.iter().position(|(u, _)| *u == unit) else {
                return false;
            };
            if position <= last_unit && last_unit != usize::MAX {
                // Units must appear in order, each at most once; the regex
                // also rejects a repeated or out-of-order unit by not
                // matching the whole string.
                if position == last_unit {
                    return false;
                }
            }
            if position < last_unit && last_unit != usize::MAX {
                return false;
            }
            last_unit = position;
            let value: f64 = match number.parse() {
                Ok(value) => value,
                Err(_) => return false,
            };
            // Only seconds may be fractional in the original regex.
            if unit != 'S' && number.contains('.') {
                return false;
            }
            *total += value * units[position].1;
            seen_any = true;
            rest = &after[unit.len_utf8()..];
        }
        true
    };
    let date_units = [
        ('Y', 366.0 * 86400.0),
        ('M', 31.0 * 86400.0),
        ('D', 86400.0),
    ];
    let time_units = [('H', 3600.0), ('M', 60.0), ('S', 1.0)];
    if !parse_part(date, &date_units, &mut total_seconds) {
        return 0.0;
    }
    if let Some(time) = time {
        if !parse_part(time, &time_units, &mut total_seconds) {
            return 0.0;
        }
    }
    let _ = seen_any;
    total_seconds * 1000.0
}

/// `attributes` are the MPD root attributes, as handed to `on_root`.
pub fn dash_resource_grace(attributes: &[(String, String)]) -> Result<f64, String> {
    let get = |name: &str| {
        attributes
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    };
    let grace_ms = MIN_RESOURCE_GRACE_MS.max(
        dash_duration(get("timeShiftBufferDepth"))
            + dash_duration(get("maxSegmentDuration"))
            + 2.0 * dash_duration(get("minimumUpdatePeriod")),
    );
    if !grace_ms.is_finite() {
        return Err("Invalid Cast DASH duration".to_string());
    }
    Ok(grace_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn echo_register() -> impl FnMut(RegisterRequest) -> Result<String, String> {
        |request| Ok(format!("relay:{}", request.urls.join("|")))
    }

    #[test]
    fn hls_extension_rules() {
        assert_eq!(hls_extension("https://x/seg.ts?y=1", Some(&[])), ".ts");
        assert_eq!(hls_extension("https://x/seg.ts", None), "");
        assert_eq!(hls_extension("data:video/mp4;base64,xx", Some(&[])), "");
        assert_eq!(hls_extension("https://x/seg", Some(&[])), "");
        assert_eq!(hls_extension("https://x/a.verylongext", Some(&[])), "");
    }

    #[test]
    fn http_url_resolution_and_rejection() {
        assert_eq!(
            http_url("../seg.ts", Some("https://EXAMPLE.com:443/a/b/list.m3u8")).unwrap(),
            "https://example.com/a/seg.ts"
        );
        assert_eq!(
            http_url("//cdn.example.com/x", Some("http://a/b")).unwrap(),
            "http://cdn.example.com/x"
        );
        assert!(http_url("file:///etc/passwd", None).is_err());
        assert!(http_url("https://user:pass@x/y", None).is_err());
        assert_eq!(http_url("https://x", None).unwrap(), "https://x/");
    }

    #[test]
    fn dash_rewrite_registers_media_and_base_urls() {
        let xml = r#"<?xml version="1.0"?><MPD><Period><AdaptationSet mimeType="video/mp4"><BaseURL>cdn/</BaseURL><SegmentTemplate media="seg-$Number$.m4s" initialization="init.mp4"/></AdaptationSet></Period></MPD>"#;
        let mut register = echo_register();
        let out = rewrite_cast_dash(
            xml,
            "https://x/manifest.mpd",
            &mut register,
            None,
            None,
            false,
        )
        .unwrap();
        assert!(out.contains("relay:https://x/cdn/"), "{out}");
        assert!(
            out.contains("relay:https://x/cdn/seg-$Number$.m4s"),
            "{out}"
        );
        assert!(out.contains("relay:https://x/cdn/init.mp4"), "{out}");
    }

    #[test]
    fn dash_rejects_doctype_and_wrong_root() {
        let mut register = echo_register();
        assert!(rewrite_cast_dash(
            "<!DOCTYPE MPD><MPD/>",
            "https://x/",
            &mut register,
            None,
            None,
            false
        )
        .is_err());
        assert!(
            rewrite_cast_dash("<Other/>", "https://x/", &mut register, None, None, false).is_err()
        );
    }

    #[test]
    fn dash_single_video_container_drops_webm() {
        let xml = r#"<MPD><Period><AdaptationSet mimeType="video/webm"><Representation/></AdaptationSet><AdaptationSet mimeType="video/mp4"><Representation/></AdaptationSet><AdaptationSet mimeType="audio/mp4"><Representation/></AdaptationSet></Period></MPD>"#;
        let mut register = echo_register();
        let out = rewrite_cast_dash(xml, "https://x/", &mut register, None, None, true).unwrap();
        assert!(!out.contains("webm"), "{out}");
        assert!(out.contains("audio/mp4"), "{out}");
    }

    #[test]
    fn dash_patch_location_dropped_and_text_escaped() {
        let xml =
            "<MPD><PatchLocation>https://x/patch</PatchLocation><Period>a &amp; b</Period></MPD>";
        let mut register = echo_register();
        let out = rewrite_cast_dash(xml, "https://x/", &mut register, None, None, false).unwrap();
        assert!(!out.contains("PatchLocation"), "{out}");
        assert!(out.contains("a &amp; b"), "{out}");
    }

    #[test]
    fn hls_rewrite_variables_and_playlists() {
        let text = "#EXTM3U\n#EXT-X-DEFINE:NAME=\"host\",VALUE=\"cdn.example.com\"\n#EXT-X-STREAM-INF:BANDWIDTH=1\nhttps://{$host}/variant.m3u8\n#EXTINF:4,\nseg1.ts\n";
        let mut seen: Vec<RegisterRequest> = Vec::new();
        let mut register = |request: RegisterRequest| {
            seen.push(request.clone());
            Ok(format!("relay:{}", request.urls[0]))
        };
        let out = rewrite_cast_hls(text, "https://x/list.m3u8", &mut register, &[]).unwrap();
        assert!(
            out.contains("relay:https://cdn.example.com/variant.m3u8"),
            "{out}"
        );
        assert!(out.contains("relay:https://x/seg1.ts"), "{out}");
        assert_eq!(
            seen[0].content_type.as_deref(),
            Some("application/x-mpegurl")
        );
        assert_eq!(seen[1].content_type, None);
        assert_eq!(
            seen[1].variables.as_deref(),
            Some(&[("host".to_string(), "cdn.example.com".to_string())][..])
        );
    }

    #[test]
    fn hls_rewrite_rejects_undefined_variable_and_bad_manifest() {
        let mut register = echo_register();
        assert!(
            rewrite_cast_hls("#EXTM3U\n{$nope}.ts\n", "https://x/", &mut register, &[]).is_err()
        );
        assert!(rewrite_cast_hls("not a playlist", "https://x/", &mut register, &[]).is_err());
        assert!(rewrite_cast_hls(
            "#EXTM3U\n#EXT-X-DEFINE:IMPORT=\"missing\"\n",
            "https://x/",
            &mut register,
            &[]
        )
        .is_err());
    }

    #[test]
    fn hls_uri_attributes_registered() {
        let text = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,URI=\"audio.m3u8\"\n#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n";
        let mut register = echo_register();
        let out = rewrite_cast_hls(text, "https://x/list.m3u8", &mut register, &[]).unwrap();
        assert!(out.contains("URI=\"relay:https://x/audio.m3u8\""), "{out}");
        assert!(out.contains("URI=\"relay:https://x/key.bin\""), "{out}");
    }

    #[test]
    fn grace_periods() {
        assert_eq!(
            hls_resource_grace("#EXTM3U\n").unwrap(),
            MIN_RESOURCE_GRACE_MS
        );
        let text = "#EXTM3U\n#EXT-X-TARGETDURATION:10\n#EXTINF:60,\na.ts\n#EXTINF:60,\nb.ts\n";
        assert_eq!(hls_resource_grace(text).unwrap(), 180_000.0);
        let attrs = vec![
            ("timeShiftBufferDepth".to_string(), "PT1H".to_string()),
            ("minimumUpdatePeriod".to_string(), "PT30S".to_string()),
        ];
        assert_eq!(dash_resource_grace(&attrs).unwrap(), 3_660_000.0);
        assert_eq!(dash_resource_grace(&[]).unwrap(), MIN_RESOURCE_GRACE_MS);
        // A malformed duration counts as zero, as in the original.
        let bad = vec![("maxSegmentDuration".to_string(), "soon".to_string())];
        assert_eq!(dash_resource_grace(&bad).unwrap(), MIN_RESOURCE_GRACE_MS);
    }
}
