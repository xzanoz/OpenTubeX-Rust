//! Rspack minimizer selection, ported from `_scripts/rspack/minimizers.js`.
//!
//! The caller owns rspack: it constructs the plugins this module selects,
//! in order, and for the JSON minimizer it parses and re-stringifies each
//! emitted `.json` asset (the JavaScript `JSON.stringify(JSON.parse(...))`)
//! at the optimize-size stage. Target queries are browserslist strings the
//! caller passes through unchanged.

/// Plugin name the JSON minimizer taps under.
pub const JSON_MINIMIZER_PLUGIN_NAME: &str = "JsonMinimizer";
/// The rspack compilation stage the JSON minimizer taps:
/// `Compilation.PROCESS_ASSETS_STAGE_OPTIMIZE_SIZE`.
pub const JSON_MINIMIZER_STAGE: &str = "PROCESS_ASSETS_STAGE_OPTIMIZE_SIZE";

/// Chrome 111 is the oldest with `:has()`, container queries and
/// `color-mix()`, which the styles need. Android uses it too, as its
/// WebView is Chrome; the polyfills cover what it lacks, among them
/// relative colors, and the app warns about older WebViews. The renderer
/// also calls `Intl.Segmenter` (Firefox 125) and
/// `Element.checkVisibility()` (Safari 17.4).
pub const MIN_CHROME_VERSION: u32 = 111;
pub const WEB_TARGETS: [&str; 4] = [
    "chrome >= 111",
    "firefox >= 125",
    "safari >= 17.4",
    "ios_saf >= 17.4",
];
/// Keep in sync with `IPHONEOS_DEPLOYMENT_TARGET` in
/// `ios/App/App.xcodeproj`.
pub const IOS_TARGETS: &str = "ios_saf >= 17.4";

/// The CSS minifier's browserslist query: one query, or several.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CssTargets {
    Query(String),
    Queries(Vec<String>),
}

/// One minimizer for the caller to construct, in selection order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Minimizer {
    /// `SwcJsMinimizerRspackPlugin` with comments extracted and two
    /// compress passes. Always present.
    SwcJs {
        extract_comments: bool,
        compress_passes: u32,
    },
    /// `LightningCssMinimizerRspackPlugin`, which adds, removes and lowers
    /// syntax for its targets. Present only with CSS targets.
    LightningCss { targets: CssTargets },
    /// The JSON minimizer above. Present only when asked for.
    Json,
}

/// Selects the minimizers. An empty CSS query string counts as no targets
/// (JavaScript falsiness); an empty query list still selects the CSS
/// minimizer, as an empty array is truthy.
pub fn get_minimizers(css_targets: Option<CssTargets>, json: bool) -> Vec<Minimizer> {
    let mut minimizers = vec![Minimizer::SwcJs {
        extract_comments: true,
        compress_passes: 2,
    }];
    match css_targets {
        Some(CssTargets::Query(query)) if query.is_empty() => {}
        Some(targets) => minimizers.push(Minimizer::LightningCss { targets }),
        None => {}
    }
    if json {
        minimizers.push(Minimizer::Json);
    }
    minimizers
}

/// Whether an emitted asset is one the JSON minimizer rewrites. The
/// `.json` suffix check is case-sensitive, as `endsWith` is.
pub fn is_json_asset(name: &str) -> bool {
    name.ends_with(".json")
}

/// The Electron browserslist target for an Electron version string: its
/// major version only, as in `` `electron >= ${version.split('.')[0]}` ``.
pub fn electron_targets(electron_version: &str) -> String {
    let major = electron_version.split('.').next().unwrap_or("");
    format!("electron >= {major}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_select_only_the_js_minimizer() {
        assert_eq!(
            get_minimizers(None, false),
            vec![Minimizer::SwcJs {
                extract_comments: true,
                compress_passes: 2,
            }]
        );
    }

    #[test]
    fn css_and_json_follow_in_order() {
        let targets = CssTargets::Queries(vec!["chrome >= 111".to_owned()]);
        assert_eq!(
            get_minimizers(Some(targets.clone()), true),
            vec![
                Minimizer::SwcJs {
                    extract_comments: true,
                    compress_passes: 2,
                },
                Minimizer::LightningCss { targets },
                Minimizer::Json,
            ]
        );
    }

    #[test]
    fn empty_query_string_is_no_targets_but_empty_list_is() {
        assert_eq!(
            get_minimizers(Some(CssTargets::Query(String::new())), false).len(),
            1
        );
        assert_eq!(
            get_minimizers(Some(CssTargets::Queries(Vec::new())), false).len(),
            2
        );
        assert_eq!(
            get_minimizers(Some(CssTargets::Query(WEB_TARGETS[0].to_owned())), false).len(),
            2
        );
    }

    #[test]
    fn json_assets_are_the_lowercase_suffix() {
        assert!(is_json_asset("static/data.json"));
        assert!(!is_json_asset("static/data.JSON"));
        assert!(!is_json_asset("static/data.json.map"));
        assert!(!is_json_asset("json"));
    }

    #[test]
    fn electron_target_keeps_the_major_version() {
        assert_eq!(electron_targets("35.1.5"), "electron >= 35");
        assert_eq!(electron_targets("35"), "electron >= 35");
        assert_eq!(electron_targets(""), "electron >= ");
    }

    #[test]
    fn web_targets_match_the_minimum_chrome() {
        assert_eq!(WEB_TARGETS[0], format!("chrome >= {MIN_CHROME_VERSION}"));
        assert_eq!(WEB_TARGETS[3], IOS_TARGETS);
    }
}
