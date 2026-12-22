//! Port of the pure planning in `_scripts/build/build.mjs`.
//!
//! Caller boundary: preparing the Cast sender and the per-platform native
//! pieces, running electron-builder, and printing the outputs stay with
//! the caller. This module fixes the architecture check, the preparation
//! order, and the build requests each platform makes.

/// One preparation step, in the order the script runs them. The Cast sender
/// is always prepared first, before the platform branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrepareStep {
    /// `prepareCastSender('dist', platform, targetArch)`.
    CastSender {
        output: &'static str,
        platform: String,
        arch: String,
    },
    /// `prepareMacosNative(targetArch)`.
    MacosNative { arch: String },
    /// `prepareWindowsShare(targetArch)`.
    WindowsShare { arch: String },
    /// `prepareWindowsInterposer()`, Windows x64 only.
    WindowsInterposer,
    /// `prepareLinuxPackageScripts(packageDetails.version)`.
    LinuxPackageScripts { version: String },
}

/// Which electron-builder config a request uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildConfig {
    /// The imported `ebuilder.config.mjs` as-is.
    Plain,
    /// `withWindowsPortable(config, targetArch)`.
    WindowsPortable,
}

/// One `build({ targets, config, publish: 'never' })` call. Outputs are
/// collected in request order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildRequest {
    pub platform: &'static str,
    pub targets: Vec<&'static str>,
    pub arch: String,
    pub config: BuildConfig,
    pub publish: &'static str,
}

/// The whole script plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopBuildPlan {
    pub prepare: Vec<PrepareStep>,
    pub requests: Vec<BuildRequest>,
}

/// `args[2] ?? process.arch`: only a missing argument falls back; an empty
/// string is kept and then rejected by the architecture check.
pub fn target_arch(argument: Option<&str>, process_arch: &str) -> String {
    argument.unwrap_or(process_arch).to_owned()
}

/// Plans the script for `platform` (`process.platform`) and the already
/// resolved target architecture. `version` is `package.json`'s version,
/// used only on Linux.
///
/// An architecture other than `x64`/`arm64` throws before anything is
/// prepared. An unknown platform still prepares the Cast sender, then the
/// original iterates the never-assigned `buildRequests` and throws a
/// `TypeError`; that failure is the `Err` here, and the caller must run
/// the Cast sender step before surfacing it.
pub fn desktop_build_plan(
    platform: &str,
    arch: &str,
    version: &str,
) -> Result<DesktopBuildPlan, String> {
    if arch != "x64" && arch != "arm64" {
        return Err(format!("Unsupported build architecture: {arch}"));
    }
    let mut prepare = vec![PrepareStep::CastSender {
        output: "dist",
        platform: platform.to_owned(),
        arch: arch.to_owned(),
    }];
    let request = |platform_name: &'static str, targets: Vec<&'static str>, config| BuildRequest {
        platform: platform_name,
        targets,
        arch: arch.to_owned(),
        config,
        publish: "never",
    };
    let requests = match platform {
        "darwin" => {
            prepare.push(PrepareStep::MacosNative {
                arch: arch.to_owned(),
            });
            vec![request("MAC", vec!["DMG", "zip", "7z"], BuildConfig::Plain)]
        }
        "win32" => {
            prepare.push(PrepareStep::WindowsShare {
                arch: arch.to_owned(),
            });
            if arch == "x64" {
                prepare.push(PrepareStep::WindowsInterposer);
            }
            vec![
                request("WINDOWS", vec!["nsis"], BuildConfig::Plain),
                request("WINDOWS", vec!["zip", "7z"], BuildConfig::WindowsPortable),
            ]
        }
        "linux" => {
            prepare.push(PrepareStep::LinuxPackageScripts {
                version: version.to_owned(),
            });
            vec![request(
                "LINUX",
                vec!["deb", "zip", "7z", "rpm", "AppImage", "pacman"],
                BuildConfig::Plain,
            )]
        }
        _ => return Err("buildRequests is not iterable".to_owned()),
    };
    Ok(DesktopBuildPlan { prepare, requests })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_arch_falls_back_only_when_missing() {
        assert_eq!(target_arch(None, "arm64"), "arm64");
        assert_eq!(target_arch(Some("x64"), "arm64"), "x64");
        assert_eq!(target_arch(Some(""), "x64"), "");
    }

    #[test]
    fn unsupported_architecture_throws_first() {
        for arch in ["ia32", "arm", "", "X64", "amd64"] {
            assert_eq!(
                desktop_build_plan("linux", arch, "1.0.0").unwrap_err(),
                format!("Unsupported build architecture: {arch}")
            );
        }
    }

    #[test]
    fn macos_plan() {
        let plan = desktop_build_plan("darwin", "arm64", "1.0.0").unwrap();
        assert_eq!(
            plan.prepare,
            [
                PrepareStep::CastSender {
                    output: "dist",
                    platform: "darwin".to_owned(),
                    arch: "arm64".to_owned(),
                },
                PrepareStep::MacosNative {
                    arch: "arm64".to_owned(),
                },
            ]
        );
        assert_eq!(plan.requests.len(), 1);
        assert_eq!(plan.requests[0].platform, "MAC");
        assert_eq!(plan.requests[0].targets, ["DMG", "zip", "7z"]);
        assert_eq!(plan.requests[0].arch, "arm64");
        assert_eq!(plan.requests[0].config, BuildConfig::Plain);
        assert_eq!(plan.requests[0].publish, "never");
    }

    #[test]
    fn windows_x64_prepares_interposer_and_two_requests() {
        let plan = desktop_build_plan("win32", "x64", "1.0.0").unwrap();
        assert_eq!(
            plan.prepare,
            [
                PrepareStep::CastSender {
                    output: "dist",
                    platform: "win32".to_owned(),
                    arch: "x64".to_owned(),
                },
                PrepareStep::WindowsShare {
                    arch: "x64".to_owned(),
                },
                PrepareStep::WindowsInterposer,
            ]
        );
        assert_eq!(plan.requests.len(), 2);
        assert_eq!(plan.requests[0].targets, ["nsis"]);
        assert_eq!(plan.requests[0].config, BuildConfig::Plain);
        assert_eq!(plan.requests[1].targets, ["zip", "7z"]);
        assert_eq!(plan.requests[1].config, BuildConfig::WindowsPortable);
        assert!(plan
            .requests
            .iter()
            .all(|request| request.platform == "WINDOWS" && request.publish == "never"));
    }

    #[test]
    fn windows_arm64_skips_interposer() {
        let plan = desktop_build_plan("win32", "arm64", "1.0.0").unwrap();
        assert_eq!(plan.prepare.len(), 2);
        assert_eq!(plan.requests.len(), 2);
    }

    #[test]
    fn linux_plan_uses_package_version() {
        let plan = desktop_build_plan("linux", "x64", "2.3.4").unwrap();
        assert_eq!(
            plan.prepare[1],
            PrepareStep::LinuxPackageScripts {
                version: "2.3.4".to_owned(),
            }
        );
        assert_eq!(plan.requests.len(), 1);
        assert_eq!(plan.requests[0].platform, "LINUX");
        assert_eq!(
            plan.requests[0].targets,
            ["deb", "zip", "7z", "rpm", "AppImage", "pacman"]
        );
        assert_eq!(plan.requests[0].config, BuildConfig::Plain);
    }

    #[test]
    fn unknown_platform_fails_after_cast_sender_step() {
        // The plan errors, but the doc comment records that the Cast sender
        // preparation already ran in the original.
        assert_eq!(
            desktop_build_plan("freebsd", "x64", "1.0.0").unwrap_err(),
            "buildRequests is not iterable"
        );
        assert!(desktop_build_plan("windows", "x64", "1.0.0").is_err());
        assert!(desktop_build_plan("", "x64", "1.0.0").is_err());
    }

    #[test]
    fn architecture_check_precedes_platform_failure() {
        assert_eq!(
            desktop_build_plan("freebsd", "ia32", "1.0.0").unwrap_err(),
            "Unsupported build architecture: ia32"
        );
    }
}
