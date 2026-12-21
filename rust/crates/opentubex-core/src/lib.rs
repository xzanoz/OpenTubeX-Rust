//! Platform-independent core logic for OpenTubeX, ported module by module
//! from the JavaScript renderer. See `RUST-MIGRATION.md` at the repository
//! root for the migration plan.

pub mod account_ratings;
pub mod api_backends;
pub mod chapter_scroll;
pub mod feed_cache;
pub mod history;
pub mod history_repair;
pub mod internal_routes;
pub mod landing_page;
pub mod menu_separators;
pub mod navigation_availability;
pub mod navigation_items;
pub mod opml;
pub mod ordered_items;
pub mod page_list_types;
pub mod playlist_repair;
pub mod search_history;
pub mod setting_traits;
pub mod shared_utils;
pub mod subscription_feed_processing;
pub mod unavailable_video_thumbnail;
pub mod video_quality;
pub mod view_counts;
pub mod watch_queue;
