//! Port of `src/main/LiveReminderManager.js`, reduced to its state: the
//! datastore is the `records` list, timers are recorded deadlines fired
//! by [`LiveReminderManager::fire_timer`], and `notify`/`onChange` land in
//! `notifications`/`changes`. The serial queue collapses to plain calls.
//! The unit tests below mirror `tests/unit/live-reminder-manager.test.mjs`.

pub const MAX_TIMER_DELAY: i64 = 2_147_483_647;
// A stream that started while the app was closed is likely still live.
pub const MISSED_REMINDER_GRACE_MS: i64 = 60 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reminder {
    pub video_id: String,
    pub start_timestamp: i64,
    pub notification_title: String,
    pub notification_body: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    pub id: u64,
    pub delay: i64,
}

#[derive(Clone, Debug, Default)]
pub struct LiveReminderManager {
    /// The persisted datastore records (`_id` is the video ID).
    pub records: Vec<Reminder>,
    pub timers: Vec<(String, Timer)>,
    pub cleared_timers: Vec<u64>,
    pub notifications: Vec<Reminder>,
    pub changes: Vec<(String, bool)>,
    reminders: Vec<Reminder>,
    next_timer_id: u64,
}

impl LiveReminderManager {
    pub fn new(records: Vec<Reminder>) -> Self {
        Self {
            records,
            next_timer_id: 1,
            ..Self::default()
        }
    }

    pub fn initialize(&mut self, now: i64) {
        for reminder in self.records.clone() {
            if reminder.video_id.is_empty()
                || reminder.start_timestamp <= now - MISSED_REMINDER_GRACE_MS
            {
                self.records
                    .retain(|record| record.video_id != reminder.video_id);
            } else {
                self.set_reminder(reminder.clone());
                // A reminder that came due while the app was closed fires right away.
                self.arm_timer(&reminder, now);
            }
        }
    }

    pub fn get(&self, video_id: &str) -> Option<Reminder> {
        self.reminders
            .iter()
            .find(|r| r.video_id == video_id)
            .cloned()
    }

    pub fn list(&self) -> Vec<Reminder> {
        let mut reminders = self.reminders.clone();
        reminders.sort_by_key(|r| r.start_timestamp);
        reminders
    }

    pub fn schedule(&mut self, reminder: Reminder, now: i64) -> bool {
        if reminder.start_timestamp <= now {
            return false;
        }
        match self
            .records
            .iter_mut()
            .find(|r| r.video_id == reminder.video_id)
        {
            Some(record) => *record = reminder.clone(),
            None => self.records.push(reminder.clone()),
        }
        self.set_reminder(reminder.clone());
        self.arm_timer(&reminder, now);
        self.changes.push((reminder.video_id, true));
        true
    }

    pub fn cancel(&mut self, video_id: &str) -> bool {
        self.records.retain(|record| record.video_id != video_id);
        self.clear_timer(video_id);
        let before = self.reminders.len();
        self.reminders.retain(|r| r.video_id != video_id);
        let removed = self.reminders.len() != before;
        if removed {
            self.changes.push((video_id.to_string(), false));
        }
        removed
    }

    fn set_reminder(&mut self, reminder: Reminder) {
        match self
            .reminders
            .iter_mut()
            .find(|r| r.video_id == reminder.video_id)
        {
            Some(existing) => *existing = reminder,
            None => self.reminders.push(reminder),
        }
    }

    fn arm_timer(&mut self, reminder: &Reminder, now: i64) {
        self.clear_timer(&reminder.video_id);
        let delay = (reminder.start_timestamp - now).clamp(0, MAX_TIMER_DELAY);
        let timer = Timer {
            id: self.next_timer_id,
            delay,
        };
        self.next_timer_id += 1;
        self.timers.push((reminder.video_id.clone(), timer));
    }

    fn clear_timer(&mut self, video_id: &str) {
        if let Some(index) = self.timers.iter().position(|(id, _)| id == video_id) {
            let (_, timer) = self.timers.remove(index);
            self.cleared_timers.push(timer.id);
        }
    }

    /// The timer callback: re-arms while the start is still ahead (a
    /// chunked delay), otherwise fires.
    pub fn fire_timer(&mut self, timer_id: u64, now: i64) {
        let Some(index) = self
            .timers
            .iter()
            .position(|(_, timer)| timer.id == timer_id)
        else {
            return;
        };
        let (video_id, _) = self.timers.remove(index);
        match self.get(&video_id) {
            Some(reminder) if reminder.start_timestamp > now => self.arm_timer(&reminder, now),
            _ => self.fire(&video_id, now),
        }
    }

    fn fire(&mut self, video_id: &str, now: i64) {
        let Some(reminder) = self.get(video_id) else {
            return;
        };
        if reminder.start_timestamp > now {
            self.arm_timer(&reminder, now);
            return;
        }
        self.records.retain(|record| record.video_id != video_id);
        self.reminders.retain(|r| r.video_id != video_id);
        self.changes.push((video_id.to_string(), false));
        self.notifications.push(reminder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO_ID: &str = "abcdefghijk";

    fn reminder(start_timestamp: i64, video_id: &str) -> Reminder {
        Reminder {
            video_id: video_id.into(),
            start_timestamp,
            notification_title: "Scheduled video starting".into(),
            notification_body: "A video is starting now".into(),
        }
    }

    #[test]
    fn loads_future_reminders_notifies_recently_missed_and_removes_expired() {
        let now = 3 * 60 * 60 * 1000;
        let future = reminder(now + 4_000, VIDEO_ID);
        let missed = reminder(now - 10 * 60 * 1000, "missed12345");
        let expired = reminder(now - 2 * 60 * 60 * 1000, "expired1234");
        let mut manager = LiveReminderManager::new(vec![future.clone(), missed, expired]);

        manager.initialize(now);

        let mut record_ids: Vec<&str> = manager
            .records
            .iter()
            .map(|r| r.video_id.as_str())
            .collect();
        record_ids.sort_unstable();
        assert_eq!(record_ids, [VIDEO_ID, "missed12345"]);
        assert_eq!(
            manager
                .timers
                .iter()
                .map(|(_, timer)| timer.delay)
                .collect::<Vec<_>>(),
            [4_000, 0]
        );
        assert_eq!(manager.get(VIDEO_ID), Some(future));

        // A stream that started while the app was closed is announced right away.
        let missed_timer = manager.timers[1].1.id;
        manager.fire_timer(missed_timer, now);
        assert_eq!(
            manager
                .notifications
                .iter()
                .map(|r| r.video_id.as_str())
                .collect::<Vec<_>>(),
            ["missed12345"]
        );
        assert_eq!(
            manager
                .records
                .iter()
                .map(|r| r.video_id.as_str())
                .collect::<Vec<_>>(),
            [VIDEO_ID]
        );
    }

    #[test]
    fn rescheduling_replaces_the_timer_and_persisted_timestamp() {
        let mut manager = LiveReminderManager::new(vec![]);
        assert!(manager.schedule(reminder(5_000, VIDEO_ID), 1_000));
        assert!(manager.schedule(reminder(8_000, VIDEO_ID), 1_000));

        assert_eq!(manager.records[0].start_timestamp, 8_000);
        assert_eq!(manager.cleared_timers, [1]);
        assert_eq!(manager.timers[0].1.delay, 7_000);
        assert_eq!(
            manager.changes,
            [(VIDEO_ID.to_string(), true), (VIDEO_ID.to_string(), true)]
        );
    }

    #[test]
    fn fires_and_removes_a_reminder_at_its_scheduled_time() {
        let mut manager = LiveReminderManager::new(vec![]);
        let scheduled = reminder(5_000, VIDEO_ID);
        assert!(manager.schedule(scheduled.clone(), 1_000));

        let timer = manager.timers[0].1.id;
        manager.fire_timer(timer, 5_000);

        assert!(manager.records.is_empty());
        assert_eq!(manager.notifications, [scheduled]);
        assert_eq!(manager.changes.last(), Some(&(VIDEO_ID.to_string(), false)));
    }

    #[test]
    fn chunks_delays_beyond_the_platform_timer_limit() {
        let mut manager = LiveReminderManager::new(vec![]);
        assert!(manager.schedule(reminder(5_000_000_000, VIDEO_ID), 1_000));
        assert_eq!(manager.timers[0].1.delay, 2_147_483_647);
    }

    #[test]
    fn cancels_a_persisted_reminder_and_its_timer() {
        let mut manager = LiveReminderManager::new(vec![]);
        assert!(manager.schedule(reminder(5_000, VIDEO_ID), 1_000));
        assert!(manager.cancel(VIDEO_ID));

        assert!(manager.records.is_empty());
        assert_eq!(manager.cleared_timers, [1]);
        assert_eq!(manager.changes.last(), Some(&(VIDEO_ID.to_string(), false)));
    }
}
