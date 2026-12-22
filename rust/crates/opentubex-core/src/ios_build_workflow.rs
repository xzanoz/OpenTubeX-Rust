//! The iOS packaging decisions of `tests/unit/ios-build-workflow.test.mjs`:
//! the version step of `.github/workflows/package-ios.yml` and the
//! "Prepare release assets" step of `.github/workflows/build.yml`.
//!
//! Caller boundary: running the workflows, reading `package.json`, and
//! moving artifact files stay with the caller (GitHub Actions). This
//! module owns the pure decisions those steps make from their inputs:
//! the snapshot version suffix, the IPA artifact name, and which file
//! each artifact directory contributes to the release assets.

/// The package version after the workflow's "Set package version" step.
///
/// With `snapshot` on, a ref containing `development` (matched
/// case-insensitively, as the step lowercases the ref first) gets
/// `-nightly-<run_number>`, and a ref containing `rc` gets
/// `-RC-<run_number>`; the development check wins when both match.
/// Anything else keeps the base version unchanged.
pub fn ios_package_version(
    base_version: &str,
    snapshot: bool,
    github_ref: &str,
    run_number: &str,
) -> String {
    if snapshot {
        let lower_case_ref = github_ref.to_lowercase();
        if lower_case_ref.contains("development") {
            return format!("{base_version}-nightly-{run_number}");
        }
        if lower_case_ref.contains("rc") {
            return format!("{base_version}-RC-{run_number}");
        }
    }
    base_version.to_string()
}

/// The unsigned IPA artifact name the step writes to the workflow output
/// (`name=opentubex-<version>-ios-unsigned.ipa`), which the upload step
/// then uses as both the artifact name and the file path under `ios/`,
/// failing the job when no file matches.
pub fn ios_artifact_name(version: &str) -> String {
    format!("opentubex-{version}-ios-unsigned.ipa")
}

/// One downloaded artifact directory in the nightly publish job: its name
/// and the files found under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactDirectory<'a> {
    pub name: &'a str,
    pub files: Vec<&'a str>,
}

/// The release-assets plan: each artifact directory contributes its one
/// file under the directory's own name, so the IPA sits alongside the
/// desktop packages. A directory holding anything but exactly one file
/// fails the step with the message the shell prints, naming the first
/// such directory in input order.
pub fn plan_release_assets<'a>(
    artifacts: &[ArtifactDirectory<'a>],
) -> Result<Vec<(&'a str, &'a str)>, String> {
    let mut plan = Vec::with_capacity(artifacts.len());
    for artifact in artifacts {
        if artifact.files.len() != 1 {
            return Err(format!(
                "Expected one file in artifacts/{}, found {}",
                artifact.name,
                artifact.files.len()
            ));
        }
        plan.push((artifact.files[0], artifact.name));
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The two snapshot cases the JavaScript test runs through the real
    // workflow step, with base version 0.34.0 and run number 123.
    #[test]
    fn snapshot_development_ref_gets_the_nightly_suffix() {
        let version = ios_package_version("0.34.0", true, "refs/heads/development", "123");
        assert_eq!(version, "0.34.0-nightly-123");
        assert_eq!(
            ios_artifact_name(&version),
            "opentubex-0.34.0-nightly-123-ios-unsigned.ipa"
        );
    }

    #[test]
    fn snapshot_rc_ref_gets_the_rc_suffix() {
        let version = ios_package_version("0.34.0", true, "refs/heads/v0.34.0-RC", "123");
        assert_eq!(version, "0.34.0-RC-123");
        assert_eq!(
            ios_artifact_name(&version),
            "opentubex-0.34.0-RC-123-ios-unsigned.ipa"
        );
    }

    #[test]
    fn other_branches_of_the_version_step_keep_the_base_version() {
        // Snapshot off: even a development ref is untouched.
        assert_eq!(
            ios_package_version("0.34.0", false, "refs/heads/development", "123"),
            "0.34.0"
        );
        // Snapshot on, but neither marker in the ref.
        assert_eq!(
            ios_package_version("0.34.0", true, "refs/heads/feature-x", "123"),
            "0.34.0"
        );
        // The ref is lowercased before matching, and development is
        // checked before rc.
        assert_eq!(
            ios_package_version("0.34.0", true, "refs/heads/Development-RC", "7"),
            "0.34.0-nightly-7"
        );
    }

    #[test]
    fn nightly_assets_include_the_ipa_alongside_desktop_packages() {
        let artifacts = [
            ArtifactDirectory {
                name: "opentubex-0.34.0-nightly-123-ios-unsigned.ipa",
                files: vec!["artifacts/opentubex-0.34.0-nightly-123-ios-unsigned.ipa/opentubex-0.34.0-nightly-123-ios-unsigned.ipa"],
            },
            ArtifactDirectory {
                name: "opentubex-0.34.0-nightly-123-amd64.AppImage",
                files: vec!["artifacts/opentubex-0.34.0-nightly-123-amd64.AppImage/opentubex-0.34.0-nightly-123-amd64.AppImage"],
            },
        ];
        let plan = plan_release_assets(&artifacts).unwrap();
        let mut names: Vec<&str> = plan.iter().map(|(_, name)| *name).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "opentubex-0.34.0-nightly-123-amd64.AppImage",
                "opentubex-0.34.0-nightly-123-ios-unsigned.ipa",
            ]
        );
    }

    #[test]
    fn an_artifact_directory_without_exactly_one_file_fails() {
        let empty = [ArtifactDirectory {
            name: "opentubex-0.34.0-nightly-123-ios-unsigned.ipa",
            files: vec![],
        }];
        assert_eq!(
            plan_release_assets(&empty).unwrap_err(),
            "Expected one file in artifacts/opentubex-0.34.0-nightly-123-ios-unsigned.ipa, found 0"
        );
        let crowded = [ArtifactDirectory {
            name: "bundle",
            files: vec!["artifacts/bundle/a", "artifacts/bundle/b"],
        }];
        assert_eq!(
            plan_release_assets(&crowded).unwrap_err(),
            "Expected one file in artifacts/bundle, found 2"
        );
    }
}
