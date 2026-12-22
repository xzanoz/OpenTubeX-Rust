//! Port of the pure start/stop decisions in
//! `src/renderer/composables/useBackgroundServices.js`: which
//! library services and background monitors start on which
//! platform, the once-only guards, and the dispose order.
//!
//! Caller boundary: Vue `effectScope`/`onBeforeUnmount`, the store,
//! dynamic `import()`, the services themselves, timers and
//! network/storage inside them, and i18n stay with the caller. It
//! performs the actions returned here and reports import outcomes
//! back. Preserved quirks: `startLibraryServices` has no once-only
//! guard of its own; the Twitch follow sync is gated on yt-dlp
//! support, not on a Twitch flag; a failed monitor import leaves
//! its placeholder in place, so that monitor never retries, while
//! a failed comment-reply import clears its loading flag and may
//! retry; and the subscription auto-refresh promise is kept even
//! after a failure, so it never retries either.

/// What the build and feature checks say. `supports_yt_dlp` gates
/// the Twitch follow sync in the source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BackgroundServicesEnv {
    pub is_electron: bool,
    pub is_capacitor: bool,
    pub supports_youtube_account: bool,
    pub supports_yt_dlp: bool,
    pub supports_notification_history: bool,
}

/// A library service `startLibraryServices` starts, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryService {
    /// `setupListenersToSyncWindows`, Electron only.
    WindowSync,
    /// `initializeSyncServer`, always.
    SyncServer,
    /// Lazily imported, when YouTube accounts are supported.
    YouTubeSync,
    /// Lazily imported, when yt-dlp is supported.
    TwitchFollowSync,
}

/// A background monitor `startBackgroundMonitors` starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundMonitor {
    RssFeedAutoRefresh,
    PlatformFeedAutoRefresh,
    InactiveChannelNotifications,
    TwitchLiveNotifications,
    ChannelIndexCrawler,
    /// Electron only.
    RemovedVideoChecks,
    /// Started synchronously, not through a lazy import.
    AndroidNotificationSuppressions,
    /// Only with notification-history support.
    CommentReplyNotifications,
}

/// The monitors in source start order.
pub const BACKGROUND_MONITORS: [BackgroundMonitor; 8] = [
    BackgroundMonitor::RssFeedAutoRefresh,
    BackgroundMonitor::PlatformFeedAutoRefresh,
    BackgroundMonitor::InactiveChannelNotifications,
    BackgroundMonitor::TwitchLiveNotifications,
    BackgroundMonitor::ChannelIndexCrawler,
    BackgroundMonitor::RemovedVideoChecks,
    BackgroundMonitor::AndroidNotificationSuppressions,
    BackgroundMonitor::CommentReplyNotifications,
];

/// What `startSubscriptionAutoRefresh` decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubscriptionRefreshStart {
    /// Import and start it; on Capacitor also listen for native
    /// cancellation after starting.
    Start {
        listen_for_native_cancellation: bool,
    },
    /// The earlier call's promise is returned as-is, even if that
    /// import failed or the services have since been disposed.
    ReturnExisting,
    /// Disposed before any call: returns `null`.
    ReturnNull,
}

/// One slot of a lazily imported monitor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum MonitorSlot {
    #[default]
    Empty,
    /// The `{ stop: () => {} }` / `() => {}` placeholder installed
    /// synchronously so a second start does not import again.
    Placeholder,
    Running,
}

/// The composable's start/stop state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackgroundServices {
    disposed: bool,
    subscription_promise: bool,
    subscription_running: bool,
    subscription_scope: bool,
    rss: MonitorSlot,
    rss_scope: bool,
    platform: MonitorSlot,
    platform_scope: bool,
    inactive_channel: MonitorSlot,
    twitch_live: MonitorSlot,
    channel_index: MonitorSlot,
    removed_video: MonitorSlot,
    android_suppressions_running: bool,
    comment_reply: MonitorSlot,
    comment_reply_loading: bool,
}

impl BackgroundServices {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed
    }

    /// `startLibraryServices`: nothing once disposed, else the
    /// services for this platform, in order. Calling it again
    /// starts them again; the source has no guard here.
    pub fn start_library_services(&self, env: BackgroundServicesEnv) -> Vec<LibraryService> {
        if self.disposed {
            return Vec::new();
        }
        let mut services = Vec::new();
        if env.is_electron {
            services.push(LibraryService::WindowSync);
        }
        services.push(LibraryService::SyncServer);
        if env.supports_youtube_account {
            services.push(LibraryService::YouTubeSync);
        }
        if env.supports_yt_dlp {
            services.push(LibraryService::TwitchFollowSync);
        }
        services
    }

    /// Whether a lazily imported library service may start when
    /// its import resolves: not after dispose.
    pub fn library_import_may_start(&self) -> bool {
        !self.disposed
    }

    /// `startSubscriptionAutoRefresh`.
    pub fn start_subscription_auto_refresh(
        &mut self,
        env: BackgroundServicesEnv,
    ) -> SubscriptionRefreshStart {
        if self.subscription_promise {
            return SubscriptionRefreshStart::ReturnExisting;
        }
        if self.disposed {
            return SubscriptionRefreshStart::ReturnNull;
        }
        self.subscription_promise = true;
        SubscriptionRefreshStart::Start {
            listen_for_native_cancellation: env.is_capacitor,
        }
    }

    /// The subscription import resolved: unless disposed meanwhile,
    /// it runs in its scope. Returns whether the caller starts it.
    /// A failed import needs no call: the promise stays, so later
    /// starts keep returning it.
    pub fn subscription_import_resolved(&mut self) -> bool {
        if self.disposed {
            return false;
        }
        self.subscription_scope = true;
        self.subscription_running = true;
        true
    }

    fn slot_mut(&mut self, monitor: BackgroundMonitor) -> &mut MonitorSlot {
        match monitor {
            BackgroundMonitor::RssFeedAutoRefresh => &mut self.rss,
            BackgroundMonitor::PlatformFeedAutoRefresh => &mut self.platform,
            BackgroundMonitor::InactiveChannelNotifications => &mut self.inactive_channel,
            BackgroundMonitor::TwitchLiveNotifications => &mut self.twitch_live,
            BackgroundMonitor::ChannelIndexCrawler => &mut self.channel_index,
            BackgroundMonitor::RemovedVideoChecks => &mut self.removed_video,
            BackgroundMonitor::CommentReplyNotifications => &mut self.comment_reply,
            BackgroundMonitor::AndroidNotificationSuppressions => {
                unreachable!("started synchronously, no slot")
            }
        }
    }

    /// `startBackgroundMonitors`: the monitors to start now, in
    /// source order, installing their placeholders so a repeat
    /// call starts nothing twice. Nothing once disposed.
    pub fn start_background_monitors(
        &mut self,
        env: BackgroundServicesEnv,
    ) -> Vec<BackgroundMonitor> {
        if self.disposed {
            return Vec::new();
        }
        let mut started = Vec::new();
        for monitor in BACKGROUND_MONITORS {
            match monitor {
                BackgroundMonitor::RemovedVideoChecks if !env.is_electron => continue,
                BackgroundMonitor::AndroidNotificationSuppressions => {
                    if !self.android_suppressions_running {
                        self.android_suppressions_running = true;
                        started.push(monitor);
                    }
                }
                BackgroundMonitor::CommentReplyNotifications => {
                    if env.supports_notification_history
                        && self.comment_reply == MonitorSlot::Empty
                        && !self.comment_reply_loading
                    {
                        self.comment_reply_loading = true;
                        started.push(monitor);
                    }
                }
                _ => {
                    let slot = self.slot_mut(monitor);
                    if *slot == MonitorSlot::Empty {
                        *slot = MonitorSlot::Placeholder;
                        started.push(monitor);
                    }
                }
            }
        }
        started
    }

    /// A monitor import resolved: unless disposed meanwhile, the
    /// monitor replaces its placeholder and runs (the feed
    /// refreshes in an effect scope). Returns whether the caller
    /// starts it. The Android suppressions never come through
    /// here; they started synchronously.
    pub fn monitor_import_resolved(&mut self, monitor: BackgroundMonitor) -> bool {
        if self.disposed {
            return false;
        }
        match monitor {
            BackgroundMonitor::RssFeedAutoRefresh => self.rss_scope = true,
            BackgroundMonitor::PlatformFeedAutoRefresh => self.platform_scope = true,
            BackgroundMonitor::AndroidNotificationSuppressions => return false,
            _ => {}
        }
        *self.slot_mut(monitor) = MonitorSlot::Running;
        true
    }

    /// A monitor import failed. Only the comment-reply monitor may
    /// retry, because its loading flag clears; every other
    /// placeholder stays, blocking later starts. Returns whether
    /// a later `start_background_monitors` may retry it.
    pub fn monitor_import_failed(&mut self, monitor: BackgroundMonitor) -> bool {
        if monitor == BackgroundMonitor::CommentReplyNotifications {
            self.comment_reply_loading = false;
            true
        } else {
            false
        }
    }

    /// Dispose (`onBeforeUnmount`): mark disposed and return what
    /// to stop, in source order. Placeholders stop as no-ops, so
    /// a monitor whose import is still pending is listed too; a
    /// monitor never started is not. The subscription scope stops
    /// right after the subscription itself, likewise the feed
    /// refresh scopes, named by their monitor with `scope` set.
    pub fn dispose(&mut self) -> Vec<StopAction> {
        self.disposed = true;
        let mut stops = Vec::new();
        if self.subscription_running {
            stops.push(StopAction::SubscriptionAutoRefresh { scope: false });
        }
        if self.subscription_scope {
            stops.push(StopAction::SubscriptionAutoRefresh { scope: true });
        }
        if self.rss != MonitorSlot::Empty {
            stops.push(StopAction::Monitor {
                monitor: BackgroundMonitor::RssFeedAutoRefresh,
                scope: false,
            });
        }
        if self.rss_scope {
            stops.push(StopAction::Monitor {
                monitor: BackgroundMonitor::RssFeedAutoRefresh,
                scope: true,
            });
        }
        if self.platform != MonitorSlot::Empty {
            stops.push(StopAction::Monitor {
                monitor: BackgroundMonitor::PlatformFeedAutoRefresh,
                scope: false,
            });
        }
        if self.platform_scope {
            stops.push(StopAction::Monitor {
                monitor: BackgroundMonitor::PlatformFeedAutoRefresh,
                scope: true,
            });
        }
        for (monitor, slot) in [
            (BackgroundMonitor::TwitchLiveNotifications, self.twitch_live),
            (BackgroundMonitor::RemovedVideoChecks, self.removed_video),
            (BackgroundMonitor::ChannelIndexCrawler, self.channel_index),
            (
                BackgroundMonitor::InactiveChannelNotifications,
                self.inactive_channel,
            ),
            (
                BackgroundMonitor::CommentReplyNotifications,
                self.comment_reply,
            ),
        ] {
            if slot != MonitorSlot::Empty {
                stops.push(StopAction::Monitor {
                    monitor,
                    scope: false,
                });
            }
        }
        if self.android_suppressions_running {
            stops.push(StopAction::Monitor {
                monitor: BackgroundMonitor::AndroidNotificationSuppressions,
                scope: false,
            });
        }
        stops
    }
}

/// One stop call of the dispose sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopAction {
    SubscriptionAutoRefresh {
        scope: bool,
    },
    Monitor {
        monitor: BackgroundMonitor,
        scope: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn electron_env() -> BackgroundServicesEnv {
        BackgroundServicesEnv {
            is_electron: true,
            supports_youtube_account: true,
            supports_yt_dlp: true,
            supports_notification_history: true,
            ..Default::default()
        }
    }

    #[test]
    fn library_services_follow_the_platform() {
        let services = BackgroundServices::new();
        assert_eq!(
            services.start_library_services(electron_env()),
            [
                LibraryService::WindowSync,
                LibraryService::SyncServer,
                LibraryService::YouTubeSync,
                LibraryService::TwitchFollowSync,
            ]
        );
        assert_eq!(
            services.start_library_services(BackgroundServicesEnv::default()),
            [LibraryService::SyncServer]
        );
        // No once-only guard: a second call starts them again.
        assert_eq!(services.start_library_services(electron_env()).len(), 4);
    }

    #[test]
    fn disposed_services_start_nothing() {
        let mut services = BackgroundServices::new();
        services.dispose();
        assert!(services.is_disposed());
        assert!(services.start_library_services(electron_env()).is_empty());
        assert!(services
            .start_background_monitors(electron_env())
            .is_empty());
        assert!(!services.library_import_may_start());
        assert_eq!(
            services.start_subscription_auto_refresh(electron_env()),
            SubscriptionRefreshStart::ReturnNull
        );
    }

    #[test]
    fn subscription_refresh_starts_once() {
        let mut services = BackgroundServices::new();
        let capacitor = BackgroundServicesEnv {
            is_capacitor: true,
            ..Default::default()
        };
        assert_eq!(
            services.start_subscription_auto_refresh(capacitor),
            SubscriptionRefreshStart::Start {
                listen_for_native_cancellation: true
            }
        );
        assert_eq!(
            services.start_subscription_auto_refresh(capacitor),
            SubscriptionRefreshStart::ReturnExisting
        );
        assert!(services.subscription_import_resolved());
        // Even disposed, the existing promise is returned.
        services.dispose();
        assert_eq!(
            services.start_subscription_auto_refresh(capacitor),
            SubscriptionRefreshStart::ReturnExisting
        );
    }

    #[test]
    fn monitors_start_once_in_source_order() {
        let mut services = BackgroundServices::new();
        assert_eq!(
            services.start_background_monitors(electron_env()),
            BACKGROUND_MONITORS
        );
        assert!(services
            .start_background_monitors(electron_env())
            .is_empty());

        let mut web = BackgroundServices::new();
        let started = web.start_background_monitors(BackgroundServicesEnv::default());
        assert!(!started.contains(&BackgroundMonitor::RemovedVideoChecks));
        assert!(!started.contains(&BackgroundMonitor::CommentReplyNotifications));
        assert!(started.contains(&BackgroundMonitor::AndroidNotificationSuppressions));
    }

    #[test]
    fn failed_imports_retry_only_for_comment_replies() {
        let mut services = BackgroundServices::new();
        services.start_background_monitors(electron_env());
        assert!(!services.monitor_import_failed(BackgroundMonitor::RssFeedAutoRefresh));
        assert!(services.monitor_import_failed(BackgroundMonitor::CommentReplyNotifications));
        // The RSS placeholder blocks a retry; comment replies retry.
        assert_eq!(
            services.start_background_monitors(electron_env()),
            [BackgroundMonitor::CommentReplyNotifications]
        );
    }

    #[test]
    fn imports_resolving_after_dispose_do_not_start() {
        let mut services = BackgroundServices::new();
        services.start_background_monitors(electron_env());
        services.start_subscription_auto_refresh(electron_env());
        services.dispose();
        assert!(!services.monitor_import_resolved(BackgroundMonitor::RssFeedAutoRefresh));
        assert!(!services.subscription_import_resolved());
    }

    #[test]
    fn dispose_stops_in_source_order() {
        let mut services = BackgroundServices::new();
        services.start_subscription_auto_refresh(electron_env());
        services.subscription_import_resolved();
        services.start_background_monitors(electron_env());
        for monitor in BACKGROUND_MONITORS {
            services.monitor_import_resolved(monitor);
        }
        assert_eq!(
            services.dispose(),
            [
                StopAction::SubscriptionAutoRefresh { scope: false },
                StopAction::SubscriptionAutoRefresh { scope: true },
                StopAction::Monitor {
                    monitor: BackgroundMonitor::RssFeedAutoRefresh,
                    scope: false
                },
                StopAction::Monitor {
                    monitor: BackgroundMonitor::RssFeedAutoRefresh,
                    scope: true
                },
                StopAction::Monitor {
                    monitor: BackgroundMonitor::PlatformFeedAutoRefresh,
                    scope: false
                },
                StopAction::Monitor {
                    monitor: BackgroundMonitor::PlatformFeedAutoRefresh,
                    scope: true
                },
                StopAction::Monitor {
                    monitor: BackgroundMonitor::TwitchLiveNotifications,
                    scope: false
                },
                StopAction::Monitor {
                    monitor: BackgroundMonitor::RemovedVideoChecks,
                    scope: false
                },
                StopAction::Monitor {
                    monitor: BackgroundMonitor::ChannelIndexCrawler,
                    scope: false
                },
                StopAction::Monitor {
                    monitor: BackgroundMonitor::InactiveChannelNotifications,
                    scope: false
                },
                StopAction::Monitor {
                    monitor: BackgroundMonitor::CommentReplyNotifications,
                    scope: false
                },
                StopAction::Monitor {
                    monitor: BackgroundMonitor::AndroidNotificationSuppressions,
                    scope: false
                },
            ]
        );
    }

    #[test]
    fn dispose_of_nothing_stops_nothing() {
        let mut services = BackgroundServices::new();
        assert!(services.dispose().is_empty());
    }
}
