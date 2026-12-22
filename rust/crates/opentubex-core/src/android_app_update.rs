//! Android app update selection, ported from
//! `src/renderer/helpers/androidAppUpdate.js`. The unit tests below
//! mirror `tests/unit/android-app-update.test.mjs`.
//!
//! The caller owns the Capacitor plugin, fetch and installation: it
//! reports the installation, hands over the parsed release or F-Droid
//! index, and downloads, verifies and installs the APK this module
//! picks. Sizes are `Option<i64>` so a missing or non-integer JSON
//! size fails the same checks `Number.isSafeInteger` fails in JS.

const RELEASE_DOWNLOADS: &str = "https://github.com/OpenTubeX/OpenTubeX/releases/download/";
/// The F-Droid repository rebuilds stable releases with the Nightly
/// package IDs, so Nightly installations get them without switching apps.
const PROMOTED_REPOSITORY: &str = "https://fdroid.opentubex.org/repo";
/// `_scripts/android/apks.py` publishes an APK for each of these and a
/// universal one.
const PUBLISHED_ABIS: [&str; 4] = ["arm64-v8a", "armeabi-v7a", "x86", "x86_64"];
const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateApk {
    pub url: String,
    pub digest: String,
    pub size: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: Option<String>,
    pub browser_download_url: Option<String>,
    pub digest: Option<String>,
    pub size: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Release {
    pub tag_name: Option<String>,
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Updater {
    pub package_name: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installation {
    pub package_name: String,
    pub abis: Vec<String>,
    pub updater: Option<Updater>,
}

/// One version entry of the F-Droid repository's index-v2.json, for the
/// installed package, in index order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PromotedVersion {
    pub version_name: Option<String>,
    pub nativecode: Vec<String>,
    pub file_name: Option<String>,
    pub file_sha256: Option<String>,
    pub file_size: Option<i64>,
}

/// Stable or Nightly, full or Lite; local development builds receive no
/// updates. Returns `(nightly, lite)`.
fn parse_package(package_name: &str) -> Option<(bool, bool)> {
    // /^org\.opentubex\.app(\.nightly)?(\.lite)?$/
    let rest = package_name.strip_prefix("org.opentubex.app")?;
    match rest {
        "" => Some((false, false)),
        ".lite" => Some((false, true)),
        ".nightly" => Some((true, false)),
        ".nightly.lite" => Some((true, true)),
        _ => None,
    }
}

fn is_nightly_package(package_name: &str) -> bool {
    matches!(parse_package(package_name), Some((true, _)))
}

/// `^\d+\.\d+\.\d+$` parts, when `value` is exactly that.
fn is_plain_version(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// The version of a release tag: `v<version>-beta` or
/// `v<version>-nightly-<number>`, as in
/// `/^v(\d+\.\d+\.\d+(?:-beta|-nightly-\d+))$/`.
fn tag_version(tag_name: &str) -> Option<&str> {
    let version = tag_name.strip_prefix('v')?;
    if let Some(plain) = version.strip_suffix("-beta") {
        return is_plain_version(plain).then_some(version);
    }
    let (plain, number) = version.split_once("-nightly-")?;
    (is_plain_version(plain) && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .then_some(version)
}

fn is_sha256_digest(digest: &str) -> bool {
    // /^sha256:[0-9a-f]{64}$/
    digest.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

fn is_usable_size(size: Option<i64>) -> Option<i64> {
    size.filter(|size| *size > 0 && *size <= MAX_SAFE_INTEGER)
}

/// Picks the APK of a release that updates the installed app: the same
/// app for the device's preferred ABI, or the universal APK. GitHub's
/// SHA-256 digest of the asset lets the app verify the download.
pub fn find_update_apk(release: &Release, installation: &Installation) -> Option<UpdateApk> {
    let (nightly, lite) = parse_package(&installation.package_name)?;
    let tag_name = release.tag_name.as_deref()?;
    let version = tag_version(tag_name)?;
    // Nightlies are a separate app, so stable releases only have APKs
    // for them in the F-Droid repository.
    if nightly != version.contains("-nightly-") {
        return None;
    }
    let asset_name = |abi: &str| {
        if nightly {
            format!(
                "opentubex-{version}-android-{}{abi}.apk",
                if lite { "lite-" } else { "" }
            )
        } else {
            format!(
                "org.opentubex.app-{version}{}{}.apk",
                if lite { "-lite" } else { "" },
                if abi == "universal" {
                    String::new()
                } else {
                    format!("-{abi}")
                }
            )
        }
    };

    let abis = installation
        .abis
        .iter()
        .map(String::as_str)
        .filter(|abi| PUBLISHED_ABIS.contains(abi))
        .chain(["universal"]);
    for abi in abis {
        let name = asset_name(abi);
        let Some(asset) = release
            .assets
            .iter()
            .find(|asset| asset.name.as_deref() == Some(name.as_str()))
        else {
            continue;
        };
        let url = format!("{RELEASE_DOWNLOADS}{tag_name}/{name}");
        if asset.browser_download_url.as_deref() == Some(url.as_str())
            && asset.digest.as_deref().is_some_and(is_sha256_digest)
            && is_usable_size(asset.size).is_some()
        {
            return Some(UpdateApk {
                url,
                digest: asset.digest.clone().unwrap(),
                size: asset.size.unwrap(),
            });
        }
    }
    None
}

/// Picks the APK that the F-Droid repository rebuilt from a stable
/// release for a Nightly installation, for the device's preferred ABI.
/// `versions` are the index entries for the installed package; an
/// unknown package passes an empty slice.
pub fn find_promoted_apk(
    versions: &[PromotedVersion],
    installation: &Installation,
    version_name: &str,
) -> Option<UpdateApk> {
    for abi in installation
        .abis
        .iter()
        .filter(|abi| PUBLISHED_ABIS.contains(&abi.as_str()))
    {
        let found = versions.iter().find(|version| {
            version.version_name.as_deref() == Some(version_name)
                && version.nativecode.iter().any(|code| code == abi)
                && version.file_name.as_deref().is_some_and(|name| {
                    // /^\/[\w.-]+\.apk$/: file names stay in the repository.
                    name.strip_prefix('/')
                        .and_then(|rest| rest.strip_suffix(".apk"))
                        .is_some_and(|stem| {
                            !stem.is_empty()
                                && stem.bytes().all(|b| {
                                    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-')
                                })
                        })
                })
                && version.file_sha256.as_deref().is_some_and(|sha| {
                    sha.len() == 64 && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                })
                && is_usable_size(version.file_size).is_some()
        });
        if let Some(version) = found {
            return Some(UpdateApk {
                url: format!(
                    "{PROMOTED_REPOSITORY}{}",
                    version.file_name.as_deref().unwrap()
                ),
                digest: format!("sha256:{}", version.file_sha256.as_deref().unwrap()),
                size: version.file_size.unwrap(),
            });
        }
    }
    None
}

/// The installed version as the update check compares it. Nightly
/// installations of a stable release that the F-Droid repository
/// rebuilt keep following nightlies. `package_name` is `None` when
/// there is no update plugin.
pub fn installed_release_version(version: &str, package_name: Option<&str>) -> String {
    match package_name {
        Some(package_name) if is_plain_version(version) && is_nightly_package(package_name) => {
            format!("{version}-nightly-0")
        }
        _ => version.to_string(),
    }
}

/// How a release can update the installed app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AndroidUpdate {
    /// Through the app store or updater that installed it.
    Updater(Updater),
    /// With an APK the app installs itself.
    Apk(UpdateApk),
    /// A stable release the F-Droid repository rebuilt for Nightly;
    /// the repository is only asked once the user chooses to update.
    Promoted { promoted_version: String },
}

/// `installation` is `None` when there is no update plugin.
pub fn find_android_update(
    release: &Release,
    installation: Option<&Installation>,
) -> Option<AndroidUpdate> {
    let installation = installation?;
    if let Some(updater) = &installation.updater {
        return Some(AndroidUpdate::Updater(updater.clone()));
    }
    let stable_version = release
        .tag_name
        .as_deref()
        .and_then(|tag| tag.strip_prefix('v'))
        .and_then(|version| version.strip_suffix("-beta"))
        .filter(|plain| is_plain_version(plain));
    if is_nightly_package(&installation.package_name) {
        if let Some(stable_version) = stable_version {
            return Some(AndroidUpdate::Promoted {
                promoted_version: stable_version.to_string(),
            });
        }
    }
    find_update_apk(release, installation).map(AndroidUpdate::Apk)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest() -> String {
        format!("sha256:{}", "a".repeat(64))
    }

    fn release(tag_name: &str, names: &[&str]) -> Release {
        Release {
            tag_name: Some(tag_name.into()),
            assets: names
                .iter()
                .enumerate()
                .map(|(index, name)| ReleaseAsset {
                    name: Some((*name).into()),
                    browser_download_url: Some(format!(
                        "https://github.com/OpenTubeX/OpenTubeX/releases/download/{tag_name}/{name}"
                    )),
                    digest: Some(digest()),
                    size: Some(1000 + index as i64),
                })
                .collect(),
        }
    }

    // The asset names _scripts/android/apks.py gives stable and nightly APKs
    fn stable() -> Release {
        release(
            "v0.40.0-beta",
            &[
                "org.opentubex.app-0.40.0-beta-arm64-v8a.apk",
                "org.opentubex.app-0.40.0-beta-armeabi-v7a.apk",
                "org.opentubex.app-0.40.0-beta-lite-arm64-v8a.apk",
                "org.opentubex.app-0.40.0-beta-lite.apk",
                "org.opentubex.app-0.40.0-beta.apk",
            ],
        )
    }

    fn nightly() -> Release {
        release(
            "v0.40.0-nightly-4500",
            &[
                "opentubex-0.40.0-nightly-4500-android-arm64-v8a.apk",
                "opentubex-0.40.0-nightly-4500-android-lite-arm64-v8a.apk",
                "opentubex-0.40.0-nightly-4500-android-lite-universal.apk",
                "opentubex-0.40.0-nightly-4500-android-universal.apk",
            ],
        )
    }

    fn installation(package_name: &str, abis: &[&str]) -> Installation {
        Installation {
            package_name: package_name.into(),
            abis: abis.iter().map(|abi| abi.to_string()).collect(),
            updater: None,
        }
    }

    fn file_name(apk: Option<UpdateApk>) -> Option<String> {
        apk.map(|apk| apk.url.rsplit('/').next().unwrap().to_string())
    }

    #[test]
    fn updates_pick_the_apk_of_the_installed_app_for_the_preferred_abi() {
        let arm64 = ["arm64-v8a", "armeabi-v7a", "armeabi"];
        assert_eq!(
            file_name(find_update_apk(
                &stable(),
                &installation("org.opentubex.app", &arm64)
            ))
            .as_deref(),
            Some("org.opentubex.app-0.40.0-beta-arm64-v8a.apk")
        );
        assert_eq!(
            file_name(find_update_apk(
                &stable(),
                &installation("org.opentubex.app.lite", &arm64)
            ))
            .as_deref(),
            Some("org.opentubex.app-0.40.0-beta-lite-arm64-v8a.apk")
        );
        assert_eq!(
            file_name(find_update_apk(
                &nightly(),
                &installation("org.opentubex.app.nightly", &arm64)
            ))
            .as_deref(),
            Some("opentubex-0.40.0-nightly-4500-android-arm64-v8a.apk")
        );
        assert_eq!(
            file_name(find_update_apk(
                &nightly(),
                &installation("org.opentubex.app.nightly.lite", &arm64)
            ))
            .as_deref(),
            Some("opentubex-0.40.0-nightly-4500-android-lite-arm64-v8a.apk")
        );
        assert_eq!(
            find_update_apk(&stable(), &installation("org.opentubex.app", &arm64)),
            Some(UpdateApk {
                url: "https://github.com/OpenTubeX/OpenTubeX/releases/download/v0.40.0-beta/org.opentubex.app-0.40.0-beta-arm64-v8a.apk".into(),
                digest: digest(),
                size: 1000,
            })
        );
    }

    #[test]
    fn updates_fall_back_to_the_universal_apk() {
        assert_eq!(
            file_name(find_update_apk(
                &stable(),
                &installation("org.opentubex.app.lite", &["x86_64", "x86"])
            ))
            .as_deref(),
            Some("org.opentubex.app-0.40.0-beta-lite.apk")
        );
        assert_eq!(
            file_name(find_update_apk(
                &nightly(),
                &installation("org.opentubex.app.nightly", &["riscv64"])
            ))
            .as_deref(),
            Some("opentubex-0.40.0-nightly-4500-android-universal.apk")
        );
    }

    #[test]
    fn updates_skip_releases_of_another_app_and_unverifiable_assets() {
        let arm64 = ["arm64-v8a"];
        // Nightlies and development builds are separate apps
        assert_eq!(
            find_update_apk(
                &stable(),
                &installation("org.opentubex.app.nightly", &arm64)
            ),
            None
        );
        assert_eq!(
            find_update_apk(&nightly(), &installation("org.opentubex.app", &arm64)),
            None
        );
        assert_eq!(
            find_update_apk(&nightly(), &installation("org.opentubex.app.dev", &arm64)),
            None
        );

        let mut without_digest = stable();
        for asset in &mut without_digest.assets {
            asset.digest = None;
        }
        assert_eq!(
            find_update_apk(&without_digest, &installation("org.opentubex.app", &arm64)),
            None
        );

        // An asset hosted elsewhere falls back to the universal APK
        let mut moved = stable();
        moved.assets[0].browser_download_url =
            Some("https://example.com/org.opentubex.app-0.40.0-beta-arm64-v8a.apk".into());
        assert_eq!(
            file_name(find_update_apk(
                &moved,
                &installation("org.opentubex.app", &arm64)
            ))
            .as_deref(),
            Some("org.opentubex.app-0.40.0-beta.apk")
        );
    }

    #[test]
    fn nightly_installations_update_to_stable_releases_rebuilt_for_them() {
        let sha256 = "b".repeat(64);
        let version = |version_name: &str, abi: &str, name: &str| PromotedVersion {
            version_name: Some(version_name.into()),
            nativecode: vec![abi.into()],
            file_name: Some(name.into()),
            file_sha256: Some(sha256.clone()),
            file_size: Some(2000),
        };
        let mut versions = vec![
            version("0.40.0", "x86_64", "/opentubex-0.40.0-android-x86_64.apk"),
            version(
                "0.40.0",
                "arm64-v8a",
                "/opentubex-0.40.0-android-arm64-v8a.apk",
            ),
            version(
                "0.40.0-nightly-4500",
                "arm64-v8a",
                "/opentubex-0.40.0-nightly-4500-android-arm64-v8a.apk",
            ),
        ];
        let nightly_install =
            installation("org.opentubex.app.nightly", &["arm64-v8a", "armeabi-v7a"]);
        assert_eq!(
            find_promoted_apk(&versions, &nightly_install, "0.40.0"),
            Some(UpdateApk {
                url: "https://fdroid.opentubex.org/repo/opentubex-0.40.0-android-arm64-v8a.apk"
                    .into(),
                digest: format!("sha256:{sha256}"),
                size: 2000,
            })
        );
        assert_eq!(
            find_promoted_apk(&versions, &nightly_install, "0.41.0"),
            None
        );
        assert_eq!(
            find_promoted_apk(
                &versions,
                &installation("org.opentubex.app.nightly", &["armeabi-v7a"]),
                "0.40.0"
            ),
            None
        );
        // An unknown package has no index entries.
        assert_eq!(
            find_promoted_apk(
                &[],
                &installation("org.opentubex.app.nightly.lite", &["arm64-v8a"]),
                "0.40.0"
            ),
            None
        );

        // File names stay inside the repository
        versions[1].file_name = Some("/../evil.apk".into());
        assert_eq!(
            find_promoted_apk(&versions, &nightly_install, "0.40.0"),
            None
        );
    }

    #[test]
    fn update_route_and_installed_version_follow_the_package() {
        let mut with_updater = installation("org.opentubex.app", &["arm64-v8a"]);
        with_updater.updater = Some(Updater {
            package_name: "org.fdroid.fdroid".into(),
            label: "F-Droid".into(),
        });
        assert!(matches!(
            find_android_update(&stable(), Some(&with_updater)),
            Some(AndroidUpdate::Updater(_))
        ));
        assert_eq!(
            find_android_update(
                &stable(),
                Some(&installation("org.opentubex.app.nightly", &["arm64-v8a"]))
            ),
            Some(AndroidUpdate::Promoted {
                promoted_version: "0.40.0".into()
            })
        );
        assert_eq!(find_android_update(&stable(), None), None);
        assert_eq!(
            installed_release_version("0.40.0", Some("org.opentubex.app.nightly.lite")),
            "0.40.0-nightly-0"
        );
        assert_eq!(
            installed_release_version("0.40.0", Some("org.opentubex.app")),
            "0.40.0"
        );
        assert_eq!(
            installed_release_version("0.40.0-beta", None),
            "0.40.0-beta"
        );
    }
}
