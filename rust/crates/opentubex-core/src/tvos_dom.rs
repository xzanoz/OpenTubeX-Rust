//! Port of `src/tvos/runtime/dom.js`: an inert document. Shared modules
//! that the core loads touch the DOM while they load, for styles,
//! listeners and media queries; the tvOS app draws its interface
//! natively, so nothing here renders.
//!
//! Caller boundary: event listeners (`EventTarget`, ported with the
//! tvOS events runtime) stay with the caller; nodes are arena ids here
//! instead of object references. Everything else mirrors the original:
//! the tree moves nodes between parents, and queries find nothing.

/// A class list: an insertion-ordered set of names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClassList {
    names: Vec<String>,
}

impl ClassList {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, names: &[&str]) {
        for name in names {
            if !self.names.iter().any(|existing| existing == name) {
                self.names.push(name.to_string());
            }
        }
    }

    pub fn remove(&mut self, names: &[&str]) {
        self.names
            .retain(|existing| !names.contains(&existing.as_str()));
    }

    pub fn contains(&self, name: &str) -> bool {
        self.names.iter().any(|existing| existing == name)
    }

    /// Toggles a name, or forces it present or absent; returns whether
    /// it is present afterwards.
    pub fn toggle(&mut self, name: &str, force: Option<bool>) -> bool {
        let add = force.unwrap_or(!self.contains(name));
        if add {
            self.add(&[name]);
        } else {
            self.remove(&[name]);
        }
        add
    }

    /// Replaces a name, keeping no order promise beyond the set's: the
    /// new name goes last. `false` when the old name was absent.
    pub fn replace(&mut self, old_name: &str, new_name: &str) -> bool {
        if !self.contains(old_name) {
            return false;
        }
        self.remove(&[old_name]);
        self.add(&[new_name]);
        true
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub fn value(&self) -> String {
        self.names.join(" ")
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }
}

/// Inline style properties by name, in assignment order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    properties: Vec<(String, String)>,
}

impl Style {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_property(&mut self, name: &str, value: &str) {
        if let Some(existing) = self.properties.iter_mut().find(|(key, _)| key == name) {
            existing.1 = value.to_string();
        } else {
            self.properties.push((name.to_string(), value.to_string()));
        }
    }

    pub fn get_property_value(&self, name: &str) -> &str {
        self.properties
            .iter()
            .find(|(key, _)| key == name)
            .map_or("", |(_, value)| value.as_str())
    }

    pub fn remove_property(&mut self, name: &str) {
        self.properties.retain(|(key, _)| key != name);
    }
}

/// A DOM failure, with the original's `DOMException` name and message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DomError {
    pub name: &'static str,
    pub message: &'static str,
}

pub const HIERARCHY_REQUEST_ERROR: DomError = DomError {
    name: "HierarchyRequestError",
    message: "A node cannot be inserted into itself",
};
pub const NOT_FOUND_ERROR: DomError = DomError {
    name: "NotFoundError",
    message: "The node is not a child of this node",
};
pub const REFERENCE_NOT_FOUND_ERROR: DomError = DomError {
    name: "NotFoundError",
    message: "The reference is not a child of this node",
};

/// What a node is. Elements carry the element fields; text nodes are
/// plain nodes with text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Node,
    Element,
    Document,
}

#[derive(Clone, Debug, PartialEq)]
struct NodeData {
    kind: NodeKind,
    child_nodes: Vec<usize>,
    parent_node: Option<usize>,
    text_content: String,
    tag_name: String,
    class_list: ClassList,
    style: Style,
    dataset: Vec<(String, String)>,
    attributes: Vec<(String, String)>,
    inner_html: String,
    id: String,
}

impl NodeData {
    fn new(kind: NodeKind, tag_name: &str) -> Self {
        Self {
            kind,
            child_nodes: Vec::new(),
            parent_node: None,
            text_content: String::new(),
            tag_name: tag_name.to_uppercase(),
            class_list: ClassList::new(),
            style: Style::new(),
            dataset: Vec::new(),
            attributes: Vec::new(),
            inner_html: String::new(),
            id: String::new(),
        }
    }
}

/// The inert node tree. Ids are stable for the life of the tree; nodes
/// are never destroyed, only detached, as in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dom {
    nodes: Vec<NodeData>,
}

impl Dom {
    pub fn new() -> Self {
        Self::default()
    }

    fn push(&mut self, data: NodeData) -> usize {
        self.nodes.push(data);
        self.nodes.len() - 1
    }

    pub fn create_node(&mut self) -> usize {
        self.push(NodeData::new(NodeKind::Node, ""))
    }

    pub fn create_element(&mut self, tag_name: &str) -> usize {
        self.push(NodeData::new(NodeKind::Element, tag_name))
    }

    /// The namespace is ignored, as in the original.
    pub fn create_element_ns(&mut self, _namespace: &str, tag_name: &str) -> usize {
        self.create_element(tag_name)
    }

    pub fn create_document_fragment(&mut self) -> usize {
        self.create_element("#document-fragment")
    }

    pub fn create_text_node(&mut self, text: &str) -> usize {
        let node = self.create_node();
        self.nodes[node].text_content = text.to_string();
        node
    }

    pub fn kind(&self, node: usize) -> NodeKind {
        self.nodes[node].kind
    }

    pub fn child_nodes(&self, node: usize) -> &[usize] {
        &self.nodes[node].child_nodes
    }

    /// An element's children are its child nodes, text included.
    pub fn children(&self, node: usize) -> &[usize] {
        self.child_nodes(node)
    }

    pub fn parent_node(&self, node: usize) -> Option<usize> {
        self.nodes[node].parent_node
    }

    pub fn parent_element(&self, node: usize) -> Option<usize> {
        self.parent_node(node)
    }

    pub fn first_child(&self, node: usize) -> Option<usize> {
        self.nodes[node].child_nodes.first().copied()
    }

    /// Nothing here is ever connected to a rendered document.
    pub fn is_connected(&self, _node: usize) -> bool {
        false
    }

    pub fn text_content(&self, node: usize) -> &str {
        &self.nodes[node].text_content
    }

    pub fn set_text_content(&mut self, node: usize, text: &str) {
        self.nodes[node].text_content = text.to_string();
    }

    pub fn append_child(&mut self, parent: usize, child: usize) -> Result<usize, DomError> {
        self.insert_before(parent, child, None)
    }

    /// Appends each child in order. The original skips non-nodes; every
    /// id here is a node.
    pub fn append(&mut self, parent: usize, children: &[usize]) -> Result<(), DomError> {
        for child in children {
            self.append_child(parent, *child)?;
        }
        Ok(())
    }

    pub fn prepend(&mut self, parent: usize, children: &[usize]) -> Result<(), DomError> {
        for child in children.iter().rev() {
            let first = self.first_child(parent);
            self.insert_before(parent, *child, first)?;
        }
        Ok(())
    }

    pub fn insert_before(
        &mut self,
        parent: usize,
        child: usize,
        reference: Option<usize>,
    ) -> Result<usize, DomError> {
        if self.contains(child, parent) {
            return Err(HIERARCHY_REQUEST_ERROR);
        }
        if let Some(reference) = reference {
            if self.nodes[reference].parent_node != Some(parent) {
                return Err(REFERENCE_NOT_FOUND_ERROR);
            }
        }
        // Inserting a node before itself keeps it where it is.
        let reference = if reference == Some(child) {
            let siblings = &self.nodes[parent].child_nodes;
            siblings
                .iter()
                .position(|node| *node == child)
                .and_then(|at| siblings.get(at + 1).copied())
        } else {
            reference
        };
        // A node has one parent, so it leaves its current one.
        if let Some(old_parent) = self.nodes[child].parent_node {
            self.remove_child(old_parent, child)?;
        }
        let index = reference.and_then(|reference| {
            self.nodes[parent]
                .child_nodes
                .iter()
                .position(|node| *node == reference)
        });
        self.nodes[child].parent_node = Some(parent);
        match index {
            Some(index) => self.nodes[parent].child_nodes.insert(index, child),
            None => self.nodes[parent].child_nodes.push(child),
        }
        Ok(child)
    }

    pub fn remove_child(&mut self, parent: usize, child: usize) -> Result<usize, DomError> {
        let index = self.nodes[parent]
            .child_nodes
            .iter()
            .position(|node| *node == child)
            .ok_or(NOT_FOUND_ERROR)?;
        self.nodes[parent].child_nodes.remove(index);
        self.nodes[child].parent_node = None;
        Ok(child)
    }

    pub fn remove(&mut self, node: usize) {
        if let Some(parent) = self.nodes[node].parent_node {
            let _ = self.remove_child(parent, node);
        }
    }

    pub fn contains(&self, node: usize, other: usize) -> bool {
        let mut current = Some(other);
        while let Some(at) = current {
            if at == node {
                return true;
            }
            current = self.nodes[at].parent_node;
        }
        false
    }

    pub fn tag_name(&self, node: usize) -> &str {
        &self.nodes[node].tag_name
    }

    pub fn node_name(&self, node: usize) -> &str {
        self.tag_name(node)
    }

    pub fn class_list(&self, node: usize) -> &ClassList {
        &self.nodes[node].class_list
    }

    pub fn class_list_mut(&mut self, node: usize) -> &mut ClassList {
        &mut self.nodes[node].class_list
    }

    pub fn class_name(&self, node: usize) -> String {
        self.nodes[node].class_list.value()
    }

    pub fn set_class_name(&mut self, node: usize, value: &str) {
        let mut class_list = ClassList::new();
        let names: Vec<&str> = value.split_whitespace().collect();
        class_list.add(&names);
        self.nodes[node].class_list = class_list;
    }

    pub fn style(&self, node: usize) -> &Style {
        &self.nodes[node].style
    }

    pub fn style_mut(&mut self, node: usize) -> &mut Style {
        &mut self.nodes[node].style
    }

    pub fn dataset(&self, node: usize) -> &[(String, String)] {
        &self.nodes[node].dataset
    }

    pub fn set_dataset(&mut self, node: usize, name: &str, value: &str) {
        let dataset = &mut self.nodes[node].dataset;
        if let Some(existing) = dataset.iter_mut().find(|(key, _)| key == name) {
            existing.1 = value.to_string();
        } else {
            dataset.push((name.to_string(), value.to_string()));
        }
    }

    pub fn set_attribute(&mut self, node: usize, name: &str, value: &str) {
        let attributes = &mut self.nodes[node].attributes;
        if let Some(existing) = attributes.iter_mut().find(|(key, _)| key == name) {
            existing.1 = value.to_string();
        } else {
            attributes.push((name.to_string(), value.to_string()));
        }
    }

    pub fn get_attribute(&self, node: usize, name: &str) -> Option<&str> {
        self.nodes[node]
            .attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn has_attribute(&self, node: usize, name: &str) -> bool {
        self.get_attribute(node, name).is_some()
    }

    pub fn remove_attribute(&mut self, node: usize, name: &str) {
        self.nodes[node].attributes.retain(|(key, _)| key != name);
    }

    pub fn inner_html(&self, node: usize) -> &str {
        &self.nodes[node].inner_html
    }

    pub fn set_inner_html(&mut self, node: usize, html: &str) {
        self.nodes[node].inner_html = html.to_string();
    }

    pub fn id(&self, node: usize) -> &str {
        &self.nodes[node].id
    }

    pub fn set_id(&mut self, node: usize, id: &str) {
        self.nodes[node].id = id.to_string();
    }

    /// Queries find nothing in a document that never renders.
    pub fn query_selector(&self, _node: usize) -> Option<usize> {
        None
    }

    pub fn query_selector_all(&self, _node: usize) -> Vec<usize> {
        Vec::new()
    }

    pub fn get_elements_by_tag_name(&self, _node: usize) -> Vec<usize> {
        Vec::new()
    }

    pub fn get_elements_by_class_name(&self, _node: usize) -> Vec<usize> {
        Vec::new()
    }

    pub fn closest(&self, _node: usize) -> Option<usize> {
        None
    }

    pub fn matches(&self, _node: usize) -> bool {
        false
    }

    pub fn get_bounding_client_rect(&self, _node: usize) -> BoundingRect {
        BoundingRect::default()
    }

    pub fn attach_shadow(&mut self, _node: usize) -> usize {
        self.create_element("shadow-root")
    }

    /// Every measured size is zero.
    pub fn client_width(&self, _node: usize) -> u32 {
        0
    }

    pub fn client_height(&self, _node: usize) -> u32 {
        0
    }

    pub fn offset_width(&self, _node: usize) -> u32 {
        0
    }

    pub fn offset_height(&self, _node: usize) -> u32 {
        0
    }

    pub fn scroll_width(&self, _node: usize) -> u32 {
        0
    }

    pub fn scroll_height(&self, _node: usize) -> u32 {
        0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoundingRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

/// The inert document: an `html` element holding `head` and `body`,
/// visible, complete, and titled for the app.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub dom: Dom,
    pub node: usize,
    pub document_element: usize,
    pub head: usize,
    pub body: usize,
    pub visibility_state: String,
    pub hidden: bool,
    pub ready_state: &'static str,
    pub cookie: String,
    pub title: String,
    pub dir: &'static str,
    pub active_element: Option<usize>,
    pub fullscreen_element: Option<usize>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        let mut dom = Dom::new();
        let node = dom.push(NodeData::new(NodeKind::Document, ""));
        let document_element = dom.create_element("html");
        let head = dom.create_element("head");
        let body = dom.create_element("body");
        let _ = dom.append(document_element, &[head, body]);
        Self {
            dom,
            node,
            document_element,
            head,
            body,
            visibility_state: "visible".to_string(),
            hidden: false,
            ready_state: "complete",
            cookie: String::new(),
            title: "OpenTubeX".to_string(),
            dir: "ltr",
            active_element: Some(body),
            fullscreen_element: None,
        }
    }

    /// The app left or returned to the screen; the caller dispatches
    /// the events the original dispatches.
    pub fn set_visibility(&mut self, visible: bool) {
        self.visibility_state = if visible { "visible" } else { "hidden" }.to_string();
        self.hidden = !visible;
    }

    pub fn get_element_by_id(&self, _id: &str) -> Option<usize> {
        None
    }

    pub fn has_focus(&self) -> bool {
        false
    }

    /// The document fonts always report ready and every font present.
    pub fn fonts_check(&self) -> bool {
        true
    }
}

/// A media query list for a large screen without a pointer, in dark
/// mode: dark-scheme and minimum-width queries match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaQueryList {
    pub media: String,
    pub matches: bool,
}

pub fn match_media(query: &str) -> MediaQueryList {
    MediaQueryList {
        media: query.to_string(),
        matches: dark_scheme_query(query) || query.contains("min-width"),
    }
}

fn dark_scheme_query(query: &str) -> bool {
    let Some(at) = query.find("prefers-color-scheme:") else {
        return false;
    };
    query[at + "prefers-color-scheme:".len()..]
        .trim_start()
        .starts_with("dark")
}

/// An observer of a DOM that never changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InertObserver;

impl InertObserver {
    pub fn observe(&self) {}

    pub fn unobserve(&self) {}

    pub fn disconnect(&self) {}

    pub fn take_records<T>(&self) -> Vec<T> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_list_adds_removes_toggles_and_replaces() {
        let mut list = ClassList::new();
        list.add(&["a", "b", "a"]);
        assert_eq!(list.value(), "a b");
        assert_eq!(list.len(), 2);
        assert!(list.contains("b"));
        assert!(!list.toggle("a", None));
        assert!(list.toggle("a", Some(true)));
        assert!(list.toggle("a", Some(true)));
        assert!(!list.toggle("c", Some(false)));
        assert!(list.replace("b", "d"));
        assert_eq!(list.value(), "a d");
        assert!(!list.replace("missing", "e"));
        list.remove(&["a", "missing"]);
        assert_eq!(list.iter().collect::<Vec<_>>(), ["d"]);
    }

    #[test]
    fn style_properties_round_trip() {
        let mut style = Style::new();
        assert_eq!(style.get_property_value("color"), "");
        style.set_property("color", "red");
        style.set_property("color", "blue");
        assert_eq!(style.get_property_value("color"), "blue");
        style.remove_property("color");
        assert_eq!(style.get_property_value("color"), "");
    }

    #[test]
    fn nodes_move_between_parents() {
        let mut dom = Dom::new();
        let first = dom.create_element("div");
        let second = dom.create_element("div");
        let child = dom.create_element("span");
        dom.append_child(first, child).unwrap();
        dom.append_child(second, child).unwrap();
        assert!(dom.child_nodes(first).is_empty());
        assert_eq!(dom.child_nodes(second), [child]);
        assert_eq!(dom.parent_element(child), Some(second));
        assert_eq!(dom.first_child(second), Some(child));
        assert!(!dom.is_connected(child));
        dom.remove(child);
        assert_eq!(dom.parent_node(child), None);
        assert_eq!(dom.remove_child(second, child), Err(NOT_FOUND_ERROR));
    }

    #[test]
    fn inserting_before_itself_keeps_its_place() {
        let mut dom = Dom::new();
        let parent = dom.create_element("ul");
        let a = dom.create_element("li");
        let b = dom.create_element("li");
        let c = dom.create_element("li");
        dom.append(parent, &[a, b, c]).unwrap();
        dom.insert_before(parent, b, Some(b)).unwrap();
        assert_eq!(dom.child_nodes(parent), [a, b, c]);
        dom.insert_before(parent, c, Some(a)).unwrap();
        assert_eq!(dom.child_nodes(parent), [c, a, b]);
        let other = dom.create_element("li");
        assert_eq!(
            dom.insert_before(parent, other, Some(other)),
            Err(REFERENCE_NOT_FOUND_ERROR)
        );
        assert_eq!(dom.append_child(a, parent), Err(HIERARCHY_REQUEST_ERROR));
        assert!(dom.contains(parent, b));
        assert!(!dom.contains(b, parent));
    }

    #[test]
    fn prepend_puts_children_first_in_order() {
        let mut dom = Dom::new();
        let parent = dom.create_element("div");
        let a = dom.create_element("span");
        let b = dom.create_element("span");
        let c = dom.create_element("span");
        dom.append_child(parent, c).unwrap();
        dom.prepend(parent, &[a, b]).unwrap();
        assert_eq!(dom.child_nodes(parent), [a, b, c]);
    }

    #[test]
    fn elements_carry_tag_class_and_attributes() {
        let mut dom = Dom::new();
        let element = dom.create_element("div");
        assert_eq!(dom.tag_name(element), "DIV");
        assert_eq!(dom.node_name(element), "DIV");
        dom.set_class_name(element, "  one  two one ");
        assert_eq!(dom.class_name(element), "one two");
        dom.set_attribute(element, "data-x", "1");
        assert_eq!(dom.get_attribute(element, "data-x"), Some("1"));
        assert!(dom.has_attribute(element, "data-x"));
        dom.remove_attribute(element, "data-x");
        assert_eq!(dom.get_attribute(element, "data-x"), None);
        assert_eq!(dom.query_selector(element), None);
        assert!(dom.query_selector_all(element).is_empty());
        assert!(!dom.matches(element));
        assert_eq!(dom.client_width(element), 0);
        assert_eq!(
            dom.get_bounding_client_rect(element),
            BoundingRect::default()
        );
        let shadow = dom.attach_shadow(element);
        assert_eq!(dom.tag_name(shadow), "SHADOW-ROOT");
        let fragment = dom.create_document_fragment();
        assert_eq!(dom.tag_name(fragment), "#DOCUMENT-FRAGMENT");
        let text = dom.create_text_node("hello");
        assert_eq!(dom.text_content(text), "hello");
    }

    #[test]
    fn document_starts_visible_and_complete() {
        let mut document = Document::new();
        assert_eq!(document.dom.tag_name(document.document_element), "HTML");
        assert_eq!(
            document.dom.child_nodes(document.document_element),
            [document.head, document.body]
        );
        assert_eq!(document.visibility_state, "visible");
        assert!(!document.hidden);
        assert_eq!(document.ready_state, "complete");
        assert_eq!(document.title, "OpenTubeX");
        assert_eq!(document.active_element, Some(document.body));
        assert_eq!(document.get_element_by_id("anything"), None);
        assert!(!document.has_focus());
        assert!(document.fonts_check());
        document.set_visibility(false);
        assert_eq!(document.visibility_state, "hidden");
        assert!(document.hidden);
    }

    #[test]
    fn match_media_describes_a_dark_large_screen() {
        assert!(match_media("(prefers-color-scheme: dark)").matches);
        assert!(match_media("(prefers-color-scheme:dark)").matches);
        assert!(!match_media("(prefers-color-scheme: light)").matches);
        assert!(match_media("(min-width: 700px)").matches);
        assert!(!match_media("(max-width: 700px)").matches);
        assert!(!match_media("(pointer: fine)").matches);
        assert_eq!(match_media("(min-width: 1px)").media, "(min-width: 1px)");
        let observer = InertObserver;
        observer.observe();
        assert!(observer.take_records::<usize>().is_empty());
    }
}
