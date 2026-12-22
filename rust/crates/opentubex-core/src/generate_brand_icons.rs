//! Port of `_scripts/brand/generate-brand-icons.mjs`: the themed in-app
//! logo assets (the small sidebar mark and the "OpenTubeX" wordmark) for
//! every theme, preserving each theme's original fill color and the
//! dimensions the renderer/CSS expects.
//!
//! Caller boundary: reading `_scripts/brand/mark-black.svg` and
//! `_scripts/brand/wordmark-paths.svg` and writing the generated files
//! under `_icons/` stay with the caller; this module extracts the path
//! geometry from the source text it is handed and plans the outputs as
//! `(file_name, content)` pairs in the order the JavaScript writes them.
//! There is no JavaScript unit test for this script; the tests below come
//! from the source branches.

/// The mark's viewBox, fixed in the script regardless of the source file.
pub const MARK_VIEWBOX: &str = "0 0 657.69397 657.69397";

/// Tight bounding box of the wordmark glyphs (from `inkscape --query`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WordBbox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub const WORD_BBOX: WordBbox = WordBbox {
    x: 12.0117,
    y: 78.8086,
    w: 1667.92,
    h: 282.422,
};

/// Per-theme fill colors (matching the original FreeTube assets), in the
/// script's insertion order. Each theme keeps the exact single color it
/// shipped with, so the rebrand only swaps the artwork, never the
/// per-theme contrast treatment. "Color" (default light/dark/black) is no
/// longer referenced by themes.css after the monochrome split, but is
/// regenerated as a neutral dark mark so no stale FreeTube-shaped artwork
/// lingers.
pub const THEMES: &[(&str, &str)] = &[
    ("Black", "#000"),
    ("White", "#fff"),
    ("Color", "#212121"),
    ("CatppuccinFrappeDark", "#303446"),
    ("CatppuccinFrappeLight", "#c6d0f5"),
    ("CatppuccinLatteDark", "#4c4f69"),
    ("CatppuccinLatteLight", "#eff1f5"),
    ("CatppuccinMochaDark", "#1e1e2e"),
    ("CatppuccinMochaLight", "#cdd6f4"),
    ("DraculaDark", "#282a36"),
    ("DraculaLight", "#f8f8f8"),
    ("EverforestDarkHard", "#1e2326"),
    ("EverforestDarkLow", "#293136"),
    ("EverforestDarkMedium", "#232a2e"),
    ("EverforestLightHard", "#f2efdf"),
    ("EverforestLightLow", "#e5dfc5"),
    ("EverforestLightMedium", "#efebd4"),
    ("GruvboxDark", "#282828"),
    ("GruvboxLight", "#ebdbb2"),
    ("NordicLight", "#eee"),
    ("SolarizedDark", "#002b36"),
    ("SolarizedLight", "#fdf6e3"),
];

/// Every `<path ... d="...">` geometry in `source`, in document order,
/// mirroring the script's `/<path\b[^>]*\bd="([^"]+)"[^>]*>/g` extraction:
/// the `d` attribute must be double-quoted and non-empty, and the tag must
/// close with `>` after it. The caller throws `No mark paths found` when
/// this comes back empty for the mark source.
pub fn extract_path_data(source: &str) -> Vec<&str> {
    let bytes = source.as_bytes();
    let mut paths = Vec::new();
    let mut i = 0;
    while i + 5 <= bytes.len() {
        // `<path` followed by a word boundary (not a name character).
        if &bytes[i..i + 5] == b"<path"
            && bytes
                .get(i + 5)
                .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_')
        {
            if let Some((data, end)) = path_data_at(source, i + 5) {
                paths.push(data);
                i = end;
                continue;
            }
        }
        i += 1;
    }
    paths
}

/// The first path geometry in `source`, mirroring the script's single
/// `.match(...)` for the wordmark; the caller throws
/// `No wordmark path found` on `None`.
pub fn extract_first_path_data(source: &str) -> Option<&str> {
    extract_path_data(source).into_iter().next()
}

/// One `<path` tag starting after the name: find its `d="..."` before the
/// closing `>`, returning the geometry and the index past the `>`.
fn path_data_at(source: &str, from: usize) -> Option<(&str, usize)> {
    let rest = &source[from..];
    let tag_end = rest.find('>')?;
    let tag = &rest[..tag_end];
    // `\bd="`: a `d` at a word boundary, immediately followed by `="`.
    let bytes = tag.as_bytes();
    let mut i = 0;
    while i + 3 <= bytes.len() {
        if bytes[i] == b'd'
            && &bytes[i + 1..i + 3] == b"=\""
            && (i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_'))
        {
            let value_start = i + 3;
            let value_end = tag[value_start..].find('"')? + value_start;
            if value_end > value_start {
                return Some((&tag[value_start..value_end], from + tag_end + 1));
            }
            // `[^"]+` cannot match an empty value; keep scanning the tag.
        }
        i += 1;
    }
    None
}

/// `Number(n.toFixed(3))`: round to three decimals, then print the way
/// JavaScript prints the resulting number (no trailing zeros).
fn round3(n: f64) -> String {
    let rounded = (n * 1000.0).round() / 1000.0;
    if rounded == rounded.trunc() {
        format!("{}", rounded as i64)
    } else {
        let mut text = format!("{rounded:.3}");
        while text.ends_with('0') {
            text.pop();
        }
        text
    }
}

/// The 25x25 sidebar mark in one theme color.
pub fn icon_svg(mark_paths: &[&str], color: &str) -> String {
    let mut paths = String::new();
    for d in mark_paths {
        paths.push_str(&format!("<path d=\"{d}\" fill=\"{color}\"/>"));
    }
    format!(
        "<svg width=\"25\" height=\"25\" viewBox=\"{MARK_VIEWBOX}\" \
         xmlns=\"http://www.w3.org/2000/svg\">{paths}</svg>"
    )
}

/// The 100-wide wordmark in one theme color, scaled from the glyph box.
pub fn text_svg(word_path: &str, color: &str) -> String {
    let width = 100.0;
    let height = round3(width * WORD_BBOX.h / WORD_BBOX.w);
    format!(
        "<svg width=\"100\" height=\"{height}\" viewBox=\"0 0 {} {}\" \
         xmlns=\"http://www.w3.org/2000/svg\">\
         <g transform=\"translate({},{})\">\
         <path d=\"{word_path}\" fill=\"{color}\"/></g></svg>",
        round3(WORD_BBOX.w),
        round3(WORD_BBOX.h),
        round3(-WORD_BBOX.x),
        round3(-WORD_BBOX.y),
    )
}

/// The whole run as `(file_name, content)` pairs relative to `_icons/`:
/// `icon<Theme>Small.svg` then `text<Theme>Small.svg` per theme, each
/// content ending with the newline the script appends. The script's final
/// log line reports `pairs.len()` as the count of themed brand assets.
pub fn plan_brand_icons(mark_paths: &[&str], word_path: &str) -> Vec<(String, String)> {
    let mut files = Vec::with_capacity(THEMES.len() * 2);
    for (theme, color) in THEMES {
        files.push((
            format!("icon{theme}Small.svg"),
            format!("{}\n", icon_svg(mark_paths, color)),
        ));
        files.push((
            format!("text{theme}Small.svg"),
            format!("{}\n", text_svg(word_path, color)),
        ));
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_every_mark_path_in_order() {
        let source = "<svg><path d=\"M1 2\" fill=\"#000\"/><path id=\"x\" d=\"M3 4\"/></svg>";
        assert_eq!(extract_path_data(source), ["M1 2", "M3 4"]);
        assert_eq!(extract_first_path_data(source), Some("M1 2"));
    }

    #[test]
    fn extraction_matches_the_regex_branches() {
        // No path at all: the caller throws "No mark paths found".
        assert!(extract_path_data("<svg></svg>").is_empty());
        assert_eq!(extract_first_path_data("<svg></svg>"), None);
        // Empty or single-quoted d does not match `d="([^"]+)"`.
        assert!(extract_path_data("<path d=\"\"/>").is_empty());
        assert!(extract_path_data("<path d='M1'/>").is_empty());
        // `\bd` matches the `d` in `data-d` too (the `-` is a word
        // boundary), exactly as the JavaScript regex does; `pathology`
        // is not `path`.
        assert_eq!(extract_path_data("<path data-d=\"M1\"/>"), ["M1"]);
        assert!(extract_path_data("<pathology d=\"M1\"/>").is_empty());
    }

    #[test]
    fn icon_svg_uses_the_fixed_mark_box_and_theme_color() {
        assert_eq!(
            icon_svg(&["M1 2", "M3 4"], "#000"),
            "<svg width=\"25\" height=\"25\" viewBox=\"0 0 657.69397 657.69397\" \
             xmlns=\"http://www.w3.org/2000/svg\">\
             <path d=\"M1 2\" fill=\"#000\"/><path d=\"M3 4\" fill=\"#000\"/></svg>"
        );
    }

    #[test]
    fn text_svg_scales_the_wordmark_box_like_to_fixed() {
        // height = round(100 * 282.422 / 1667.92) = 16.933, box rounds to
        // 1667.92 x 282.422, translate to (-12.012, -78.809).
        assert_eq!(
            text_svg("M0 0", "#fff"),
            "<svg width=\"100\" height=\"16.933\" viewBox=\"0 0 1667.92 282.422\" \
             xmlns=\"http://www.w3.org/2000/svg\">\
             <g transform=\"translate(-12.012,-78.809)\">\
             <path d=\"M0 0\" fill=\"#fff\"/></g></svg>"
        );
    }

    #[test]
    fn plan_writes_icon_then_text_for_every_theme() {
        let files = plan_brand_icons(&["M1"], "M2");
        assert_eq!(files.len(), THEMES.len() * 2);
        assert_eq!(files[0].0, "iconBlackSmall.svg");
        assert!(files[0].1.contains("fill=\"#000\"") && files[0].1.ends_with('\n'));
        assert_eq!(files[1].0, "textBlackSmall.svg");
        assert_eq!(files[2].0, "iconWhiteSmall.svg");
        assert!(files[2].1.contains("fill=\"#fff\""));
        let (last_name, last_content) = files.last().unwrap();
        assert_eq!(last_name, "textSolarizedLightSmall.svg");
        assert!(last_content.contains("fill=\"#fdf6e3\""));
    }
}
