//! Port of `_scripts/rspack/ProcessBoundaryPlugin.js`.
//!
//! Caller boundary: the caller walks the bundler's module graph, passes
//! each module's resource path (`None` for a non-string resource, as in the
//! original's `typeof` check), and relativizes chain paths for the message.

pub const PLUGIN_NAME: &str = "ProcessBoundaryPlugin";

fn is_separator(byte: u8) -> bool {
    byte == b'/' || byte == b'\\'
}

/// Whether `path` contains `/segment/` (either separator) and returns what
/// follows that segment, for each occurrence.
fn after_segment<'a>(path: &'a str, segment: &str) -> Vec<&'a str> {
    let bytes = path.as_bytes();
    let mut tails = Vec::new();
    for index in 0..bytes.len() {
        if !is_separator(bytes[index]) {
            continue;
        }
        let rest = &path[index + 1..];
        if let Some(tail) = rest.strip_prefix(segment) {
            if tail
                .as_bytes()
                .first()
                .is_some_and(|byte| is_separator(*byte))
            {
                tails.push(&tail[1..]);
            }
        }
    }
    tails
}

const RENDERER_ONLY_PREFIXES: [&str; 10] = [
    "App.vue",
    "main.js",
    "components",
    "composables",
    "directives",
    "router",
    "store",
    "tabs",
    "views",
    // `i18n/index.js`, with either separator, handled below.
    "i18n",
];

const RENDERER_ONLY_PACKAGES: [&str; 8] = [
    "vue",
    "vuex",
    "vue-router",
    "vue-i18n",
    "@vue",
    "@capacitor",
    "@capawesome",
    "shaka-player",
];

/// Whether a module resource is renderer-only, per the original's three
/// patterns. The patterns have no trailing word boundary, so `main.jsx`
/// and `componentsFoo` match, and the `src/renderer` pattern needs a
/// separator before `src`.
pub fn is_renderer_only(resource: Option<&str>) -> bool {
    let Some(resource) = resource else {
        return false;
    };
    if resource.ends_with(".vue") {
        return true;
    }
    for tail in after_segment(resource, "src") {
        let Some(renderer) = tail.strip_prefix("renderer") else {
            continue;
        };
        if !renderer
            .as_bytes()
            .first()
            .is_some_and(|byte| is_separator(*byte))
        {
            continue;
        }
        let inner = &renderer[1..];
        for prefix in RENDERER_ONLY_PREFIXES {
            let Some(rest) = inner.strip_prefix(prefix) else {
                continue;
            };
            if prefix != "i18n" {
                return true;
            }
            if rest.len() > 1
                && is_separator(rest.as_bytes()[0])
                && rest[1..].starts_with("index.js")
            {
                return true;
            }
        }
    }
    for tail in after_segment(resource, "node_modules") {
        for package in RENDERER_ONLY_PACKAGES {
            if let Some(rest) = tail.strip_prefix(package) {
                if rest
                    .as_bytes()
                    .first()
                    .is_some_and(|byte| is_separator(*byte))
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Whether the module at the end of an issuer chain (root first) is where
/// the chain first crosses into renderer-only code, which is the only
/// crossing the original reports.
pub fn is_first_crossing(chain: &[Option<&str>]) -> bool {
    match chain.split_last() {
        Some((last, earlier)) => {
            is_renderer_only(*last) && !earlier.iter().any(|resource| is_renderer_only(*resource))
        }
        None => false,
    }
}

/// The build error for a crossing chain, with paths already relativized.
pub fn format_error(bundle_name: &str, relative_chain: &[&str]) -> String {
    format!(
        "{PLUGIN_NAME}: the {bundle_name} bundle must not include renderer-only modules:\n  {}",
        relative_chain.join("\n  -> ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_paths_are_renderer_only() {
        for path in [
            "/app/src/renderer/App.vue",
            "/app/src/renderer/main.js",
            "/app/src/renderer/components/FtButton.vue",
            "/app/src/renderer/composables/useThing.js",
            "/app/src/renderer/directives/vSaferHtml.js",
            "/app/src/renderer/router/index.js",
            "/app/src/renderer/store/index.js",
            "/app/src/renderer/tabs/open.js",
            "/app/src/renderer/views/Home.vue",
            "/app/src/renderer/i18n/index.js",
            "C:\\app\\src\\renderer\\store\\index.js",
            "C:\\app\\src\\renderer\\i18n\\index.js",
        ] {
            assert!(is_renderer_only(Some(path)), "{path}");
        }
    }

    #[test]
    fn shared_renderer_helpers_are_allowed() {
        for path in [
            "/app/src/renderer/helpers/share.js",
            "/app/src/renderer/constants/scrollbar.js",
            "/app/src/renderer/i18n/plurals.js",
            "/app/src/main/index.js",
            "/app/src/preload/main.js",
        ] {
            assert!(!is_renderer_only(Some(path)), "{path}");
        }
    }

    #[test]
    fn patterns_have_no_trailing_boundary() {
        assert!(is_renderer_only(Some("/app/src/renderer/main.jsx")));
        assert!(is_renderer_only(Some(
            "/app/src/renderer/componentsFoo/x.js"
        )));
        assert!(is_renderer_only(Some("/app/src/renderer/i18n/index.jsx")));
        // But the src/renderer pattern needs a separator before `src`.
        assert!(!is_renderer_only(Some("src/renderer/store/index.js")));
        assert!(!is_renderer_only(Some("/app/xsrc/renderer/store/index.js")));
    }

    #[test]
    fn any_vue_file_is_renderer_only() {
        assert!(is_renderer_only(Some("/anywhere/Widget.vue")));
        assert!(!is_renderer_only(Some("/anywhere/Widget.VUE")));
        assert!(!is_renderer_only(Some("/anywhere/Widget.vue.js")));
    }

    #[test]
    fn renderer_only_packages() {
        for path in [
            "/app/node_modules/vue/index.js",
            "/app/node_modules/vuex/dist/x.js",
            "/app/node_modules/vue-router/dist/x.js",
            "/app/node_modules/vue-i18n/dist/x.js",
            "/app/node_modules/@vue/reactivity/index.js",
            "/app/node_modules/@capacitor/core/index.js",
            "/app/node_modules/@capawesome/capacitor-file-picker/index.js",
            "/app/node_modules/shaka-player/dist/x.js",
            "C:\\app\\node_modules\\vue\\index.js",
        ] {
            assert!(is_renderer_only(Some(path)), "{path}");
        }
        for path in [
            "/app/node_modules/vue",
            "/app/node_modules/vuefoo/index.js",
            "/app/node_modules/lodash/index.js",
            "node_modules/vue/index.js",
        ] {
            assert!(!is_renderer_only(Some(path)), "{path}");
        }
    }

    #[test]
    fn non_string_resources_are_not_renderer_only() {
        assert!(!is_renderer_only(None));
        assert!(!is_renderer_only(Some("")));
    }

    #[test]
    fn only_the_first_crossing_is_reported() {
        let main = Some("/app/src/main/index.js");
        let store = Some("/app/src/renderer/store/index.js");
        let vue = Some("/app/node_modules/vue/index.js");
        assert!(is_first_crossing(&[main, store]));
        assert!(!is_first_crossing(&[main, store, vue]));
        assert!(!is_first_crossing(&[main, main]));
        assert!(is_first_crossing(&[store]));
        assert!(!is_first_crossing(&[]));
        assert!(is_first_crossing(&[None, store]));
    }

    #[test]
    fn error_message_format() {
        assert_eq!(
            format_error(
                "main",
                &["src/main/index.js", "src/renderer/store/index.js"]
            ),
            "ProcessBoundaryPlugin: the main bundle must not include renderer-only modules:\n  \
             src/main/index.js\n  -> src/renderer/store/index.js"
        );
        assert_eq!(
            format_error("preload", &[]),
            "ProcessBoundaryPlugin: the preload bundle must not include renderer-only modules:\n  "
        );
    }
}
