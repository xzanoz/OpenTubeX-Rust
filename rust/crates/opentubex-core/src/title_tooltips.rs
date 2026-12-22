//! Themed title tooltips, ported from
//! `src/renderer/helpers/titleTooltips.js`. Chromium draws title
//! attribute tooltips natively, ignoring the app's theme; while the
//! pointer rests on a titled element, its title is moved here so the
//! native tooltip stays hidden, and a themed tooltip shows the text
//! instead.
//!
//! Caller boundary: the DOM is the caller's. It creates the tooltip
//! element, listens for pointer, scroll, and visibility events, observes
//! the anchor's title attribute, and carries out the [`TooltipEffect`]s
//! this state machine returns, in order. Timers are the caller's too: it
//! schedules the delay an effect asks for and calls
//! [`TitleTooltips::show_timer_fired`] when it elapses, passing the
//! anchor's current state, which the source reads from the DOM at that
//! moment. No JavaScript unit test covers this file, so the tests below
//! follow the branches of the source.

/// How long the pointer rests before the tooltip shows.
pub const SHOW_DELAY_MS: f64 = 500.0;
/// Moving straight to another titled element shows its tooltip without
/// delay, within this long of the last one closing.
pub const WARM_PERIOD_MS: f64 = 300.0;
/// Tooltips center on anchors up to this size and open at the pointer on
/// larger ones.
pub const COMPACT_HEIGHT_PX: f64 = 64.0;
pub const COMPACT_WIDTH_PX: f64 = 320.0;
pub const ANCHOR_GAP_PX: f64 = 6.0;
pub const CURSOR_GAP_PX: f64 = 18.0;
pub const VIEWPORT_MARGIN_PX: f64 = 8.0;
/// Inside elements matching this, such as the video player, tooltips open
/// above like the player's control tooltips.
pub const ABOVE_SELECTOR: &str = "[data-title-tooltips-above]";
/// Elements with this attribute only show their title while their text is
/// cut off.
pub const TRUNCATED_ATTRIBUTE: &str = "data-title-tooltip-truncated";

/// The ARIA attribute that carries the held title to assistive technology.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AriaAttribute {
    Label,
    Description,
}

impl AriaAttribute {
    pub fn as_str(self) -> &'static str {
        match self {
            AriaAttribute::Label => "aria-label",
            AriaAttribute::Description => "aria-description",
        }
    }
}

/// An anchor element, as far as the tooltip reads it when the pointer
/// reaches it. The caller names elements with its own IDs.
#[derive(Clone, Debug, PartialEq)]
pub struct TooltipAnchor {
    pub id: u64,
    pub title: String,
    /// Whether the element has a name of its own, so the title is its
    /// description rather than its label. See [`has_own_name`].
    pub has_own_name: bool,
    pub has_aria_label: bool,
    pub has_aria_description: bool,
    /// Whether the title needs a tooltip now. See [`needs_tooltip`].
    pub needs_tooltip: bool,
    pub connected: bool,
}

/// What the caller does to the DOM, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum TooltipEffect {
    /// Set the anchor's title attribute to the empty string. An empty
    /// title rather than none, which would show the native tooltip of a
    /// titled ancestor.
    StripTitle {
        anchor: u64,
    },
    /// Put the held title back on the anchor.
    RestoreTitle {
        anchor: u64,
        title: String,
    },
    /// Mirror the held title into an ARIA attribute.
    SetAria {
        anchor: u64,
        attribute: AriaAttribute,
        title: String,
    },
    /// Remove the ARIA attribute the title was mirrored into.
    ClearAria {
        anchor: u64,
        attribute: AriaAttribute,
    },
    /// Watch the anchor's title attribute for changes by its owner.
    ObserveTitle {
        anchor: u64,
    },
    /// Stop watching, discarding any records not yet read.
    DisconnectObserver,
    /// Show the tooltip after this delay, unless cancelled first.
    ScheduleShow {
        delay_ms: f64,
    },
    CancelShowTimer,
    /// Show the tooltip with this text, reopening it so it moves above
    /// dialogs and fullscreen elements shown since the last time, and
    /// position it from the origin the pointer rested at.
    Show {
        title: String,
        origin: (f64, f64),
    },
    /// Change the open tooltip's text and position it again.
    UpdateText {
        title: String,
    },
    Hide,
}

/// The tooltip state: one anchor at a time, its held title, and whether
/// the tooltip is showing, waiting, or suppressed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TitleTooltips {
    anchor: Option<TooltipAnchor>,
    title: String,
    /// Whether the anchor's title attribute is currently held here.
    stripped: bool,
    aria_attribute: Option<AriaAttribute>,
    /// After a press, scroll or key press the tooltip stays hidden until
    /// the pointer leaves.
    suppressed: bool,
    show_timer_pending: bool,
    warm_until: f64,
    pointer: (f64, f64),
    /// Where the pointer was when the tooltip opened, so it stays put
    /// while the pointer moves.
    origin: (f64, f64),
    visible: bool,
}

impl TitleTooltips {
    pub fn new() -> Self {
        TitleTooltips::default()
    }

    pub fn anchor_id(&self) -> Option<u64> {
        self.anchor.as_ref().map(|anchor| anchor.id)
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Accessibility APIs read a title as the name of an element without
    /// another name source and as its description otherwise. Keep it
    /// available that way.
    fn mirror_title(&mut self, effects: &mut Vec<TooltipEffect>) {
        let Some(anchor) = &self.anchor else { return };
        if self.aria_attribute.is_none() {
            let attribute = if anchor.has_own_name {
                AriaAttribute::Description
            } else {
                AriaAttribute::Label
            };
            let already_present = match attribute {
                AriaAttribute::Label => anchor.has_aria_label,
                AriaAttribute::Description => anchor.has_aria_description,
            };
            if already_present {
                return;
            }
            self.aria_attribute = Some(attribute);
        }
        effects.push(TooltipEffect::SetAria {
            anchor: anchor.id,
            attribute: self.aria_attribute.unwrap(),
            title: self.title.clone(),
        });
    }

    fn clear_mirror(&mut self, effects: &mut Vec<TooltipEffect>) {
        if let (Some(attribute), Some(anchor)) = (self.aria_attribute.take(), &self.anchor) {
            effects.push(TooltipEffect::ClearAria {
                anchor: anchor.id,
                attribute,
            });
        }
    }

    fn strip_title(&mut self, effects: &mut Vec<TooltipEffect>) {
        let Some((anchor_id, title)) = self
            .anchor
            .as_ref()
            .map(|anchor| (anchor.id, anchor.title.clone()))
        else {
            return;
        };
        self.title = title;
        effects.push(TooltipEffect::StripTitle { anchor: anchor_id });
        self.stripped = true;
        self.mirror_title(effects);
        effects.push(TooltipEffect::ObserveTitle { anchor: anchor_id });
    }

    /// `changed_by_owner` is whether the observer recorded the anchor's
    /// owner changing or removing the title while it was held; such a
    /// title is kept, not overwritten with the held one.
    fn restore_title(&mut self, changed_by_owner: bool, effects: &mut Vec<TooltipEffect>) {
        if !self.stripped {
            return;
        }
        self.stripped = false;
        effects.push(TooltipEffect::DisconnectObserver);
        self.clear_mirror(effects);
        if !changed_by_owner {
            if let Some(anchor) = &self.anchor {
                effects.push(TooltipEffect::RestoreTitle {
                    anchor: anchor.id,
                    title: self.title.clone(),
                });
            }
        }
    }

    fn hide(&mut self, effects: &mut Vec<TooltipEffect>) {
        if self.show_timer_pending {
            self.show_timer_pending = false;
            effects.push(TooltipEffect::CancelShowTimer);
        }
        if self.visible {
            self.visible = false;
            effects.push(TooltipEffect::Hide);
        }
    }

    fn show(&mut self, needs_tooltip: bool, connected: bool, effects: &mut Vec<TooltipEffect>) {
        self.show_timer_pending = false;
        if self.anchor.is_none()
            || !connected
            || !self.stripped
            || self.title.trim().is_empty()
            || !needs_tooltip
        {
            return;
        }
        self.origin = self.pointer;
        if self.visible {
            effects.push(TooltipEffect::Hide);
        }
        self.visible = true;
        effects.push(TooltipEffect::Show {
            title: self.title.clone(),
            origin: self.origin,
        });
    }

    /// Moves the tooltip to another anchor, or none. `now_ms` is the
    /// caller's clock, the source's `performance.now()`.
    pub fn set_anchor(
        &mut self,
        now_ms: f64,
        next: Option<TooltipAnchor>,
        changed_by_owner: bool,
    ) -> Vec<TooltipEffect> {
        if next.as_ref().map(|anchor| anchor.id) == self.anchor_id() {
            return Vec::new();
        }
        let mut effects = Vec::new();
        if self.anchor.is_some() {
            if self.visible {
                self.warm_until = now_ms + WARM_PERIOD_MS;
            }
            self.hide(&mut effects);
            self.restore_title(changed_by_owner, &mut effects);
            self.anchor = None;
            self.suppressed = false;
        }
        let Some(next) = next else {
            return effects;
        };
        let (needs_tooltip, connected) = (next.needs_tooltip, next.connected);
        self.anchor = Some(next);
        self.strip_title(&mut effects);
        if now_ms < self.warm_until {
            self.show(needs_tooltip, connected, &mut effects);
        } else {
            self.show_timer_pending = true;
            effects.push(TooltipEffect::ScheduleShow {
                delay_ms: SHOW_DELAY_MS,
            });
        }
        effects
    }

    /// The pointer entered an element; `next` is the anchor the caller
    /// found for it with [`find_anchor`]. Touch pointers get no tooltip.
    pub fn pointer_over(
        &mut self,
        now_ms: f64,
        pointer: (f64, f64),
        touch: bool,
        next: Option<TooltipAnchor>,
        changed_by_owner: bool,
    ) -> Vec<TooltipEffect> {
        if touch {
            return Vec::new();
        }
        self.pointer = pointer;
        self.set_anchor(now_ms, next, changed_by_owner)
    }

    /// The pointer left the window when there is no related target.
    pub fn pointer_out(
        &mut self,
        now_ms: f64,
        related_target_is_null: bool,
        changed_by_owner: bool,
    ) -> Vec<TooltipEffect> {
        if related_target_is_null {
            self.set_anchor(now_ms, None, changed_by_owner)
        } else {
            Vec::new()
        }
    }

    /// Keeps the native tooltip hidden while the pointer moves on after a
    /// press: a title the anchor shows again is held again.
    /// `anchor_title` is the anchor's current title attribute, if any.
    pub fn pointer_move(
        &mut self,
        pointer: (f64, f64),
        anchor_title: Option<&str>,
    ) -> Vec<TooltipEffect> {
        self.pointer = pointer;
        let mut effects = Vec::new();
        if self.suppressed && !self.stripped {
            if let (Some(anchor), Some(title)) = (&mut self.anchor, anchor_title) {
                anchor.title = title.to_string();
                self.strip_title(&mut effects);
            }
        }
        effects
    }

    /// A press, key press, or wheel: the tooltip stays hidden until the
    /// pointer leaves, and the title goes back so tests and other code
    /// can look the element up by it after a click.
    pub fn suppress(&mut self, changed_by_owner: bool) -> Vec<TooltipEffect> {
        let mut effects = Vec::new();
        if self.anchor.is_none() || self.suppressed {
            return effects;
        }
        self.suppressed = true;
        self.hide(&mut effects);
        self.restore_title(changed_by_owner, &mut effects);
        effects
    }

    /// Scrolling the anchor's own container suppresses the tooltip.
    pub fn scroll(
        &mut self,
        target_contains_anchor: bool,
        changed_by_owner: bool,
    ) -> Vec<TooltipEffect> {
        if self.anchor.is_some() && target_contains_anchor {
            self.suppress(changed_by_owner)
        } else {
            Vec::new()
        }
    }

    /// The page hid or the window blurred: no anchor any more.
    pub fn clear_anchor(&mut self, now_ms: f64, changed_by_owner: bool) -> Vec<TooltipEffect> {
        self.set_anchor(now_ms, None, changed_by_owner)
    }

    /// The show delay elapsed.
    pub fn show_timer_fired(&mut self, needs_tooltip: bool, connected: bool) -> Vec<TooltipEffect> {
        let mut effects = Vec::new();
        self.show(needs_tooltip, connected, &mut effects);
        effects
    }

    /// The anchor's owner changed its title attribute, or removed it
    /// (`None`), while the title was held here.
    pub fn title_mutated(
        &mut self,
        now_ms: f64,
        new_title: Option<&str>,
        needs_tooltip: bool,
        connected: bool,
    ) -> Vec<TooltipEffect> {
        let mut effects = Vec::new();
        let Some(anchor) = &mut self.anchor else {
            return effects;
        };
        let Some(new_title) = new_title else {
            // Removed by the anchor's owner, so there is nothing to restore.
            self.stripped = false;
            effects.push(TooltipEffect::DisconnectObserver);
            self.clear_mirror(&mut effects);
            effects.extend(self.set_anchor(now_ms, None, false));
            return effects;
        };
        anchor.title = new_title.to_string();
        self.title = new_title.to_string();
        effects.push(TooltipEffect::StripTitle { anchor: anchor.id });
        self.mirror_title(&mut effects);
        if self.title.trim().is_empty() || !needs_tooltip {
            // Keep a pending delay, so a title that changes back still
            // waits for it.
            if self.visible {
                self.visible = false;
                effects.push(TooltipEffect::Hide);
            }
        } else if self.visible {
            effects.push(TooltipEffect::UpdateText {
                title: self.title.clone(),
            });
        } else if !self.show_timer_pending && !self.suppressed {
            // The delay passed while the title was empty or its text fit.
            self.show(needs_tooltip, connected, &mut effects);
        }
        effects
    }
}

/// Which anchor a pointer target belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorChoice {
    /// The current anchor keeps the tooltip.
    Current,
    /// The titled element the caller found, by its ID.
    Titled(u64),
    None,
}

/// Finds the anchor for a pointer target. The caller's `closest('[title]')`
/// also finds an emptied title on a child or on the active anchor itself,
/// so a target inside the current anchor keeps it unless a titled element
/// inside the anchor takes over. An empty title hides the tooltips of its
/// ancestors.
pub fn find_anchor(
    current_contains_target: bool,
    titled: Option<(u64, &str, bool)>,
) -> AnchorChoice {
    if current_contains_target {
        match titled {
            None => return AnchorChoice::Current,
            Some((_, _, titled_contains_current)) if titled_contains_current => {
                return AnchorChoice::Current;
            }
            _ => {}
        }
    }
    match titled {
        Some((id, title, _)) if !title.trim().is_empty() => AnchorChoice::Titled(id),
        _ => AnchorChoice::None,
    }
}

/// Whether an element has a name of its own, from an ARIA label, labels,
/// image alt text, or its text.
pub fn has_own_name(
    has_aria_label: bool,
    has_aria_labelledby: bool,
    label_count: usize,
    image_alt: Option<&str>,
    text_content: &str,
) -> bool {
    has_aria_label
        || has_aria_labelledby
        || label_count > 0
        || image_alt.is_some_and(|alt| !alt.is_empty())
        || !text_content.trim().is_empty()
}

/// Whether a title needs a tooltip: always, unless the element only shows
/// it while its text is cut off. The tolerance absorbs fractional UI
/// Scale rounding.
pub fn needs_tooltip(
    only_when_truncated: bool,
    scroll_height: f64,
    client_height: f64,
    scroll_width: f64,
    client_width: f64,
) -> bool {
    if !only_when_truncated {
        return true;
    }
    scroll_height > client_height + 1.0 || scroll_width > client_width + 1.0
}

/// A rectangle in viewport pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TooltipRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl TooltipRect {
    pub fn right(&self) -> f64 {
        self.left + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.top + self.height
    }
}

/// Where a tooltip goes, and whether it opened above its anchor, which
/// the open animation grows out of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooltipPlacement {
    pub left: f64,
    pub top: f64,
    pub above: bool,
}

/// What placing a tooltip measures. `gap` is the anchor's
/// `--title-tooltip-gap`, which lets a group of anchors line its tooltips
/// up with other tooltips nearby; only compact anchors use it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooltipPlacementInput {
    pub anchor: TooltipRect,
    pub tooltip_width: f64,
    pub tooltip_height: f64,
    pub viewport_width: f64,
    pub viewport_height: f64,
    pub origin: (f64, f64),
    pub gap: Option<f64>,
    pub prefers_above: bool,
}

/// Centers the tooltip below small anchors and places it below the
/// pointer on large ones, flipping it above when there is no room.
/// Anchors that prefer the space above flip below instead.
pub fn tooltip_placement(input: &TooltipPlacementInput) -> TooltipPlacement {
    let TooltipPlacementInput {
        anchor,
        tooltip_width,
        tooltip_height,
        viewport_width,
        viewport_height,
        origin,
        gap,
        prefers_above,
    } = *input;
    let compact = anchor.width <= COMPACT_WIDTH_PX && anchor.height <= COMPACT_HEIGHT_PX;
    let center_x = if compact {
        anchor.left + anchor.width / 2.0
    } else {
        origin.0
    };
    let max_top = viewport_height - tooltip_height - VIEWPORT_MARGIN_PX;
    let gap = if compact {
        gap.filter(|gap| *gap != 0.0).unwrap_or(ANCHOR_GAP_PX)
    } else {
        ANCHOR_GAP_PX
    };
    let below_top = if compact {
        anchor.bottom() + gap
    } else {
        origin.1 + CURSOR_GAP_PX
    };
    let above_top = (if compact { anchor.top } else { origin.1 }) - gap - tooltip_height;
    let above = if prefers_above {
        above_top >= VIEWPORT_MARGIN_PX || below_top > max_top
    } else {
        below_top > max_top
    };
    let top = if above { above_top } else { below_top };
    let left = (center_x - tooltip_width / 2.0)
        .max(VIEWPORT_MARGIN_PX)
        .min(viewport_width - tooltip_width - VIEWPORT_MARGIN_PX);
    TooltipPlacement {
        left: left.round(),
        top: top.max(VIEWPORT_MARGIN_PX).min(max_top).round(),
        above,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::too_many_arguments)]
    fn placement(
        anchor: TooltipRect,
        tooltip_width: f64,
        tooltip_height: f64,
        viewport_width: f64,
        viewport_height: f64,
        origin: (f64, f64),
        gap: Option<f64>,
        prefers_above: bool,
    ) -> TooltipPlacement {
        tooltip_placement(&TooltipPlacementInput {
            anchor,
            tooltip_width,
            tooltip_height,
            viewport_width,
            viewport_height,
            origin,
            gap,
            prefers_above,
        })
    }

    fn anchor(id: u64, title: &str) -> TooltipAnchor {
        TooltipAnchor {
            id,
            title: title.to_string(),
            has_own_name: false,
            has_aria_label: false,
            has_aria_description: false,
            needs_tooltip: true,
            connected: true,
        }
    }

    #[test]
    fn resting_on_a_titled_element_holds_its_title_and_shows_after_the_delay() {
        let mut tooltips = TitleTooltips::new();
        let effects =
            tooltips.pointer_over(0.0, (10.0, 20.0), false, Some(anchor(1, "Hello")), false);
        assert_eq!(
            effects,
            vec![
                TooltipEffect::StripTitle { anchor: 1 },
                TooltipEffect::SetAria {
                    anchor: 1,
                    attribute: AriaAttribute::Label,
                    title: "Hello".to_string(),
                },
                TooltipEffect::ObserveTitle { anchor: 1 },
                TooltipEffect::ScheduleShow { delay_ms: 500.0 },
            ]
        );
        assert_eq!(
            tooltips.show_timer_fired(true, true),
            vec![TooltipEffect::Show {
                title: "Hello".to_string(),
                origin: (10.0, 20.0),
            }]
        );
        assert!(tooltips.is_visible());

        // Moving straight to another titled element shows its tooltip
        // without delay, and the first title goes back.
        let effects =
            tooltips.pointer_over(1000.0, (30.0, 40.0), false, Some(anchor(2, "Next")), false);
        assert_eq!(
            effects,
            vec![
                TooltipEffect::Hide,
                TooltipEffect::DisconnectObserver,
                TooltipEffect::ClearAria {
                    anchor: 1,
                    attribute: AriaAttribute::Label,
                },
                TooltipEffect::RestoreTitle {
                    anchor: 1,
                    title: "Hello".to_string(),
                },
                TooltipEffect::StripTitle { anchor: 2 },
                TooltipEffect::SetAria {
                    anchor: 2,
                    attribute: AriaAttribute::Label,
                    title: "Next".to_string(),
                },
                TooltipEffect::ObserveTitle { anchor: 2 },
                TooltipEffect::Show {
                    title: "Next".to_string(),
                    origin: (30.0, 40.0),
                },
            ]
        );
    }

    #[test]
    fn leaving_restores_the_title_unless_its_owner_changed_it() {
        let mut tooltips = TitleTooltips::new();
        tooltips.set_anchor(0.0, Some(anchor(1, "Hello")), false);
        // Leaving before the delay cancels the show.
        assert_eq!(
            tooltips.pointer_out(100.0, true, false),
            vec![
                TooltipEffect::CancelShowTimer,
                TooltipEffect::DisconnectObserver,
                TooltipEffect::ClearAria {
                    anchor: 1,
                    attribute: AriaAttribute::Label,
                },
                TooltipEffect::RestoreTitle {
                    anchor: 1,
                    title: "Hello".to_string(),
                },
            ]
        );

        let mut tooltips = TitleTooltips::new();
        tooltips.set_anchor(0.0, Some(anchor(1, "Hello")), false);
        let effects = tooltips.set_anchor(100.0, None, true);
        assert!(!effects
            .iter()
            .any(|effect| matches!(effect, TooltipEffect::RestoreTitle { .. })));

        // Touch pointers get no tooltip.
        let mut tooltips = TitleTooltips::new();
        assert_eq!(
            tooltips.pointer_over(0.0, (0.0, 0.0), true, Some(anchor(1, "Hello")), false),
            Vec::new()
        );
        assert_eq!(tooltips.anchor_id(), None);
    }

    #[test]
    fn a_press_suppresses_until_the_pointer_leaves() {
        let mut tooltips = TitleTooltips::new();
        tooltips.pointer_over(0.0, (0.0, 0.0), false, Some(anchor(1, "Hello")), false);
        tooltips.show_timer_fired(true, true);
        let effects = tooltips.suppress(false);
        assert!(effects.contains(&TooltipEffect::Hide));
        assert!(effects.contains(&TooltipEffect::RestoreTitle {
            anchor: 1,
            title: "Hello".to_string(),
        }));
        // Moving on holds the title again so the native tooltip stays
        // hidden, but nothing shows.
        let effects = tooltips.pointer_move((5.0, 5.0), Some("Hello"));
        assert!(effects.contains(&TooltipEffect::StripTitle { anchor: 1 }));
        assert!(!tooltips.is_visible());
        // Leaving clears the suppression for the next anchor.
        tooltips.pointer_out(100.0, true, false);
        let effects =
            tooltips.pointer_over(200.0, (0.0, 0.0), false, Some(anchor(2, "Next")), false);
        assert!(effects.contains(&TooltipEffect::ScheduleShow { delay_ms: 500.0 }));
    }

    #[test]
    fn title_changes_update_or_hide_the_tooltip() {
        let mut tooltips = TitleTooltips::new();
        tooltips.pointer_over(0.0, (0.0, 0.0), false, Some(anchor(1, "Hello")), false);
        tooltips.show_timer_fired(true, true);
        assert_eq!(
            tooltips.title_mutated(600.0, Some("Changed"), true, true),
            vec![
                TooltipEffect::StripTitle { anchor: 1 },
                TooltipEffect::SetAria {
                    anchor: 1,
                    attribute: AriaAttribute::Label,
                    title: "Changed".to_string(),
                },
                TooltipEffect::UpdateText {
                    title: "Changed".to_string()
                },
            ]
        );
        // An emptied title hides the tooltip.
        let effects = tooltips.title_mutated(700.0, Some(""), true, true);
        assert!(effects.contains(&TooltipEffect::Hide));
        // A title that comes back after the delay shows at once.
        let effects = tooltips.title_mutated(800.0, Some("Back"), true, true);
        assert!(effects.contains(&TooltipEffect::Show {
            title: "Back".to_string(),
            origin: (0.0, 0.0),
        }));
        // Removing the title leaves nothing to restore.
        let effects = tooltips.title_mutated(900.0, None, true, true);
        assert_eq!(tooltips.anchor_id(), None);
        assert!(!effects
            .iter()
            .any(|effect| matches!(effect, TooltipEffect::RestoreTitle { .. })));
    }

    #[test]
    fn anchors_aria_and_truncation_rules() {
        assert_eq!(find_anchor(true, None), AnchorChoice::Current);
        assert_eq!(
            find_anchor(true, Some((1, "", true))),
            AnchorChoice::Current
        );
        assert_eq!(
            find_anchor(true, Some((2, "Inner", false))),
            AnchorChoice::Titled(2)
        );
        // An empty title hides the tooltips of its ancestors.
        assert_eq!(
            find_anchor(false, Some((2, "  ", false))),
            AnchorChoice::None
        );

        assert!(has_own_name(false, false, 0, None, "Text"));
        assert!(has_own_name(false, false, 1, None, ""));
        assert!(has_own_name(false, false, 0, Some("Alt"), ""));
        assert!(!has_own_name(false, false, 0, Some(""), "  "));

        assert!(needs_tooltip(false, 10.0, 10.0, 10.0, 10.0));
        assert!(!needs_tooltip(true, 11.0, 10.0, 11.0, 10.0));
        assert!(needs_tooltip(true, 12.0, 10.0, 10.0, 10.0));

        // An element with its own name mirrors the title as a description,
        // unless it already has one.
        let mut named = anchor(1, "Hello");
        named.has_own_name = true;
        let mut tooltips = TitleTooltips::new();
        let effects = tooltips.set_anchor(0.0, Some(named.clone()), false);
        assert!(effects.contains(&TooltipEffect::SetAria {
            anchor: 1,
            attribute: AriaAttribute::Description,
            title: "Hello".to_string(),
        }));
        named.has_aria_description = true;
        let mut tooltips = TitleTooltips::new();
        let effects = tooltips.set_anchor(0.0, Some(named), false);
        assert!(!effects
            .iter()
            .any(|effect| matches!(effect, TooltipEffect::SetAria { .. })));
    }

    #[test]
    fn placement_centers_on_small_anchors_and_flips_without_room() {
        let small = TooltipRect {
            left: 100.0,
            top: 50.0,
            width: 40.0,
            height: 20.0,
        };
        assert_eq!(
            placement(small, 80.0, 30.0, 800.0, 600.0, (0.0, 0.0), None, false),
            TooltipPlacement {
                left: 80.0,
                top: 76.0,
                above: false,
            }
        );
        // No room below flips it above.
        let low = TooltipRect {
            top: 560.0,
            ..small
        };
        assert_eq!(
            placement(low, 80.0, 30.0, 800.0, 600.0, (0.0, 0.0), None, false),
            TooltipPlacement {
                left: 80.0,
                top: 524.0,
                above: true,
            }
        );
        // Anchors that prefer above open there, and flip below without room.
        assert!(placement(small, 80.0, 30.0, 800.0, 600.0, (0.0, 0.0), None, true).above);
        let high = TooltipRect { top: 10.0, ..small };
        assert!(!placement(high, 80.0, 30.0, 800.0, 600.0, (0.0, 0.0), None, true).above);
        // Large anchors open at the pointer instead of centering.
        let large = TooltipRect {
            left: 0.0,
            top: 0.0,
            width: 800.0,
            height: 400.0,
        };
        assert_eq!(
            placement(
                large,
                80.0,
                30.0,
                800.0,
                600.0,
                (200.0, 100.0),
                Some(50.0),
                false
            ),
            TooltipPlacement {
                left: 160.0,
                top: 118.0,
                above: false,
            }
        );
        // The left edge stays inside the viewport margin.
        let edge = TooltipRect { left: 0.0, ..small };
        assert_eq!(
            placement(edge, 80.0, 30.0, 800.0, 600.0, (0.0, 0.0), None, false).left,
            8.0
        );
    }
}
