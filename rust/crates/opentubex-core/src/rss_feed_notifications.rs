//! RSS feed notifications, ported from
//! `src/renderer/helpers/rssFeedNotifications.js`.
//!
//! Caller boundary: the caller owns the store, the Web Lock, the
//! `localStorage` record of announced items, URL parsing, and actually
//! showing a notification (Electron history or the mobile delivery).
//! It passes the followed feeds, seen marks, and announcement keys in,
//! persists the stored list this module returns, and delivers the
//! announcements it keeps, in order, skipping none when one fails.

/// How many announced items are remembered across windows.
pub const ANNOUNCED_LIMIT: usize = 500;

/// The Web Lock that keeps two windows from announcing the same item.
pub const ANNOUNCE_LOCK_NAME: &str = "opentubex-rss-feed-notifications";

/// `rssFeedNotificationsShown`: whether the app shows notifications at
/// all, so that announcing is worth it.
pub fn rss_feed_notifications_shown(supports_notification_history: bool, mode: &str) -> bool {
    supports_notification_history && mode != "off"
}

/// One announcement: the key that identifies the item across windows,
/// and the item URL stored beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssAnnouncement {
    pub key: String,
    pub url: String,
}

/// The outcome of `takeUnannounced`: indices into the announcements
/// that no window announced yet, and the new stored list to persist,
/// or `None` when nothing fresh was taken and storage stays as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakenAnnouncements {
    pub fresh: Vec<usize>,
    pub stored: Option<Vec<RssAnnouncement>>,
}

/// `takeUnannounced`, inside the lock: takes the items no window
/// announced yet, and records them as announced. A feed can list an
/// item twice, so duplicates within the batch are taken once. A larger
/// batch stays whole, as another window may take the same one, so the
/// stored list is capped at the larger of the limit and the batch.
pub fn take_unannounced(
    announcements: &[RssAnnouncement],
    announced: &[RssAnnouncement],
) -> TakenAnnouncements {
    let mut known: Vec<&str> = announced.iter().map(|item| item.key.as_str()).collect();
    let mut fresh = Vec::new();
    for (index, announcement) in announcements.iter().enumerate() {
        if !known.contains(&announcement.key.as_str()) {
            known.push(&announcement.key);
            fresh.push(index);
        }
    }
    let stored = if fresh.is_empty() {
        None
    } else {
        let cap = ANNOUNCED_LIMIT.max(fresh.len());
        let mut stored: Vec<RssAnnouncement> = fresh
            .iter()
            .map(|index| announcements[*index].clone())
            .chain(announced.iter().cloned())
            .collect();
        stored.truncate(cap);
        Some(stored)
    };
    TakenAnnouncements { fresh, stored }
}

/// `isStillAnnounced`: whether the item is still to be announced, as
/// the user can turn off the feed's bell, or see the item, while the
/// refresh saves it. `followed` holds each followed feed's URL and
/// whether its notifications are on; `seen_mark` is the item's seen
/// mark, where only exactly `true` counts as seen.
pub fn is_still_announced(
    followed: &[(String, bool)],
    feed_url: &str,
    seen_mark: Option<bool>,
) -> bool {
    followed
        .iter()
        .any(|(url, notifications)| url == feed_url && *notifications)
        && seen_mark != Some(true)
}

/// The notification title: just the feed name, so narrow notifications
/// don't cut it off. Empty names fall through, as `||` does; the
/// caller supplies the feed URL's hostname for the last resort.
pub fn announcement_title<'a>(
    feed_title: Option<&'a str>,
    item_author: Option<&'a str>,
    feed_hostname: &'a str,
) -> &'a str {
    feed_title
        .filter(|title| !title.is_empty())
        .or_else(|| item_author.filter(|author| !author.is_empty()))
        .unwrap_or(feed_hostname)
}

/// The notification thumbnail, when the item has one and thumbnails
/// are allowed.
pub fn announcement_thumbnail(
    item_thumbnail: Option<&str>,
    thumbnails_allowed: bool,
) -> Option<&str> {
    item_thumbnail.filter(|thumbnail| !thumbnail.is_empty() && thumbnails_allowed)
}

/// Whether `announceRssFeedItems` does anything at all.
pub fn should_announce(announcements_len: usize, shown: bool) -> bool {
    announcements_len > 0 && shown
}

/// Where an announcement is delivered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnouncementDelivery {
    /// Electron's notification history, silenced in quiet time.
    ElectronHistory { silent: bool },
    /// The mobile local notification, rechecked against
    /// `rssFeedNotificationsShown` at delivery time.
    Mobile,
}

pub fn announcement_delivery(is_electron: bool, quiet_time: bool) -> AnnouncementDelivery {
    if is_electron {
        AnnouncementDelivery::ElectronHistory { silent: quiet_time }
    } else {
        AnnouncementDelivery::Mobile
    }
}

/// The announcements `announceRssFeedItems` reports as notified: the
/// taken ones that were still announced and whose delivery succeeded.
/// One failed notification must not skip the others, so failures drop
/// out without stopping the rest. `still_announced` and `delivered`
/// are aligned with `taken`.
pub fn notified_announcements(
    taken: &[usize],
    still_announced: &[bool],
    delivered: &[bool],
) -> Vec<usize> {
    taken
        .iter()
        .zip(still_announced)
        .zip(delivered)
        .filter(|((_, still), delivered)| **still && **delivered)
        .map(|((index, _), _)| *index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(key: &str) -> RssAnnouncement {
        RssAnnouncement {
            key: key.to_string(),
            url: format!("https://example.com/{key}"),
        }
    }

    #[test]
    fn shown_needs_support_and_mode() {
        assert!(rss_feed_notifications_shown(true, "all"));
        assert!(!rss_feed_notifications_shown(true, "off"));
        assert!(!rss_feed_notifications_shown(false, "all"));
        // Only the exact 'off' hides them.
        assert!(rss_feed_notifications_shown(true, "Off"));
        assert!(rss_feed_notifications_shown(true, ""));
    }

    #[test]
    fn take_unannounced_dedupes() {
        let announcements = vec![item("a"), item("b"), item("a"), item("c")];
        let announced = vec![item("c"), item("d")];
        let taken = take_unannounced(&announcements, &announced);
        assert_eq!(taken.fresh, vec![0, 1]);
        assert_eq!(
            taken.stored,
            Some(vec![item("a"), item("b"), item("c"), item("d")])
        );
    }

    #[test]
    fn take_unannounced_nothing_fresh_writes_nothing() {
        let taken = take_unannounced(&[item("a")], &[item("a")]);
        assert!(taken.fresh.is_empty());
        assert_eq!(taken.stored, None);
        let taken = take_unannounced(&[], &[item("a")]);
        assert!(taken.fresh.is_empty());
        assert_eq!(taken.stored, None);
    }

    #[test]
    fn stored_list_capped_but_batch_stays_whole() {
        let announced: Vec<_> = (0..600).map(|n| item(&format!("old{n}"))).collect();
        let taken = take_unannounced(&[item("new")], &announced);
        let stored = taken.stored.unwrap();
        assert_eq!(stored.len(), ANNOUNCED_LIMIT);
        assert_eq!(stored[0], item("new"));
        assert_eq!(stored[499], item("old498"));

        let announcements: Vec<_> = (0..600).map(|n| item(&format!("new{n}"))).collect();
        let taken = take_unannounced(&announcements, &announced);
        assert_eq!(taken.fresh.len(), 600);
        // The whole batch is kept, the old record is pushed out.
        let stored = taken.stored.unwrap();
        assert_eq!(stored.len(), 600);
        assert_eq!(stored[599], item("new599"));
    }

    #[test]
    fn still_announced_needs_bell_and_unseen() {
        let followed = vec![
            ("https://a.example/feed".to_string(), false),
            ("https://b.example/feed".to_string(), true),
        ];
        assert!(is_still_announced(
            &followed,
            "https://b.example/feed",
            None
        ));
        assert!(is_still_announced(
            &followed,
            "https://b.example/feed",
            Some(false)
        ));
        assert!(!is_still_announced(
            &followed,
            "https://b.example/feed",
            Some(true)
        ));
        assert!(!is_still_announced(
            &followed,
            "https://a.example/feed",
            None
        ));
        assert!(!is_still_announced(
            &followed,
            "https://gone.example/feed",
            None
        ));
        assert!(!is_still_announced(&[], "https://b.example/feed", None));
    }

    #[test]
    fn title_and_thumbnail_fallbacks() {
        assert_eq!(
            announcement_title(Some("Feed"), Some("Author"), "host.example"),
            "Feed"
        );
        assert_eq!(
            announcement_title(Some(""), Some("Author"), "host.example"),
            "Author"
        );
        assert_eq!(
            announcement_title(None, Some(""), "host.example"),
            "host.example"
        );
        assert_eq!(announcement_thumbnail(Some("t.png"), true), Some("t.png"));
        assert_eq!(announcement_thumbnail(Some("t.png"), false), None);
        assert_eq!(announcement_thumbnail(Some(""), true), None);
        assert_eq!(announcement_thumbnail(None, true), None);
    }

    #[test]
    fn announce_gate_and_delivery() {
        assert!(should_announce(1, true));
        assert!(!should_announce(0, true));
        assert!(!should_announce(1, false));
        assert_eq!(
            announcement_delivery(true, true),
            AnnouncementDelivery::ElectronHistory { silent: true }
        );
        assert_eq!(
            announcement_delivery(true, false),
            AnnouncementDelivery::ElectronHistory { silent: false }
        );
        assert_eq!(
            announcement_delivery(false, true),
            AnnouncementDelivery::Mobile
        );
    }

    #[test]
    fn notified_skips_stale_and_failed() {
        assert_eq!(
            notified_announcements(
                &[0, 1, 2, 3],
                &[true, false, true, true],
                &[true, true, false, true]
            ),
            vec![0, 3]
        );
        assert!(notified_announcements(&[], &[], &[]).is_empty());
    }
}
