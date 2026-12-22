//! The generated app icon preset artwork, ported from
//! `_scripts/brand/generate-app-icon-presets.mjs`.
//!
//! Reading the master and variant artwork and writing the generated files
//! stay with the caller: this module plans them as `(path, content)` pairs
//! relative to the output root, in the order the JavaScript writes them.
//! The unit tests mirror `tests/unit/app-icon-presets.test.mjs`.

/// One app icon preset. The first is the default, which has no colors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppIconPreset {
    pub id: String,
    pub foreground: Option<String>,
    pub background: Option<String>,
}

/// The artwork of one build variant (`main`, `dev` or `debug`): its
/// monochrome launcher vector and the SVG its preview is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconVariant {
    pub source: String,
    pub suffix: String,
    pub monochrome_xml: String,
    pub artwork_svg: String,
}

/// Everything the generator reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerateAppIconPresetsInput {
    pub presets: Vec<AppIconPreset>,
    pub master_svg: String,
    pub variants: Vec<IconVariant>,
    pub wordmark_svg: String,
    pub manifest_xml: String,
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Finds `<name` followed by a word boundary, at or after `from`.
fn find_tag(text: &str, name: &str, from: usize) -> Option<usize> {
    let needle = format!("<{name}");
    let mut search = from;
    while let Some(found) = text[search..].find(&needle) {
        let start = search + found;
        let after = start + needle.len();
        if after >= text.len() || !is_word(text.as_bytes()[after]) {
            return Some(start);
        }
        search = start + 1;
    }
    None
}

/// The master icon without its outer `<svg>` element.
fn master_inner(master: &str) -> String {
    let mut result = String::new();
    let mut rest = master;
    loop {
        let open = find_tag(rest, "svg", 0);
        let close = rest.find("</svg>");
        match (open, close) {
            (Some(start), Some(end)) if end < start => {
                result.push_str(&rest[..end]);
                rest = &rest[end + "</svg>".len()..];
            }
            (Some(start), _) => {
                result.push_str(&rest[..start]);
                match rest[start..].find('>') {
                    Some(end) => rest = &rest[start + end + 1..],
                    None => {
                        rest = "";
                    }
                }
            }
            (None, Some(end)) => {
                result.push_str(&rest[..end]);
                rest = &rest[end + "</svg>".len()..];
            }
            (None, None) => {
                result.push_str(rest);
                break;
            }
        }
    }
    result
}

/// Replaces the first self-closing `<image ... />` with the master artwork,
/// so SVG previews are self-contained, and strips trailing spaces and tabs
/// from every line.
fn default_icon(artwork_svg: &str, master: &str) -> String {
    let mut replaced = artwork_svg.to_string();
    if let Some(start) = find_tag(artwork_svg, "image", 0) {
        if let Some(end) = artwork_svg[start..].find('>') {
            let end = start + end;
            // `<image\b[^>]+/>`: at least one character before the `/>`.
            if end > start + "<image".len() + 1 && artwork_svg[..end].ends_with('/') {
                replaced = format!(
                    "{}{}{}",
                    &artwork_svg[..start],
                    master_inner(master),
                    &artwork_svg[end + 1..]
                );
            }
        }
    }
    let mut trimmed = String::new();
    for line in replaced.split_inclusive('\n') {
        let (body, newline) = match line.strip_suffix('\n') {
            Some(body) => (body, "\n"),
            None => (line, ""),
        };
        trimmed.push_str(body.trim_end_matches([' ', '\t']));
        trimmed.push_str(newline);
    }
    trimmed
}

/// The monochrome vector recolored to a preset's foreground.
fn recolored_vector(monochrome: &str, foreground: &str) -> String {
    let needle = "android:fillColor=\"";
    let mut result = String::new();
    let mut rest = monochrome;
    while let Some(start) = rest.find(needle) {
        let value_start = start + needle.len();
        match rest[value_start..].find('"') {
            Some(end) if end > 0 => {
                result.push_str(&rest[..value_start]);
                result.push_str(foreground);
                rest = &rest[value_start + end..];
            }
            _ => break,
        }
    }
    result.push_str(rest);
    result
}

fn attribute<'a>(attributes: &'a str, name: &str) -> &'a str {
    let needle = format!("android:{name}=\"");
    if let Some(start) = attributes.find(&needle) {
        let value_start = start + needle.len();
        if let Some(end) = attributes[value_start..].find('"') {
            if end > 0 {
                return &attributes[value_start..value_start + end];
            }
        }
    }
    "0"
}

/// The preview SVG of one preset, using the exact Android geometry,
/// including the Dev/Nightly badges.
fn preview_svg(vector: &str, foreground: &str, background: &str) -> String {
    let mut groups = String::new();
    let mut rest = vector;
    while let Some(start) = find_tag(rest, "group", 0) {
        let Some(attributes_end) = rest[start..].find('>') else {
            break;
        };
        let attributes = &rest[start + "<group".len()..start + attributes_end];
        let paths_start = start + attributes_end + 1;
        let Some(paths_end) = rest[paths_start..].find("</group>") else {
            break;
        };
        let paths = &rest[paths_start..paths_start + paths_end];
        let mut svg_paths = String::new();
        let mut path_rest = paths;
        while let Some(found) = path_rest.find("android:pathData=\"") {
            let value_start = found + "android:pathData=\"".len();
            let Some(end) = path_rest[value_start..].find('"') else {
                break;
            };
            if end > 0 {
                svg_paths.push_str(&format!(
                    "<path d=\"{}\"/>",
                    &path_rest[value_start..value_start + end]
                ));
            }
            path_rest = &path_rest[value_start + end..];
        }
        groups.push_str(&format!(
            "<g transform=\"translate({} {}) scale({} {})\">{svg_paths}</g>",
            attribute(attributes, "translateX"),
            attribute(attributes, "translateY"),
            attribute(attributes, "scaleX"),
            attribute(attributes, "scaleY"),
        ));
        rest = &rest[paths_start + paths_end + "</group>".len()..];
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1024 1024\">\
         <rect width=\"1024\" height=\"1024\" rx=\"230.4\" fill=\"{background}\"/>\
         <g fill=\"{foreground}\">{groups}</g></svg>\n"
    )
}

fn adaptive_icon(resource: &str, version: u32) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <adaptive-icon xmlns:android=\"http://schemas.android.com/apk/res/android\">\n    \
         <background android:drawable=\"@color/{resource}\" />\n    \
         <foreground android:drawable=\"@drawable/{resource}\" />\n\
         {}</adaptive-icon>\n",
        if version == 33 {
            "    <monochrome android:drawable=\"@drawable/ic_preset_monochrome\" />\n"
        } else {
            ""
        }
    )
}

/// `Number(value.toFixed(4))` as the JavaScript template prints it.
fn round(value: f64) -> String {
    let rounded = format!("{value:.4}");
    let trimmed = rounded.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

fn stop_colors(master: &str) -> Option<(String, String)> {
    let gradient = find_tag(master, "linearGradient", 0)?;
    let mut rest = &master[gradient..];
    let mut colors = Vec::new();
    while colors.len() < 2 {
        let found = rest.find("stop-color=\"#")?;
        let value_start = found + "stop-color=\"#".len();
        let value = rest.get(value_start..value_start + 6)?;
        if !value.bytes().all(is_word) || !rest[value_start + 6..].starts_with('"') {
            rest = &rest[value_start..];
            continue;
        }
        colors.push(format!("#FF{}", value.to_uppercase()));
        rest = &rest[value_start + 7..];
    }
    Some((colors[0].clone(), colors[1].clone()))
}

/// The Android TV launcher banner: 320 × 180 dp, the mark and wordmark in
/// white on the icon's background.
fn tv_banner(master: &str, wordmark_svg: &str) -> Result<String, String> {
    let (background_start, background_end) = stop_colors(master)
        .ok_or_else(|| "The master icon has no background gradient".to_string())?;
    let mut mark_paths = Vec::new();
    let mut rest = master;
    while let Some(found) = rest.find("<path d=\"") {
        let value_start = found + "<path d=\"".len();
        let Some(end) = rest[value_start..].find('"') else {
            break;
        };
        if end > 0 && rest[value_start + end..].starts_with("\" fill=\"#ffffff\"/>") {
            mark_paths.push(rest[value_start..value_start + end].to_string());
        }
        rest = &rest[value_start + end..];
    }
    let wordmark = {
        let mut search = 0;
        loop {
            let Some(found) = wordmark_svg[search..].find("d=\"") else {
                return Err("The wordmark has no path".to_string());
            };
            let start = search + found;
            if start == 0 || !is_word(wordmark_svg.as_bytes()[start - 1]) {
                let value_start = start + "d=\"".len();
                let Some(end) = wordmark_svg[value_start..].find('"') else {
                    return Err("The wordmark has no path".to_string());
                };
                break wordmark_svg[value_start..value_start + end].to_string();
            }
            search = start + 1;
        }
    };
    // The mark's own square and the wordmark's glyph bounds (see
    // generate-brand-icons.mjs).
    let mark_size = 657.69397;
    let (word_x, word_y, word_width, word_height) = (12.0117, 78.8086, 1667.92, 282.422);
    let mark_height = 64.0;
    let wordmark_height = 30.0;
    let gap = 12.0;
    let mark_scale = mark_height / mark_size;
    let word_scale = wordmark_height / word_height;
    let start = (320.0 - mark_height - gap - word_width * word_scale) / 2.0;
    let path = |d: &str| {
        format!(
            "        <path\n            android:fillColor=\"#FFFFFFFF\"\n            android:pathData=\"{d}\" />"
        )
    };
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <vector xmlns:android=\"http://schemas.android.com/apk/res/android\"\n    \
         xmlns:aapt=\"http://schemas.android.com/aapt\"\n    \
         android:width=\"320dp\"\n    \
         android:height=\"180dp\"\n    \
         android:viewportWidth=\"320\"\n    \
         android:viewportHeight=\"180\">\n    \
         <path android:pathData=\"M0,0h320v180h-320z\">\n        \
         <aapt:attr name=\"android:fillColor\">\n            \
         <gradient\n                \
         android:type=\"linear\"\n                \
         android:startX=\"0\"\n                \
         android:startY=\"0\"\n                \
         android:endX=\"0\"\n                \
         android:endY=\"180\"\n                \
         android:startColor=\"{background_start}\"\n                \
         android:endColor=\"{background_end}\" />\n        \
         </aapt:attr>\n    \
         </path>\n    \
         <group\n        \
         android:translateX=\"{}\"\n        \
         android:translateY=\"{}\"\n        \
         android:scaleX=\"{}\"\n        \
         android:scaleY=\"{}\">\n\
         {}\n    \
         </group>\n    \
         <group\n        \
         android:translateX=\"{}\"\n        \
         android:translateY=\"{}\"\n        \
         android:scaleX=\"{}\"\n        \
         android:scaleY=\"{}\">\n\
         {}\n    \
         </group>\n\
         </vector>\n",
        round(start),
        round((180.0 - mark_height) / 2.0),
        round(mark_scale),
        round(mark_scale),
        mark_paths
            .iter()
            .map(|d| path(d))
            .collect::<Vec<_>>()
            .join("\n"),
        round(start + mark_height + gap - word_x * word_scale),
        round((180.0 - wordmark_height) / 2.0 - word_y * word_scale),
        round(word_scale),
        round(word_scale),
        path(&wordmark),
    ))
}

fn launcher_aliases(presets: &[AppIconPreset]) -> String {
    presets
        .iter()
        .map(|preset| {
            let id = &preset.id;
            let icon = if id == "default" {
                "ic_launcher".to_string()
            } else {
                format!("ic_preset_{}", id.to_lowercase())
            };
            let round_icon = if id == "default" {
                "ic_launcher_round".to_string()
            } else {
                icon.clone()
            };
            format!(
                "        <activity-alias\n            \
                 android:name=\"org.opentubex.app.launcher.{id}\"\n            \
                 android:targetActivity=\".LauncherActivity\"\n            \
                 android:enabled=\"{}\"\n            \
                 android:exported=\"true\"\n            \
                 android:label=\"@string/app_name\"\n            \
                 android:icon=\"@mipmap/{icon}\"\n            \
                 android:roundIcon=\"@mipmap/{round_icon}\">\n            \
                 <intent-filter>\n                \
                 <action android:name=\"android.intent.action.MAIN\" />\n                \
                 <category android:name=\"android.intent.category.LAUNCHER\" />\n                \
                 <category android:name=\"android.intent.category.LEANBACK_LAUNCHER\" />\n            \
                 </intent-filter>\n        \
                 </activity-alias>",
                id == "default"
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Plans every generated file, in write order.
pub fn generate_app_icon_presets(
    input: &GenerateAppIconPresetsInput,
) -> Result<Vec<(String, String)>, String> {
    let mut files = Vec::new();
    let presets = &input.presets[1.min(input.presets.len())..];
    for variant in &input.variants {
        let source = &variant.source;
        let res = format!("android/{source}/res");
        files.push((
            format!("{res}/values/app_icon_variant.xml"),
            format!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources><string name=\"app_icon_variant\" translatable=\"false\">{source}</string></resources>\n"
            ),
        ));
        files.push((
            format!("previews/{source}/default.svg"),
            default_icon(&variant.artwork_svg, &input.master_svg),
        ));
        for preset in presets {
            let foreground = preset.foreground.as_deref().unwrap_or("undefined");
            let background = preset.background.as_deref().unwrap_or("undefined");
            let resource = format!("ic_preset_{}", preset.id.to_lowercase());
            let vector = recolored_vector(&variant.monochrome_xml, foreground);
            files.push((format!("{res}/drawable/{resource}.xml"), vector.clone()));
            if source == "main" {
                for version in [26, 33] {
                    files.push((
                        format!("{res}/mipmap-anydpi-v{version}/{resource}.xml"),
                        adaptive_icon(&resource, version),
                    ));
                }
            }
            files.push((
                format!("previews/{source}/{}.svg", preset.id),
                preview_svg(&vector, foreground, background),
            ));
        }
        files.push((
            format!("{res}/drawable/ic_preset_monochrome.xml"),
            variant.monochrome_xml.clone(),
        ));
    }
    files.push((
        "android/main/res/values/app_icon_presets.xml".to_string(),
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n{}\n</resources>\n",
            presets
                .iter()
                .map(|preset| format!(
                    "    <color name=\"ic_preset_{}\">{}</color>",
                    preset.id.to_lowercase(),
                    preset.background.as_deref().unwrap_or("undefined")
                ))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    ));
    files.push((
        "android/main/res/drawable/tv_banner.xml".to_string(),
        tv_banner(&input.master_svg, &input.wordmark_svg)?,
    ));
    let aliases = launcher_aliases(&input.presets);
    let manifest = {
        let start_marker = "        <!-- App icon presets:start -->";
        let end_marker = "        <!-- App icon presets:end -->";
        match (
            input.manifest_xml.find(start_marker),
            input.manifest_xml.find(end_marker),
        ) {
            (Some(start), Some(end)) if end > start => format!(
                "{}{start_marker}\n{aliases}\n{end_marker}{}",
                &input.manifest_xml[..start],
                &input.manifest_xml[end + end_marker.len()..]
            ),
            _ => input.manifest_xml.clone(),
        }
    };
    files.push(("AndroidManifest.xml".to_string(), manifest));
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> GenerateAppIconPresetsInput {
        let variant = |source: &str, suffix: &str| IconVariant {
            source: source.to_string(),
            suffix: suffix.to_string(),
            monochrome_xml: "<vector><group android:translateX=\"10\" android:translateY=\"20\" \
                             android:scaleX=\"2\" android:scaleY=\"2\">\
                             <path android:fillColor=\"#000000\" android:pathData=\"M0 0\"/>\
                             </group></vector>"
                .to_string(),
            artwork_svg: "<svg><image href=\"master\"/>  \n</svg>".to_string(),
        };
        GenerateAppIconPresetsInput {
            presets: vec![
                AppIconPreset {
                    id: "default".to_string(),
                    foreground: None,
                    background: None,
                },
                AppIconPreset {
                    id: "hotPink".to_string(),
                    foreground: Some("#000000".to_string()),
                    background: Some("#ff69b4".to_string()),
                },
            ],
            master_svg: "<svg viewBox=\"0 0 1024 1024\"><linearGradient>\
                         <stop stop-color=\"#112233\"/><stop stop-color=\"#445566\"/>\
                         </linearGradient><path d=\"M1 1\" fill=\"#ffffff\"/></svg>"
                .to_string(),
            variants: vec![variant("main", ""), variant("dev", "_dev")],
            wordmark_svg: "<svg><path d=\"M2 2\"/></svg>".to_string(),
            manifest_xml: "<manifest>\n        <!-- App icon presets:start -->\nold\n        \
                           <!-- App icon presets:end -->\n</manifest>"
                .to_string(),
        }
    }

    fn content<'a>(files: &'a [(String, String)], path: &str) -> &'a str {
        &files
            .iter()
            .find(|(name, _)| name == path)
            .unwrap_or_else(|| panic!("missing {path}"))
            .1
    }

    #[test]
    fn every_preset_has_a_unique_alias_and_packaged_artwork() {
        let files = generate_app_icon_presets(&input()).unwrap();
        let manifest = content(&files, "AndroidManifest.xml");
        assert_eq!(manifest.matches("<activity-alias").count(), 2);
        assert_eq!(manifest.matches("android:enabled=\"true\"").count(), 1);
        assert!(manifest.contains("org.opentubex.app.launcher.default\""));
        assert!(manifest.contains("org.opentubex.app.launcher.hotPink\""));
        assert!(manifest.contains("android.intent.category.LEANBACK_LAUNCHER"));
        assert!(!manifest.contains("old"));
        for variant in ["main", "dev"] {
            let preview = content(&files, &format!("previews/{variant}/hotPink.svg"));
            assert!(preview.contains("<path d=\"M0 0\"/>"));
            assert!(preview.contains("fill=\"#000000\""));
            assert!(preview.contains("fill=\"#ff69b4\""));
            assert!(preview.contains("translate(10 20) scale(2 2)"));
            let default = content(&files, &format!("previews/{variant}/default.svg"));
            assert!(!default.contains("<image"), "previews are self-contained");
            assert!(default.contains("stop-color=\"#112233\""));
            assert!(!default.contains("  \n"), "trailing spaces are stripped");
        }
        assert!(content(
            &files,
            "android/main/res/mipmap-anydpi-v26/ic_preset_hotpink.xml"
        )
        .contains("<adaptive-icon"));
        assert!(content(
            &files,
            "android/main/res/mipmap-anydpi-v33/ic_preset_hotpink.xml"
        )
        .contains("@drawable/ic_preset_monochrome"));
        // Only main gets the adaptive icons.
        assert!(!files
            .iter()
            .any(|(name, _)| name.contains("android/dev/res/mipmap")));
        assert!(
            content(&files, "android/main/res/values/app_icon_presets.xml")
                .contains("<color name=\"ic_preset_hotpink\">#ff69b4</color>")
        );
        assert!(
            content(&files, "android/dev/res/values/app_icon_variant.xml")
                .contains(">dev</string>")
        );
    }

    #[test]
    fn tv_banner_geometry_and_colors() {
        let files = generate_app_icon_presets(&input()).unwrap();
        let banner = content(&files, "android/main/res/drawable/tv_banner.xml");
        assert!(banner.contains("android:startColor=\"#FF112233\""));
        assert!(banner.contains("android:endColor=\"#FF445566\""));
        assert!(banner.contains("android:translateX=\"33.4134\""));
        assert!(banner.contains("android:translateY=\"58\""));
        assert!(banner.contains("android:scaleX=\"0.0973\""));
        assert!(banner.contains("android:translateX=\"108.1375\""));
        assert!(banner.contains("android:translateY=\"66.6286\""));
        assert!(banner.contains("android:scaleX=\"0.1062\""));
        assert!(banner.contains("android:pathData=\"M1 1\""));
        assert!(banner.contains("android:pathData=\"M2 2\""));
    }

    #[test]
    fn manifest_without_markers_is_unchanged_and_bad_master_errors() {
        let mut input = input();
        input.manifest_xml = "<manifest/>".to_string();
        let files = generate_app_icon_presets(&input).unwrap();
        assert_eq!(content(&files, "AndroidManifest.xml"), "<manifest/>");
        input.master_svg = "<svg/>".to_string();
        assert!(generate_app_icon_presets(&input).is_err());
    }
}
