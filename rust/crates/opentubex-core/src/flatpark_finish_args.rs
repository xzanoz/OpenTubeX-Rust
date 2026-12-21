//! FlatPark finish-args sync, ported from
//! `_scripts/linux/syncFlatpakFinishArgs.mjs`.
//!
//! Only the pure manifest transform lives here; reading and writing the
//! manifest files stays with the caller, as in the script's `main`.

struct FinishArgs {
    args: Vec<String>,
    start: usize,
    end: usize,
    lines: Vec<String>,
}

fn find_finish_args(manifest: &str, label: &str) -> Result<FinishArgs, String> {
    let lines: Vec<String> = manifest.split('\n').map(str::to_owned).collect();
    let start = lines
        .iter()
        .position(|line| {
            line.strip_prefix("finish-args:")
                .is_some_and(|rest| rest.chars().all(char::is_whitespace))
        })
        .ok_or_else(|| format!("{label} has no top-level finish-args block"))?;

    let mut end = start + 1;
    while end < lines.len() && lines[end].chars().next().is_none_or(char::is_whitespace) {
        end += 1;
    }

    let mut args = Vec::new();
    for line in &lines[start + 1..end] {
        // /^\s+-\s+(--\S.*?)\s*$/
        let entry = line
            .strip_prefix(|c: char| c.is_whitespace())
            .map(|rest| rest.trim_start())
            .and_then(|rest| rest.strip_prefix('-'))
            .filter(|rest| rest.starts_with(char::is_whitespace))
            .map(|rest| rest.trim())
            .filter(|rest| {
                rest.starts_with("--")
                    && !rest[2..].starts_with(char::is_whitespace)
                    && rest.len() > 2
            });
        if let Some(arg) = entry {
            args.push(arg.to_owned());
        } else if !line.trim().is_empty() && !line.trim_start().starts_with('#') {
            return Err(format!(
                "{label} has an unsupported finish-args entry: {}",
                line.trim()
            ));
        }
    }

    if args.is_empty() {
        return Err(format!("{label} has an empty finish-args block"));
    }

    Ok(FinishArgs {
        args,
        start,
        end,
        lines,
    })
}

/// Copy the official manifest's top-level `finish-args` into the FlatPark
/// manifest, replacing its whole block (comments included).
pub fn sync_flatpak_finish_args(
    official_manifest: &str,
    flatpark_manifest: &str,
) -> Result<String, String> {
    let official = find_finish_args(official_manifest, "Official Flatpak manifest")?;
    let mut flatpark = find_finish_args(flatpark_manifest, "FlatPark manifest")?;
    let finish_args: Vec<String> = official
        .args
        .iter()
        .map(|arg| format!("  - {arg}"))
        .collect();

    flatpark
        .lines
        .splice(flatpark.start + 1..flatpark.end, finish_args);
    Ok(flatpark.lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFFICIAL: &str = "app-id: org.opentubex.OpenTubeX\nfinish-args:\n  - --device=dri\n  - --own-name=org.mpris.MediaPlayer2.opentubex.*\n  - --unset-env=ELECTRON_RUN_AS_NODE\nmodules: []\n";

    #[test]
    fn copies_the_official_finish_args_into_the_flatpark_manifest() {
        let flatpark = "id: org.opentubex.OpenTubeX\nfinish-args:\n  # Permission for the currently published package.\n  - --own-name=org.mpris.MediaPlayer2.chromium.*\n  - --own-name=org.mpris.MediaPlayer2.opentubex\n  # This comment must not leave stale permission documentation behind.\nmodules: []\n";
        assert_eq!(
            sync_flatpak_finish_args(OFFICIAL, flatpark).unwrap(),
            "id: org.opentubex.OpenTubeX\nfinish-args:\n  - --device=dri\n  - --own-name=org.mpris.MediaPlayer2.opentubex.*\n  - --unset-env=ELECTRON_RUN_AS_NODE\nmodules: []\n"
        );
    }

    #[test]
    fn rejects_unsupported_official_finish_args_structures() {
        let error =
            sync_flatpak_finish_args("finish-args:\n  socket: wayland\nmodules: []\n", OFFICIAL)
                .unwrap_err();
        assert!(error.contains("unsupported finish-args entry"), "{error}");
    }

    #[test]
    fn rejects_missing_or_empty_blocks() {
        assert!(sync_flatpak_finish_args("modules: []\n", OFFICIAL)
            .unwrap_err()
            .contains("has no top-level finish-args block"));
        assert!(
            sync_flatpak_finish_args("finish-args:\nmodules: []\n", OFFICIAL)
                .unwrap_err()
                .contains("has an empty finish-args block")
        );
    }
}
