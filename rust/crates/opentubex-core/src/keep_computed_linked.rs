//! Keeping shared computeds linked, ported from
//! `src/renderer/helpers/keepComputedLinked.js`.
//!
//! When the last subscriber of a Vue computed unmounts, Vue unlinks the
//! computed from each of its dependencies, and the next mount links them
//! all again. For a computed over a large store that costs phones over
//! 100 ms on each page switch, so the JavaScript registers one subscriber
//! that never reruns: an effect in a detached scope that reads the
//! computed, with an empty scheduler. The computed still recomputes only
//! when read after a change.
//!
//! The caller owns the Vue side: it assigns each computed that outlives
//! the pages a stable identity id (the JavaScript `WeakSet` key) and, when
//! [`KeepComputedLinked::keep_computed_linked`] returns `true`, runs the
//! never-rerunning effect for that computed exactly once. Ids must not be
//! reused for a different computed while this registry lives; unlike the
//! `WeakSet`, an id here is never forgotten.

use std::collections::HashSet;

/// Which computeds already have their keep-alive subscriber.
#[derive(Debug, Default)]
pub struct KeepComputedLinked {
    linked: HashSet<u64>,
}

impl KeepComputedLinked {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `source` (a computed that outlives the pages). Returns
    /// `true` the first time, when the caller must create the effect, and
    /// `false` for every later call with the same id.
    pub fn keep_computed_linked(&mut self, source: u64) -> bool {
        self.linked.insert(source)
    }

    pub fn is_linked(&self, source: u64) -> bool {
        self.linked.contains(&source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_registration_links_later_ones_do_not() {
        let mut registry = KeepComputedLinked::new();
        assert!(!registry.is_linked(1));
        assert!(registry.keep_computed_linked(1));
        assert!(registry.is_linked(1));
        assert!(!registry.keep_computed_linked(1));
        assert!(!registry.keep_computed_linked(1));
    }

    #[test]
    fn distinct_computeds_link_independently() {
        let mut registry = KeepComputedLinked::new();
        assert!(registry.keep_computed_linked(1));
        assert!(registry.keep_computed_linked(2));
        assert!(!registry.keep_computed_linked(2));
        assert!(!registry.is_linked(3));
    }
}
