//! Port of the pure parts of `_scripts/windows/interposer.mjs`.
//!
//! Caller boundary: everything that touches the machine stays with the
//! caller — reading `registry.cpp`/`registry.h` for the cache key, hashing
//! (SHA-256) the patch, git clone/apply, vcpkg, msbuild, and copying the
//! built DLL into the cache. This module owns the pinned version/commit/
//! patch hash, the PE verification of the built `version.dll`, the
//! prepare decision, and the portable extra-files list (paths forwarded by
//! the caller, since they depend on the checkout layout).

pub const WINDOWS_INTERPOSER_VERSION: &str = "1.1.0";
pub const WINDOWS_INTERPOSER_COMMIT: &str = "374aa10a904532acc7bb72f656cea1dcf1eefa14";
pub const WINDOWS_INTERPOSER_PATCH_SHA256: &str =
    "f59f79fcde8d826f4ac8b7940d859c57e78f7ce284c5fc34153568e3f0e95fa6";
pub const WINDOWS_INTERPOSER_REPOSITORY: &str =
    "https://github.com/LANCommander/LANCommander.Interposer.git";

const DOS_HEADER_SIGNATURE: u16 = 0x5A4D;
const PE_HEADER_OFFSET_POSITION: usize = 0x3C;
const PE_HEADER_SIGNATURE: u32 = 0x0000_4550;
const PE_SIGNATURE_SIZE: usize = 4;
const COFF_HEADER_SIZE: usize = 20;
const COFF_OPTIONAL_HEADER_SIZE_OFFSET: usize = 16;
const COFF_CHARACTERISTICS_OFFSET: usize = 18;
const PE32_PLUS_MINIMUM_HEADER_SIZE: u16 = 112;
const PE32_PLUS_MAGIC: u16 = 0x20B;
const WINDOWS_X64_MACHINE: u16 = 0x8664;
const IMAGE_FILE_DLL: u16 = 0x2000;

fn read_u16_le(contents: &[u8], offset: usize) -> Option<u16> {
    contents
        .get(offset..offset + 2)
        .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32_le(contents: &[u8], offset: usize) -> Option<u32> {
    contents
        .get(offset..offset + 4)
        .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Verifies the built interposer is a Windows x64 PE32+ DLL. Error strings
/// match the JS messages.
pub fn verify_windows_x64_dll(contents: &[u8]) -> Result<(), String> {
    if contents.len() < 0x40 || read_u16_le(contents, 0) != Some(DOS_HEADER_SIGNATURE) {
        return Err("LANCommander Interposer is not a Windows PE file".to_string());
    }

    let pe_header_offset =
        read_u32_le(contents, PE_HEADER_OFFSET_POSITION).expect("length checked above") as usize;
    let coff_header_offset = pe_header_offset + PE_SIGNATURE_SIZE;
    if coff_header_offset + COFF_HEADER_SIZE > contents.len()
        || read_u32_le(contents, pe_header_offset) != Some(PE_HEADER_SIGNATURE)
    {
        return Err("LANCommander Interposer has an invalid PE header".to_string());
    }
    if read_u16_le(contents, coff_header_offset) != Some(WINDOWS_X64_MACHINE) {
        return Err("LANCommander Interposer is not an x64 DLL".to_string());
    }
    let characteristics =
        read_u16_le(contents, coff_header_offset + COFF_CHARACTERISTICS_OFFSET).unwrap_or(0);
    if characteristics & IMAGE_FILE_DLL == 0 {
        return Err("LANCommander Interposer is not a DLL".to_string());
    }
    let optional_header_offset = coff_header_offset + COFF_HEADER_SIZE;
    let optional_header_size = read_u16_le(
        contents,
        coff_header_offset + COFF_OPTIONAL_HEADER_SIZE_OFFSET,
    )
    .unwrap_or(0);
    if optional_header_size < PE32_PLUS_MINIMUM_HEADER_SIZE
        || optional_header_offset + optional_header_size as usize > contents.len()
        || read_u16_le(contents, optional_header_offset) != Some(PE32_PLUS_MAGIC)
    {
        return Err("LANCommander Interposer has an invalid PE32+ optional header".to_string());
    }
    Ok(())
}

/// What `prepareWindowsInterposer` should do; the caller executes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrepareAction {
    /// Not Windows: nothing to prepare.
    Skip,
    /// A prepared `version.dll` is cached: verify it and reuse it.
    VerifyCached,
    /// Build from source, verify, and cache the result.
    Build,
}

pub fn prepare_action(platform: &str, prepared_proxy_exists: bool) -> PrepareAction {
    if platform != "win32" {
        return PrepareAction::Skip;
    }
    if prepared_proxy_exists {
        PrepareAction::VerifyCached
    } else {
        PrepareAction::Build
    }
}

/// Source paths the caller resolved from the checkout layout.
#[derive(Clone, Debug, PartialEq)]
pub struct InterposerPaths {
    /// `<cache>/version.dll`
    pub prepared_proxy: String,
    /// `_scripts/windows/interposer/Config.yml`
    pub config: String,
    /// `_scripts/windows/interposer/LICENSE.txt`
    pub license: String,
    /// `_scripts/windows/portable.marker`
    pub portable_marker: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExtraFile {
    pub from: String,
    pub to: String,
}

/// The files the portable Windows build ships beside the executable.
pub fn get_windows_portable_extra_files(
    platform: &str,
    architecture: &str,
    paths: &InterposerPaths,
) -> Result<Vec<ExtraFile>, String> {
    if platform != "win32" {
        return Ok(Vec::new());
    }
    if architecture != "x64" {
        return Err(format!(
            "LANCommander Interposer does not support Windows {architecture}"
        ));
    }
    Ok(vec![
        ExtraFile {
            from: paths.prepared_proxy.clone(),
            to: "version.dll".to_string(),
        },
        ExtraFile {
            from: paths.config.clone(),
            to: ".interposer/Config.yml".to_string(),
        },
        ExtraFile {
            from: paths.license.clone(),
            to: "LANCommander.Interposer.LICENSE.txt".to_string(),
        },
        ExtraFile {
            from: paths.portable_marker.clone(),
            to: "portable.marker".to_string(),
        },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_u16_le(contents: &mut [u8], offset: usize, value: u16) {
        contents[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn write_u32_le(contents: &mut [u8], offset: usize, value: u32) {
        contents[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    // Mirrors tests/unit/windows-interposer-build.test.mjs (the Config.yml
    // redirect patterns are data, not this module's logic).
    #[test]
    fn rejects_invalid_non_dll_and_non_x64_interposer_binaries() {
        let pe_header_offset = 0x40usize;
        let machine_position = pe_header_offset + 4;
        let optional_header_size_position = machine_position + 16;
        let optional_header_position = machine_position + COFF_HEADER_SIZE;
        let optional_header_size = 240u16;
        let characteristics_position = machine_position + 18;

        let mut binary = vec![0u8; optional_header_position + optional_header_size as usize];
        write_u16_le(&mut binary, 0, DOS_HEADER_SIGNATURE);
        write_u32_le(
            &mut binary,
            PE_HEADER_OFFSET_POSITION,
            pe_header_offset as u32,
        );
        write_u32_le(&mut binary, pe_header_offset, PE_HEADER_SIGNATURE);
        write_u16_le(&mut binary, machine_position, WINDOWS_X64_MACHINE);
        write_u16_le(&mut binary, characteristics_position, IMAGE_FILE_DLL);
        write_u16_le(
            &mut binary,
            optional_header_size_position,
            optional_header_size,
        );
        write_u16_le(&mut binary, optional_header_position, PE32_PLUS_MAGIC);

        assert!(verify_windows_x64_dll(&binary).is_ok());
        for invalid_size in [0, 111, optional_header_size + 1] {
            write_u16_le(&mut binary, optional_header_size_position, invalid_size);
            assert!(
                verify_windows_x64_dll(&binary)
                    .unwrap_err()
                    .contains("invalid PE32+ optional header"),
                "{invalid_size}"
            );
        }
        write_u16_le(
            &mut binary,
            optional_header_size_position,
            optional_header_size,
        );
        assert!(verify_windows_x64_dll(&binary[..optional_header_position])
            .unwrap_err()
            .contains("invalid PE32+ optional header"));
        write_u16_le(&mut binary, optional_header_position, 0x10B);
        assert!(verify_windows_x64_dll(&binary)
            .unwrap_err()
            .contains("invalid PE32+ optional header"));
        write_u16_le(&mut binary, optional_header_position, PE32_PLUS_MAGIC);
        let truncated = &binary[..pe_header_offset + 4 + COFF_HEADER_SIZE - 1];
        assert!(verify_windows_x64_dll(truncated)
            .unwrap_err()
            .contains("invalid PE header"));
        write_u16_le(&mut binary, characteristics_position, 0);
        assert!(verify_windows_x64_dll(&binary)
            .unwrap_err()
            .contains("not a DLL"));
        write_u16_le(&mut binary, characteristics_position, IMAGE_FILE_DLL);
        write_u16_le(&mut binary, machine_position, 0xAA64);
        assert!(verify_windows_x64_dll(&binary)
            .unwrap_err()
            .contains("not an x64 DLL"));
    }

    #[test]
    fn prepare_and_extra_files_follow_platform_and_architecture() {
        assert_eq!(prepare_action("linux", false), PrepareAction::Skip);
        assert_eq!(prepare_action("win32", true), PrepareAction::VerifyCached);
        assert_eq!(prepare_action("win32", false), PrepareAction::Build);

        let paths = InterposerPaths {
            prepared_proxy: "cache/version.dll".into(),
            config: "interposer/Config.yml".into(),
            license: "interposer/LICENSE.txt".into(),
            portable_marker: "windows/portable.marker".into(),
        };
        assert!(get_windows_portable_extra_files("linux", "x64", &paths)
            .unwrap()
            .is_empty());
        assert!(get_windows_portable_extra_files("win32", "arm64", &paths)
            .unwrap_err()
            .contains("does not support Windows arm64"));
        let files = get_windows_portable_extra_files("win32", "x64", &paths).unwrap();
        let destinations: Vec<_> = files.iter().map(|file| file.to.as_str()).collect();
        assert_eq!(
            destinations,
            [
                "version.dll",
                ".interposer/Config.yml",
                "LANCommander.Interposer.LICENSE.txt",
                "portable.marker",
            ]
        );
    }
}
