//! Port of `_scripts/linux/patchMprisName.mjs`.
//! The unit test below mirrors `tests/unit/linux-mpris-name.test.mjs`.
//!
//! Reading and writing the executable stays with the caller; this is the
//! byte replacement the script performs between the two.

pub const CHROMIUM_MPRIS_SERVICE_NAME: &str = "org.mpris.MediaPlayer2.chromium.instance%i";
// "instance" is shortened because "opentubex" is one byte longer than
// "chromium" and the replacement must preserve the executable's byte layout.
pub const OPENTUBEX_MPRIS_SERVICE_NAME: &str = "org.mpris.MediaPlayer2.opentubex.instanc%i";

const _: () = assert!(
    CHROMIUM_MPRIS_SERVICE_NAME.len() == OPENTUBEX_MPRIS_SERVICE_NAME.len(),
    "MPRIS service names must have equal byte lengths"
);

/// Give Electron's Linux MPRIS service an application-specific D-Bus prefix
/// by replacing every occurrence in `executable` in place, preserving its
/// length. Returns the number of replacements; on other platforms nothing
/// is touched. `executable_path` only names the file in the error, as in
/// the original.
pub fn patch_linux_mpris_name(
    electron_platform_name: &str,
    executable_path: &str,
    executable: &mut [u8],
) -> Result<usize, String> {
    if electron_platform_name != "linux" {
        return Ok(0);
    }
    let chromium_name = CHROMIUM_MPRIS_SERVICE_NAME.as_bytes();
    let opentubex_name = OPENTUBEX_MPRIS_SERVICE_NAME.as_bytes();
    let mut offset = 0;
    let mut replacements = 0;
    while offset + chromium_name.len() <= executable.len() {
        match executable[offset..]
            .windows(chromium_name.len())
            .position(|window| window == chromium_name)
        {
            Some(found) => {
                let at = offset + found;
                executable[at..at + opentubex_name.len()].copy_from_slice(opentubex_name);
                offset = at + opentubex_name.len();
                replacements += 1;
            }
            None => break,
        }
    }
    if replacements == 0 {
        return Err(format!(
            "Could not find Chromium's MPRIS service name in {executable_path}"
        ));
    }
    Ok(replacements)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contains(haystack: &[u8], needle: &str) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
    }

    #[test]
    fn uses_an_opentubex_specific_mpris_name_in_linux_packages() {
        let original = format!("prefix{CHROMIUM_MPRIS_SERVICE_NAME}suffix");
        let mut executable = original.clone().into_bytes();
        patch_linux_mpris_name("linux", "opentubex", &mut executable).unwrap();
        assert_eq!(executable.len(), original.len());
        assert!(!contains(&executable, CHROMIUM_MPRIS_SERVICE_NAME));
        assert!(contains(&executable, OPENTUBEX_MPRIS_SERVICE_NAME));
    }

    #[test]
    fn fails_if_electron_changes_its_mpris_service_name() {
        let mut executable = b"no MPRIS service name".to_vec();
        let error = patch_linux_mpris_name("linux", "opentubex", &mut executable).unwrap_err();
        assert!(error.contains("Could not find Chromium's MPRIS service name"));
    }
}
