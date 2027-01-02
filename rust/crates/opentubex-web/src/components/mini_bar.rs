//! Mobile mini bar DOM (scroll mini player), ready to mount.
//!
//! No web surface mounts this yet: `app.rs`/`player.rs` have no
//! mini player state, rect, or dismissal wiring, so this module
//! only defines the DOM + props/callback contract and the CSS in
//! `styles.css` (`.mini-bar*`, beside the existing
//! `.miniBarButtons` geometry). Do not invent a mount here.
//!
//! Coordinator mount contract, when mini player state exists:
//! render only while core `use_scroll_mini_player::
//! mobile_mini_bar_shown(...)` holds, position/size the root from
//! `mobile_mini_bar_rect(...)` (the caller owns fixed positioning;
//! this component only sets its height class), pass
//! `single_row` matching `mobile_mini_bar_height(single_row)`,
//! `dismissible` from `mobile_mini_bar_can_dismiss(...)`, and wire
//! the callbacks to the player (toggle, queue prev/next, open the
//! watch page, dismiss). Button-row geometry is core
//! `mini_bar_buttons_style`: `CENTERED_CLASS` on the row,
//! `PLAY_CLASS` on play/pause, `--mini-before/--mini-after` from
//! `style_vars`, single-row variant classes as in
//! `miniBarButtons.css`. The root is the inline-size container
//! those `cqi` lengths resolve against.

use leptos::prelude::*;
use opentubex_core::mini_bar_buttons_style::{centered, style_vars, CENTERED_CLASS, PLAY_CLASS};

use crate::i18n::tr;

/// Row variant class for the buttons row: empty in the two-row
/// form, the single-row untitled/titled form otherwise, plus the
/// dismissible reserve when the hide button sits at the end.
fn row_variant_class(single_row: bool, titled: bool, dismissible: bool) -> String {
    let mut class = CENTERED_CLASS.to_owned();
    if single_row {
        class.push_str(if titled {
            " single-row-titled"
        } else {
            " single-row-untitled"
        });
        if dismissible {
            class.push_str(" dismissible");
        }
    }
    class
}

#[component]
pub fn MiniBar(
    /// Video title; `None` is the single-row untitled form
    /// (buttons centered, clear of the thumbnail).
    #[prop(optional)]
    title: Option<String>,
    /// Validated thumbnail URL, decorative (`alt=""`); the title
    /// names the bar. Caller validates like card thumbnails.
    #[prop(optional)]
    thumbnail: Option<String>,
    /// Caller-owned playback state; the button only reports taps.
    playing: Signal<bool>,
    on_toggle_play: Callback<()>,
    /// Queue neighbours; absent callback, absent button. Their
    /// presence feeds the centered-row counts.
    #[prop(optional)]
    on_previous: Option<Callback<()>>,
    #[prop(optional)]
    on_next: Option<Callback<()>>,
    /// Tap on the title opens the watch page.
    #[prop(optional)]
    on_open: Option<Callback<()>>,
    /// Hide button at the end; absent callback, no button and no
    /// end reserve in the single-row geometry.
    #[prop(optional)]
    on_dismiss: Option<Callback<()>>,
    /// 64px single row vs 108px two row (core
    /// `mobile_mini_bar_height`); caller keeps rect in sync.
    #[prop(default = true)]
    single_row: bool,
) -> impl IntoView {
    let titled = title.as_deref().is_some_and(|t| !t.trim().is_empty());
    let dismissible = on_dismiss.is_some();
    // Core decides centering; the titled single row is the one
    // form where the row follows the title instead (CSS variant).
    debug_assert_eq!(centered(single_row, titled), !single_row || !titled);
    let before = usize::from(on_previous.is_some());
    let count = before + 1 + usize::from(on_next.is_some());
    let row_class = row_variant_class(single_row, titled, dismissible);
    let row_style = style_vars(before, count);
    let title_text = title.unwrap_or_default();
    let title_view = titled.then(|| match on_open {
        Some(on_open) => view! {
            <button
                type="button"
                class="mini-bar__title"
                on:click=move |_| on_open.run(())
            >
                {title_text.clone()}
            </button>
        }
        .into_any(),
        None => view! { <p class="mini-bar__title">{title_text.clone()}</p> }.into_any(),
    });
    view! {
        <section
            class="mini-bar"
            class:mini-bar--single-row=single_row
            class:mini-bar--two-row=!single_row
            aria-label=title_text
        >
            {thumbnail.map(|src| view! {
                <img
                    class="mini-bar__thumb"
                    src=src
                    alt=""
                    loading="lazy"
                    decoding="async"
                />
            })}
            {title_view}
            <div class=row_class style=row_style>
                {on_previous.map(|on_previous| view! {
                    <button
                        type="button"
                        aria-label=tr("Player.Previous", "Previous")
                        on:click=move |_| on_previous.run(())
                    >
                        <svg aria-hidden="true" focusable="false" width="22" height="22" viewBox="0 0 24 24">
                            <path d="M6 5h2v14H6Zm12 0v14L9 12Z" fill="currentColor" />
                        </svg>
                    </button>
                })}
                <button
                    type="button"
                    class=PLAY_CLASS
                    aria-label=move || {
                        if playing.get() {
                            tr("Player.Pause", "Pause")
                        } else {
                            tr("Player.Play", "Play")
                        }
                    }
                    on:click=move |_| on_toggle_play.run(())
                >
                    {move || {
                        if playing.get() {
                            view! {
                                <svg aria-hidden="true" focusable="false" width="26" height="26" viewBox="0 0 24 24">
                                    <path d="M6 4h4v16H6Zm8 0h4v16h-4Z" fill="currentColor" />
                                </svg>
                            }
                            .into_any()
                        } else {
                            view! {
                                <svg aria-hidden="true" focusable="false" width="26" height="26" viewBox="0 0 24 24">
                                    <path d="M7 4l13 8-13 8Z" fill="currentColor" />
                                </svg>
                            }
                            .into_any()
                        }
                    }}
                </button>
                {on_next.map(|on_next| view! {
                    <button
                        type="button"
                        aria-label=tr("Player.Next", "Next")
                        on:click=move |_| on_next.run(())
                    >
                        <svg aria-hidden="true" focusable="false" width="22" height="22" viewBox="0 0 24 24">
                            <path d="M16 5h2v14h-2ZM6 5v14l9-7Z" fill="currentColor" />
                        </svg>
                    </button>
                })}
            </div>
            {on_dismiss.map(|on_dismiss| view! {
                <button
                    type="button"
                    class="mini-bar__dismiss"
                    aria-label=tr("Close", "Close")
                    on:click=move |_| on_dismiss.run(())
                >
                    <span aria-hidden="true">"\u{d7}"</span>
                </button>
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_variant_matches_core_centering_forms() {
        assert_eq!(row_variant_class(false, true, true), "miniBarButtons");
        assert_eq!(
            row_variant_class(true, false, false),
            "miniBarButtons single-row-untitled"
        );
        assert_eq!(
            row_variant_class(true, false, true),
            "miniBarButtons single-row-untitled dismissible"
        );
        assert_eq!(
            row_variant_class(true, true, true),
            "miniBarButtons single-row-titled dismissible"
        );
    }
}
