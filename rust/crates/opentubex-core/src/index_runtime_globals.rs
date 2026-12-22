//! The fixed global values installed by `src/tvos/runtime/index.js`.
//!
//! Caller boundary: assigning onto `globalThis`, the classes and
//! functions themselves (`URL`, `fetch`, `document`, timers behind
//! `requestAnimationFrame`), and the native host values (`userAgent`,
//! `languages`, `platform`) stay with the caller. This module owns the
//! constant shapes and defaults: `performance`, `navigator`,
//! `location`, `screen`, `history`, the idle deadline, and the list of
//! installed names.

/// `APP_ORIGIN` from `fetch.js`, re-exported through the location.
pub const APP_ORIGIN: &str = "https://app.opentubex.invalid";

/// Delay `requestAnimationFrame` schedules with.
pub const ANIMATION_FRAME_DELAY_MS: f64 = 16.0;
/// Delay `requestIdleCallback` schedules with.
pub const IDLE_CALLBACK_DELAY_MS: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Performance {
    pub time_origin: f64,
}

impl Performance {
    /// `now()` is `Date.now() - startTime`; both readings are the
    /// caller's. `mark`, `measure`, and the clear methods are no-ops
    /// and `getEntriesByName` always returns an empty list.
    pub fn now(&self, date_now_ms: f64) -> f64 {
        date_now_ms - self.time_origin
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Navigator {
    pub user_agent: String,
    pub language: String,
    pub languages: Vec<String>,
    pub platform: String,
    pub on_line: bool,
    pub hardware_concurrency: u32,
    pub max_touch_points: u32,
    pub vendor: String,
    pub cookie_enabled: bool,
}

/// `language` is the first native language, or `en-US` when the host
/// reports none; `languages` is a frozen copy in the source.
pub fn navigator(user_agent: &str, languages: &[String], platform: &str) -> Navigator {
    Navigator {
        user_agent: user_agent.to_string(),
        language: languages
            .first()
            .cloned()
            .unwrap_or_else(|| "en-US".to_string()),
        languages: languages.to_vec(),
        platform: platform.to_string(),
        on_line: true,
        hardware_concurrency: 2,
        max_touch_points: 0,
        vendor: "Apple Computer, Inc.".to_string(),
        cookie_enabled: false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub href: String,
    pub origin: String,
    pub protocol: String,
    pub host: String,
    pub hostname: String,
    pub port: String,
    pub pathname: String,
    pub search: String,
    pub hash: String,
}

/// The app-files location; `reload`, `assign`, and `replace` are
/// no-ops in the source.
pub fn location() -> Location {
    Location {
        href: format!("{APP_ORIGIN}/"),
        origin: APP_ORIGIN.to_string(),
        protocol: "https:".to_string(),
        host: "app.opentubex.invalid".to_string(),
        hostname: "app.opentubex.invalid".to_string(),
        port: String::new(),
        pathname: "/".to_string(),
        search: String::new(),
        hash: String::new(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdleDeadline {
    pub did_timeout: bool,
    pub time_remaining_ms: u32,
}

/// The frozen deadline every idle callback receives.
pub fn idle_deadline() -> IdleDeadline {
    IdleDeadline {
        did_timeout: false,
        time_remaining_ms: 50,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub avail_width: u32,
    pub avail_height: u32,
    pub orientation_type: &'static str,
    pub orientation_angle: u32,
}

/// The 1920x1080 landscape screen, also the window's inner and outer
/// size; `devicePixelRatio` is 1 and the context is secure.
pub fn screen() -> Screen {
    Screen {
        width: 1920,
        height: 1080,
        avail_width: 1920,
        avail_height: 1080,
        orientation_type: "landscape-primary",
        orientation_angle: 0,
    }
}

pub const INNER_WIDTH: u32 = 1920;
pub const INNER_HEIGHT: u32 = 1080;
pub const DEVICE_PIXEL_RATIO: f64 = 1.0;

/// `history.length`; `state` is `null` and every navigation method is
/// a no-op in the source.
pub const HISTORY_LENGTH: u32 = 1;

/// `getComputedStyle` answers every property with the empty string.
pub fn computed_style_property(_property: &str) -> &'static str {
    ""
}

/// Names `Object.assign(global, ...)` installs, in source order,
/// followed by the event-target methods and `window`/`self` aliases
/// defined right after.
pub fn installed_global_names() -> &'static [&'static str] {
    &[
        "URL",
        "URLSearchParams",
        "ReadableStream",
        "WritableStream",
        "TransformStream",
        "CompressionStream",
        "DecompressionStream",
        "Blob",
        "File",
        "Headers",
        "Request",
        "Response",
        "fetch",
        "crypto",
        "CryptoKey",
        "Storage",
        "localStorage",
        "sessionStorage",
        "indexedDB",
        "performance",
        "structuredClone",
        "navigator",
        "location",
        "document",
        "Node",
        "Element",
        "HTMLElement",
        "HTMLVideoElement",
        "HTMLMediaElement",
        "SVGElement",
        "Document",
        "matchMedia",
        "getComputedStyle",
        "ResizeObserver",
        "MutationObserver",
        "IntersectionObserver",
        "PerformanceObserver",
        "requestAnimationFrame",
        "cancelAnimationFrame",
        "requestIdleCallback",
        "cancelIdleCallback",
        "innerWidth",
        "innerHeight",
        "outerWidth",
        "outerHeight",
        "devicePixelRatio",
        "screen",
        "history",
        "isSecureContext",
        "addEventListener",
        "removeEventListener",
        "dispatchEvent",
        "window",
        "self",
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn performance_now_is_relative_to_start() {
        let performance = Performance {
            time_origin: 1_000.0,
        };
        assert_eq!(performance.now(1_250.0), 250.0);
        assert_eq!(performance.now(1_000.0), 0.0);
    }

    #[test]
    fn navigator_language_falls_back_to_en_us() {
        let empty = navigator("agent", &[], "tvOS");
        assert_eq!(empty.language, "en-US");
        assert!(empty.languages.is_empty());
        let languages = vec!["id-ID".to_string(), "en-US".to_string()];
        let nav = navigator("agent", &languages, "tvOS");
        assert_eq!(nav.language, "id-ID");
        assert_eq!(nav.languages, languages);
        assert_eq!(nav.hardware_concurrency, 2);
        assert_eq!(nav.max_touch_points, 0);
        assert_eq!(nav.vendor, "Apple Computer, Inc.");
        assert!(nav.on_line);
        assert!(!nav.cookie_enabled);
    }

    #[test]
    fn location_is_the_app_origin_root() {
        let location = location();
        assert_eq!(location.href, "https://app.opentubex.invalid/");
        assert_eq!(location.origin, APP_ORIGIN);
        assert_eq!(location.protocol, "https:");
        assert_eq!(location.host, location.hostname);
        assert_eq!(location.pathname, "/");
        assert!(location.port.is_empty());
        assert!(location.search.is_empty());
        assert!(location.hash.is_empty());
    }

    #[test]
    fn idle_deadline_and_scheduling_delays() {
        let deadline = idle_deadline();
        assert!(!deadline.did_timeout);
        assert_eq!(deadline.time_remaining_ms, 50);
        assert_eq!(ANIMATION_FRAME_DELAY_MS, 16.0);
        assert_eq!(IDLE_CALLBACK_DELAY_MS, 1.0);
    }

    #[test]
    fn screen_and_window_size_agree() {
        let screen = screen();
        assert_eq!((screen.width, screen.height), (INNER_WIDTH, INNER_HEIGHT));
        assert_eq!(
            (screen.avail_width, screen.avail_height),
            (screen.width, screen.height)
        );
        assert_eq!(screen.orientation_type, "landscape-primary");
        assert_eq!(screen.orientation_angle, 0);
        assert_eq!(DEVICE_PIXEL_RATIO, 1.0);
        assert_eq!(HISTORY_LENGTH, 1);
        assert_eq!(computed_style_property("color"), "");
    }

    #[test]
    fn installed_names_cover_fetch_and_aliases() {
        let names = installed_global_names();
        for expected in [
            "fetch",
            "Headers",
            "indexedDB",
            "structuredClone",
            "window",
            "self",
        ] {
            assert!(names.contains(&expected), "missing {expected}");
        }
        assert_eq!(names.first(), Some(&"URL"));
        assert_eq!(names.last(), Some(&"self"));
        let mut sorted = names.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len());
    }
}
