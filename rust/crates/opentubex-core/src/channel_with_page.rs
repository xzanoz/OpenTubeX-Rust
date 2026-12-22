//! A channel loaded together with a tab page, ported from
//! `src/platforms/channelWithPage.js`.
//!
//! The caller owns the requests: `get_channel` stands in for the
//! platform's `getChannel(fetch, id, signal)` and `get_page` for
//! `getChannelPage(fetch, channel, tab, null, signal)`, while `early` is
//! the page already loading for IDs that the platform's pages take as
//! they are, so it does not wait for the channel. As in the JavaScript,
//! a dropped page's failure is swallowed by the caller (its
//! `page.catch(() => {})`), and a page failure never fails this call:
//! the page travels beside the channel for the caller to await. There
//! is no JavaScript unit test for this module; the tests below cover
//! the branches of the source.

/// Loads a channel with the first page of a tab, for platforms that load
/// them with separate requests. An unknown channel drops the page and
/// yields `None`; the channel request's own failure propagates.
pub fn load_channel_with_page<C, P, E>(
    get_channel: impl FnOnce() -> Result<Option<C>, E>,
    early: Option<P>,
    get_page: impl FnOnce(&C) -> P,
) -> Result<Option<(C, P)>, E> {
    let Some(channel) = get_channel()? else {
        // Unknown channels drop the page.
        return Ok(None);
    };
    let page = match early {
        Some(page) => page,
        None => get_page(&channel),
    };
    Ok(Some((channel, page)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn an_unknown_channel_drops_the_page() {
        let page_requested = Cell::new(false);
        let result = load_channel_with_page::<&str, &str, &str>(
            || Ok(None),
            Some("early page"),
            |_| {
                page_requested.set(true);
                "fetched page"
            },
        );
        assert_eq!(result, Ok(None));
        assert!(!page_requested.get());
    }

    #[test]
    fn an_early_page_is_used_without_a_second_request() {
        let page_requested = Cell::new(false);
        let result = load_channel_with_page::<&str, &str, &str>(
            || Ok(Some("channel")),
            Some("early page"),
            |_| {
                page_requested.set(true);
                "fetched page"
            },
        );
        assert_eq!(result, Ok(Some(("channel", "early page"))));
        assert!(!page_requested.get());
    }

    #[test]
    fn without_an_early_page_the_page_loads_for_the_channel() {
        let result = load_channel_with_page::<&str, String, &str>(
            || Ok(Some("channel")),
            None,
            |channel| format!("page of {channel}"),
        );
        assert_eq!(result, Ok(Some(("channel", "page of channel".to_owned()))));
    }

    #[test]
    fn a_channel_failure_propagates() {
        let result = load_channel_with_page::<&str, &str, &str>(
            || Err("request failed"),
            Some("early page"),
            |_| "fetched page",
        );
        assert_eq!(result, Err("request failed"));
    }
}
