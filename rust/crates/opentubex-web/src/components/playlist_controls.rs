//! Playlist search/sort panel (Eve wiring, reconciled to core).
//!
//! Core `playlist::playlist_controls` decides where the controls
//! render: collapsed (stacked/phone) they are buttons beside the
//! title, wide they are a search row plus a sort row. This panel is
//! the expanded form both layouts share: search field with clear,
//! then the sort select whose values are core
//! `USER_SORT_BY_SELECT_VALUES` (direction is part of each value,
//! so there is no separate direction toggle). Typing emits through
//! core `PlaylistSearchQuery` after `SEARCH_QUERY_DEBOUNCE_MS`;
//! Escape or clear closes the search and drops a pending emit, so a
//! query typed just before closing cannot re-filter the list.
//!
//! Mount point for the coordinator: inside the playlist page
//! between `PlaylistHeader` (screens/misc.rs) and `PlaylistList`,
//! gated by `playlist_controls(...)` (`wide_search_row` /
//! `sort_row`, or the collapsed buttons opening this panel), with
//! `list_id` set to the list element's id. The caller owns query,
//! sort and filtering; this panel holds no duplicate state.

use leptos::prelude::*;
#[cfg(target_arch = "wasm32")]
use opentubex_core::playlist::SEARCH_QUERY_DEBOUNCE_MS;
use opentubex_core::playlist::{PlaylistSearchQuery, USER_SORT_BY_SELECT_VALUES};

use crate::i18n::{tr, tr_count};

/// Locale key and English fallback for one core sort value.
pub fn playlist_sort_label(value: &str) -> (&'static str, &'static str) {
    match value {
        "date_added_descending" => ("Playlist.Sort By.DateAddedNewest", "Date added (Newest)"),
        "date_added_ascending" => ("Playlist.Sort By.DateAddedOldest", "Date added (Oldest)"),
        "published_descending" => (
            "Playlist.Sort By.PublishedNewest",
            "Date published (Newest)",
        ),
        "published_ascending" => (
            "Playlist.Sort By.PublishedOldest",
            "Date published (Oldest)",
        ),
        "author_ascending" => ("Playlist.Sort By.AuthorAscending", "Author (A-Z)"),
        "author_descending" => ("Playlist.Sort By.AuthorDescending", "Author (Z-A)"),
        "video_title_ascending" => ("Playlist.Sort By.VideoTitleAscending", "Title (A-Z)"),
        "video_title_descending" => ("Playlist.Sort By.VideoTitleDescending", "Title (Z-A)"),
        "video_duration_ascending" => (
            "Playlist.Sort By.VideoDurationAscending",
            "Duration (Shortest)",
        ),
        "video_duration_descending" => (
            "Playlist.Sort By.VideoDurationDescending",
            "Duration (Longest)",
        ),
        _ => ("Playlist.Sort By.Custom", "Custom"),
    }
}

#[component]
pub fn PlaylistControlsPanel(
    /// Query as typed (caller-owned, shared collapsed/wide).
    query: Signal<String>,
    /// Debounced query emit; also fired immediately on clear.
    on_query: Callback<String>,
    /// Active core sort value.
    sort: Signal<String>,
    on_sort: Callback<String>,
    /// Rows shown after search/sort, for the polite status line.
    result_count: Signal<usize>,
    /// Id of the playlist list element (`aria-controls`).
    list_id: String,
    #[prop(default = true)] show_search: bool,
    #[prop(default = true)] show_sort: bool,
) -> impl IntoView {
    let state = StoredValue::new(PlaylistSearchQuery::default());
    // Generation counter: a newer keystroke (or a close) makes an
    // older pending timeout a no-op instead of clearing timers.
    let generation = StoredValue::new(0u64);

    let emit_debounced = move |value: String| {
        state.update_value(|s| s.update(&value));
        generation.update_value(|g| *g += 1);
        let gen = generation.get_value();
        #[cfg(target_arch = "wasm32")]
        {
            let _ = set_timeout_with_handle(
                move || {
                    if generation.get_value() != gen {
                        return;
                    }
                    if let Some(pending) =
                        state.try_update_value(|s| s.take_pending_emit()).flatten()
                    {
                        on_query.run(pending);
                    }
                },
                std::time::Duration::from_millis(SEARCH_QUERY_DEBOUNCE_MS),
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = gen;
            if let Some(pending) = state.try_update_value(|s| s.take_pending_emit()).flatten() {
                on_query.run(pending);
            }
        }
    };

    let close_search = move || {
        generation.update_value(|g| *g += 1);
        state.update_value(|s| s.close());
        on_query.run(String::new());
    };

    let list_id_search = list_id.clone();
    let list_id_sort = list_id;
    view! {
        <section class="playlist-mobile-controls" aria-label=tr("Playlist.Playlist", "Playlist")>
            {show_search.then(|| view! { <div class="playlist-mobile-controls__search-row">
                <div class="playlist-mobile-controls__field playlist-mobile-controls__field--search">
                    <label class="playlist-mobile-controls__label" for="playlist-controls-search">
                        {tr("User Playlists.Search in Playlists", "Search in Playlists")}
                    </label>
                    <div class="playlist-mobile-controls__search-box">
                        <input
                            id="playlist-controls-search"
                            class="playlist-mobile-controls__search-input"
                            type="search"
                            autocomplete="off"
                            autocapitalize="none"
                            enterkeyhint="search"
                            aria-controls=list_id_search
                            prop:value=move || query.get()
                            on:input=move |event| emit_debounced(event_target_value(&event))
                            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                                if event.key() == "Escape" {
                                    close_search();
                                }
                            }
                        />
                        {move || {
                            (!query.get().is_empty()).then(|| {
                                view! {
                                    <button
                                        type="button"
                                        class="playlist-mobile-controls__clear"
                                        aria-label=tr("Global.Clear", "Clear")
                                        on:click=move |_| close_search()
                                    >
                                        <span aria-hidden="true">"\u{d7}"</span>
                                    </button>
                                }
                            })
                        }}
                    </div>
                </div>
            </div> })}
            {show_sort.then(|| view! { <div class="playlist-mobile-controls__sort-row">
                <div class="playlist-mobile-controls__field playlist-mobile-controls__field--sort">
                    <label class="playlist-mobile-controls__label" for="playlist-controls-sort">
                        {tr("Global.Sort By", "Sort By")}
                    </label>
                    <select
                        id="playlist-controls-sort"
                        class="playlist-mobile-controls__sort-select"
                        aria-controls=list_id_sort
                        prop:value=move || sort.get()
                        on:change=move |event| on_sort.run(event_target_value(&event))
                    >
                        {USER_SORT_BY_SELECT_VALUES
                            .iter()
                            .map(|value| {
                                let (key, fallback) = playlist_sort_label(value);
                                view! {
                                    <option value=*value>{tr(key, fallback)}</option>
                                }
                            })
                            .collect_view()}
                    </select>
                </div>
            </div> })}
            <p
                class="playlist-mobile-controls__status"
                role="status"
                aria-live="polite"
                aria-atomic="true"
            >
                {move || {
                    let count = result_count.get();
                    tr_count(
                        "Global.Counts.Video Count",
                        "{count} videos",
                        count as i64,
                        &count.to_string(),
                    )
                }}
            </p>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_core_sort_value_has_its_own_label() {
        let mut keys = Vec::new();
        for value in USER_SORT_BY_SELECT_VALUES {
            let (key, fallback) = playlist_sort_label(value);
            assert!(!fallback.is_empty(), "{value}");
            assert!(!keys.contains(&key), "duplicate label for {value}");
            keys.push(key);
        }
        assert_eq!(keys.len(), 11);
    }
}
