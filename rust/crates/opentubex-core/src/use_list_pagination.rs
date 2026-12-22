//! Port of `src/renderer/composables/useListPagination.js`. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source function.
//!
//! The caller owns reactivity and the DOM: it reports the item count
//! whenever the list changes (the source's `watch(lastPage, ...)`
//! clamp), restores the overlay scroll position when [`ListPagination::reset`]
//! or a page change in a non-append view asks for it, and focuses the
//! first newly appended item after its next tick when
//! [`ListPagination::load_more`] returns its index. Page and page size
//! stay `f64`, as in the JavaScript, so fractional sizes slice the
//! same way.

/// Pagination state of an in-memory list, or of a Load more view that
/// retains earlier pages when `append` is set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListPagination {
    page: f64,
    page_size: f64,
    append: bool,
    item_count: usize,
}

/// The index `Array.prototype.slice` uses for a fractional bound on a
/// list of `len` items: truncated toward zero, then clamped.
fn slice_index(bound: f64, len: usize) -> usize {
    if bound.is_nan() {
        return 0;
    }
    let truncated = bound.trunc();
    if truncated < 0.0 {
        // A negative bound counts back from the end; page bounds are
        // never negative in the source, but slice still defines it.
        (len as f64 + truncated).max(0.0) as usize
    } else {
        truncated.min(len as f64) as usize
    }
}

impl ListPagination {
    pub fn new(item_count: usize, page_size: f64, append: bool) -> Self {
        Self {
            page: 0.0,
            page_size,
            append,
            item_count,
        }
    }

    pub fn page(&self) -> f64 {
        self.page
    }

    /// The last page index, `Math.max(0, Math.ceil(length / pageSize) - 1)`.
    pub fn last_page(&self) -> f64 {
        ((self.item_count as f64 / self.page_size).ceil() - 1.0).max(0.0)
    }

    /// Reports a new item count and clamps the page to the last page,
    /// as the source's watcher on `lastPage` does. Returns whether the
    /// page changed, which is when a non-append view with a scroll
    /// target restores its scroll position.
    pub fn set_item_count(&mut self, item_count: usize) -> bool {
        self.item_count = item_count;
        let clamped = self.page.min(self.last_page());
        let changed = clamped != self.page;
        self.page = clamped;
        changed
    }

    /// The range of item indices the current page displays: from the
    /// start in an append view, from the page's first item otherwise.
    pub fn displayed_range(&self) -> (usize, usize) {
        let start = if self.append {
            0.0
        } else {
            self.page * self.page_size
        };
        (
            slice_index(start, self.item_count),
            slice_index((self.page + 1.0) * self.page_size, self.item_count),
        )
    }

    /// The items the current page displays.
    pub fn displayed_items<'a, T>(&self, items: &'a [T]) -> &'a [T] {
        let (start, end) = self.displayed_range();
        let start = start.min(items.len());
        let end = end.min(items.len()).max(start);
        &items[start..end]
    }

    pub fn has_more(&self) -> bool {
        self.page < self.last_page()
    }

    /// Advances one page when there is a next one. Returns the index
    /// of the first newly displayed item, which the caller focuses
    /// after its next tick, or `None` when already on the last page.
    pub fn load_more(&mut self) -> Option<usize> {
        if !self.has_more() {
            return None;
        }
        let (start, end) = self.displayed_range();
        let first_new_index = end - start;
        self.page += 1.0;
        Some(first_new_index)
    }

    /// Returns to the first page. Returns whether the caller restores
    /// the scroll position: an append view always does, and a paged
    /// view does when it is already on the first page (changing the
    /// page restores it through the page watcher instead). A new
    /// query is a new view even when it stays on the first page.
    pub fn reset(&mut self) -> bool {
        let restore_scroll = self.append || self.page == 0.0;
        self.page = 0.0;
        restore_scroll
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_slice_the_list() {
        let mut pagination = ListPagination::new(25, 10.0, false);
        assert_eq!(pagination.last_page(), 2.0);
        assert_eq!(pagination.displayed_items(&[0; 25]).len(), 10);
        assert!(pagination.has_more());
        assert_eq!(pagination.load_more(), Some(10));
        assert_eq!(pagination.displayed_range(), (10, 20));
        assert_eq!(pagination.load_more(), Some(10));
        assert_eq!(pagination.displayed_range(), (20, 25));
        assert!(!pagination.has_more());
        assert_eq!(pagination.load_more(), None);
        assert_eq!(pagination.page(), 2.0);
    }

    #[test]
    fn append_retains_earlier_pages() {
        let mut pagination = ListPagination::new(25, 10.0, true);
        assert_eq!(pagination.displayed_range(), (0, 10));
        // The first new item is the one after those already shown.
        assert_eq!(pagination.load_more(), Some(10));
        assert_eq!(pagination.displayed_range(), (0, 20));
        assert_eq!(pagination.load_more(), Some(20));
        assert_eq!(pagination.displayed_range(), (0, 25));
    }

    #[test]
    fn empty_and_exact_lists_have_one_page() {
        let empty = ListPagination::new(0, 10.0, false);
        assert_eq!(empty.last_page(), 0.0);
        assert!(!empty.has_more());
        let exact = ListPagination::new(20, 10.0, false);
        assert_eq!(exact.last_page(), 1.0);
    }

    #[test]
    fn shrinking_the_list_clamps_the_page() {
        let mut pagination = ListPagination::new(25, 10.0, false);
        pagination.load_more();
        pagination.load_more();
        assert!(pagination.set_item_count(12));
        assert_eq!(pagination.page(), 1.0);
        assert!(!pagination.set_item_count(30));
        assert_eq!(pagination.page(), 1.0);
    }

    #[test]
    fn reset_reports_whether_to_restore_scroll() {
        let mut paged = ListPagination::new(25, 10.0, false);
        assert!(paged.reset());
        paged.load_more();
        assert!(!paged.reset());
        assert_eq!(paged.page(), 0.0);

        let mut appended = ListPagination::new(25, 10.0, true);
        appended.load_more();
        assert!(appended.reset());
        assert_eq!(appended.page(), 0.0);
    }

    #[test]
    fn fractional_page_sizes_slice_like_javascript() {
        let mut pagination = ListPagination::new(10, 2.5, false);
        assert_eq!(pagination.last_page(), 3.0);
        assert_eq!(pagination.displayed_range(), (0, 2));
        pagination.load_more();
        assert_eq!(pagination.displayed_range(), (2, 5));
    }
}
