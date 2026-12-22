//! Port of `src/preload/main.js`, the whole of which is exposing the
//! preload interface to the renderer. The name carries the folder because
//! `src/renderer/main.js` is ported separately as `renderer_main`.
//!
//! Caller boundary: Electron's `contextBridge` and the interface object
//! itself (`src/preload/interface.js`, outside this batch's range) stay
//! with the caller; this module only fixes the exposed name and that the
//! interface is exposed as-is, under that one name and no other. There is
//! no direct JavaScript unit test for this file, so the tests below follow
//! the source instead.

/// The global the renderer reaches the Electron API through
/// (`window.ftElectron`).
pub const EXPOSED_NAME: &str = "ftElectron";

/// The one exposure the preload script makes: name and the interface
/// unchanged.
pub fn exposure<A>(api: A) -> (&'static str, A) {
    (EXPOSED_NAME, api)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interface_is_exposed_as_ft_electron_unchanged() {
        let (name, api) = exposure(vec!["handleShowSettingsWindow", "tabs"]);
        assert_eq!(name, "ftElectron");
        assert_eq!(api, ["handleShowSettingsWindow", "tabs"]);
    }
}
