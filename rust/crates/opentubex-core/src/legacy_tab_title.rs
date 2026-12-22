//! Normalizing tab titles saved by released versions, ported from
//! `src/legacyTabTitle.js`.
//! The JavaScript module has no direct unit test, so the tests below cover
//! each branch of the source instead.
//!
//! Caller boundary: `None` stands for a stored title that is not a string,
//! which the JavaScript original also turns into an empty title.

const LEGACY_APP_NAME: &str = "OpenTubeX";
const LEGACY_SUFFIX: &str = " - OpenTubeX";

/// Released versions saved and synced tab titles as window titles: with the
/// app name appended, or the bare app name for pages without a title.
pub fn normalize_legacy_tab_title(title: Option<&str>) -> &str {
    let Some(title) = title else {
        return "";
    };
    if title == LEGACY_APP_NAME {
        return "";
    }
    title.strip_suffix(LEGACY_SUFFIX).unwrap_or(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_string_and_bare_app_name_become_empty() {
        assert_eq!(normalize_legacy_tab_title(None), "");
        assert_eq!(normalize_legacy_tab_title(Some("OpenTubeX")), "");
    }

    #[test]
    fn strips_one_appended_app_name_suffix() {
        assert_eq!(
            normalize_legacy_tab_title(Some("Some video - OpenTubeX")),
            "Some video"
        );
        assert_eq!(normalize_legacy_tab_title(Some(" - OpenTubeX")), "");
        assert_eq!(
            normalize_legacy_tab_title(Some("Video - OpenTubeX - OpenTubeX")),
            "Video - OpenTubeX"
        );
    }

    #[test]
    fn keeps_other_titles_unchanged() {
        assert_eq!(normalize_legacy_tab_title(Some("")), "");
        assert_eq!(
            normalize_legacy_tab_title(Some("OpenTubeX - Video")),
            "OpenTubeX - Video"
        );
        assert_eq!(
            normalize_legacy_tab_title(Some("Video - OpenTubeX ")),
            "Video - OpenTubeX "
        );
    }
}
