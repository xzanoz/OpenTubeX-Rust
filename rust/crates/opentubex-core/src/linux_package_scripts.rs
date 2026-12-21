//! Port of `_scripts/linux/packageScripts.mjs`, reduced to its pure parts:
//! the script paths, the channel values, template filling, and assembling
//! electron-builder's default script with the OpenTubeX addition. Reading
//! and writing files stay with the caller. The unit test below mirrors
//! `tests/unit/linux-package-scripts.test.mjs`.

/// Package scripts that `prepareLinuxPackageScripts` writes, relative to
/// the project directory.
pub const DEB_AFTER_INSTALL: &str = "build/package-scripts/deb-after-install.tpl";
pub const DEB_AFTER_REMOVE: &str = "build/package-scripts/deb-after-remove.tpl";
pub const RPM_AFTER_INSTALL: &str = "build/package-scripts/rpm-after-install.tpl";

/// The `@NAME@` values for a build: nightly builds contain `-nightly-` in
/// the version, and add the nightly repositories so packages installed from
/// a downloaded file receive updates.
pub fn package_script_values(version: &str, archive_keyring: &str) -> Vec<(&'static str, String)> {
    let nightly = version.contains("-nightly-");
    vec![
        ("ARCHIVE_KEYRING", archive_keyring.trim().to_string()),
        ("SUITE", if nightly { "nightly" } else { "stable" }.into()),
        (
            "REPOSITORY_ID",
            if nightly {
                "opentubex-nightly"
            } else {
                "opentubex"
            }
            .into(),
        ),
        (
            "REPOSITORY_NAME",
            if nightly {
                "OpenTubeX Nightly"
            } else {
                "OpenTubeX"
            }
            .into(),
        ),
        (
            "REPOSITORY_URL",
            if nightly {
                "https://rpm.opentubex.org/nightly/"
            } else {
                "https://rpm.opentubex.org/"
            }
            .into(),
        ),
        ("METADATA_EXPIRE", if nightly { "1h" } else { "6h" }.into()),
    ]
}

/// Replaces every `@NAME@` (uppercase and underscores) in `script`.
pub fn fill(script: &str, values: &[(&str, String)]) -> Result<String, String> {
    let mut out = String::with_capacity(script.len());
    let mut rest = script;
    while let Some(at) = rest.find('@') {
        let tail = &rest[at + 1..];
        let name_len = tail
            .find(|c: char| !(c.is_ascii_uppercase() || c == '_'))
            .unwrap_or(tail.len());
        if name_len > 0 && tail[name_len..].starts_with('@') {
            let name = &tail[..name_len];
            let value = values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.as_str())
                .ok_or_else(|| format!("No value for @{name}@ in a Linux package script"))?;
            out.push_str(&rest[..at]);
            out.push_str(value);
            rest = &tail[name_len + 1..];
        } else {
            out.push_str(&rest[..=at]);
            rest = tail;
        }
    }
    out.push_str(rest);
    Ok(out)
}

/// Assembles one output script: electron-builder's default, followed by the
/// filled OpenTubeX addition. The addition must not use `${name}`
/// expansions, which electron-builder reads as macros and fails on.
pub fn assemble_package_script(
    default_template: &str,
    addition: &str,
    addition_name: &str,
    values: &[(&str, String)],
) -> Result<String, String> {
    let script = fill(addition, values)?;
    if has_macro_expansion(&script) {
        return Err(format!(
            "{addition_name} must not use ${{name}} expansions, electron-builder reads them as macros"
        ));
    }
    Ok(format!("{}\n\n{script}", default_template.trim_end()))
}

fn has_macro_expansion(script: &str) -> bool {
    script.match_indices("${").any(|(index, _)| {
        let tail = &script[index + 2..];
        let name_len = tail
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(tail.len());
        name_len > 0 && tail[name_len..].starts_with('}')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYRING: &str =
        "-----BEGIN PGP PUBLIC KEY BLOCK-----\nkey\n-----END PGP PUBLIC KEY BLOCK-----\n";

    #[test]
    fn nightly_deb_and_rpm_packages_add_the_nightly_repositories() {
        let values = package_script_values("0.39.0-nightly-2600", KEYRING);

        let deb = assemble_package_script(
            "default deb\n",
            "Suites: @SUITE@\n@ARCHIVE_KEYRING@\n",
            "deb-after-install.sh",
            &values,
        )
        .unwrap();
        assert!(deb.lines().any(|line| line == "Suites: nightly"));
        assert!(deb
            .lines()
            .any(|line| line == "-----END PGP PUBLIC KEY BLOCK-----"));

        let rpm = fill("baseurl=@REPOSITORY_URL@\n", &values).unwrap();
        assert!(!rpm
            .lines()
            .any(|line| line == "baseurl=https://rpm.opentubex.org/"));
        assert!(rpm
            .lines()
            .any(|line| line == "baseurl=https://rpm.opentubex.org/nightly/"));

        let stable = package_script_values("0.39.0", KEYRING);
        assert_eq!(
            fill("@SUITE@ @REPOSITORY_URL@", &stable).unwrap(),
            "stable https://rpm.opentubex.org/"
        );
        assert!(fill("@UNKNOWN@", &values).is_err());
        assert!(assemble_package_script("", "echo ${name}", "x.sh", &values).is_err());
    }
}
