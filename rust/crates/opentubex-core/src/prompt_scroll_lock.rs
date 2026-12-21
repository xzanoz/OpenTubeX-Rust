//! Port of `src/renderer/components/FtPrompt/scrollLock.js`.
//! Tests mirror `tests/unit/prompt-scroll-lock.test.mjs`.
//! The struct stands in for the document element: the caller applies
//! [`PromptScrollLock::overflow`] and the `appScrollLocked` class
//! ([`PromptScrollLock::is_locked`]) to it.

/// Reference-counted body scroll lock for overlapping prompts: the first
/// lock saves the original overflow, and only the final unlock restores
/// it. The root viewport is locked rather than turning the body into an
/// overflow container, which would make its sticky app chrome scroll out
/// of view; its scrollbar takes up no space, so hiding it shifts nothing.
pub struct PromptScrollLock {
    count: usize,
    original_overflow: String,
    overflow: String,
}

impl PromptScrollLock {
    pub fn new(overflow: &str) -> Self {
        Self {
            count: 0,
            original_overflow: String::new(),
            overflow: overflow.to_string(),
        }
    }

    pub fn overflow(&self) -> &str {
        &self.overflow
    }

    /// Whether the `appScrollLocked` class is present.
    pub fn is_locked(&self) -> bool {
        self.count > 0
    }

    pub fn lock(&mut self) {
        if self.count == 0 {
            self.original_overflow = self.overflow.clone();
            self.overflow = "hidden".to_string();
        }
        self.count += 1;
    }

    pub fn unlock(&mut self) {
        if self.count == 0 {
            return;
        }
        self.count -= 1;
        if self.count == 0 {
            self.overflow = self.original_overflow.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_prompts_restore_document_styles_after_the_final_unlock() {
        let mut lock = PromptScrollLock::new("auto");
        lock.lock();
        lock.lock();
        lock.unlock();

        assert_eq!(lock.overflow(), "hidden");
        assert!(lock.is_locked());

        lock.unlock();

        assert_eq!(lock.overflow(), "auto");
        assert!(!lock.is_locked());

        // Extra unlocks are no-ops, as in the test's cleanup.
        lock.unlock();
        lock.unlock();
        assert_eq!(lock.overflow(), "auto");
    }
}
