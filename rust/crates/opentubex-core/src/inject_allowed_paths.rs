//! Port of `_scripts/build/injectAllowedPaths.mjs`. There is no JS
//! unit test for this module; the tests below cover the branches of
//! the source script.
//!
//! The caller walks the dist directory and rewrites `main.js`; this
//! module decides which files the renderer may read and performs the
//! placeholder replacement. Paths use `/` here, as the injected list
//! does on every platform. The web-directory exclusion keeps the
//! source's plain string-prefix check.

pub const ALLOWED_PATHS_PLACEHOLDER: &str = "__FREETUBE_ALLOWED_PATHS__";

/// The dist directory name: the script's argument, or `dist`.
pub fn dist_directory_name(argument: Option<&str>) -> &str {
    argument.unwrap_or("dist")
}

/// One entry of the recursive dist listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DistEntry<'a> {
    pub name: &'a str,
    pub parent_path: &'a str,
    pub is_file: bool,
}

/// A main-process chunk: `main.<digits>.js`, with its license file.
pub fn is_main_chunk(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("main.") else {
        return false;
    };
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return false;
    }
    matches!(&rest[digits..], ".js" | ".js.LICENSE.txt")
}

/// Whether a dist file may be read by the renderer: files only, never
/// the main process, preload, or BotGuard script, their chunks and
/// license files, or anything of a web build inside the dist.
pub fn is_allowed(entry: &DistEntry, web_directory: &str) -> bool {
    entry.is_file
        && entry.name != "main.js"
        && entry.name != "main.js.LICENSE.txt"
        && entry.name != "preload.js"
        && entry.name != "botGuardScript.js"
        && !is_main_chunk(entry.name)
        && !entry.parent_path.starts_with(web_directory)
}

/// `path.relative` for `/`-separated paths.
fn relative_path(from: &str, to: &str) -> String {
    let from_parts: Vec<&str> = from.split('/').filter(|part| !part.is_empty()).collect();
    let to_parts: Vec<&str> = to.split('/').filter(|part| !part.is_empty()).collect();
    let common = from_parts
        .iter()
        .zip(&to_parts)
        .take_while(|(a, b)| a == b)
        .count();
    let mut parts: Vec<&str> = vec![".."; from_parts.len() - common];
    parts.extend(&to_parts[common..]);
    parts.join("/")
}

/// The injected list: every allowed file as `/` plus its path
/// relative to the dist directory, in listing order.
pub fn allowed_paths(
    entries: &[DistEntry],
    dist_directory: &str,
    web_directory: &str,
) -> Vec<String> {
    entries
        .iter()
        .filter(|entry| is_allowed(entry, web_directory))
        .map(|entry| {
            let joined = format!("{}/{}", entry.parent_path, entry.name);
            format!(
                "/{}",
                relative_path(dist_directory, &joined).replace('\\', "/")
            )
        })
        .collect()
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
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

/// `JSON.stringify` of the path list.
pub fn paths_json(paths: &[String]) -> String {
    let items: Vec<String> = paths.iter().map(|path| json_string(path)).collect();
    format!("[{}]", items.join(","))
}

/// Replaces the first placeholder in `main.js` with the path list,
/// as `String.replace` with a string pattern does; contents without
/// the placeholder pass through unchanged.
pub fn inject_allowed_paths(contents: &str, paths: &[String]) -> String {
    contents.replacen(ALLOWED_PATHS_PLACEHOLDER, &paths_json(paths), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry<'a>(name: &'a str, parent_path: &'a str) -> DistEntry<'a> {
        DistEntry {
            name,
            parent_path,
            is_file: true,
        }
    }

    #[test]
    fn the_dist_directory_defaults_to_dist() {
        assert_eq!(dist_directory_name(None), "dist");
        assert_eq!(dist_directory_name(Some("dist-e2e")), "dist-e2e");
    }

    #[test]
    fn main_chunks_are_numbered() {
        assert!(is_main_chunk("main.1.js"));
        assert!(is_main_chunk("main.123.js.LICENSE.txt"));
        assert!(!is_main_chunk("main.js"));
        assert!(!is_main_chunk("main.js.LICENSE.txt"));
        assert!(!is_main_chunk("main.a.js"));
        assert!(!is_main_chunk("main.1.css"));
        assert!(!is_main_chunk("domain.1.js"));
        assert!(!is_main_chunk("main.1.js.map"));
    }

    #[test]
    fn only_renderer_files_are_allowed() {
        let dist = "/build/dist";
        let web = "/build/dist/web";
        let mut directory = entry("assets", dist);
        directory.is_file = false;
        let entries = [
            entry("index.html", dist),
            entry("main.js", dist),
            entry("main.js.LICENSE.txt", dist),
            entry("preload.js", dist),
            entry("botGuardScript.js", dist),
            entry("main.42.js", dist),
            entry("main.42.js.LICENSE.txt", dist),
            entry("renderer.js", dist),
            entry("logo.png", "/build/dist/assets"),
            entry("index.html", web),
            entry("app.js", "/build/dist/web/assets"),
            directory,
        ];
        assert_eq!(
            allowed_paths(&entries, dist, web),
            ["/index.html", "/renderer.js", "/assets/logo.png"]
        );
    }

    #[test]
    fn paths_outside_the_dist_stay_relative() {
        let entries = [entry("shared.txt", "/build/shared")];
        assert_eq!(
            allowed_paths(&entries, "/build/dist", "/build/dist/web"),
            ["/../shared/shared.txt"]
        );
    }

    #[test]
    fn injection_replaces_the_first_placeholder_only() {
        let paths = vec!["/index.html".to_string(), "/assets/logo.png".to_string()];
        assert_eq!(
            inject_allowed_paths("const p = __FREETUBE_ALLOWED_PATHS__;", &paths),
            "const p = [\"/index.html\",\"/assets/logo.png\"];"
        );
        assert_eq!(
            inject_allowed_paths(
                "__FREETUBE_ALLOWED_PATHS__ __FREETUBE_ALLOWED_PATHS__",
                &paths
            ),
            "[\"/index.html\",\"/assets/logo.png\"] __FREETUBE_ALLOWED_PATHS__"
        );
        assert_eq!(
            inject_allowed_paths("no placeholder", &paths),
            "no placeholder"
        );
        assert_eq!(
            inject_allowed_paths("__FREETUBE_ALLOWED_PATHS__", &[]),
            "[]"
        );
    }

    #[test]
    fn path_json_escapes_like_json_stringify() {
        let paths = vec!["/a\"b\\c\nd\u{1}é".to_string()];
        assert_eq!(paths_json(&paths), "[\"/a\\\"b\\\\c\\nd\\u0001é\"]");
    }
}
