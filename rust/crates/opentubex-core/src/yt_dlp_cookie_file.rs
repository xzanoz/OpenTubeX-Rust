//! Port of `src/main/ytDlpCookieFile.js`.
//!
//! Caller boundary: all filesystem work (reading the shared cookie file,
//! `mkdtemp`, writing the private copy with mode 0o600, atomic replace via
//! temp file + rename, cleanup, `console.warn`) stays with the caller. This
//! module owns the pure decisions: which argument gets the private copy
//! ([`checkout_plan`]) and how a finished process's cookies merge back
//! ([`merge_yt_dlp_cookies`]). The caller feeds file contents in as strings
//! and writes back whatever the merge returns; a failed write keeps the
//! previous file, as in the JS `replaceFile`.

pub const COOKIE_FILE_HEADER: &str = "# Netscape HTTP Cookie File";

#[derive(Clone, Debug, PartialEq)]
struct Cookie {
    line: String,
    state: String,
}

/// Reads the cookies of a Netscape cookie file, keyed like yt-dlp's cookie
/// jar. Insertion order is kept, like the JS `Map`.
fn parse_cookies(text: &str) -> Vec<(String, Cookie)> {
    let mut cookies: Vec<(String, Cookie)> = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.starts_with('#') && !line.starts_with("#HttpOnly_") {
            continue;
        }
        let fields: Vec<&str> = line
            .strip_prefix("#HttpOnly_")
            .unwrap_or(line)
            .split('\t')
            .collect();
        if fields.len() != 7 {
            continue;
        }
        let (domain, path, secure, expires, name, value) = (
            fields[0], fields[2], fields[3], fields[4], fields[5], fields[6],
        );
        // yt-dlp drops the HttpOnly prefix and stores session cookies as
        // expiring at 0 when it saves, so only compare what it keeps.
        let expires = expires
            .trim()
            .parse::<f64>()
            .map(|number| number.trunc())
            .unwrap_or(0.0);
        let expires = if expires == 0.0 || !expires.is_finite() {
            0
        } else {
            expires as i64
        };
        let key = format!("{domain}\t{path}\t{name}");
        let cookie = Cookie {
            line: line.to_string(),
            state: format!("{secure}\t{expires}\t{value}"),
        };
        match cookies.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, existing)) => *existing = cookie,
            None => cookies.push((key, cookie)),
        }
    }
    cookies
}

fn cookie_state<'a>(cookies: &'a [(String, Cookie)], key: &str) -> Option<&'a str> {
    cookies
        .iter()
        .find(|(existing, _)| existing == key)
        .map(|(_, cookie)| cookie.state.as_str())
}

/// Applies the cookies one yt-dlp process added or changed to the current
/// file, keeping those other processes changed in the meantime.
/// `base` is the file the process started with, `result` the file it saved,
/// `current` the shared file now. Returns the merged file, or `None` when
/// nothing changed.
pub fn merge_yt_dlp_cookies(base: &str, result: &str, current: &str) -> Option<String> {
    // yt-dlp writes the header first and ends every cookie with a newline,
    // so this rejects a save stopped inside a row. One stopped between rows
    // looks like a complete save without the remaining cookies, so no merge
    // removes cookies.
    if !result.starts_with(COOKIE_FILE_HEADER) || !result.ends_with('\n') {
        return None;
    }
    let before = parse_cookies(base);
    let mut merged = parse_cookies(current);
    let mut changed = false;
    for (key, cookie) in parse_cookies(result) {
        if cookie_state(&before, &key) == Some(cookie.state.as_str())
            || cookie_state(&merged, &key) == Some(cookie.state.as_str())
        {
            continue;
        }
        match merged.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, existing)) => *existing = cookie,
            None => merged.push((key, cookie)),
        }
        changed = true;
    }
    if !changed {
        return None;
    }
    let mut output = format!("{COOKIE_FILE_HEADER}\n");
    for (_, cookie) in &merged {
        output.push_str(&cookie.line);
        output.push('\n');
    }
    Some(output)
}

/// What the caller should do with a yt-dlp argument list.
#[derive(Clone, Debug, PartialEq)]
pub enum CheckoutPlan {
    /// No `--cookies` file (or it could not be read/copied): run as-is.
    /// yt-dlp reports a missing file itself.
    Share { args: Vec<String> },
    /// Copy `base` (the shared file's current contents) to a private file
    /// and run with `args`, where the `--cookies` value is the placeholder
    /// the caller replaces with the copy's path. On release, merge the
    /// copy back with [`merge_yt_dlp_cookies`] against `base`.
    Copy {
        args: Vec<String>,
        shared: String,
        base: String,
    },
}

/// Placeholder for the private copy path in [`CheckoutPlan::Copy`] args.
pub const COPY_PATH_PLACEHOLDER: &str = "{opentubex-cookie-copy}";

/// Decides the checkout for `args`. `read_shared` returns the shared cookie
/// file's contents, or `None` when it cannot be read; it is only called
/// when a `--cookies` value is present. If the caller then fails to create
/// the private copy, it falls back to the original args, as in the JS.
pub fn checkout_plan(
    args: &[String],
    read_shared: &mut dyn FnMut(&str) -> Option<String>,
) -> CheckoutPlan {
    let Some(index) = args.iter().rposition(|arg| arg == "--cookies") else {
        return CheckoutPlan::Share {
            args: args.to_vec(),
        };
    };
    let Some(shared) = args.get(index + 1) else {
        return CheckoutPlan::Share {
            args: args.to_vec(),
        };
    };
    let Some(base) = read_shared(shared) else {
        return CheckoutPlan::Share {
            args: args.to_vec(),
        };
    };
    let mut copy_args = args.to_vec();
    copy_args[index + 1] = COPY_PATH_PLACEHOLDER.to_string();
    CheckoutPlan::Copy {
        args: copy_args,
        shared: shared.clone(),
        base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "# Netscape HTTP Cookie File\n";

    fn cookie(name: &str, value: &str, expires: &str) -> String {
        format!(".youtube.com\tTRUE\t/\tTRUE\t{expires}\t{name}\t{value}\n")
    }

    /// Saves a cookie file the way yt-dlp does when it exits.
    fn save(cookies: &[String]) -> String {
        format!(
            "{HEADER}# This file is generated by yt-dlp.  Do not edit.\n\n{}",
            cookies.concat()
        )
    }

    // Mirrors tests/unit/yt-dlp-cookie-file.test.mjs (merge half; the file
    // writing half stays with the caller).
    #[test]
    fn concurrent_processes_keep_the_cookies_each_of_them_rotated() {
        // A session cookie and an HttpOnly one, which yt-dlp saves without
        // their markers.
        let shared = format!(
            "{HEADER}{}{}{}",
            cookie("SID", "session", ""),
            "#HttpOnly_".to_string() + &cookie("SIDTS", "first", "4102444800"),
            cookie("PREF", "old", "4102444800")
        );

        // The first process rotates the session token, and the second, which
        // started with the old token and exits later, only changes a
        // preference.
        let first_result = save(&[
            cookie("SID", "session", "0"),
            cookie("SIDTS", "second", "4102444800"),
            cookie("PREF", "old", "4102444800"),
        ]);
        let second_result = save(&[
            cookie("SID", "session", "0"),
            cookie("SIDTS", "first", "4102444800"),
            cookie("PREF", "new", "4102444800"),
            cookie("VISITOR", "added", "4102444800"),
        ]);

        let after_first =
            merge_yt_dlp_cookies(&shared, &first_result, &shared).expect("first release merges");
        let merged = merge_yt_dlp_cookies(&shared, &second_result, &after_first)
            .expect("second release merges");

        assert!(merged.contains("\tSIDTS\tsecond\n"), "{merged}");
        assert!(merged.contains("\tPREF\tnew\n"), "{merged}");
        assert!(merged.contains("\tVISITOR\tadded\n"), "{merged}");
        assert!(merged.contains("\tSID\tsession\n"), "{merged}");

        // A process stopped while saving leaves a partial file, which must
        // not remove cookies, even when it stopped after a complete row.
        let stopped = format!("{HEADER}{}", cookie("SID", "session", "4102444800"));
        let stopped = &stopped[..stopped.len() - 4];
        assert_eq!(merge_yt_dlp_cookies(&merged, stopped, &merged), None);
        let cut_at_row = save(&[cookie("SID", "session", "0")]);
        assert_eq!(merge_yt_dlp_cookies(&merged, &cut_at_row, &merged), None);
    }

    #[test]
    fn unchanged_or_headerless_saves_merge_nothing() {
        let shared = format!("{HEADER}{}", cookie("SID", "session", "4102444800"));
        let same = save(&[cookie("SID", "session", "4102444800")]);
        assert_eq!(merge_yt_dlp_cookies(&shared, &same, &shared), None);
        assert_eq!(
            merge_yt_dlp_cookies(&shared, &cookie("SID", "other", "4102444800"), &shared),
            None
        );
    }

    #[test]
    fn checkout_only_copies_when_a_readable_cookies_file_is_named() {
        let args: Vec<String> = ["--cookies", "/tmp/shared.txt", "https://example.test"]
            .iter()
            .map(|arg| arg.to_string())
            .collect();
        let plan = checkout_plan(&args, &mut |path| {
            assert_eq!(path, "/tmp/shared.txt");
            Some("base".to_string())
        });
        assert_eq!(
            plan,
            CheckoutPlan::Copy {
                args: vec![
                    "--cookies".into(),
                    COPY_PATH_PLACEHOLDER.into(),
                    "https://example.test".into(),
                ],
                shared: "/tmp/shared.txt".into(),
                base: "base".into(),
            }
        );

        // Missing file: share as-is, yt-dlp reports it.
        assert_eq!(
            checkout_plan(&args, &mut |_| None),
            CheckoutPlan::Share { args: args.clone() }
        );
        // No --cookies value at all: the reader is never called.
        let plain: Vec<String> = vec!["https://example.test".into()];
        assert_eq!(
            checkout_plan(&plain, &mut |_| panic!("unexpected read")),
            CheckoutPlan::Share { args: plain }
        );
        let dangling: Vec<String> = vec!["--cookies".into()];
        assert_eq!(
            checkout_plan(&dangling, &mut |_| panic!("unexpected read")),
            CheckoutPlan::Share { args: dangling }
        );
    }
}
