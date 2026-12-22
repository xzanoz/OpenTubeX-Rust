//! Port of the pure decision logic in
//! `src/renderer/helpers/automaticDownloads.js`: which channels a feed
//! refresh must include for automatic rules, which discovered videos start
//! downloading, and the session guard against scheduling one twice.
//!
//! Caller boundary: the store getters, rule parsing/normalizing and
//! matching (`automaticDownloadRules`), template resolution, thumbnail
//! saving, history lookups, the yt-dlp download call, toasts, and
//! notification recording all stay with the caller. It hands in the
//! normalized rule, whether each video matches it, and the existing
//! downloads reduced to status + video ID, then executes the [`StartPlan`]
//! in order: thumbnails first (they save in the background), then the
//! history prefetch when asked, then each start. A start whose result is
//! null or an error is reported back through
//! [`Scheduler::download_failed_to_start`], which releases the video for a
//! later refresh and tells the caller to toast and record the failure.
//!
//! No JS unit test covers this module (the rules themselves are tested in
//! `tests/unit/automatic-download-rules.test.mjs`), so the tests below
//! follow the source branches directly.

/// The rule template value that downloads no media (thumbnails may still
/// save). Mirrors `NO_MEDIA_TEMPLATE` in `automaticDownloadRules`.
pub const NO_MEDIA_TEMPLATE: &str = "none";

/// Which feed a refresh is reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Videos,
    Shorts,
    Live,
}

/// The parts of a normalized automatic-download rule this module decides on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub template: String,
    pub save_thumbnail: bool,
    pub include_videos: bool,
    pub include_shorts: bool,
    pub include_livestreams: bool,
}

/// Whether a rule can act on a feed from `source`: it must either download
/// media (media enabled and a real template) or save thumbnails, and it
/// must include the feed's kind. The videos feed also carries livestreams,
/// so either flag admits a channel there.
fn rule_applies(
    rule: &Rule,
    source: Source,
    downloads_media: bool,
    saves_thumbnails: bool,
) -> bool {
    let acts = (downloads_media && rule.template != NO_MEDIA_TEMPLATE)
        || (saves_thumbnails && rule.save_thumbnail);
    if !acts {
        return false;
    }
    match source {
        Source::Shorts => rule.include_shorts,
        Source::Live => rule.include_livestreams,
        Source::Videos => rule.include_videos || rule.include_livestreams,
    }
}

/// Adds channels with automatic rules to the set fetched for a subscription
/// feed, even when the current profile filters those channels out. With
/// neither media nor thumbnails enabled, or no applicable rule, the active
/// list comes back unchanged; otherwise every root subscription with an
/// applicable rule that is not already active is appended in root order.
pub fn include_automatic_download_channels(
    active_ids: &[String],
    all_root_ids: &[String],
    rules: &[(String, Rule)],
    source: Source,
    downloads_media: bool,
    saves_thumbnails: bool,
) -> Vec<String> {
    if !downloads_media && !saves_thumbnails {
        return active_ids.to_vec();
    }
    let automatic: Vec<&str> = rules
        .iter()
        .filter(|(_, rule)| rule_applies(rule, source, downloads_media, saves_thumbnails))
        .map(|(channel_id, _)| channel_id.as_str())
        .collect();
    if automatic.is_empty() {
        return active_ids.to_vec();
    }
    let mut included = active_ids.to_vec();
    for channel_id in all_root_ids {
        if automatic.contains(&channel_id.as_str()) && !active_ids.contains(channel_id) {
            included.push(channel_id.clone());
        }
    }
    included
}

/// A discovered video, reduced to what starting a download needs.
/// `matches_rule` is the caller's `matchesAutomaticDownloadRule` result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Video {
    pub video_id: String,
    pub title: String,
    pub thumbnail_url: Option<String>,
    /// The last of `videoThumbnails`, which the source prefers over the
    /// plain `thumbnail` field.
    pub last_thumbnail_url: Option<String>,
    pub thumbnail: Option<String>,
    pub live_now: bool,
    pub matches_rule: bool,
}

impl Video {
    /// `thumbnailUrl ?? videoThumbnails.at(-1).url ?? thumbnail ?? ''`.
    pub fn thumbnail(&self) -> &str {
        self.thumbnail_url
            .as_deref()
            .or(self.last_thumbnail_url.as_deref())
            .or(self.thumbnail.as_deref())
            .unwrap_or("")
    }

    /// The title falls back to the video ID when empty (`video.title ||
    /// video.videoId`).
    pub fn title_or_id(&self) -> &str {
        if self.title.is_empty() {
            &self.video_id
        } else {
            &self.title
        }
    }
}

/// The media kind recorded for an automatic download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaType {
    Short,
    Livestream,
    Video,
}

pub fn automatic_media_type(source: Source, live_now: bool) -> MediaType {
    match source {
        Source::Shorts => MediaType::Short,
        Source::Live => MediaType::Livestream,
        Source::Videos if live_now => MediaType::Livestream,
        Source::Videos => MediaType::Video,
    }
}

/// An existing download, reduced to the dedupe decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExistingDownload {
    pub status: String,
    pub video_id: String,
}

/// One download for the caller to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    pub video_id: String,
    pub title: String,
    pub thumbnail: String,
    pub media_type: MediaType,
}

/// What one channel refresh asks the caller to do, in source order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartPlan {
    /// Save the rule's thumbnails in the background. Set whenever a rule
    /// exists, even when no media downloads follow.
    pub save_thumbnails: bool,
    /// The rule's template no longer exists: warn and start nothing
    /// (thumbnails were already handed off).
    pub warn_missing_template: bool,
    /// History entries to load before starting, so watched videos the
    /// cleanup removed are not downloaded again. Empty unless watched
    /// cleanup is on and there are candidates.
    pub ensure_history_ids: Vec<String>,
    pub starts: Vec<Start>,
}

/// The session-level guard: videos already scheduled by an earlier refresh
/// (refreshes can overlap across profiles and views). The persistent
/// download history remains the caller's source of truth for terminal
/// deduplication.
#[derive(Clone, Debug, Default)]
pub struct Scheduler {
    scheduled: Vec<String>,
}

impl Scheduler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_scheduled(&self, video_id: &str) -> bool {
        self.scheduled.iter().any(|id| id == video_id)
    }

    /// A failed or canceled automatic download may be retried by a later
    /// feed refresh. Anything else keeps its schedule slot.
    pub fn release_schedule(&mut self, automatic: bool, status: &str, video_id: &str) {
        if automatic && (status == "failed" || status == "cancelled") {
            self.scheduled.retain(|id| id != video_id);
        }
    }

    /// Plans the downloads for one channel's discovered videos and marks
    /// the planned ones scheduled. `rule` is `None` when the channel has
    /// no automatic rule (nothing happens at all, thumbnails included).
    /// `template_exists` is the caller's template resolution; it is only
    /// consulted when media downloads are enabled and the rule downloads
    /// media. `watched_ids` are the history entries the caller loaded for
    /// [`StartPlan::ensure_history_ids`] on a previous pass, or the ones
    /// it already holds; they only skip videos when `skip_watched` is on.
    #[allow(clippy::too_many_arguments)] // mirrors the source's planning inputs
    pub fn plan_channel(
        &mut self,
        videos: &[Video],
        source: Source,
        rule: Option<&Rule>,
        downloads_media: bool,
        template_exists: bool,
        existing: &[ExistingDownload],
        skip_watched: bool,
        watched_ids: &[String],
    ) -> StartPlan {
        let Some(rule) = rule else {
            return StartPlan::default();
        };
        let mut plan = StartPlan {
            save_thumbnails: true,
            ..StartPlan::default()
        };
        if !downloads_media || rule.template == NO_MEDIA_TEMPLATE {
            return plan;
        }
        if !template_exists {
            plan.warn_missing_template = true;
            return plan;
        }
        // Failed/canceled downloads do not block a retry; every other
        // known video does.
        let known: Vec<&str> = existing
            .iter()
            .filter(|download| download.status != "failed" && download.status != "cancelled")
            .map(|download| download.video_id.as_str())
            .collect();
        let candidates: Vec<&Video> = videos
            .iter()
            .filter(|video| {
                video.matches_rule
                    && !self.is_scheduled(&video.video_id)
                    && !known.contains(&video.video_id.as_str())
            })
            .collect();
        if skip_watched && !candidates.is_empty() {
            plan.ensure_history_ids = candidates
                .iter()
                .map(|video| video.video_id.clone())
                .collect();
        }
        for video in candidates {
            if self.is_scheduled(&video.video_id)
                || (skip_watched && watched_ids.contains(&video.video_id))
            {
                continue;
            }
            self.scheduled.push(video.video_id.clone());
            plan.starts.push(Start {
                video_id: video.video_id.clone(),
                title: video.title_or_id().to_string(),
                thumbnail: video.thumbnail().to_string(),
                media_type: automatic_media_type(source, video.live_now),
            });
        }
        plan
    }

    /// A start came back null or with an error: release the video so a
    /// later refresh retries it, and tell the caller to toast and record
    /// the failure notification.
    pub fn download_failed_to_start(&mut self, video_id: &str) -> FailureNotice {
        self.scheduled.retain(|id| id != video_id);
        FailureNotice {
            toast: true,
            record_notification: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FailureNotice {
    pub toast: bool,
    pub record_notification: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> Rule {
        Rule {
            template: "default".into(),
            save_thumbnail: false,
            include_videos: true,
            include_shorts: false,
            include_livestreams: false,
        }
    }

    fn video(id: &str) -> Video {
        Video {
            video_id: id.into(),
            matches_rule: true,
            ..Video::default()
        }
    }

    #[test]
    fn channels_are_added_only_for_applicable_rules() {
        let active = vec!["a".to_string()];
        let all = vec!["a".into(), "b".into(), "c".into(), "d".into()];
        let mut shorts_only = rule();
        shorts_only.include_videos = false;
        shorts_only.include_shorts = true;
        let mut thumbnail_only = rule();
        thumbnail_only.template = NO_MEDIA_TEMPLATE.into();
        thumbnail_only.save_thumbnail = true;
        let rules = vec![
            ("b".into(), rule()),
            ("c".into(), shorts_only),
            ("d".into(), thumbnail_only),
        ];
        // Videos feed, media on, thumbnails off: only b joins.
        assert_eq!(
            include_automatic_download_channels(&active, &all, &rules, Source::Videos, true, false),
            vec!["a", "b"]
        );
        // Thumbnails on as well: d joins too, in root order.
        assert_eq!(
            include_automatic_download_channels(&active, &all, &rules, Source::Videos, true, true),
            vec!["a", "b", "d"]
        );
        // Shorts feed: only the shorts rule applies.
        assert_eq!(
            include_automatic_download_channels(&active, &all, &rules, Source::Shorts, true, true),
            vec!["a", "c"]
        );
        // Nothing enabled: unchanged.
        assert_eq!(
            include_automatic_download_channels(
                &active,
                &all,
                &rules,
                Source::Videos,
                false,
                false
            ),
            vec!["a"]
        );
        // A livestreams-only rule still joins the videos feed.
        let mut live_only = rule();
        live_only.include_videos = false;
        live_only.include_livestreams = true;
        assert_eq!(
            include_automatic_download_channels(
                &active,
                &all,
                &[("b".into(), live_only)],
                Source::Videos,
                true,
                false
            ),
            vec!["a", "b"]
        );
    }

    #[test]
    fn no_rule_means_nothing_not_even_thumbnails() {
        let mut scheduler = Scheduler::new();
        let plan = scheduler.plan_channel(
            &[video("v1")],
            Source::Videos,
            None,
            true,
            true,
            &[],
            false,
            &[],
        );
        assert_eq!(plan, StartPlan::default());
    }

    #[test]
    fn thumbnails_save_even_when_media_does_not() {
        let mut scheduler = Scheduler::new();
        let mut no_media = rule();
        no_media.template = NO_MEDIA_TEMPLATE.into();
        let plan = scheduler.plan_channel(
            &[video("v1")],
            Source::Videos,
            Some(&no_media),
            true,
            false,
            &[],
            false,
            &[],
        );
        assert!(plan.save_thumbnails);
        assert!(plan.starts.is_empty());
        assert!(!plan.warn_missing_template, "no template is resolved");
        let plan = scheduler.plan_channel(
            &[video("v1")],
            Source::Videos,
            Some(&rule()),
            false,
            false,
            &[],
            false,
            &[],
        );
        assert!(plan.save_thumbnails && plan.starts.is_empty());
    }

    #[test]
    fn missing_template_warns_and_starts_nothing() {
        let mut scheduler = Scheduler::new();
        let plan = scheduler.plan_channel(
            &[video("v1")],
            Source::Videos,
            Some(&rule()),
            true,
            false,
            &[],
            false,
            &[],
        );
        assert!(plan.save_thumbnails && plan.warn_missing_template && plan.starts.is_empty());
        assert!(!scheduler.is_scheduled("v1"));
    }

    #[test]
    fn candidates_skip_unmatched_scheduled_and_known_videos() {
        let mut scheduler = Scheduler::new();
        let mut unmatched = video("unmatched");
        unmatched.matches_rule = false;
        let videos = vec![video("new"), unmatched, video("known"), video("retry")];
        let existing = vec![
            ExistingDownload {
                status: "downloading".into(),
                video_id: "known".into(),
            },
            ExistingDownload {
                status: "failed".into(),
                video_id: "retry".into(),
            },
            ExistingDownload {
                status: "cancelled".into(),
                video_id: "gone".into(),
            },
        ];
        let plan = scheduler.plan_channel(
            &videos,
            Source::Videos,
            Some(&rule()),
            true,
            true,
            &existing,
            false,
            &[],
        );
        let started: Vec<&str> = plan.starts.iter().map(|s| s.video_id.as_str()).collect();
        assert_eq!(started, vec!["new", "retry"]);
        // A second refresh schedules neither again.
        let plan = scheduler.plan_channel(
            &videos,
            Source::Videos,
            Some(&rule()),
            true,
            true,
            &existing,
            false,
            &[],
        );
        assert!(plan.starts.is_empty());
        // Releasing a failed automatic download lets it retry; a manual
        // or completed one keeps its slot.
        scheduler.release_schedule(true, "failed", "new");
        scheduler.release_schedule(false, "failed", "retry");
        scheduler.release_schedule(true, "completed", "retry");
        assert!(!scheduler.is_scheduled("new"));
        assert!(scheduler.is_scheduled("retry"));
    }

    #[test]
    fn watched_cleanup_prefetches_history_and_skips_watched() {
        let mut scheduler = Scheduler::new();
        let videos = vec![video("watched"), video("fresh")];
        let plan = scheduler.plan_channel(
            &videos,
            Source::Videos,
            Some(&rule()),
            true,
            true,
            &[],
            true,
            &["watched".into()],
        );
        assert_eq!(plan.ensure_history_ids, vec!["watched", "fresh"]);
        assert_eq!(plan.starts.len(), 1);
        assert_eq!(plan.starts[0].video_id, "fresh");
        assert!(!scheduler.is_scheduled("watched"));
    }

    #[test]
    fn start_fields_follow_the_source_fallbacks() {
        let mut scheduler = Scheduler::new();
        let mut live = video("live1");
        live.live_now = true;
        live.last_thumbnail_url = Some("last".into());
        live.thumbnail = Some("plain".into());
        let mut titled = video("v2");
        titled.title = "Title".into();
        titled.thumbnail_url = Some("url".into());
        titled.last_thumbnail_url = Some("last".into());
        let plan = scheduler.plan_channel(
            &[live, titled],
            Source::Videos,
            Some(&rule()),
            true,
            true,
            &[],
            false,
            &[],
        );
        assert_eq!(
            plan.starts[0].title, "live1",
            "empty title falls back to the ID"
        );
        assert_eq!(plan.starts[0].thumbnail, "last");
        assert_eq!(plan.starts[0].media_type, MediaType::Livestream);
        assert_eq!(plan.starts[1].thumbnail, "url");
        assert_eq!(plan.starts[1].media_type, MediaType::Video);
        assert_eq!(automatic_media_type(Source::Shorts, true), MediaType::Short);
        assert_eq!(
            automatic_media_type(Source::Live, false),
            MediaType::Livestream
        );
    }

    #[test]
    fn failed_start_releases_the_video_and_notifies() {
        let mut scheduler = Scheduler::new();
        let plan = scheduler.plan_channel(
            &[video("v1")],
            Source::Videos,
            Some(&rule()),
            true,
            true,
            &[],
            false,
            &[],
        );
        assert_eq!(plan.starts.len(), 1);
        let notice = scheduler.download_failed_to_start("v1");
        assert!(notice.toast && notice.record_notification);
        assert!(!scheduler.is_scheduled("v1"));
    }
}
