//! Port of `src/renderer/components/FtListLazyWrapper/lazyListComponents.js`.
//!
//! The JavaScript module has no direct unit test, so the tests below cover
//! each branch of the source instead.
//!
//! Caller boundary: Vue's `defineAsyncComponent` and the dynamic `import()`
//! stay with the caller (the Leptos/WASM renderer later). This module only
//! records which list card types are asynchronous, under which export name,
//! and from which component path they load, so the split cannot drift:
//! video cards dominate most result lists and stay synchronous in the
//! caller, while these card types, used only by particular routes, stay
//! out of the initial list chunk until data of that type is rendered.

/// One asynchronously loaded list card component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LazyListComponent {
    Channel,
    Playlist,
    CommunityPost,
    Hashtag,
}

/// Every lazy list component, in the source's export order.
pub const LAZY_LIST_COMPONENTS: [LazyListComponent; 4] = [
    LazyListComponent::Channel,
    LazyListComponent::Playlist,
    LazyListComponent::CommunityPost,
    LazyListComponent::Hashtag,
];

impl LazyListComponent {
    /// The name the JavaScript module exports this component under.
    pub fn export_name(self) -> &'static str {
        match self {
            Self::Channel => "FtListChannel",
            Self::Playlist => "FtListPlaylist",
            Self::CommunityPost => "FtCommunityPost",
            Self::Hashtag => "FtListHashtag",
        }
    }

    /// The dynamic-import path, relative to the source module, exactly as
    /// written in its `defineAsyncComponent(() => import(...))` call.
    pub fn import_path(self) -> &'static str {
        match self {
            Self::Channel => "../FtListChannel/FtListChannel.vue",
            Self::Playlist => "../FtListPlaylist/FtListPlaylist.vue",
            Self::CommunityPost => "../FtCommunityPost/FtCommunityPost.vue",
            Self::Hashtag => "../FtListHashtag/FtListHashtag.vue",
        }
    }

    /// Always `true`: every export of the source is a
    /// `defineAsyncComponent`, never a synchronous component. The common
    /// video card is deliberately not among them.
    pub fn is_async(self) -> bool {
        true
    }
}

/// Looks a component up by its JavaScript export name; anything else,
/// including the synchronous video card, is not a lazy list component.
pub fn lazy_list_component(export_name: &str) -> Option<LazyListComponent> {
    LAZY_LIST_COMPONENTS
        .into_iter()
        .find(|component| component.export_name() == export_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_keep_source_order_names_and_paths() {
        let expected = [
            ("FtListChannel", "../FtListChannel/FtListChannel.vue"),
            ("FtListPlaylist", "../FtListPlaylist/FtListPlaylist.vue"),
            ("FtCommunityPost", "../FtCommunityPost/FtCommunityPost.vue"),
            ("FtListHashtag", "../FtListHashtag/FtListHashtag.vue"),
        ];
        assert_eq!(LAZY_LIST_COMPONENTS.len(), expected.len());
        for (component, (name, path)) in LAZY_LIST_COMPONENTS.into_iter().zip(expected) {
            assert_eq!(component.export_name(), name);
            assert_eq!(component.import_path(), path);
            assert!(component.is_async());
        }
    }

    #[test]
    fn lookup_by_export_name() {
        assert_eq!(
            lazy_list_component("FtListPlaylist"),
            Some(LazyListComponent::Playlist)
        );
        assert_eq!(
            lazy_list_component("FtCommunityPost"),
            Some(LazyListComponent::CommunityPost)
        );
    }

    #[test]
    fn synchronous_and_unknown_names_are_not_lazy() {
        // The video card stays on the synchronous path in the caller.
        assert_eq!(lazy_list_component("FtListVideo"), None);
        assert_eq!(lazy_list_component(""), None);
        assert_eq!(lazy_list_component("ftlistchannel"), None);
    }
}
