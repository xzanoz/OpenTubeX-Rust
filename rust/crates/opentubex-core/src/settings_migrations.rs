//! Settings value migrations, ported from
//! `src/renderer/helpers/settings-migrations.js`.
//!
//! Caller boundary: reading, persisting, and retrying settings stay
//! with the caller; this only decides the migrated sync server URL.
//! The unit tests below mirror the `migrateSyncServerUrl` case of
//! `tests/unit/settings-migrations.test.mjs`.
//!
//! Without dependencies there is no WHATWG URL parser here. The check
//! below covers what the migration relies on: scheme and host
//! lowercasing, slashes or backslashes after the scheme, credentials,
//! default port removal, dot-segment paths, and empty search or hash.
//! It does not do IDNA or percent-decoding of the host, so an encoded
//! spelling of the old host is left untouched instead of migrated.

const OLD_SYNC_SERVER_HOST: &str = "sync.d3sox.me";
const NEW_SYNC_SERVER_URL: &str = "https://sync.opentubex.org";

/// Whether `rest`, the part after the authority, normalizes to the
/// root path with no search and no hash, as `url.pathname === '/' &&
/// !url.search && !url.hash` in the original. A bare `?` or `#` has
/// an empty search or hash and still counts.
fn is_root_without_search_or_hash(rest: &str) -> bool {
    let (path, tail) = match rest.find(['?', '#']) {
        Some(at) => rest.split_at(at),
        None => (rest, ""),
    };
    // `?` starts the search and `#` the hash; either is non-empty
    // only when something follows it before the next marker.
    let mut markers = tail.char_indices().filter(|(_, c)| *c == '?' || *c == '#');
    let mut previous = None;
    for (at, _) in &mut markers {
        if let Some(before) = previous {
            if at > before + 1 {
                return false;
            }
        }
        previous = Some(at);
    }
    if let Some(before) = previous {
        if tail.len() > before + 1 {
            return false;
        }
    }

    // Dot segments collapse, as in URL path normalization; empty
    // segments stay, so `//` is not the root path.
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    let mut segments: Vec<&str> = Vec::new();
    for (at, segment) in parts.iter().enumerate() {
        if at == 0 && segment.is_empty() && parts.len() > 1 {
            continue;
        }
        let last = at + 1 == parts.len();
        match segment.to_ascii_lowercase().as_str() {
            "." | "%2e" => {
                if last {
                    segments.push("");
                }
            }
            ".." | ".%2e" | "%2e." | "%2e%2e" => {
                segments.pop();
                if last {
                    segments.push("");
                }
            }
            _ => segments.push(segment),
        }
    }
    segments == [""]
}

/// Migrates the old public sync server URL to the new one. Every
/// other value, including a missing one (`None` for a non-string
/// setting), is returned unchanged.
pub fn migrate_sync_server_url(value: Option<&str>) -> Option<&str> {
    let value = value?;
    // The URL parser strips tabs and newlines and trims leading and
    // trailing spaces and control characters.
    let cleaned: String = value
        .trim_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let Some((scheme, after_scheme)) = cleaned.split_once(':') else {
        return Some(value);
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return Some(value);
    }
    let after_slashes = after_scheme.trim_start_matches(['/', '\\']);
    let authority_end = after_slashes
        .find(['/', '\\', '?', '#'])
        .unwrap_or(after_slashes.len());
    let (authority, rest) = after_slashes.split_at(authority_end);

    // Credentials keep the setting untouched, unless both are empty.
    let host_port = match authority.rsplit_once('@') {
        Some((credentials, host_port)) => {
            if !credentials.is_empty() && credentials != ":" {
                return Some(value);
            }
            host_port
        }
        None => authority,
    };
    let host = match host_port.rsplit_once(':') {
        Some((host, port)) => {
            // The default port is removed by the URL parser; any
            // other port makes the origin differ.
            if !port.is_empty() && port.parse::<u32>() != Ok(443) {
                return Some(value);
            }
            host
        }
        None => host_port,
    };
    if host.eq_ignore_ascii_case(OLD_SYNC_SERVER_HOST) && is_root_without_search_or_hash(rest) {
        Some(NEW_SYNC_SERVER_URL)
    } else {
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors "migrates only the old public sync server URL" in
    // tests/unit/settings-migrations.test.mjs.
    #[test]
    fn migrates_only_the_old_public_sync_server_url() {
        for value in [
            "https://sync.d3sox.me",
            "https://sync.d3sox.me/",
            "https://SYNC.D3SOX.ME:443/",
        ] {
            assert_eq!(
                migrate_sync_server_url(Some(value)),
                Some("https://sync.opentubex.org"),
                "{value}"
            );
        }
        for value in [
            "https://sync.opentubex.org",
            "https://sync.libretube.dev",
            "https://sync.d3sox.me/custom",
            "https://sync.d3sox.me:8443",
            "https://sync.d3sox.me.example.org",
            "https://sync.d3sox.me?custom=1",
            "https://user:password@sync.d3sox.me",
            "",
        ] {
            assert_eq!(migrate_sync_server_url(Some(value)), Some(value), "{value}");
        }
        assert_eq!(migrate_sync_server_url(None), None);
    }

    #[test]
    fn url_normalization_branches() {
        for value in [
            "https://sync.d3sox.me/.",
            "https://sync.d3sox.me/a/..",
            "https://sync.d3sox.me?",
            "https://sync.d3sox.me#",
            "https://@sync.d3sox.me",
            "https:\\\\sync.d3sox.me",
            " https://sync.d3sox.me ",
        ] {
            assert_eq!(
                migrate_sync_server_url(Some(value)),
                Some("https://sync.opentubex.org"),
                "{value}"
            );
        }
        for value in [
            "http://sync.d3sox.me",
            "https://sync.d3sox.me/#section",
            "https://sync.d3sox.me//",
            "not a url",
        ] {
            assert_eq!(migrate_sync_server_url(Some(value)), Some(value), "{value}");
        }
    }
}
