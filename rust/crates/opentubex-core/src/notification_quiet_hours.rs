//! Port of `src/renderer/helpers/notificationQuietHours.js`.
//!
//! Caller boundary: the store getters, `parseTimeOfDay` from
//! `digitalWellbeing.js`, and `isWithinQuietHours` from
//! `src/newUploadNotifications.js` stay with the caller, which passes
//! the parsed bedtime minutes and the within-hours check in. This
//! module is the composition between them, as in the original: quiet
//! hours exist only while bedtime silences notifications, and a
//! missing window reaches the check as JavaScript's `undefined`.
//! There is no direct JavaScript unit test for this module; the tests
//! below follow the branches of the source.

/// The quiet hours of the digital wellbeing settings, during which
/// notifications about new uploads and feed items make no sound, as
/// minutes since midnight. A bound is `None` when the stored bedtime
/// did not parse, which the within-hours check treats as no window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuietHours {
    pub start: Option<i64>,
    pub end: Option<i64>,
}

/// The quiet hours while bedtime silences notifications, or `None`.
/// The caller parses the stored bedtimes with `parseTimeOfDay` first;
/// they are only read when silencing is on, as in the original.
pub fn get_notification_quiet_hours(
    bedtime_silence_notifications: bool,
    bedtime_start_minutes: Option<i64>,
    bedtime_end_minutes: Option<i64>,
) -> Option<QuietHours> {
    if bedtime_silence_notifications {
        Some(QuietHours {
            start: bedtime_start_minutes,
            end: bedtime_end_minutes,
        })
    } else {
        None
    }
}

/// Whether notifications about new uploads and feed items make no
/// sound now. `is_within_quiet_hours` is the caller's check against
/// the current time; it receives `None` for no window, mirroring the
/// original's `getNotificationQuietHours() ?? undefined`.
pub fn is_notification_quiet_time(
    bedtime_silence_notifications: bool,
    bedtime_start_minutes: Option<i64>,
    bedtime_end_minutes: Option<i64>,
    is_within_quiet_hours: impl FnOnce(Option<QuietHours>) -> bool,
) -> bool {
    is_within_quiet_hours(get_notification_quiet_hours(
        bedtime_silence_notifications,
        bedtime_start_minutes,
        bedtime_end_minutes,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn quiet_hours_exist_only_while_bedtime_silences_notifications() {
        assert_eq!(
            get_notification_quiet_hours(true, Some(22 * 60), Some(7 * 60)),
            Some(QuietHours {
                start: Some(1320),
                end: Some(420)
            })
        );
        assert_eq!(
            get_notification_quiet_hours(false, Some(1320), Some(420)),
            None
        );
        assert_eq!(get_notification_quiet_hours(false, None, None), None);
    }

    #[test]
    fn unparsed_bedtimes_stay_none_inside_the_window() {
        assert_eq!(
            get_notification_quiet_hours(true, None, Some(420)),
            Some(QuietHours {
                start: None,
                end: Some(420)
            })
        );
        assert_eq!(
            get_notification_quiet_hours(true, None, None),
            Some(QuietHours {
                start: None,
                end: None
            })
        );
    }

    #[test]
    fn quiet_time_forwards_the_window_or_none_to_the_check() {
        let seen = Cell::new(None);
        let quiet = is_notification_quiet_time(true, Some(1320), Some(420), |window| {
            seen.set(window);
            true
        });
        assert!(quiet);
        assert_eq!(
            seen.get(),
            Some(QuietHours {
                start: Some(1320),
                end: Some(420)
            })
        );

        let seen = Cell::new(Some(QuietHours {
            start: Some(0),
            end: Some(0),
        }));
        let quiet = is_notification_quiet_time(false, Some(1320), Some(420), |window| {
            seen.set(window);
            false
        });
        assert!(!quiet);
        assert_eq!(seen.get(), None);
    }
}
