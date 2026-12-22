//! Shaping the `clientInfo` a video load returns, ported from
//! `loadLocalVideoInfo` and `createVisionOsVideoInfo` in
//! `src/renderer/helpers/api/local.js`. Both build the same object
//! from a session client's fields, translating the client name
//! through youtubei.js's `Constants.CLIENT_NAME_IDS`.
//!
//! Caller boundary: the sessions and the `CLIENT_NAME_IDS` table
//! stay with the caller, which passes the client fields and the
//! table in. A name the table does not know reads as `undefined`
//! in the source and as `None` here. No JavaScript unit test
//! covers this shaping directly, so the tests follow the source.

/// The fields of a session `context.client` the shaping reads.
/// `client_version`, `os_name`, and `os_version` pass through
/// untouched, missing ones included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionClient<'a> {
    pub client_name: &'a str,
    pub client_version: Option<&'a str>,
    pub os_name: Option<&'a str>,
    pub os_version: Option<&'a str>,
}

/// The `clientInfo` object: the numeric client name id plus the
/// version and OS fields of whichever client supplied the streams.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClientInfo<'a> {
    pub client_name_id: Option<i64>,
    pub client_version: Option<&'a str>,
    pub os_name: Option<&'a str>,
    pub os_version: Option<&'a str>,
}

/// `Constants.CLIENT_NAME_IDS[clientName]` and the passthrough
/// fields. The visionOS-first result shapes its session client
/// exactly this way; the full load shapes the selected client
/// below.
pub fn client_info<'a>(
    client: SessionClient<'a>,
    client_name_ids: &[(&str, i64)],
) -> ClientInfo<'a> {
    ClientInfo {
        client_name_id: client_name_ids
            .iter()
            .find(|(name, _)| *name == client.client_name)
            .map(|(_, id)| *id),
        client_version: client.client_version,
        os_name: client.os_name,
        os_version: client.os_version,
    }
}

/// Which client the full load reports: the account's when its
/// streams play (`accountClient ?? context.client`), otherwise
/// the watch page session's. Only a missing account client falls
/// back; an account client with missing fields is still the one
/// reported.
pub fn selected_client<'a>(
    account_client: Option<SessionClient<'a>>,
    context_client: SessionClient<'a>,
) -> SessionClient<'a> {
    account_client.unwrap_or(context_client)
}

/// When the WEB_EMBEDDED bypass supplies playable streams, its
/// client replaces the selected one wholesale; a bypass that was
/// tried and not adopted changes nothing. Whether it adopts is
/// ported in `local_web_embedded_bypass`.
pub fn client_after_bypass<'a>(
    selected: SessionClient<'a>,
    embedded_client: SessionClient<'a>,
    bypass_adopted: bool,
) -> SessionClient<'a> {
    if bypass_adopted {
        embedded_client
    } else {
        selected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDS: &[(&str, i64)] = &[("WEB", 1), ("ANDROID", 3), ("VISIONOS", 101)];

    fn client(name: &'static str) -> SessionClient<'static> {
        SessionClient {
            client_name: name,
            client_version: Some("2.0"),
            os_name: Some("Windows"),
            os_version: Some("10.0"),
        }
    }

    #[test]
    fn the_name_becomes_its_id_and_the_rest_passes_through() {
        let info = client_info(client("WEB"), IDS);
        assert_eq!(info.client_name_id, Some(1));
        assert_eq!(info.client_version, Some("2.0"));
        assert_eq!(info.os_name, Some("Windows"));
        assert_eq!(info.os_version, Some("10.0"));
        assert_eq!(
            client_info(client("VISIONOS"), IDS).client_name_id,
            Some(101)
        );
    }

    #[test]
    fn an_unknown_name_reads_as_undefined() {
        assert_eq!(client_info(client("TVHTML5"), IDS).client_name_id, None);
        assert_eq!(client_info(client(""), IDS).client_name_id, None);
        // The lookup is exact: case and padding do not match.
        assert_eq!(client_info(client("web"), IDS).client_name_id, None);
        assert_eq!(client_info(client(" WEB"), IDS).client_name_id, None);
        assert_eq!(client_info(client("WEB"), &[]).client_name_id, None);
    }

    #[test]
    fn missing_fields_stay_missing() {
        let sparse = SessionClient {
            client_name: "ANDROID",
            ..SessionClient::default()
        };
        let info = client_info(sparse, IDS);
        assert_eq!(info.client_name_id, Some(3));
        assert_eq!(info.client_version, None);
        assert_eq!(info.os_name, None);
        assert_eq!(info.os_version, None);
    }

    #[test]
    fn the_account_client_wins_over_the_context_client() {
        let account = client("ANDROID");
        let context = client("WEB");
        assert_eq!(selected_client(Some(account), context), account);
        assert_eq!(selected_client(None, context), context);
        // Present but sparse still wins: `??` only skips nullish.
        let sparse_account = SessionClient {
            client_name: "ANDROID",
            ..SessionClient::default()
        };
        assert_eq!(
            selected_client(Some(sparse_account), context),
            sparse_account
        );
    }

    #[test]
    fn only_an_adopted_bypass_replaces_the_client() {
        let selected = client("WEB");
        let embedded = SessionClient {
            client_name: "WEB_EMBEDDED_PLAYER",
            client_version: Some("1.0"),
            os_name: None,
            os_version: None,
        };
        assert_eq!(client_after_bypass(selected, embedded, true), embedded);
        assert_eq!(client_after_bypass(selected, embedded, false), selected);
    }
}
