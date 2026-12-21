//! Port of `src/renderer/helpers/playlist-pagination.js`.
//! Tests mirror `tests/unit/playlist-pagination.test.mjs`.
//! The JavaScript request is a promise; here the caller runs it (awaiting
//! as needed) and returns its `Result`, while this keeps the loading and
//! error states paired on every control-flow path.

/// Runs one retryable playlist request: loading on, error cleared, then
/// loading off again whether the request succeeds or fails, with the
/// error reported before the failure comes back. A failed page is left
/// untouched by the caller, so retrying asks for the same page again.
pub fn run_retryable_playlist_request<T, E>(
    request: impl FnOnce() -> Result<T, E>,
    mut set_loading: impl FnMut(bool),
    mut set_error: impl FnMut(Option<&E>),
) -> Result<T, E> {
    set_loading(true);
    set_error(None);
    let result = request();
    if let Err(error) = &result {
        set_error(Some(error));
    }
    set_loading(false);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn clears_playlist_pagination_loading_after_failure_and_retries_the_same_page() {
        let requested_pages = Rc::new(RefCell::new(Vec::new()));
        let loading_states = Rc::new(RefCell::new(Vec::new()));
        let errors: Rc<RefCell<Vec<Option<String>>>> = Rc::new(RefCell::new(Vec::new()));
        let next_page = Rc::new(RefCell::new(2));

        let run_request = {
            let requested_pages = Rc::clone(&requested_pages);
            let loading_states = Rc::clone(&loading_states);
            let errors = Rc::clone(&errors);
            let next_page = Rc::clone(&next_page);
            move || {
                let requested_pages = Rc::clone(&requested_pages);
                let next_page = Rc::clone(&next_page);
                let loading_states = Rc::clone(&loading_states);
                let errors = Rc::clone(&errors);
                run_retryable_playlist_request(
                    move || {
                        requested_pages.borrow_mut().push(*next_page.borrow());
                        if requested_pages.borrow().len() == 1 {
                            Err("Synthetic pagination failure".to_string())
                        } else {
                            *next_page.borrow_mut() += 1;
                            Ok(())
                        }
                    },
                    move |loading| loading_states.borrow_mut().push(loading),
                    move |error| errors.borrow_mut().push(error.cloned()),
                )
            }
        };

        let failed = run_request();
        assert!(failed.is_err());
        assert_eq!(*next_page.borrow(), 2);
        assert_eq!(*loading_states.borrow(), [true, false]);
        assert_eq!(errors.borrow()[0], None);
        assert!(errors.borrow()[1]
            .as_deref()
            .unwrap()
            .contains("Synthetic pagination failure"));

        let retried = run_request();
        assert!(retried.is_ok());
        assert_eq!(*next_page.borrow(), 3);
        assert_eq!(*requested_pages.borrow(), [2, 2]);
        assert_eq!(*loading_states.borrow(), [true, false, true, false]);
        assert_eq!(errors.borrow()[2], None);
    }
}
