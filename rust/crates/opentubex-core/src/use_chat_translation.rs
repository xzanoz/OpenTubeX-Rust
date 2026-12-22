//! Port of the pure state machine in
//! `src/renderer/composables/useChatTranslation.js`.
//!
//! Caller boundary: the store, language detection, the translation
//! service, timers, document visibility and toasts stay with the caller.
//! It supplies settings as booleans, runs the batches this module hands
//! out after the delays it returns, and reports each message's result
//! back. No JavaScript unit test covers this file, so the tests below
//! follow the source branches.

/// Chats drop old messages, so translations past this many are forgotten
/// too.
pub const MAX_TRANSLATIONS: usize = 500;
/// A busy chat sends more than the device translates, so automatic
/// translations take the newest messages and skip what scrolled by.
pub const MAX_QUEUED_MESSAGES: usize = 40;
/// How many of the newest messages a chat offers for automatic
/// translation.
pub const MAX_AUTOMATIC_CANDIDATES: usize = MAX_QUEUED_MESSAGES;
pub const AUTOMATIC_BATCH_SIZE: usize = 20;
pub const AUTOMATIC_BATCH_DELAY_MS: u64 = 500;
/// A hidden chat retries its batch after four batch delays.
pub const INACTIVE_BATCH_DELAY_MS: u64 = AUTOMATIC_BATCH_DELAY_MS * 4;

/// One message's translation state. `None` marks messages automatic
/// translation left as they are, such as ones in the app language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatTranslation {
    Loading,
    Shown(String),
    Hidden(String),
    None,
}

/// Automatic translation runs only while translations are enabled.
pub fn automatic_enabled(enabled: bool, auto_translate_setting: bool) -> bool {
    enabled && auto_translate_setting
}

/// The ignored languages setting, when it is not an array, reads as none.
/// The caller reports whether the stored value is an array.
pub fn ignored_languages(stored: Option<&[String]>) -> &[String] {
    stored.unwrap_or(&[])
}

/// What toggling a message does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleAction {
    /// Translations are off, or this message is already loading.
    Ignore,
    /// Show or hide the existing translation.
    Flip,
    /// Start translating; report the result with this generation.
    Start { generation: u64 },
}

/// What one translation request produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranslationResult {
    Text(String),
    /// Already in the target language (`null` in the source).
    AlreadyInLanguage,
    /// A download the user declined, or one automatic translations do
    /// not start; no message is shown.
    DownloadNotConfirmed,
    Failed,
}

/// What the caller reports after a manual toggle finishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleReport {
    Shown,
    AlreadyInLanguageToast,
    Silent,
    FailedToast,
    /// Disposed, or the settings changed meanwhile; nothing changes.
    Stale,
}

/// What running a scheduled batch does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchAction {
    /// Disposed or nothing queued; no new timer.
    Stop,
    /// The chat is hidden; retry after this delay.
    WaitInactive { delay_ms: u64 },
    /// Every queued message in the batch was translated meanwhile;
    /// schedule again for what remains.
    Reschedule,
    /// Translate these newest messages, reporting with this generation.
    Translate {
        generation: u64,
        batch: Vec<(String, String)>,
    },
}

/// What finishing a batch leaves behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchFinish {
    /// Some message failed for a reason worth a console warning.
    pub failed: bool,
    /// Schedule another batch for what is still queued.
    pub schedule: bool,
}

/// The translations, automatic queue and generation of one chat.
#[derive(Clone, Debug, Default)]
pub struct ChatTranslations {
    entries: Vec<(String, ChatTranslation)>,
    queue: Vec<(String, String)>,
    queued_ids: Vec<String>,
    timer_pending: bool,
    translating: bool,
    generation: u64,
    disposed: bool,
}

impl ChatTranslations {
    pub fn new() -> Self {
        ChatTranslations::default()
    }

    pub fn get(&self, id: &str) -> Option<&ChatTranslation> {
        self.entries
            .iter()
            .find(|(entry_id, _)| entry_id == id)
            .map(|(_, translation)| translation)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn queued_len(&self) -> usize {
        self.queue.len()
    }

    /// Sets a translation, forgetting the oldest once past the cap.
    /// Updating an existing message keeps its place, as a `Map` does.
    fn set_translation(&mut self, id: &str, translation: ChatTranslation) {
        match self.entries.iter_mut().find(|(entry_id, _)| entry_id == id) {
            Some((_, existing)) => *existing = translation,
            None => self.entries.push((id.to_string(), translation)),
        }
        if self.entries.len() > MAX_TRANSLATIONS {
            self.entries.remove(0);
        }
    }

    fn clear_queue(&mut self) {
        self.queue.clear();
        self.queued_ids.clear();
    }

    /// Translations into another language are of no use anymore, and
    /// turning translations off hides them and drops the ones still
    /// loading.
    pub fn reset(&mut self) {
        self.generation += 1;
        self.clear_queue();
        self.entries.clear();
    }

    /// Turning automatic translation off drops the queue only.
    pub fn automatic_turned_off(&mut self) {
        self.clear_queue();
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
        self.timer_pending = false;
        self.clear_queue();
    }

    /// Shows or hides a message's translation, or starts one.
    pub fn toggle(&mut self, enabled: bool, id: &str) -> ToggleAction {
        if !enabled {
            return ToggleAction::Ignore;
        }
        match self.get(id) {
            Some(ChatTranslation::Loading) => ToggleAction::Ignore,
            Some(ChatTranslation::Shown(text)) => {
                let text = text.clone();
                self.set_translation(id, ChatTranslation::Hidden(text));
                ToggleAction::Flip
            }
            Some(ChatTranslation::Hidden(text)) => {
                let text = text.clone();
                self.set_translation(id, ChatTranslation::Shown(text));
                ToggleAction::Flip
            }
            // `none` carries no text, so it translates like a fresh
            // message.
            Some(ChatTranslation::None) | None => {
                self.set_translation(id, ChatTranslation::Loading);
                ToggleAction::Start {
                    generation: self.generation,
                }
            }
        }
    }

    /// Applies a manual translation result.
    pub fn finish_toggle(
        &mut self,
        id: &str,
        generation: u64,
        result: TranslationResult,
    ) -> ToggleReport {
        if self.disposed || generation != self.generation {
            return ToggleReport::Stale;
        }
        match result {
            TranslationResult::Text(text) => {
                self.set_translation(id, ChatTranslation::Shown(text));
                ToggleReport::Shown
            }
            other => {
                self.entries.retain(|(entry_id, _)| entry_id != id);
                match other {
                    TranslationResult::AlreadyInLanguage => ToggleReport::AlreadyInLanguageToast,
                    TranslationResult::DownloadNotConfirmed => ToggleReport::Silent,
                    _ => ToggleReport::FailedToast,
                }
            }
        }
    }

    /// Queues a message for automatic translation, returning the batch
    /// delay to schedule when one is due. The queue keeps only the
    /// newest messages; skipped ones may queue again later.
    pub fn translate_automatically(
        &mut self,
        automatic: bool,
        id: &str,
        text: &str,
    ) -> Option<u64> {
        if !automatic
            || self.get(id).is_some()
            || self.queued_ids.iter().any(|queued| queued == id)
            || text.trim().is_empty()
        {
            return None;
        }
        self.queue.push((id.to_string(), text.to_string()));
        self.queued_ids.push(id.to_string());
        if self.queue.len() > MAX_QUEUED_MESSAGES {
            let skipped = self.queue.len() - MAX_QUEUED_MESSAGES;
            let dropped: Vec<String> = self
                .queue
                .drain(..skipped)
                .map(|(dropped_id, _)| dropped_id)
                .collect();
            self.queued_ids.retain(|queued| !dropped.contains(queued));
        }
        self.schedule_batch()
    }

    /// The delay to schedule a batch after, when none is pending,
    /// running, or disposed of.
    pub fn schedule_batch(&mut self) -> Option<u64> {
        if self.timer_pending || self.translating || self.disposed {
            return None;
        }
        self.timer_pending = true;
        Some(AUTOMATIC_BATCH_DELAY_MS)
    }

    /// Runs a scheduled batch: the newest messages first, as the oldest
    /// scroll by first. Messages translated meanwhile drop out.
    pub fn run_batch(&mut self, is_active: bool, document_hidden: bool) -> BatchAction {
        self.timer_pending = false;
        if self.disposed || self.queue.is_empty() {
            return BatchAction::Stop;
        }
        // A hidden chat translates its newest messages once it shows
        // again.
        if !is_active || document_hidden {
            self.timer_pending = true;
            return BatchAction::WaitInactive {
                delay_ms: INACTIVE_BATCH_DELAY_MS,
            };
        }
        let start = self.queue.len().saturating_sub(AUTOMATIC_BATCH_SIZE);
        let drained: Vec<(String, String)> = self.queue.drain(start..).collect();
        let batch: Vec<(String, String)> = drained
            .into_iter()
            .filter(|(id, _)| self.get(id).is_none())
            .collect();
        if batch.is_empty() {
            return BatchAction::Reschedule;
        }
        self.translating = true;
        BatchAction::Translate {
            generation: self.generation,
            batch,
        }
    }

    /// Whether a batch may still apply its results: not disposed, same
    /// generation, automatic translation still on, same service. The
    /// caller checks this before translating and again per request.
    pub fn batch_still_valid(
        &self,
        generation: u64,
        automatic: bool,
        service_changed: bool,
    ) -> bool {
        !self.disposed && generation == self.generation && automatic && !service_changed
    }

    /// Applies a batch's results by message ID. A message with no result
    /// (not offered for translation) is marked `none`; one the user
    /// translated by hand meanwhile is left alone; a declined download
    /// leaves no mark. The finally-block bookkeeping always runs.
    pub fn finish_batch(
        &mut self,
        generation: u64,
        batch_ids: &[String],
        results: &[(String, TranslationResult)],
    ) -> BatchFinish {
        let mut failed = false;
        if !self.disposed && generation == self.generation {
            for id in batch_ids {
                if self.get(id).is_some() {
                    continue;
                }
                let result = results
                    .iter()
                    .find(|(result_id, _)| result_id == id)
                    .map(|(_, result)| result);
                match result {
                    Some(TranslationResult::Text(text)) => {
                        self.set_translation(id, ChatTranslation::Shown(text.clone()));
                    }
                    Some(TranslationResult::DownloadNotConfirmed) => {}
                    Some(TranslationResult::Failed) => failed = true,
                    Some(TranslationResult::AlreadyInLanguage) | None => {
                        self.set_translation(id, ChatTranslation::None);
                    }
                }
            }
        }
        self.translating = false;
        // Messages that failed stay marked, so a failing service is not
        // asked again for each of them, until the marks themselves grow
        // past the translation cap.
        if generation == self.generation && self.queued_ids.len() > MAX_TRANSLATIONS {
            self.queued_ids.clear();
        }
        BatchFinish {
            failed,
            schedule: !self.queue.is_empty(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_needs_enabled() {
        assert!(automatic_enabled(true, true));
        assert!(!automatic_enabled(false, true));
        assert!(!automatic_enabled(true, false));
        let stored = vec!["es".to_string()];
        assert_eq!(ignored_languages(Some(&stored)), stored.as_slice());
        assert!(ignored_languages(None).is_empty());
    }

    #[test]
    fn toggle_flips_and_ignores_loading() {
        let mut chat = ChatTranslations::new();
        assert_eq!(chat.toggle(false, "1"), ToggleAction::Ignore);
        let ToggleAction::Start { generation } = chat.toggle(true, "1") else {
            panic!("expected start");
        };
        assert_eq!(chat.get("1"), Some(&ChatTranslation::Loading));
        assert_eq!(chat.toggle(true, "1"), ToggleAction::Ignore);
        assert_eq!(
            chat.finish_toggle("1", generation, TranslationResult::Text("hi".to_string())),
            ToggleReport::Shown
        );
        assert_eq!(chat.toggle(true, "1"), ToggleAction::Flip);
        assert_eq!(
            chat.get("1"),
            Some(&ChatTranslation::Hidden("hi".to_string()))
        );
        assert_eq!(chat.toggle(true, "1"), ToggleAction::Flip);
        assert_eq!(
            chat.get("1"),
            Some(&ChatTranslation::Shown("hi".to_string()))
        );
    }

    #[test]
    fn toggle_failures_clear_the_entry() {
        let mut chat = ChatTranslations::new();
        for (result, report) in [
            (
                TranslationResult::AlreadyInLanguage,
                ToggleReport::AlreadyInLanguageToast,
            ),
            (
                TranslationResult::DownloadNotConfirmed,
                ToggleReport::Silent,
            ),
            (TranslationResult::Failed, ToggleReport::FailedToast),
        ] {
            let ToggleAction::Start { generation } = chat.toggle(true, "1") else {
                panic!("expected start");
            };
            assert_eq!(chat.finish_toggle("1", generation, result), report);
            assert_eq!(chat.get("1"), None);
        }
    }

    #[test]
    fn stale_toggle_changes_nothing() {
        let mut chat = ChatTranslations::new();
        let ToggleAction::Start { generation } = chat.toggle(true, "1") else {
            panic!("expected start");
        };
        chat.reset();
        assert_eq!(
            chat.finish_toggle("1", generation, TranslationResult::Text("hi".to_string())),
            ToggleReport::Stale
        );
        assert!(chat.is_empty());
    }

    #[test]
    fn automatic_queue_keeps_the_newest() {
        let mut chat = ChatTranslations::new();
        assert_eq!(chat.translate_automatically(false, "0", "hola"), None);
        assert_eq!(chat.translate_automatically(true, "0", "  "), None);
        for index in 0..=MAX_QUEUED_MESSAGES {
            chat.translate_automatically(true, &index.to_string(), "hola");
        }
        assert_eq!(chat.queued_len(), MAX_QUEUED_MESSAGES);
        // The skipped oldest may queue again; a queued one may not.
        assert_eq!(chat.translate_automatically(true, "40", "hola"), None);
        chat.translate_automatically(true, "0", "hola");
        assert_eq!(chat.queued_len(), MAX_QUEUED_MESSAGES);
    }

    #[test]
    fn batch_takes_newest_and_waits_when_hidden() {
        let mut chat = ChatTranslations::new();
        for index in 0..25 {
            chat.translate_automatically(true, &index.to_string(), "hola");
        }
        assert_eq!(
            chat.run_batch(false, false),
            BatchAction::WaitInactive {
                delay_ms: INACTIVE_BATCH_DELAY_MS
            }
        );
        assert_eq!(chat.queued_len(), 25);
        let BatchAction::Translate { batch, .. } = chat.run_batch(true, false) else {
            panic!("expected batch");
        };
        assert_eq!(batch.len(), AUTOMATIC_BATCH_SIZE);
        assert_eq!(batch[0].0, "5");
        assert_eq!(batch[19].0, "24");
        assert_eq!(chat.queued_len(), 5);
        // While translating, no new batch schedules.
        assert_eq!(chat.schedule_batch(), None);
    }

    #[test]
    fn batch_results_mark_none_and_skip_manual() {
        let mut chat = ChatTranslations::new();
        for id in ["1", "2", "3", "4"] {
            chat.translate_automatically(true, id, "hola");
        }
        let BatchAction::Translate { generation, batch } = chat.run_batch(true, false) else {
            panic!("expected batch");
        };
        // The user translated 2 by hand meanwhile.
        chat.toggle(true, "2");
        let ids: Vec<String> = batch.iter().map(|(id, _)| id.clone()).collect();
        let results = vec![
            (
                "1".to_string(),
                TranslationResult::Text("hello".to_string()),
            ),
            ("2".to_string(), TranslationResult::Text("auto".to_string())),
            ("3".to_string(), TranslationResult::Failed),
            // 4 was not offered: no result.
        ];
        let finish = chat.finish_batch(generation, &ids, &results);
        assert!(finish.failed);
        assert!(!finish.schedule);
        assert_eq!(
            chat.get("1"),
            Some(&ChatTranslation::Shown("hello".to_string()))
        );
        assert_eq!(chat.get("2"), Some(&ChatTranslation::Loading));
        assert_eq!(chat.get("3"), None);
        assert_eq!(chat.get("4"), Some(&ChatTranslation::None));
        // A `none` message still translates when toggled by hand.
        assert!(matches!(chat.toggle(true, "4"), ToggleAction::Start { .. }));
    }

    #[test]
    fn declined_download_leaves_no_mark() {
        let mut chat = ChatTranslations::new();
        chat.translate_automatically(true, "1", "hola");
        let BatchAction::Translate { generation, .. } = chat.run_batch(true, false) else {
            panic!("expected batch");
        };
        let finish = chat.finish_batch(
            generation,
            &["1".to_string()],
            &[("1".to_string(), TranslationResult::DownloadNotConfirmed)],
        );
        assert!(!finish.failed);
        assert_eq!(chat.get("1"), None);
    }

    #[test]
    fn reset_and_dispose_drop_work() {
        let mut chat = ChatTranslations::new();
        chat.translate_automatically(true, "1", "hola");
        chat.automatic_turned_off();
        assert_eq!(chat.queued_len(), 0);
        chat.translate_automatically(true, "1", "hola");
        chat.reset();
        assert_eq!(chat.queued_len(), 0);
        assert_eq!(chat.run_batch(true, false), BatchAction::Stop);
        chat.translate_automatically(true, "2", "hola");
        chat.dispose();
        assert_eq!(chat.run_batch(true, false), BatchAction::Stop);
        assert_eq!(chat.schedule_batch(), None);
    }

    #[test]
    fn batch_validity_checks() {
        let chat = ChatTranslations::new();
        assert!(chat.batch_still_valid(0, true, false));
        assert!(!chat.batch_still_valid(1, true, false));
        assert!(!chat.batch_still_valid(0, false, false));
        assert!(!chat.batch_still_valid(0, true, true));
    }

    #[test]
    fn translations_evict_the_oldest() {
        let mut chat = ChatTranslations::new();
        for index in 0..=MAX_TRANSLATIONS {
            let id = index.to_string();
            let ToggleAction::Start { generation } = chat.toggle(true, &id) else {
                panic!("expected start");
            };
            chat.finish_toggle(&id, generation, TranslationResult::Text("x".to_string()));
        }
        assert_eq!(chat.len(), MAX_TRANSLATIONS);
        assert_eq!(chat.get("0"), None);
        assert!(chat.get(&MAX_TRANSLATIONS.to_string()).is_some());
    }
}
