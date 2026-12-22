//! Port of the pure page-chain logic in
//! `src/renderer/components/CommentSection/accountCommentRatings.js`:
//! following the app's loaded comment/reply pages with the account-ratings
//! client's own pages, one ratings page per loaded page, applied by comment
//! ID.
//!
//! Caller boundary: Vue scope disposal, the store setting/account getters,
//! `startAccountRatingsRead`, building the first continuation
//! (`createVideoCommentsContinuation`), the network read
//! (`getYouTubeCommentRatings`), and applying ratings all stay with the
//! caller. The caller asks [`RatingsState::should_start`] before starting a
//! read (the source only calls `startAccountRatingsRead` when the current
//! state is missing or stale), hands the started read's first continuation
//! in, executes each [`Fetch`] the state machine yields, and reports the
//! page or the failure back with the fetch's generation. A generation that
//! no longer matches is a read the source would have dropped because its
//! state was replaced meanwhile.
//!
//! No JS unit test covers this module (it is only stubbed in
//! `tests/unit/comment-pagination-requests.test.mjs`), so the tests below
//! follow the source branches directly.

/// One chain of ratings pages: the comments, or one comment's replies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageChain {
    /// The next page; `None` before the first reply page is known or after
    /// the last page.
    pub continuation: Option<String>,
    /// Pages the app has loaded, which the reads follow.
    pub wanted: usize,
    /// Pages already read.
    pub read: usize,
}

impl PageChain {
    fn has_page_to_read(&self) -> bool {
        self.read < self.wanted && self.continuation.is_some()
    }
}

/// Which chain a fetch belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Comments,
    Replies(String),
}

/// A page the caller should read now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetch {
    pub generation: u64,
    pub target: Target,
    pub continuation: String,
}

/// What the read loop should do next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Nothing to read (no state, already reading, or every chain caught
    /// up / exhausted). The caller ends the loop; if a loop was running it
    /// reports [`RatingsState::finish_reading`].
    Idle,
    Fetch(Fetch),
    /// Reading was turned off or the channel switched meanwhile: the state
    /// has been dropped and nothing more goes out.
    StoppedStale,
}

#[derive(Clone, Debug, Default)]
pub struct RatingsState {
    pages_loaded: usize,
    generation: u64,
    active: bool,
    reading: bool,
    comments: PageChain,
    /// Reply chains in first-seen order, as the source's `Map` keeps them.
    replies: Vec<(String, PageChain)>,
}

impl RatingsState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn pages_loaded(&self) -> usize {
        self.pages_loaded
    }

    /// Whether `ensureState` would start a new read: only when there is no
    /// state or it is no longer current, and only once a page has loaded
    /// (`pagesLoaded > 0`). `is_current` is the source's setting-plus-same-
    /// channel check, evaluated by the caller against the live store.
    pub fn should_start(&self, is_current: bool) -> bool {
        !(self.active && is_current) && self.pages_loaded > 0
    }

    /// `ensureState`: keeps a current state, otherwise replaces it with a
    /// freshly started read whose comment chain wants every loaded page.
    /// `start` is the first comments continuation when the caller started a
    /// read, `None` when starting was refused (setting off / no account).
    /// Returns whether reading is allowed.
    /// Returns whether reading is allowed and whether the state was just
    /// replaced; a fresh state's account is current by construction, so
    /// its first fetch does not re-check the old state's currency.
    fn ensure_state(&mut self, is_current: bool, start: Option<String>) -> (bool, bool) {
        if self.active && is_current {
            return (true, false);
        }
        self.generation += 1;
        self.reading = false;
        self.replies.clear();
        match start {
            Some(continuation) => {
                self.active = true;
                self.comments = PageChain {
                    continuation: Some(continuation),
                    wanted: self.pages_loaded,
                    read: 0,
                };
                (true, true)
            }
            None => {
                self.active = false;
                self.comments = PageChain::default();
                (false, true)
            }
        }
    }

    /// A page of the video's comments loaded. `more` says it continued the
    /// loaded ones rather than starting anew (which drops the state first).
    /// Returns the first fetch to run, if any.
    pub fn page_loaded(&mut self, more: bool, is_current: bool, start: Option<String>) -> Next {
        self.pages_loaded = if more { self.pages_loaded + 1 } else { 1 };
        if !more {
            self.active = false;
            self.reading = false;
        }
        let (allowed, fresh) = self.ensure_state(is_current, start);
        if !allowed {
            return Next::Idle;
        }
        self.comments.wanted = self.pages_loaded;
        self.next(is_current || fresh)
    }

    /// A page of a comment's replies loaded.
    pub fn replies_loaded(
        &mut self,
        comment_id: &str,
        is_current: bool,
        start: Option<String>,
    ) -> Next {
        let (allowed, fresh) = self.ensure_state(is_current, start);
        if !allowed {
            return Next::Idle;
        }
        match self.replies.iter_mut().find(|(id, _)| id == comment_id) {
            Some((_, chain)) => chain.wanted += 1,
            None => self.replies.push((
                comment_id.to_string(),
                PageChain {
                    continuation: None,
                    wanted: 1,
                    read: 0,
                },
            )),
        }
        self.next(is_current || fresh)
    }

    /// The read loop's next step: the comments chain first, then the first
    /// reply chain with a page to read. Re-checks currency before every
    /// fetch, exactly as the source does inside its loop, so the caller
    /// passes a fresh `is_current` each time. While a fetch is outstanding
    /// (`reading`), further calls are idle: pages loaded meanwhile only
    /// raise `wanted`, and the running loop picks them up.
    pub fn next(&mut self, is_current: bool) -> Next {
        if !self.active || self.reading {
            return Next::Idle;
        }
        let target = if self.comments.has_page_to_read() {
            Some(Target::Comments)
        } else {
            self.replies
                .iter()
                .find(|(_, chain)| chain.has_page_to_read())
                .map(|(id, _)| Target::Replies(id.clone()))
        };
        let Some(target) = target else {
            return Next::Idle;
        };
        if !is_current {
            self.active = false;
            return Next::StoppedStale;
        }
        let continuation = match &target {
            Target::Comments => self.comments.continuation.clone(),
            Target::Replies(id) => self
                .replies
                .iter()
                .find(|(reply_id, _)| reply_id == id)
                .and_then(|(_, chain)| chain.continuation.clone()),
        };
        self.reading = true;
        Next::Fetch(Fetch {
            generation: self.generation,
            target,
            continuation: continuation.expect("has_page_to_read checked it"),
        })
    }

    /// A fetched page arrived. The caller applies its ratings itself; this
    /// records the chain progress and the reply continuations the page
    /// revealed: a new reply chain starts unknown-wanted, and a chain the
    /// app already loaded replies for (read 0, continuation still unknown)
    /// adopts the revealed continuation, while a chain already being read
    /// keeps its own. Returns `false` when the fetch's state was replaced
    /// meanwhile and the page must be dropped.
    pub fn apply_page(
        &mut self,
        fetch: &Fetch,
        continuation: Option<String>,
        reply_continuations: Vec<(String, String)>,
    ) -> bool {
        if !self.active || fetch.generation != self.generation {
            return false;
        }
        self.reading = false;
        for (comment_id, reply_continuation) in reply_continuations {
            match self.replies.iter_mut().find(|(id, _)| *id == comment_id) {
                None => self.replies.push((
                    comment_id,
                    PageChain {
                        continuation: Some(reply_continuation),
                        wanted: 0,
                        read: 0,
                    },
                )),
                Some((_, chain)) if chain.read == 0 && chain.continuation.is_none() => {
                    chain.continuation = Some(reply_continuation);
                }
                Some(_) => {}
            }
        }
        let chain = match &fetch.target {
            Target::Comments => &mut self.comments,
            Target::Replies(id) => match self.replies.iter_mut().find(|(rid, _)| rid == id) {
                Some((_, chain)) => chain,
                None => return true,
            },
        };
        chain.continuation = continuation;
        chain.read += 1;
        true
    }

    /// A fetch failed: the source logs it and drops the state, so the
    /// comments show the ratings made locally instead. A later page load
    /// starts reading anew.
    pub fn fail(&mut self, generation: u64) {
        if self.active && generation == self.generation {
            self.active = false;
            self.reading = false;
        }
    }

    /// The read loop ended without a fetch outstanding (the source's
    /// `finally` clearing `reading` on its own state object).
    pub fn finish_reading(&mut self, generation: u64) {
        if generation == self.generation {
            self.reading = false;
        }
    }

    /// Scope disposal: the state goes, the loaded-page count stays.
    pub fn dispose(&mut self) {
        self.active = false;
        self.reading = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fetch(next: Next) -> Fetch {
        match next {
            Next::Fetch(fetch) => fetch,
            other => panic!("expected a fetch, got {other:?}"),
        }
    }

    #[test]
    fn first_page_starts_a_read_wanting_every_loaded_page() {
        let mut state = RatingsState::new();
        assert!(!state.should_start(true), "no page loaded yet");
        let first = fetch(state.page_loaded(false, true, Some("c1".into())));
        assert_eq!(first.target, Target::Comments);
        assert_eq!(first.continuation, "c1");
        // A second page while reading only raises `wanted`.
        assert_eq!(state.page_loaded(true, true, None), Next::Idle);
        assert!(state.apply_page(&first, Some("c2".into()), vec![]));
        let second = fetch(state.next(true));
        assert_eq!(second.continuation, "c2");
        assert!(state.apply_page(&second, None, vec![]));
        assert_eq!(state.next(true), Next::Idle, "last page reached");
    }

    #[test]
    fn refused_start_means_no_reading() {
        let mut state = RatingsState::new();
        assert_eq!(state.page_loaded(false, true, None), Next::Idle);
        assert!(!state.is_active());
        assert!(state.should_start(true), "a later page may retry");
    }

    #[test]
    fn starting_anew_drops_the_old_state_and_its_fetches() {
        let mut state = RatingsState::new();
        let old = fetch(state.page_loaded(false, true, Some("c1".into())));
        let new = fetch(state.page_loaded(false, true, Some("n1".into())));
        assert_ne!(old.generation, new.generation);
        assert!(!state.apply_page(&old, Some("c2".into()), vec![]));
        assert!(state.apply_page(&new, None, vec![]));
    }

    #[test]
    fn stale_state_is_replaced_or_stops_the_loop() {
        let mut state = RatingsState::new();
        let first = fetch(state.page_loaded(false, true, Some("c1".into())));
        assert_eq!(state.page_loaded(true, true, None), Next::Idle);
        assert!(state.apply_page(&first, Some("c2".into()), vec![]));
        // Turned off meanwhile: the loop stops and drops the state.
        assert_eq!(state.next(false), Next::StoppedStale);
        assert!(!state.is_active());
        // A page load with a stale state starts a fresh read instead.
        let mut state = RatingsState::new();
        let first = fetch(state.page_loaded(false, true, Some("c1".into())));
        assert!(state.apply_page(&first, Some("c2".into()), vec![]));
        assert!(state.should_start(false));
        let restarted = fetch(state.page_loaded(true, false, Some("r1".into())));
        assert_eq!(restarted.continuation, "r1");
    }

    #[test]
    fn reply_chains_wait_for_their_continuation() {
        let mut state = RatingsState::new();
        let first = fetch(state.page_loaded(false, true, Some("c1".into())));
        // Replies loaded before their continuation is known: wanted, unread.
        assert_eq!(state.replies_loaded("a", true, None), Next::Idle);
        assert!(state.apply_page(
            &first,
            None,
            vec![("a".into(), "ra1".into()), ("b".into(), "rb1".into())]
        ));
        // Comments exhausted, so the wanted reply chain goes next; the
        // revealed-but-unwanted chain b does not.
        let reply = fetch(state.next(true));
        assert_eq!(reply.target, Target::Replies("a".into()));
        assert_eq!(reply.continuation, "ra1");
        assert!(state.apply_page(&reply, Some("ra2".into()), vec![]));
        assert_eq!(state.next(true), Next::Idle, "a is caught up, b unwanted");
        // Loading b's replies makes its known continuation readable.
        let b = fetch(state.replies_loaded("b", true, None));
        assert_eq!(b.continuation, "rb1");
    }

    #[test]
    fn revealed_continuation_does_not_replace_a_chain_being_read() {
        let mut state = RatingsState::new();
        let first = fetch(state.page_loaded(false, true, Some("c1".into())));
        assert!(state.apply_page(&first, Some("c2".into()), vec![("a".into(), "ra1".into())]));
        // Another comments page loads: comments are read before replies.
        let second = fetch(state.page_loaded(true, true, None));
        assert_eq!(state.replies_loaded("a", true, None), Next::Idle);
        assert_eq!(second.target, Target::Comments);
        assert!(state.apply_page(&second, None, vec![("a".into(), "other".into())]));
        let reply = fetch(state.next(true));
        assert_eq!(reply.continuation, "ra1", "the first continuation wins");
    }

    #[test]
    fn failure_drops_state_and_dispose_keeps_page_count() {
        let mut state = RatingsState::new();
        let first = fetch(state.page_loaded(false, true, Some("c1".into())));
        state.fail(first.generation + 1);
        assert!(state.is_active(), "another generation's failure is ignored");
        state.fail(first.generation);
        assert!(!state.is_active());
        assert_eq!(state.pages_loaded(), 1);
        let again = fetch(state.page_loaded(true, true, Some("c1".into())));
        state.dispose();
        assert!(!state.is_active());
        assert_eq!(state.pages_loaded(), 2);
        assert!(!state.apply_page(&again, None, vec![]));
    }
}
