//! Android Back dialog preview, ported from
//! `src/renderer/helpers/androidBackDialog.js`. The unit tests below
//! mirror `tests/unit/android-back-dialog.test.mjs`.
//!
//! The caller owns the DOM, computed styles, animations, Vue ticks and
//! animation frames: it reports whether the dialog may preview, builds
//! the animations from [`dialog_exit_animations`] (paused, duration
//! [`DIALOG_EXIT_DURATION_MS`], fill both), saves and restores inline
//! styles per [`SavedStyle`], and runs Back when [`FinishAction`] says
//! so. This module only decides the plan and guards against a replaced
//! or cancelled preview dismissing a different dialog.

pub const DIALOG_EXIT_DURATION_MS: f64 = 180.0;
/// `HIDDEN_MODAL_BACKDROP.backdropFilter` from modalBackdropHandoff.js.
pub const HIDDEN_MODAL_BACKDROP_FILTER: &str = "blur(0)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogTarget {
    Element,
    Card,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DialogKeyframe {
    pub transform: Option<String>,
    pub opacity: Option<f64>,
    pub backdrop_filter: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DialogExitAnimation {
    pub target: DialogTarget,
    pub pseudo_element: Option<&'static str>,
    pub keyframes: [DialogKeyframe; 2],
}

fn exit_keyframes(transform: &str, opacity: f64) -> [DialogKeyframe; 2] {
    [
        DialogKeyframe {
            transform: Some(transform.to_string()),
            opacity: Some(opacity),
            backdrop_filter: None,
        },
        DialogKeyframe {
            transform: Some("translateY(24px) scale(0.94)".to_string()),
            opacity: Some(0.0),
            backdrop_filter: None,
        },
    ]
}

/// What the caller read from computed styles. A prompt's card gets its
/// own exit while the backdrop clears its blur and fades its dim layer
/// instead; anything else exits as one element. Custom keyframes from
/// the caller replace this plan entirely.
#[derive(Debug, Clone, PartialEq)]
pub enum DialogShape {
    Plain {
        transform: String,
        opacity: f64,
    },
    Prompt {
        backdrop_filter: String,
        before_opacity: f64,
        card_transform: String,
        card_opacity: f64,
    },
}

pub fn dialog_exit_animations(shape: &DialogShape) -> Vec<DialogExitAnimation> {
    match shape {
        DialogShape::Plain { transform, opacity } => vec![DialogExitAnimation {
            target: DialogTarget::Element,
            pseudo_element: None,
            keyframes: exit_keyframes(transform, *opacity),
        }],
        DialogShape::Prompt {
            backdrop_filter,
            before_opacity,
            card_transform,
            card_opacity,
        } => vec![
            DialogExitAnimation {
                target: DialogTarget::Element,
                pseudo_element: None,
                keyframes: [
                    DialogKeyframe {
                        backdrop_filter: Some(backdrop_filter.clone()),
                        ..Default::default()
                    },
                    DialogKeyframe {
                        backdrop_filter: Some(HIDDEN_MODAL_BACKDROP_FILTER.to_string()),
                        ..Default::default()
                    },
                ],
            },
            DialogExitAnimation {
                target: DialogTarget::Element,
                pseudo_element: Some("::before"),
                keyframes: [
                    DialogKeyframe {
                        opacity: Some(*before_opacity),
                        ..Default::default()
                    },
                    DialogKeyframe {
                        opacity: Some(0.0),
                        ..Default::default()
                    },
                ],
            },
            DialogExitAnimation {
                target: DialogTarget::Card,
                pseudo_element: None,
                keyframes: exit_keyframes(card_transform, *card_opacity),
            },
        ],
    }
}

/// Progress changes the transform from script. Without this hint,
/// Chromium rasterizes the content again at every new scale. Changing
/// the hint repaints the target, so keep one that it already has:
/// returns the `will-change` value to set with priority `important`,
/// or `None` to leave it alone. Only targets whose keyframes transform
/// need the hint.
pub fn will_change_with_transform(current: &str) -> Option<String> {
    if current.split(',').any(|hint| hint.trim() == "transform") {
        None
    } else if current == "auto" {
        Some("transform".to_string())
    } else {
        Some(format!("{current}, transform"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedStyle {
    pub target: DialogTarget,
    pub name: String,
    pub value: String,
    pub priority: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StyleRestore {
    Set {
        target: DialogTarget,
        name: String,
        value: String,
        priority: String,
    },
    Remove {
        target: DialogTarget,
        name: String,
    },
}

impl SavedStyle {
    pub fn restore(&self) -> StyleRestore {
        if self.value.is_empty() {
            StyleRestore::Remove {
                target: self.target,
                name: self.name.clone(),
            }
        } else {
            StyleRestore::Set {
                target: self.target,
                name: self.name.clone(),
                value: self.value.clone(),
                priority: self.priority.clone(),
            }
        }
    }
}

/// What finishing a preview asks of the caller, after it settles the
/// animations (play on commit, reverse on cancel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishAction {
    /// No preview, or a newer preview owns the dialog now.
    Nothing,
    /// Restore the saved styles; do not run Back.
    RestoreOnly,
    /// Suppress the CSS leave animation (`animation: none !important`),
    /// run Back, wait a tick and, while still connected, two animation
    /// frames, then restore the saved styles even if Back fails.
    BackThenRestore,
}

/// Preview the existing Back action without changing focus, scroll, or
/// view.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AndroidBackDialogPreview {
    active: Option<u64>,
    next_token: u64,
}

impl AndroidBackDialogPreview {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ordinary Back handles dialogs that are unavailable, use reduced
    /// motion, or are inert (themselves or their prompt card). On
    /// success the caller saves `transition`/`animation` (and
    /// `will-change` where [`will_change_with_transform`] asks), sets
    /// `transition: none !important`, and starts the paused exit
    /// animations. The returned token identifies this preview.
    pub fn begin(
        &mut self,
        available: bool,
        reduced_motion: bool,
        element_inert: bool,
        prompt_card_inert: bool,
    ) -> Option<u64> {
        if !available || reduced_motion || element_inert || prompt_card_inert {
            return None;
        }
        self.next_token += 1;
        self.active = Some(self.next_token);
        Some(self.next_token)
    }

    /// The animation time for a gesture progress, per animation
    /// duration (the caller applies its animation speed first).
    pub fn update_time(&self, token: u64, progress: f64, duration_ms: f64) -> Option<f64> {
        (self.active == Some(token)).then_some(progress * duration_ms)
    }

    /// Cancel the animations and restore the saved styles. A cancelled
    /// preview cannot dismiss the dialog afterwards.
    pub fn cancel(&mut self) -> bool {
        self.active.take().is_some()
    }

    /// The animations settled. `available` is re-checked so a replaced
    /// layer cannot be dismissed by this preview.
    pub fn finish(&mut self, token: u64, commit: bool, available: bool) -> FinishAction {
        if self.active != Some(token) {
            return FinishAction::Nothing;
        }
        self.active = None;
        if commit && available {
            FinishAction::BackThenRestore
        } else {
            FinishAction::RestoreOnly
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_progress_commits_or_cancels_without_dismissing() {
        for commit in [false, true] {
            let mut preview = AndroidBackDialogPreview::new();
            let token = preview.begin(true, false, false, false).unwrap();
            // Held at 0.6 of 180ms, Back has not run and the entrance
            // animation is untouched: only `transition` was suppressed.
            assert_eq!(
                preview.update_time(token, 0.6, DIALOG_EXIT_DURATION_MS),
                Some(108.0)
            );
            let action = preview.finish(token, commit, true);
            assert_eq!(
                action,
                if commit {
                    FinishAction::BackThenRestore
                } else {
                    FinishAction::RestoreOnly
                }
            );
            // Restoring puts the saved styles back either way.
            let saved = SavedStyle {
                target: DialogTarget::Element,
                name: "transition".into(),
                value: "opacity 100ms".into(),
                priority: String::new(),
            };
            assert!(matches!(saved.restore(), StyleRestore::Set { .. }));
            let unset = SavedStyle {
                value: String::new(),
                ..saved
            };
            assert!(matches!(unset.restore(), StyleRestore::Remove { .. }));
        }
    }

    #[test]
    fn nested_back_restores_the_surviving_dialog_and_can_preview_again() {
        let mut preview = AndroidBackDialogPreview::new();
        let token = preview.begin(true, false, false, false).unwrap();
        assert_eq!(
            preview.finish(token, true, true),
            FinishAction::BackThenRestore
        );
        // The dialog changed its view instead of closing.
        let token = preview.begin(true, false, false, false).unwrap();
        assert!(preview.cancel());
        assert_eq!(preview.finish(token, true, true), FinishAction::Nothing);
    }

    #[test]
    fn a_replaced_layer_or_cancelled_preview_cannot_dismiss_a_different_dialog() {
        for cancel in [true, false] {
            let mut preview = AndroidBackDialogPreview::new();
            let token = preview.begin(true, false, false, false).unwrap();
            if cancel {
                assert!(preview.cancel());
                assert_eq!(preview.finish(token, true, true), FinishAction::Nothing);
            } else {
                assert_eq!(
                    preview.finish(token, true, false),
                    FinishAction::RestoreOnly
                );
            }
        }
    }

    #[test]
    fn ordinary_back_handles_reduced_motion_and_busy_dialogs() {
        let mut preview = AndroidBackDialogPreview::new();
        assert_eq!(preview.begin(true, true, false, false), None);
        assert_eq!(preview.begin(true, false, false, true), None);
        assert_eq!(preview.begin(true, false, true, false), None);
        assert_eq!(preview.begin(false, false, false, false), None);
    }

    #[test]
    fn prompt_exit_clears_the_backdrop_and_fades_dim_and_card() {
        let animations = dialog_exit_animations(&DialogShape::Prompt {
            backdrop_filter: "blur(8px)".into(),
            before_opacity: 0.5,
            card_transform: "none".into(),
            card_opacity: 1.0,
        });
        assert_eq!(animations.len(), 3);
        assert_eq!(
            animations[0].keyframes[1].backdrop_filter.as_deref(),
            Some("blur(0)")
        );
        assert_eq!(animations[1].pseudo_element, Some("::before"));
        assert_eq!(animations[2].target, DialogTarget::Card);
        assert_eq!(
            animations[2].keyframes[1].transform.as_deref(),
            Some("translateY(24px) scale(0.94)")
        );

        let plain = dialog_exit_animations(&DialogShape::Plain {
            transform: "none".into(),
            opacity: 1.0,
        });
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].keyframes[1].opacity, Some(0.0));
    }

    #[test]
    fn will_change_keeps_existing_hints() {
        assert_eq!(
            will_change_with_transform("auto").as_deref(),
            Some("transform")
        );
        assert_eq!(
            will_change_with_transform("scroll-position").as_deref(),
            Some("scroll-position, transform")
        );
        assert_eq!(will_change_with_transform("transform"), None);
        assert_eq!(will_change_with_transform("opacity, transform"), None);
    }
}
