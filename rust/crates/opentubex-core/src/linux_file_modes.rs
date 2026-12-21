//! Port of `_scripts/linux/fileModes.mjs`.
//! The unit test below mirrors `tests/unit/linux-file-modes.test.mjs`.
//!
//! Walking the package directory and calling chmod stay with the caller;
//! this decides each entry's new mode.

/// One packaged path, as `lstat` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackageEntry {
    pub mode: u32,
    pub is_symbolic_link: bool,
}

/// Remove group and other write access from the packaged Linux app:
/// electron-builder applies the modes stored in Electron's zip, and the
/// Electron 44.10 Linux zips store 0777 and 0666, which would install a
/// world-writable executable. Symlinks are left alone, since chmod follows
/// them and link modes are meaningless on Linux.
pub fn remove_linux_group_other_write(electron_platform_name: &str, entries: &mut [PackageEntry]) {
    if electron_platform_name != "linux" {
        return;
    }
    for entry in entries {
        if !entry.is_symbolic_link && entry.mode & 0o022 != 0 {
            entry.mode &= 0o7755;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_group_and_other_write_access_from_linux_packages() {
        // Electron 44.10 Linux zips store these modes.
        let mut entries = [
            PackageEntry {
                mode: 0o777,
                is_symbolic_link: false,
            }, // executable
            PackageEntry {
                mode: 0o666,
                is_symbolic_link: false,
            }, // locales/en-US.pak
            PackageEntry {
                mode: 0o777,
                is_symbolic_link: false,
            }, // locales
            PackageEntry {
                mode: 0o777,
                is_symbolic_link: true,
            }, // link -> executable
        ];
        remove_linux_group_other_write("linux", &mut entries);
        assert_eq!(entries[0].mode, 0o755);
        assert_eq!(entries[1].mode, 0o644);
        assert_eq!(entries[2].mode, 0o755);
        assert!(entries[3].is_symbolic_link);
        assert_eq!(entries[3].mode, 0o777);
    }
}
