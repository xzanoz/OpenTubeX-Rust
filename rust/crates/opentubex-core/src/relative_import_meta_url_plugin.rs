//! Port of `_scripts/rspack/RelativeImportMetaUrlPlugin.js`.
//!
//! Caller boundary: the caller turns the project directory into a file URL
//! (Node's `pathToFileURL(...).href`) and applies the rewrite to bundler
//! assets at the optimize stage; only the pure string logic lives here.

pub const PLUGIN_NAME: &str = "RelativeImportMetaUrlPlugin";

/// The project URL prefix as the original builds it: the file URL with at
/// most one trailing slash removed, then a slash appended.
pub fn project_url(file_url_href: &str) -> String {
    let trimmed = file_url_href.strip_suffix('/').unwrap_or(file_url_href);
    format!("{trimmed}/")
}

/// Whether an asset name matches `/\.[cm]?js$/` (case-sensitive).
pub fn is_js_asset(name: &str) -> bool {
    name.ends_with(".js") || name.ends_with(".mjs") || name.ends_with(".cjs")
}

/// Replaces every occurrence of the project URL with `file:///` in a JS
/// asset's source. `None` mirrors the original leaving the asset untouched:
/// a non-JS name, or a source that never mentions the project URL.
pub fn rewrite_asset(name: &str, source: &str, project_url: &str) -> Option<String> {
    if !is_js_asset(name) || !source.contains(project_url) {
        return None;
    }
    Some(source.replace(project_url, "file:///"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_url_normalizes_one_trailing_slash() {
        assert_eq!(
            project_url("file:///home/user/app"),
            "file:///home/user/app/"
        );
        assert_eq!(
            project_url("file:///home/user/app/"),
            "file:///home/user/app/"
        );
        // Only one slash is stripped before one is appended.
        assert_eq!(project_url("file:///app//"), "file:///app//");
        assert_eq!(project_url(""), "/");
        assert_eq!(project_url("/"), "/");
    }

    #[test]
    fn js_asset_names() {
        for name in ["main.js", "main.mjs", "main.cjs", ".js", "a/b/chunk.cjs"] {
            assert!(is_js_asset(name), "{name}");
        }
        for name in [
            "main.JS",
            "main.js.map",
            "main.jsx",
            "js",
            "main.mjsx",
            "main.css",
        ] {
            assert!(!is_js_asset(name), "{name}");
        }
    }

    #[test]
    fn rewrite_replaces_every_occurrence() {
        let url = "file:///home/user/app/";
        assert_eq!(
            rewrite_asset(
                "main.js",
                "a file:///home/user/app/x b file:///home/user/app/y",
                url
            ),
            Some("a file:///x b file:///y".to_string())
        );
    }

    #[test]
    fn untouched_assets_return_none() {
        let url = "file:///home/user/app/";
        assert_eq!(
            rewrite_asset("styles.css", "file:///home/user/app/x", url),
            None
        );
        assert_eq!(rewrite_asset("main.js", "no project url here", url), None);
        assert_eq!(rewrite_asset("main.js", "", url), None);
    }

    #[test]
    fn empty_project_url_matches_js_replace_all() {
        // ''.includes and replaceAll('', ...) insert between every character.
        assert_eq!(
            rewrite_asset("main.js", "ab", ""),
            Some("file:///afile:///bfile:///".to_string())
        );
        assert_eq!(
            rewrite_asset("main.js", "", ""),
            Some("file:///".to_string())
        );
    }

    #[test]
    fn already_relative_source_is_rewritten_to_itself() {
        assert_eq!(
            rewrite_asset("main.mjs", "file:///x", "file:///"),
            Some("file:///x".to_string())
        );
    }
}
