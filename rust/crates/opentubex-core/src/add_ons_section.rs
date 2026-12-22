//! Port of the pure decisions in
//! `src/renderer/components/Settings/AddOns/AddOnsSection.vue`.
//! There is no JavaScript unit test for this component, so the tests
//! below follow the branches of the source instead.
//!
//! Caller boundary: Vue rendering and the build-time `IS_ELECTRON`
//! and `IS_ANDROID` flags stay with the caller, which passes their
//! verdicts in.

/// Class on the section's wrapper.
pub const WRAPPER_CLASS: &str = "settingsCategory";

/// One settings block of the add-ons section, in render order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddOnSettings {
    SponsorBlock,
    DeArrow,
    Ryd,
    AiSlopList,
    VoiceOverTranslation,
}

/// The settings blocks shown, in order. Voice-over translation is
/// the only gated block: it needs Electron or Android; the rest
/// always show.
pub fn add_ons_sections(using_electron: bool, is_android: bool) -> Vec<AddOnSettings> {
    let mut sections = vec![
        AddOnSettings::SponsorBlock,
        AddOnSettings::DeArrow,
        AddOnSettings::Ryd,
        AddOnSettings::AiSlopList,
    ];
    if using_electron || is_android {
        sections.push(AddOnSettings::VoiceOverTranslation);
    }
    sections
}

#[cfg(test)]
mod tests {
    use super::*;
    use AddOnSettings::*;

    #[test]
    fn voice_over_translation_shows_on_electron_or_android() {
        let with_voice_over = [SponsorBlock, DeArrow, Ryd, AiSlopList, VoiceOverTranslation];
        assert_eq!(add_ons_sections(true, false), with_voice_over);
        assert_eq!(add_ons_sections(false, true), with_voice_over);
        // Both flags together still show it only once.
        assert_eq!(add_ons_sections(true, true), with_voice_over);
    }

    #[test]
    fn plain_web_shows_only_the_always_on_blocks() {
        assert_eq!(
            add_ons_sections(false, false),
            [SponsorBlock, DeArrow, Ryd, AiSlopList]
        );
    }
}
