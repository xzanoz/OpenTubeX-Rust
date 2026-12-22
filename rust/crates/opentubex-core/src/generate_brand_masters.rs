//! Port of `_scripts/brand/generate-brand-masters.mjs`.
//!
//! The script builds the larger OpenTubeX brand lockups from the shared
//! mark and wordmark geometry: the square app icon, the horizontal
//! lockup on a dark card, and the transparent lockup fragment for
//! `FtLogoFull.vue`. Reading the source SVGs and writing the outputs
//! stay with the caller; this module keeps the path extraction and the
//! SVG builders. There is no JS unit test for this module; the tests
//! below come from the source branches.

/// Native geometry boxes, from `inkscape --query`. The mark sits in a
/// square viewBox, vertically centered.
pub const MARK_SIDE: f64 = 657.69397;
pub const MARK_ART_Y: f64 = 107.644;
pub const MARK_ART_H: f64 = 442.406;

/// The wordmark glyph bounding box.
pub const WORD_X: f64 = 12.0117;
pub const WORD_Y: f64 = 78.8086;
pub const WORD_W: f64 = 1667.92;
pub const WORD_H: f64 = 282.422;

/// The files the script writes, in order: the square icon master, the
/// 64px vector app icon, the horizontal lockup, and the transparent
/// lockup fragment.
pub const OUTPUT_FILES: [&str; 4] = [
    "_scripts/brand/icon-master.svg",
    "_icons/icon.svg",
    "_icons/logoColor.svg",
    "_scripts/brand/ftlogofull.svg",
];

/// `Number(n.toFixed(3))`: rounded to three decimals.
pub fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

/// A rounded geometry number as the JavaScript template prints it:
/// shortest form, no trailing zeros, and negative zero as `0`.
fn fmt(value: f64) -> String {
    let rounded = round3(value);
    if rounded == 0.0 {
        return "0".to_string();
    }
    let mut text = format!("{rounded:.3}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Every `<path ... d="...">` path data in an SVG, in document order:
/// the JavaScript `/<path\b[^>]*\bd="([^"]+)"[^>]*>/g` matches.
pub fn extract_mark_paths(svg: &str) -> Vec<String> {
    let bytes = svg.as_bytes();
    let mut paths = Vec::new();
    let mut search_from = 0;
    while let Some(found) = svg[search_from..].find("<path") {
        let tag_start = search_from + found;
        let after_name = tag_start + 5;
        // \b after `path`.
        if bytes.get(after_name).is_some_and(|byte| is_word(*byte)) {
            search_from = after_name;
            continue;
        }
        // [^>]*\bd="([^"]+)"[^>]*> : the d attribute inside this tag.
        let mut matched = None;
        let mut index = after_name;
        while index < bytes.len() && bytes[index] != b'>' {
            if bytes[index] == b'd'
                && !is_word(bytes[index - 1])
                && svg[index..].starts_with("d=\"")
            {
                let value_start = index + 3;
                if let Some(close) = svg[value_start..].find('"') {
                    let value_end = value_start + close;
                    if value_end > value_start {
                        if let Some(tag_end) = svg[value_end..].find('>') {
                            matched = Some((
                                svg[value_start..value_end].to_string(),
                                value_end + tag_end + 1,
                            ));
                        }
                    }
                }
                break;
            }
            index += 1;
        }
        match matched {
            Some((path, next)) => {
                paths.push(path);
                search_from = next;
            }
            None => search_from = after_name,
        }
    }
    paths
}

/// The first path data in an SVG, the wordmark's single path.
pub fn extract_word_path(svg: &str) -> Option<String> {
    extract_mark_paths(svg).into_iter().next()
}

fn mark_group(mark_paths: &[String], color: &str, scale: f64, tx: f64, ty: f64) -> String {
    let mut paths = String::new();
    for d in mark_paths {
        paths.push_str(&format!("<path d=\"{d}\" fill=\"{color}\"/>"));
    }
    format!(
        "<g transform=\"translate({},{}) scale({})\">{paths}</g>",
        fmt(tx),
        fmt(ty),
        fmt(scale)
    )
}

fn word_group(word_path: &str, color: &str, scale: f64, tx: f64, ty: f64) -> String {
    // Translate the glyph bbox to the origin first, then scale/position.
    format!(
        "<g transform=\"translate({},{}) scale({}) translate({},{})\"><path d=\"{word_path}\" fill=\"{color}\"/></g>",
        fmt(tx),
        fmt(ty),
        fmt(scale),
        fmt(-WORD_X),
        fmt(-WORD_Y)
    )
}

/// The square app icon: dark squircle background plus centered white
/// mark, at `size` pixels.
pub fn app_icon(size: f64, mark_paths: &[String]) -> String {
    let radius = fmt(size * 0.225);
    let mark_target = size * 0.56; // visible mark width as a fraction of the icon
    let scale = mark_target / MARK_SIDE;
    let tx = (size - mark_target) / 2.0;
    let ty = (size - mark_target) / 2.0;
    let size = fmt(size);
    format!(
        "<svg width=\"{size}\" height=\"{size}\" viewBox=\"0 0 {size} {size}\" xmlns=\"http://www.w3.org/2000/svg\">\n  <defs>\n    <linearGradient id=\"bg\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\">\n      <stop offset=\"0\" stop-color=\"#242424\"/>\n      <stop offset=\"1\" stop-color=\"#050505\"/>\n    </linearGradient>\n  </defs>\n  <rect width=\"{size}\" height=\"{size}\" rx=\"{radius}\" ry=\"{radius}\" fill=\"url(#bg)\"/>\n  {}\n</svg>\n",
        mark_group(mark_paths, "#ffffff", scale, tx, ty)
    )
}

/// Options for the horizontal lockup; the defaults are the JavaScript
/// parameter defaults (`radius` 0, `pad` 46).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LockupOptions<'a> {
    pub background: &'a str,
    pub mark_color: &'a str,
    pub word_color: &'a str,
    pub radius: f64,
    pub pad: f64,
}

impl<'a> LockupOptions<'a> {
    pub fn new(background: &'a str, mark_color: &'a str, word_color: &'a str) -> Self {
        Self {
            background,
            mark_color,
            word_color,
            radius: 0.0,
            pad: 46.0,
        }
    }
}

/// The shared lockup geometry: canvas width and the mark/wordmark
/// placements for a given padding.
struct LockupGeometry {
    width: f64,
    mark_scale: f64,
    mark_tx: f64,
    mark_ty: f64,
    word_scale: f64,
    word_tx: f64,
    word_ty: f64,
}

fn lockup_geometry(pad: f64) -> LockupGeometry {
    const HEIGHT: f64 = 220.0;
    let mark_scale = 132.0 / MARK_ART_H;
    let mark_w = MARK_SIDE * mark_scale;
    let word_scale = 74.0 / WORD_H;
    let word_w = WORD_W * word_scale;
    let gap = 40.0;
    LockupGeometry {
        width: round3(mark_w + gap + word_w + pad * 2.0),
        mark_scale,
        mark_tx: pad,
        // Place the mark so its art is vertically centered.
        mark_ty: HEIGHT / 2.0 - (MARK_ART_Y + MARK_ART_H / 2.0) * mark_scale,
        word_scale,
        word_tx: pad + mark_w + gap,
        word_ty: (HEIGHT - 74.0) / 2.0,
    }
}

/// The horizontal lockup (mark plus wordmark), on a rounded background
/// card when `radius` is nonzero.
pub fn lockup(mark_paths: &[String], word_path: &str, options: LockupOptions) -> String {
    let geometry = lockup_geometry(options.pad);
    let width = fmt(geometry.width);
    let rect_attrs = if options.radius != 0.0 {
        format!(
            "<rect width=\"{width}\" height=\"220\" rx=\"{}\" ry=\"{}\" fill=\"{}\"/>",
            fmt(options.radius),
            fmt(options.radius),
            options.background
        )
    } else {
        String::new()
    };
    format!(
        "<svg width=\"{width}\" height=\"220\" viewBox=\"0 0 {width} 220\" xmlns=\"http://www.w3.org/2000/svg\">\n  {rect_attrs}\n  {}\n  {}\n</svg>\n",
        mark_group(
            mark_paths,
            options.mark_color,
            geometry.mark_scale,
            geometry.mark_tx,
            geometry.mark_ty
        ),
        word_group(
            word_path,
            options.word_color,
            geometry.word_scale,
            geometry.word_tx,
            geometry.word_ty
        )
    )
}

/// The transparent lockup using CSS color classes, the `FtLogoFull.vue`
/// fragment.
pub fn ft_logo_full(mark_paths: &[String], word_path: &str) -> String {
    let geometry = lockup_geometry(0.0);
    let width = fmt(geometry.width);
    let mark_els: Vec<String> = mark_paths
        .iter()
        .map(|d| format!("      <path class=\"primary-color\" d=\"{d}\" />"))
        .collect();
    format!(
        "  <svg\n    viewBox=\"0 0 {width} 220\"\n    version=\"1.1\"\n    xmlns=\"http://www.w3.org/2000/svg\"\n  >\n    <g transform=\"translate({},{}) scale({})\">\n{}\n    </g>\n    <g transform=\"translate({},{}) scale({}) translate({},{})\">\n      <path class=\"secondary-color\" d=\"{word_path}\" />\n    </g>\n  </svg>\n",
        fmt(geometry.mark_tx),
        fmt(geometry.mark_ty),
        fmt(geometry.mark_scale),
        mark_els.join("\n"),
        fmt(geometry.word_tx),
        fmt(geometry.word_ty),
        fmt(geometry.word_scale),
        fmt(-WORD_X),
        fmt(-WORD_Y)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_path_data_in_order() {
        let svg = "<svg><path fill=\"#000\" d=\"M1 2\"/><pathway d=\"no\"/><path d=\"M3 4\" stroke=\"x\"/><path fill=\"none\"/></svg>";
        assert_eq!(extract_mark_paths(svg), ["M1 2", "M3 4"]);
        assert_eq!(extract_word_path(svg).as_deref(), Some("M1 2"));
        assert_eq!(extract_word_path("<svg/>"), None);
    }

    #[test]
    fn rounds_like_the_script() {
        assert_eq!(fmt(230.4), "230.4");
        assert_eq!(fmt(46.0), "46");
        assert_eq!(fmt(-0.0001), "0");
        assert_eq!(fmt(0.872_499), "0.872");
    }

    #[test]
    fn app_icon_geometry_matches() {
        let paths = vec!["M0 0".to_string()];
        let icon = app_icon(1024.0, &paths);
        assert!(icon.contains("viewBox=\"0 0 1024 1024\""));
        assert!(icon.contains("rx=\"230.4\""));
        assert!(icon.contains(
            "<g transform=\"translate(225.28,225.28) scale(0.872)\"><path d=\"M0 0\" fill=\"#ffffff\"/></g>"
        ));
        let small = app_icon(64.0, &paths);
        assert!(small.contains("rx=\"14.4\""));
        assert!(small.contains("translate(14.08,14.08) scale(0.054)"));
    }

    #[test]
    fn lockup_geometry_matches() {
        let paths = vec!["M0 0".to_string()];
        let mut options = LockupOptions::new("#0d0d0d", "#ffffff", "#ffffff");
        options.radius = 36.0;
        let svg = lockup(&paths, "M9 9", options);
        assert!(svg.contains("width=\"765.262\" height=\"220\""));
        assert!(svg.contains(
            "<rect width=\"765.262\" height=\"220\" rx=\"36\" ry=\"36\" fill=\"#0d0d0d\"/>"
        ));
        assert!(svg.contains("translate(46,11.882) scale(0.298)"));
        assert!(svg.contains("translate(282.235,73) scale(0.262) translate(-12.012,-78.809)"));
        // Radius 0 drops the background rect, leaving the blank line.
        let bare = lockup(&paths, "M9 9", LockupOptions::new("#000", "#fff", "#fff"));
        assert!(!bare.contains("<rect"));
        assert!(bare.contains("xmlns=\"http://www.w3.org/2000/svg\">\n  \n"));
    }

    #[test]
    fn ft_logo_full_fragment_matches() {
        let paths = vec!["M0 0".to_string(), "M1 1".to_string()];
        let svg = ft_logo_full(&paths, "M9 9");
        assert!(svg.contains("viewBox=\"0 0 673.262 220\""));
        assert!(svg.contains("translate(0,11.882) scale(0.298)"));
        assert!(svg.contains(
            "      <path class=\"primary-color\" d=\"M0 0\" />\n      <path class=\"primary-color\" d=\"M1 1\" />"
        ));
        assert!(svg.contains("translate(236.235,73) scale(0.262)"));
        assert!(svg.contains("<path class=\"secondary-color\" d=\"M9 9\" />"));
    }
}
