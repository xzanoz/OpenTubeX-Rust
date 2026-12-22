//! Pure rules from `src/renderer/components/WatchVideoDescription/WatchVideoDescription.vue`.
//! Caller owns DOM measurement, observers, clipboard, translation and linkify helpers.
pub const COLLAPSED_LINES: f64 = 4.0;
pub const SHORT_TOLERANCE_PX: f64 = 1.0;
pub const FADE_THRESHOLD_PX: f64 = 1.0;
pub fn is_expanded(always_expanded: bool, show_full: bool) -> bool {
    always_expanded || show_full
}
pub fn link_tab_index(expanded: bool) -> &'static str {
    if expanded {
        "0"
    } else {
        "-1"
    }
}
pub fn has_metadata(
    tags: usize,
    games: usize,
    music: usize,
    sections: usize,
    license: bool,
    disclosures: usize,
) -> bool {
    tags + games + music + sections + disclosures > 0 || license
}
/// Short when content height fits four lines (+1px tolerance).
pub fn is_short(content_height: f64, line_height: f64) -> bool {
    content_height <= COLLAPSED_LINES * line_height + SHORT_TOLERANCE_PX
}
/// After measuring: short stays fully shown; controls only when not short.
pub fn measured_state(short: bool, user_wants_expanded: bool) -> (bool, bool) {
    (short || user_wants_expanded, !short)
}
pub fn fade_top(scroll_top: f64) -> bool {
    scroll_top > FADE_THRESHOLD_PX
}
pub fn fade_bottom(scroll_height: f64, client_height: f64, scroll_top: f64) -> bool {
    scroll_height - client_height - scroll_top > FADE_THRESHOLD_PX
}
/// Click expands only when collapsed and the click missed links/controls.
pub fn click_expands(always_expanded: bool, expanded: bool, hit_link_or_control: bool) -> bool {
    !always_expanded && !expanded && !hit_link_or_control
}
/// Strip the attributes the source removes from remote description HTML and
/// absolutize root-relative hrefs. Redirect unwrapping stays with caller
/// URL parsing; this covers the literal replacements.
pub fn clean_description_html(html: &str) -> String {
    let mut out = html.replace("target=\"_blank\"", "");
    for attr in [
        "class",
        "id",
        "data-target-new-window",
        "data-url",
        "data-sessionlink",
    ] {
        out = strip_attr(&out, attr);
    }
    out = out.replace("rel=\"nofollow noopener\"", "");
    out = out.replace("&amp;", "&");
    out = out.replace("href=\"/", "href=\"https://www.youtube.com/");
    out.replace("yt.www.watch.player.seekTo", "changeDuration")
}
fn strip_attr(html: &str, attr: &str) -> String {
    let needle = format!("{attr}=\"");
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(pos) = rest.find(&needle) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + needle.len()..];
        match after.find('"') {
            Some(end) if !after[..end].contains('\n') => {
                rest = &after[end + 1..];
            }
            _ => {
                out.push_str(&needle);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
/// Add tabindex to every anchor start, as `processDescriptionHtml` does.
pub fn add_link_tab_index(html: &str, expanded: bool) -> String {
    html.replace(
        "<a",
        &format!("<a tabindex=\"{}\"", link_tab_index(expanded)),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn state() {
        assert!(is_short(81.0, 20.0));
        assert!(!is_short(82.0, 20.0));
        assert_eq!(measured_state(true, false), (true, false));
        assert_eq!(link_tab_index(false), "-1");
    }
    #[test]
    fn fades() {
        assert!(fade_top(2.0));
        assert!(!fade_top(1.0));
        assert!(fade_bottom(100.0, 50.0, 40.0));
        assert!(!fade_bottom(100.0, 50.0, 49.0));
    }
    #[test]
    fn html() {
        assert_eq!(
            clean_description_html("<a class=\"x\" href=\"/watch?v=1\">"),
            "<a  href=\"https://www.youtube.com/watch?v=1\">"
        );
        assert_eq!(
            add_link_tab_index("<a href=\"#\">", true),
            "<a tabindex=\"0\" href=\"#\">"
        );
    }
}
