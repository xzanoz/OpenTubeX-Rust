//! Port of `src/renderer/helpers/fullscreenDocks.js`.
//! The unit tests below mirror `tests/unit/fullscreen-docks.test.mjs`.
//!
//! The docks divide the player height between them by weight rather than by
//! pixels, so opening or closing one reflows the others without measuring
//! anything. Collapsing a dock hands its weight to a neighbor and remembers
//! what it had, so expanding it again can take that weight back.
//!
//! The JavaScript `weights` and `collapsedState` records are ordered pairs
//! here, keyed by dock name. A dock missing from `weights` reads as `NaN`,
//! as a missing record entry does in JavaScript.

pub const FULLSCREEN_DOCK_COLLAPSED_HEIGHT: f64 = 60.0;
pub const FULLSCREEN_DOCK_OUTER_INSET: f64 = 12.0;
pub const FULLSCREEN_DOCK_GAP: f64 = 12.0;

/// What a collapsed dock remembers: who it lent its weight to, and how much
/// weight it had.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollapsedDock<'a> {
    pub neighbor: &'a str,
    pub weight: f64,
}

/// Dock weights by name, in the order the caller keeps them.
pub type DockWeights<'a> = Vec<(&'a str, f64)>;

/// Collapsed state by dock name; `None` for an expanded dock.
pub type DockCollapsedState<'a> = Vec<(&'a str, Option<CollapsedDock<'a>>)>;

fn weight_of(weights: &[(&str, f64)], dock: &str) -> f64 {
    weights
        .iter()
        .find(|(name, _)| *name == dock)
        .map_or(f64::NAN, |(_, weight)| *weight)
}

fn set_weight<'a>(weights: &mut DockWeights<'a>, dock: &'a str, weight: f64) {
    match weights.iter_mut().find(|(name, _)| *name == dock) {
        Some(entry) => entry.1 = weight,
        None => weights.push((dock, weight)),
    }
}

fn collapsed_of<'a>(
    collapsed_state: &[(&str, Option<CollapsedDock<'a>>)],
    dock: &str,
) -> Option<CollapsedDock<'a>> {
    collapsed_state
        .iter()
        .find(|(name, _)| *name == dock)
        .and_then(|(_, state)| *state)
}

fn set_collapsed<'a>(
    collapsed_state: &mut DockCollapsedState<'a>,
    dock: &'a str,
    state: Option<CollapsedDock<'a>>,
) {
    match collapsed_state.iter_mut().find(|(name, _)| *name == dock) {
        Some(entry) => entry.1 = state,
        None => collapsed_state.push((dock, state)),
    }
}

/// The weight a dock occupies while collapsed, i.e. just its header.
pub fn get_fullscreen_dock_collapsed_weight(
    open_docks: &[&str],
    dock: &str,
    weights: &[(&str, f64)],
    container_height: f64,
) -> f64 {
    let index = open_docks.iter().position(|name| *name == dock);
    // A dock that is not open has index -1 in JavaScript, which only counts
    // as an edge when there are no open docks at all.
    let at_edge = match index {
        Some(index) => index == 0 || index == open_docks.len() - 1,
        None => open_docks.is_empty(),
    };
    let panel_chrome = if at_edge {
        FULLSCREEN_DOCK_OUTER_INSET + FULLSCREEN_DOCK_GAP / 2.0
    } else {
        FULLSCREEN_DOCK_GAP
    };
    let total_weight: f64 = open_docks.iter().map(|name| weight_of(weights, name)).sum();

    (FULLSCREEN_DOCK_COLLAPSED_HEIGHT + panel_chrome) / container_height * total_weight
}

/// The dock a collapsing dock hands its weight to: the nearest one that is
/// still expanded. Piling the weight onto an already collapsed neighbor
/// would render that one expanded again while it still counts as collapsed,
/// and would leave nothing to restore from.
///
/// Returns `None` when every other open dock is already collapsed, as there
/// is then nothing left to give the freed height to.
pub fn get_fullscreen_dock_collapse_neighbor<'a>(
    open_docks: &[&'a str],
    dock: &str,
    collapsed_state: &[(&str, Option<CollapsedDock<'a>>)],
) -> Option<&'a str> {
    let index = open_docks.iter().position(|name| *name == dock);
    let candidates = index
        .and_then(|index| open_docks.get(index + 1))
        .into_iter()
        .chain(
            index
                .and_then(|index| index.checked_sub(1))
                .and_then(|index| open_docks.get(index)),
        )
        .chain(open_docks.iter());
    candidates
        .copied()
        .find(|name| *name != dock && collapsed_of(collapsed_state, name).is_none())
}

/// Weight differences below this are rounding noise rather than real height.
const WEIGHT_EPSILON: f64 = 1e-9;

/// The docks a collapsed dock's weight was handed down through, nearest
/// first. Collapsing lends weight to a neighbor, and collapsing that
/// neighbor lends it on again, so reclaiming has to follow the same path
/// back. Guards against a cycle, which two docks that were collapsed onto
/// each other can form.
fn get_fullscreen_dock_loan_chain<'a>(
    preferred_donor: Option<&'a str>,
    collapsed_state: &[(&str, Option<CollapsedDock<'a>>)],
) -> Vec<&'a str> {
    let mut chain = Vec::new();
    let mut name = preferred_donor;
    while let Some(current) = name {
        if chain.contains(&current) {
            break;
        }
        chain.push(current);
        name = collapsed_of(collapsed_state, current).map(|state| state.neighbor);
    }
    chain
}

/// Frees up to `amount` of weight from the other open docks and reports how
/// much it could free. Mutates `weights`, and `collapsed_state` when a loan
/// has to be charged against a borrower that cannot pay it out of its live
/// weight.
///
/// The donors keep at least their collapsed size. A dock that was collapsed
/// after lending its weight out has already passed it on, so charging it
/// again would drive it below zero and invert the whole stack.
pub fn take_fullscreen_dock_weight<'a>(
    open_docks: &[&'a str],
    dock: &str,
    amount: f64,
    weights: &mut DockWeights<'a>,
    collapsed_state: &mut DockCollapsedState<'a>,
    container_height: f64,
    preferred_donor: Option<&'a str>,
) -> f64 {
    let mut donors: Vec<(&str, f64)> = open_docks
        .iter()
        .filter(|name| **name != dock)
        .map(|name| {
            let spare = (weight_of(weights, name)
                - get_fullscreen_dock_collapsed_weight(
                    open_docks,
                    name,
                    weights,
                    container_height,
                ))
            .max(0.0);
            (*name, spare)
        })
        .collect();

    // A lone dock fills the height whatever its weight, so there is nothing
    // to reclaim from and nothing to take into account: hand it the weight
    // outright, ready for the next dock that opens alongside it.
    if donors.is_empty() {
        return amount;
    }

    let mut remaining = amount;

    // Walk the chain of loans: the dock this one lent to pays first, then
    // whoever that dock lent to when it was collapsed in turn, and so on.
    // Following the chain is what keeps the weight moving back along the
    // path it took, instead of being reclaimed from docks that never
    // received any of it.
    for name in get_fullscreen_dock_loan_chain(preferred_donor, collapsed_state) {
        if remaining <= WEIGHT_EPSILON {
            break;
        }
        let Some(donor) = donors.iter_mut().find(|(donor, _)| *donor == name) else {
            continue;
        };

        let paid = donor.1.min(remaining);
        let weight = weight_of(weights, name) - paid;
        set_weight(weights, name, weight);
        donor.1 -= paid;
        remaining -= paid;

        // A borrower that was collapsed in the meantime has already handed
        // the weight on and cannot pay out of its live weight. Charge what
        // it still owes against what it remembers being owed, otherwise it
        // would later reclaim weight that stopped being its own and squeeze
        // another dock down to nothing that no double click can undo.
        if remaining > WEIGHT_EPSILON {
            if let Some(mut borrower_state) = collapsed_of(collapsed_state, name) {
                borrower_state.weight = weight.max(borrower_state.weight - remaining);
                set_collapsed(collapsed_state, name, Some(borrower_state));
            }
        }
    }

    if remaining <= WEIGHT_EPSILON {
        return amount;
    }

    let total_spare: f64 = donors
        .iter()
        .filter(|(_, spare)| *spare > 0.0)
        .map(|(_, spare)| spare)
        .sum();
    if total_spare == 0.0 {
        return amount - remaining;
    }

    let taken = remaining.min(total_spare);
    for (name, spare) in donors.iter().filter(|(_, spare)| *spare > 0.0) {
        let weight = weight_of(weights, name) - taken * spare / total_spare;
        set_weight(weights, name, weight);
    }

    amount - remaining + taken
}

/// Collapses the dock to its header, or expands it back. Mutates `weights`
/// and `collapsed_state`, and reports whether anything changed.
pub fn toggle_fullscreen_dock_collapsed<'a>(
    open_docks: &[&'a str],
    dock: &'a str,
    weights: &mut DockWeights<'a>,
    collapsed_state: &mut DockCollapsedState<'a>,
    container_height: f64,
) -> bool {
    if !open_docks.contains(&dock) {
        return false;
    }

    // Expanding stays available even once the dock is the only one left
    // open: the siblings it was collapsed next to may have been closed in
    // the meantime, and it has to be able to take its remembered height
    // back before they reopen.
    if let Some(saved_state) = collapsed_of(collapsed_state, dock) {
        set_collapsed(collapsed_state, dock, None);
        let reclaimed = take_fullscreen_dock_weight(
            open_docks,
            dock,
            saved_state.weight - weight_of(weights, dock),
            weights,
            collapsed_state,
            container_height,
            Some(saved_state.neighbor),
        );
        let weight = weight_of(weights, dock) + reclaimed;
        set_weight(weights, dock, weight);
        return true;
    }

    // Collapsing needs somewhere to put the freed height, so it needs a
    // sibling.
    if open_docks.len() < 2 {
        return false;
    }

    let Some(neighbor) = get_fullscreen_dock_collapse_neighbor(open_docks, dock, collapsed_state)
    else {
        return false;
    };

    let collapsed_weight =
        get_fullscreen_dock_collapsed_weight(open_docks, dock, weights, container_height);
    let weight = weight_of(weights, dock);
    set_collapsed(
        collapsed_state,
        dock,
        Some(CollapsedDock { neighbor, weight }),
    );
    let neighbor_weight = weight_of(weights, neighbor) + weight - collapsed_weight;
    set_weight(weights, neighbor, neighbor_weight);
    set_weight(weights, dock, collapsed_weight);

    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTAINER_HEIGHT: f64 = 1080.0;

    struct Stack<'a> {
        open_docks: Vec<&'a str>,
        weights: DockWeights<'a>,
        collapsed_state: DockCollapsedState<'a>,
    }

    fn create_stack<'a>(open_docks: &[&'a str]) -> Stack<'a> {
        Stack {
            open_docks: open_docks.to_vec(),
            weights: open_docks.iter().map(|dock| (*dock, 1.0)).collect(),
            collapsed_state: open_docks.iter().map(|dock| (*dock, None)).collect(),
        }
    }

    fn toggle(stack: &mut Stack, dock: &'static str) -> bool {
        toggle_fullscreen_dock_collapsed(
            &stack.open_docks.clone(),
            dock,
            &mut stack.weights,
            &mut stack.collapsed_state,
            CONTAINER_HEIGHT,
        )
    }

    fn weight(stack: &Stack, dock: &str) -> f64 {
        weight_of(&stack.weights, dock)
    }

    // Mirrors tests/unit/fullscreen-docks.test.mjs.
    #[test]
    fn collapsing_a_dock_hands_its_height_to_a_neighbor_and_expanding_takes_it_back() {
        let mut stack = create_stack(&["metadata", "transcript"]);

        assert!(toggle(&mut stack, "metadata"));
        assert_eq!(
            weight(&stack, "metadata"),
            get_fullscreen_dock_collapsed_weight(
                &stack.open_docks,
                "metadata",
                &stack.weights,
                CONTAINER_HEIGHT
            )
        );
        assert!(weight(&stack, "transcript") > 1.0);
        assert_eq!(
            collapsed_of(&stack.collapsed_state, "metadata").map(|state| state.neighbor),
            Some("transcript")
        );

        assert!(toggle(&mut stack, "metadata"));
        assert_eq!(collapsed_of(&stack.collapsed_state, "metadata"), None);
        assert_eq!(stack.weights, [("metadata", 1.0), ("transcript", 1.0)]);
    }

    #[test]
    fn a_collapsing_dock_skips_neighbors_that_are_already_collapsed() {
        let mut stack = create_stack(&["metadata", "transcript", "comments"]);

        toggle(&mut stack, "transcript");
        assert_eq!(
            collapsed_of(&stack.collapsed_state, "transcript").map(|state| state.neighbor),
            Some("comments")
        );

        // Metadata's nearest neighbor is collapsed, so it must look further
        // along.
        toggle(&mut stack, "metadata");
        assert_eq!(
            collapsed_of(&stack.collapsed_state, "metadata").map(|state| state.neighbor),
            Some("comments")
        );
        assert!(
            weight(&stack, "transcript") < 0.5,
            "the collapsed dock stays collapsed"
        );
    }

    #[test]
    fn the_last_expanded_dock_cannot_be_collapsed() {
        let mut stack = create_stack(&["metadata", "transcript"]);

        toggle(&mut stack, "metadata");
        assert_eq!(
            get_fullscreen_dock_collapse_neighbor(
                &stack.open_docks,
                "transcript",
                &stack.collapsed_state
            ),
            None
        );
        assert!(!toggle(&mut stack, "transcript"));
        assert_eq!(collapsed_of(&stack.collapsed_state, "transcript"), None);
    }

    #[test]
    fn expanding_a_dock_never_drives_another_one_below_its_collapsed_height() {
        let mut stack = create_stack(&["metadata", "transcript", "comments"]);

        // Metadata lends its height to transcript, which then lends
        // everything it has, its own share plus the borrowed one, on to
        // comments.
        toggle(&mut stack, "metadata");
        toggle(&mut stack, "transcript");

        // Expanding metadata used to reclaim its height from transcript,
        // which no longer had it, leaving transcript with a negative weight
        // so the docks overlapped and rendered upside down.
        toggle(&mut stack, "metadata");

        for dock in &stack.open_docks {
            assert!(
                weight(&stack, dock)
                    >= get_fullscreen_dock_collapsed_weight(
                        &stack.open_docks,
                        dock,
                        &stack.weights,
                        CONTAINER_HEIGHT
                    ) - 1e-9,
                "{dock} shrank below its collapsed height: {}",
                weight(&stack, dock)
            );
        }
        assert_eq!(weight(&stack, "metadata"), 1.0);

        // The stack still lays out top to bottom without overlaps.
        let total_weight: f64 = stack
            .open_docks
            .iter()
            .map(|dock| weight(&stack, dock))
            .sum();
        let mut weight_before = 0.0;
        for dock in &stack.open_docks {
            let start = weight_before / total_weight;
            let end = (weight_before + weight(&stack, dock)) / total_weight;
            assert!(start < end, "{dock} has no height");
            weight_before += weight(&stack, dock);
        }
    }

    #[test]
    fn any_collapse_and_expand_order_restores_the_layout_it_started_from() {
        fn permutations<'a>(items: &[&'a str]) -> Vec<Vec<&'a str>> {
            if items.len() <= 1 {
                return vec![items.to_vec()];
            }
            items
                .iter()
                .enumerate()
                .flat_map(|(index, item)| {
                    let rest: Vec<&str> = items
                        .iter()
                        .enumerate()
                        .filter(|(other, _)| *other != index)
                        .map(|(_, name)| *name)
                        .collect();
                    permutations(&rest)
                        .into_iter()
                        .map(|mut rest| {
                            rest.insert(0, item);
                            rest
                        })
                        .collect::<Vec<_>>()
                })
                .collect()
        }

        let open_docks = ["metadata", "transcript", "comments", "playlist"];
        // An unevenly resized stack, as the divider drags leave it.
        let start: DockWeights = vec![
            ("metadata", 1.4),
            ("transcript", 0.7),
            ("comments", 1.9),
            ("playlist", 1.0),
        ];
        let start_total: f64 = start.iter().map(|(_, weight)| weight).sum();

        for collapse_order in permutations(&open_docks) {
            for count in 1..open_docks.len() {
                let collapsed = &collapse_order[..count];
                for expand_order in permutations(collapsed) {
                    let mut stack = Stack {
                        open_docks: open_docks.to_vec(),
                        weights: start.clone(),
                        collapsed_state: open_docks.iter().map(|dock| (*dock, None)).collect(),
                    };
                    for dock in collapsed {
                        toggle(&mut stack, dock);
                    }
                    for dock in &expand_order {
                        toggle(&mut stack, dock);
                    }

                    let total: f64 = stack.weights.iter().map(|(_, weight)| weight).sum();
                    for dock in open_docks {
                        let start_weight = weight_of(&start, dock);
                        assert!(
                            (weight(&stack, dock) / total - start_weight / start_total).abs()
                                < 1e-9,
                            "collapse {collapsed:?} then expand {expand_order:?} left {dock} \
                             at {:.4} instead of {:.4}",
                            weight(&stack, dock) / total,
                            start_weight / start_total
                        );
                        assert_eq!(
                            collapsed_of(&stack.collapsed_state, dock),
                            None,
                            "{dock} kept a stale collapsed flag"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_collapsed_dock_can_still_be_expanded_after_its_sibling_is_closed() {
        let mut stack = create_stack(&["metadata", "transcript"]);

        toggle(&mut stack, "metadata");

        // The user closes the transcript panel outright, leaving the
        // collapsed metadata dock on its own. A lone dock fills the height
        // whatever its weight, so nothing looks wrong until a second dock
        // opens again, at which point it must not snap back to the sliver
        // it was collapsed to.
        stack.open_docks = vec!["metadata"];
        assert!(toggle(&mut stack, "metadata"));
        assert_eq!(collapsed_of(&stack.collapsed_state, "metadata"), None);
        assert_eq!(weight(&stack, "metadata"), 1.0);
    }

    #[test]
    fn a_lone_dock_cannot_be_collapsed_as_there_is_nowhere_to_put_its_height() {
        let mut stack = create_stack(&["metadata"]);

        assert!(!toggle(&mut stack, "metadata"));
        assert_eq!(collapsed_of(&stack.collapsed_state, "metadata"), None);
        assert_eq!(weight(&stack, "metadata"), 1.0);
    }
}
