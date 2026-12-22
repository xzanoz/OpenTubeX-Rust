//! Port of `src/renderer/helpers/player/controlFocus.js`.
//!
//! Caller boundary: the caller reads the live DOM into [`ControlNode`]
//! trees (tag, classes, children) and focuses the element a decision
//! names; this records where the focused control lies below the player
//! root so the same control is found again after Shaka rebuilds every
//! control element, and decides the restore.

/// One element of the control tree, as the caller reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ControlNode {
    pub tag_name: String,
    pub classes: Vec<String>,
    pub children: Vec<ControlNode>,
}

impl ControlNode {
    pub fn new(tag_name: &str, classes: &[&str], children: Vec<ControlNode>) -> Self {
        ControlNode {
            tag_name: tag_name.to_string(),
            classes: classes.iter().map(|class| class.to_string()).collect(),
            children,
        }
    }
}

/// One step of a recorded focus path: the element's key and how many
/// earlier siblings share it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlPathEntry {
    pub key: String,
    pub index: usize,
}

/// Shaka and the custom controls give each element its identifying class
/// first; later classes are state such as `shaka-hidden`.
pub fn control_key(element: &ControlNode) -> String {
    match element.classes.first() {
        Some(name) => format!("{}.{}", element.tag_name, name),
        None => element.tag_name.clone(),
    }
}

/// Records where the focused element lies below `root`, so the same
/// control can be found again after a rebuild. `focused` is the child
/// index path from `root` to the focused element; `None`, an empty path
/// (the root itself), or a path leaving the tree mirrors the original's
/// `null`.
pub fn get_focused_control_path(
    root: &ControlNode,
    focused: Option<&[usize]>,
) -> Option<Vec<ControlPathEntry>> {
    let focused = focused.filter(|path| !path.is_empty())?;
    let mut path = Vec::new();
    let mut parent = root;
    for &child_index in focused {
        let element = parent.children.get(child_index)?;
        let key = control_key(element);
        let index = parent.children[..child_index]
            .iter()
            .filter(|sibling| control_key(sibling) == key)
            .count();
        path.push(ControlPathEntry { key, index });
        parent = element;
    }
    Some(path)
}

/// Resolves `path` below `parent`, returning the child index path of the
/// element it names, or `None` when any step is gone.
fn resolve_path(parent: &ControlNode, path: &[ControlPathEntry]) -> Option<Vec<usize>> {
    let mut indices = Vec::new();
    let mut element = parent;
    for entry in path {
        let mut count = 0;
        let (child_index, child) = element.children.iter().enumerate().find(|(_, child)| {
            if control_key(child) != entry.key {
                return false;
            }
            let matches = count == entry.index;
            count += 1;
            matches
        })?;
        indices.push(child_index);
        element = child;
    }
    Some(indices)
}

/// Every descendant of `root` (not `root` itself, as with
/// `querySelectorAll`) matching `tag.class`, as child index paths.
fn find_anchors(root: &ControlNode, tag: &str, class: &str) -> Vec<Vec<usize>> {
    fn walk(
        node: &ControlNode,
        tag: &str,
        class: &str,
        prefix: &mut Vec<usize>,
        found: &mut Vec<Vec<usize>>,
    ) {
        for (index, child) in node.children.iter().enumerate() {
            prefix.push(index);
            if child.tag_name == tag && child.classes.iter().any(|name| name == class) {
                found.push(prefix.clone());
            }
            walk(child, tag, class, prefix, found);
            prefix.pop();
        }
    }
    let mut found = Vec::new();
    walk(root, tag, class, &mut Vec::new(), &mut found);
    found
}

fn node_at<'a>(root: &'a ControlNode, indices: &[usize]) -> Option<&'a ControlNode> {
    indices
        .iter()
        .try_fold(root, |node, &index| node.children.get(index))
}

/// Finds the control at `path`, also when a menu it lies in has moved,
/// such as into the phone layout's sheet, by starting at the outermost
/// element on the path that `root` contains only once. Returns the
/// control's child index path below `root`.
pub fn find_control(root: &ControlNode, path: &[ControlPathEntry]) -> Option<Vec<usize>> {
    if let Some(found) = resolve_path(root, path) {
        return Some(found);
    }
    for level in 0..path.len().saturating_sub(1) {
        let key = &path[level].key;
        let Some(dot) = key.find('.') else { continue };
        let anchors = find_anchors(root, &key[..dot], &key[dot + 1..]);
        if anchors.len() != 1 {
            continue;
        }
        let anchor = node_at(root, &anchors[0])?;
        if let Some(rest) = resolve_path(anchor, &path[level + 1..]) {
            let mut found = anchors.into_iter().next().expect("one anchor");
            found.extend(rest);
            return Some(found);
        }
    }
    None
}

/// Where focus currently sits, as the caller reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveFocus {
    /// Nothing, or the document body, is focused.
    NoneOrBody,
    /// The focused element is inside the player root.
    InsideRoot,
    /// Focus has moved out of the root in the meantime; it stays there.
    OutsideRoot,
}

/// One restore candidate: the found control, then the fallback control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusCandidate {
    /// The candidate is the element already focused.
    pub is_active: bool,
    /// The candidate is an `HTMLElement` (only those can be focused).
    pub is_html_element: bool,
    /// The candidate is rendered, not hidden by a closed menu.
    pub is_rendered: bool,
    /// Focusing it actually moves focus, as the caller verifies after.
    pub focus_succeeds: bool,
}

/// What restoring focus does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreFocus {
    /// Leave focus exactly as it is.
    Keep,
    /// Focus the candidate at this index (0 found, 1 fallback), with
    /// `preventScroll`, then verify as the original does.
    Focus(usize),
}

/// Decides restoring focus to the control at the recorded path, or the
/// fallback control when it is gone or hidden, such as an item of a menu
/// the rebuild closed. `candidates` holds the found control and the
/// fallback, each `None` when absent.
pub fn restore_control_focus(
    root_present: bool,
    path_present: bool,
    active: ActiveFocus,
    candidates: [Option<FocusCandidate>; 2],
) -> RestoreFocus {
    if !root_present || !path_present || active == ActiveFocus::OutsideRoot {
        return RestoreFocus::Keep;
    }
    for (index, candidate) in candidates.into_iter().enumerate() {
        let Some(candidate) = candidate else { continue };
        if candidate.is_active {
            return RestoreFocus::Keep;
        }
        if candidate.is_html_element && candidate.is_rendered && candidate.focus_succeeds {
            return RestoreFocus::Focus(index);
        }
    }
    RestoreFocus::Keep
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(class: &str) -> ControlNode {
        ControlNode::new("BUTTON", &[class], Vec::new())
    }

    fn player() -> ControlNode {
        ControlNode::new(
            "DIV",
            &["ftVideoPlayer"],
            vec![
                ControlNode::new(
                    "DIV",
                    &["shaka-controls-button-panel"],
                    vec![button("shaka-play-button"), button("shaka-mute-button")],
                ),
                ControlNode::new(
                    "DIV",
                    &["shaka-overflow-menu"],
                    vec![button("shaka-overflow-menu-button")],
                ),
            ],
        )
    }

    #[test]
    fn records_the_focused_control_path_with_sibling_indices() {
        let root = player();
        assert_eq!(
            get_focused_control_path(&root, Some(&[0, 1])),
            Some(vec![
                ControlPathEntry {
                    key: "DIV.shaka-controls-button-panel".to_string(),
                    index: 0,
                },
                ControlPathEntry {
                    key: "BUTTON.shaka-mute-button".to_string(),
                    index: 0,
                },
            ])
        );
        // Same-key siblings are counted; state classes do not change the key.
        let mut twins = player();
        twins.children[0].children[1] =
            ControlNode::new("BUTTON", &["shaka-play-button", "shaka-hidden"], Vec::new());
        let path = get_focused_control_path(&twins, Some(&[0, 1])).unwrap();
        assert_eq!(path[1].index, 1);
        assert_eq!(find_control(&twins, &path), Some(vec![0, 1]));
    }

    #[test]
    fn no_path_for_the_root_itself_or_outside_it() {
        let root = player();
        assert_eq!(get_focused_control_path(&root, None), None);
        assert_eq!(get_focused_control_path(&root, Some(&[])), None);
        assert_eq!(get_focused_control_path(&root, Some(&[9])), None);
        assert_eq!(
            control_key(&ControlNode::new("DIV", &[], Vec::new())),
            "DIV"
        );
    }

    #[test]
    fn finds_a_control_whose_menu_has_moved() {
        let root = player();
        let path = get_focused_control_path(&root, Some(&[1, 0])).unwrap();
        // The overflow menu moved into a sheet wrapper elsewhere in root.
        let moved = ControlNode::new(
            "DIV",
            &["ftVideoPlayer"],
            vec![
                root.children[0].clone(),
                ControlNode::new("DIV", &["phone-sheet"], vec![root.children[1].clone()]),
            ],
        );
        assert_eq!(find_control(&moved, &path), Some(vec![1, 0, 0]));
        // Gone entirely, and ambiguous anchors, find nothing.
        let gone = ControlNode::new("DIV", &["ftVideoPlayer"], vec![root.children[0].clone()]);
        assert_eq!(find_control(&gone, &path), None);
        let doubled = ControlNode::new(
            "DIV",
            &["ftVideoPlayer"],
            vec![
                ControlNode::new("DIV", &["sheet-a"], vec![root.children[1].clone()]),
                ControlNode::new("DIV", &["sheet-b"], vec![root.children[1].clone()]),
            ],
        );
        assert_eq!(find_control(&doubled, &path), None);
    }

    #[test]
    fn restore_decision_branches() {
        let focusable = FocusCandidate {
            is_active: false,
            is_html_element: true,
            is_rendered: true,
            focus_succeeds: true,
        };
        let hidden = FocusCandidate {
            is_rendered: false,
            ..focusable
        };
        let active = FocusCandidate {
            is_active: true,
            ..focusable
        };
        let failed = FocusCandidate {
            focus_succeeds: false,
            ..focusable
        };

        // No root, no path, or focus moved out: keep.
        assert_eq!(
            restore_control_focus(
                false,
                true,
                ActiveFocus::InsideRoot,
                [Some(focusable), None]
            ),
            RestoreFocus::Keep
        );
        assert_eq!(
            restore_control_focus(
                true,
                false,
                ActiveFocus::InsideRoot,
                [Some(focusable), None]
            ),
            RestoreFocus::Keep
        );
        assert_eq!(
            restore_control_focus(
                true,
                true,
                ActiveFocus::OutsideRoot,
                [Some(focusable), None]
            ),
            RestoreFocus::Keep
        );
        // Already focused, hidden with a focusable fallback, and a focus
        // call that does not take all fall through as in the original.
        assert_eq!(
            restore_control_focus(
                true,
                true,
                ActiveFocus::InsideRoot,
                [Some(active), Some(focusable)]
            ),
            RestoreFocus::Keep
        );
        assert_eq!(
            restore_control_focus(
                true,
                true,
                ActiveFocus::NoneOrBody,
                [Some(hidden), Some(focusable)]
            ),
            RestoreFocus::Focus(1)
        );
        assert_eq!(
            restore_control_focus(
                true,
                true,
                ActiveFocus::InsideRoot,
                [Some(failed), Some(focusable)]
            ),
            RestoreFocus::Focus(1)
        );
        assert_eq!(
            restore_control_focus(true, true, ActiveFocus::InsideRoot, [Some(focusable), None]),
            RestoreFocus::Focus(0)
        );
        assert_eq!(
            restore_control_focus(true, true, ActiveFocus::InsideRoot, [None, None]),
            RestoreFocus::Keep
        );
    }
}
