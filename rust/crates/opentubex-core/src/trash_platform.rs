//! Port of `src/main/trashPlatform.js`. The JS tests that mention this
//! module only stub it out, so the tests below cover the branches of the
//! source function instead.
//!
//! Caller boundary: the caller supplies the defaults the source reads
//! itself, namely the platform string (`process.platform`) and whether
//! `/.flatpak-info` exists, and performs the actual trash operation.

/// The file whose presence marks a Flatpak sandbox.
pub const FLATPAK_INFO_PATH: &str = "/.flatpak-info";

/// Whether trashing should go through Gio: only inside a Linux Flatpak.
pub fn should_use_gio_trash(platform: &str, is_flatpak: bool) -> bool {
    platform == "linux" && is_flatpak
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_flatpak_uses_gio_trash() {
        assert!(should_use_gio_trash("linux", true));
    }

    #[test]
    fn linux_without_flatpak_does_not() {
        assert!(!should_use_gio_trash("linux", false));
    }

    #[test]
    fn other_platforms_do_not_even_in_flatpak() {
        assert!(!should_use_gio_trash("darwin", true));
        assert!(!should_use_gio_trash("win32", true));
        assert!(!should_use_gio_trash("", true));
    }
}
