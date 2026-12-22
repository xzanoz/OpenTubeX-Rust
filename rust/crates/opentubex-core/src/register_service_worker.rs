//! Service worker registration, ported from
//! `src/renderer/startup/register-service-worker.js`.
//!
//! Caller boundary: the caller owns `navigator`, reading
//! `document.currentScript.dataset.version`, calling
//! `navigator.serviceWorker.register`, and logging a rejection. It
//! passes whether `'serviceWorker' in navigator` and the dataset
//! version in, and registers exactly what this module returns. No
//! JavaScript unit test covers this file, so the tests cover the
//! source branches directly.

/// Scope passed to `register`: the worker controls its own directory.
pub const SERVICE_WORKER_SCOPE: &str = "./";

/// Prefix of the `console.warn` when registration rejects, for
/// example on a page whose self-signed certificate was only accepted
/// after a warning. The app keeps working without the offline cache.
pub const REGISTRATION_FAILED_PREFIX: &str = "Service worker registration failed:";

/// One registration the caller should perform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub url: String,
    pub scope: &'static str,
}

/// The guarded registration: without `serviceWorker` in `navigator`
/// nothing happens. The URL embeds the build version so each build's
/// worker replaces the previous build's cache; a missing dataset
/// version interpolates as the JavaScript string `"undefined"`, and
/// an empty one leaves a bare `?v=`. The version is interpolated
/// verbatim, with no percent-encoding, exactly as the template
/// literal does.
pub fn registration(has_service_worker: bool, version: Option<&str>) -> Option<Registration> {
    if !has_service_worker {
        return None;
    }
    Some(Registration {
        url: format!("pwabuilder-sw.js?v={}", version.unwrap_or("undefined")),
        scope: SERVICE_WORKER_SCOPE,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_versioned_worker_with_directory_scope() {
        let reg = registration(true, Some("1.2.3")).expect("registration");
        assert_eq!(reg.url, "pwabuilder-sw.js?v=1.2.3");
        assert_eq!(reg.scope, "./");
    }

    #[test]
    fn missing_service_worker_registers_nothing() {
        assert_eq!(registration(false, Some("1.2.3")), None);
        assert_eq!(registration(false, None), None);
    }

    #[test]
    fn missing_version_interpolates_as_undefined() {
        let reg = registration(true, None).expect("registration");
        assert_eq!(reg.url, "pwabuilder-sw.js?v=undefined");
    }

    #[test]
    fn empty_and_unencoded_versions_pass_through_verbatim() {
        assert_eq!(
            registration(true, Some("")).expect("registration").url,
            "pwabuilder-sw.js?v="
        );
        assert_eq!(
            registration(true, Some("a b&c=d"))
                .expect("registration")
                .url,
            "pwabuilder-sw.js?v=a b&c=d"
        );
    }

    #[test]
    fn failure_prefix_matches_the_console_warning() {
        assert_eq!(
            REGISTRATION_FAILED_PREFIX,
            "Service worker registration failed:"
        );
    }
}
