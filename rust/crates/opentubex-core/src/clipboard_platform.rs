//! Port of `src/renderer/platform/clipboard.js`.
//!
//! Caller boundary: the platform clipboard itself stays with the
//! caller — `navigator.clipboard`, the Electron bridge's
//! `readClipboard`, and the Capacitor plugin, including turning an
//! image blob into a data URL and an HTML clipboard entry into its
//! text content through a `<template>` element. This module keeps the
//! platform choice, the availability rule, the write label, and what a
//! Capacitor read result or error means. The read tests mirror the
//! Capacitor cases of `tests/unit/capacitor-clipboard.test.mjs`.

/// Which clipboard implementation the app uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardPlatform {
    Browser,
    Electron,
    Capacitor,
}

/// The source's build-time choice: Capacitor first, then Electron,
/// then the browser.
pub fn clipboard_platform(is_capacitor: bool, is_electron: bool) -> ClipboardPlatform {
    if is_capacitor {
        ClipboardPlatform::Capacitor
    } else if is_electron {
        ClipboardPlatform::Electron
    } else {
        ClipboardPlatform::Browser
    }
}

/// Whether the app may use the clipboard, which browsers allow only on
/// secure pages. Electron shares the browser rule; Capacitor always
/// may. The caller supplies whether `navigator.clipboard` exists and
/// whether the page is a secure context.
pub fn clipboard_is_available(
    platform: ClipboardPlatform,
    has_navigator_clipboard: bool,
    is_secure_context: bool,
) -> bool {
    match platform {
        ClipboardPlatform::Capacitor => true,
        ClipboardPlatform::Browser | ClipboardPlatform::Electron => {
            has_navigator_clipboard && is_secure_context
        }
    }
}

/// The label Capacitor writes carry.
pub const CAPACITOR_CLIPBOARD_LABEL: &str = "OpenTubeX";

/// A Capacitor text write. The caller stringifies non-string values
/// first, as the source's `String(text)` does, because the native
/// bridge serializes options as JSON, which turns non-string values
/// such as errors into `{}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapacitorClipboardTextWrite {
    pub text: String,
    pub label: &'static str,
}

pub fn capacitor_clipboard_text_write(text: String) -> CapacitorClipboardTextWrite {
    CapacitorClipboardTextWrite {
        text,
        label: CAPACITOR_CLIPBOARD_LABEL,
    }
}

/// What a Capacitor clipboard read returned, by its `type`. For
/// `Html`, `text` is the entry's text content as the caller extracted
/// it, or `None` when there was none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CapacitorClipboardContent {
    Text(String),
    Url(String),
    Html(Option<String>),
    /// Any other type, such as an image, whose value is not text.
    Other,
}

/// The clipboard's text, or `''` when it holds no text.
pub fn capacitor_clipboard_read_text(content: CapacitorClipboardContent) -> String {
    match content {
        CapacitorClipboardContent::Text(value) | CapacitorClipboardContent::Url(value) => value,
        CapacitorClipboardContent::Html(text) => text.unwrap_or_default(),
        CapacitorClipboardContent::Other => String::new(),
    }
}

/// What a failed Capacitor read means: `Some("")` when the clipboard
/// was empty, `None` when the caller rethrows the error. The caller
/// passes the error's `code`, if it has one.
pub fn capacitor_clipboard_read_error_text(code: Option<&str>) -> Option<&'static str> {
    if code == Some("EMPTY_CLIPBOARD") {
        Some("")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacitor_wins_over_electron_and_browser() {
        assert_eq!(clipboard_platform(true, true), ClipboardPlatform::Capacitor);
        assert_eq!(
            clipboard_platform(true, false),
            ClipboardPlatform::Capacitor
        );
        assert_eq!(clipboard_platform(false, true), ClipboardPlatform::Electron);
        assert_eq!(clipboard_platform(false, false), ClipboardPlatform::Browser);
    }

    #[test]
    fn only_capacitor_is_available_without_a_secure_page() {
        assert!(clipboard_is_available(
            ClipboardPlatform::Capacitor,
            false,
            false
        ));
        for platform in [ClipboardPlatform::Browser, ClipboardPlatform::Electron] {
            assert!(clipboard_is_available(platform, true, true));
            assert!(!clipboard_is_available(platform, true, false));
            assert!(!clipboard_is_available(platform, false, true));
        }
    }

    #[test]
    fn capacitor_text_writes_carry_the_app_label() {
        assert_eq!(
            capacitor_clipboard_text_write("https://youtu.be/example".to_string()),
            CapacitorClipboardTextWrite {
                text: "https://youtu.be/example".to_string(),
                label: "OpenTubeX",
            }
        );
    }

    #[test]
    fn reads_text_from_the_capacitor_result_and_ignores_image_data() {
        assert_eq!(
            capacitor_clipboard_read_text(CapacitorClipboardContent::Text(
                "Copied text".to_string()
            )),
            "Copied text"
        );
        assert_eq!(
            capacitor_clipboard_read_text(CapacitorClipboardContent::Other),
            ""
        );
    }

    #[test]
    fn reads_native_url_clipboard_entries_as_text() {
        assert_eq!(
            capacitor_clipboard_read_text(CapacitorClipboardContent::Url(
                "https://youtu.be/example".to_string()
            )),
            "https://youtu.be/example"
        );
    }

    #[test]
    fn html_entries_read_as_their_text_content() {
        assert_eq!(
            capacitor_clipboard_read_text(CapacitorClipboardContent::Html(Some(
                "Copied text".to_string()
            ))),
            "Copied text"
        );
        assert_eq!(
            capacitor_clipboard_read_text(CapacitorClipboardContent::Html(None)),
            ""
        );
    }

    #[test]
    fn an_empty_clipboard_reads_as_empty_and_other_failures_propagate() {
        assert_eq!(
            capacitor_clipboard_read_error_text(Some("EMPTY_CLIPBOARD")),
            Some("")
        );
        assert_eq!(capacitor_clipboard_read_error_text(Some("DENIED")), None);
        assert_eq!(capacitor_clipboard_read_error_text(None), None);
    }
}
