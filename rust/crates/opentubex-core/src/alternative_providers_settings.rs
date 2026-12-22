//! Port of the pure decisions in
//! `src/renderer/components/Settings/Advanced/AlternativeProvidersSettings.vue`:
//! which rows and server sections show, the select options, the Yattee
//! connection-test status, and the Invidious instance input handling.
//!
//! Caller boundary: Vue rendering, the store and setting dispatches,
//! i18n (keys are returned, with their values), the debounce timer,
//! random instance picking, toasts, and the Yattee check itself stay
//! with the caller, as do the `apiBackends` helpers
//! (`usesInvidiousInstance`, `splitInvidiousInstanceCredentials`,
//! `getInvidiousInstanceCredentials`, `normalizeYatteeServerUrl`),
//! which are ported in `api_backends`; their results arrive here as
//! arguments. Build-time environment flags arrive as booleans.

/// How long typing an Invidious instance waits before it applies.
pub const INVIDIOUS_INPUT_DEBOUNCE_MS: u64 = 500;
/// Placeholder of the Invidious instance field.
pub const INVIDIOUS_INSTANCE_PLACEHOLDER: &str = "https://your-instance.example";
/// Placeholder of the Yattee server field.
pub const YATTEE_SERVER_PLACEHOLDER: &str = "https://yattee.example";
/// Link to the list of public Invidious instances.
pub const INVIDIOUS_INSTANCES_URL: &str = "https://api.invidious.io";
/// Link the local-API extension hint points at.
pub const LOCAL_API_EXTENSION_URL: &str =
    "https://github.com/OpenTubeX/OpenTubeX/tree/development/browser-extension#install";
/// Origins named in the Yattee CORS error message.
pub const YATTEE_CORS_ORIGINS: &str = "https://localhost,capacitor://localhost";

/// One select option: the stored value and its label, a translation key
/// unless `label_is_literal` (the codec names AV1, VP9, and H.264).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingOption {
    pub value: &'static str,
    pub label_key: &'static str,
    pub label_is_literal: bool,
}

const fn option(value: &'static str, label_key: &'static str) -> SettingOption {
    SettingOption {
        value,
        label_key,
        label_is_literal: false,
    }
}

/// The backend select options. The local API only appears in builds
/// that support it; Invidious and Yattee always do.
pub fn backend_options(supports_local_api: bool) -> Vec<SettingOption> {
    let mut options = vec![
        option(
            "invidious",
            "Settings.General Settings.Preferred API Backend.Invidious API",
        ),
        option(
            "yattee",
            "Settings.General Settings.Preferred API Backend.Yattee Server",
        ),
    ];
    if supports_local_api {
        options.push(option(
            "local",
            "Settings.General Settings.Preferred API Backend.Local API",
        ));
    }
    options
}

/// The stream extraction method options, shown when yt-dlp is usable.
pub const PLAYBACK_ENGINE_OPTIONS: [SettingOption; 2] = [
    option(
        "built-in",
        "Settings.General Settings.Stream Extraction Method.Built-in",
    ),
    option(
        "yt-dlp",
        "Settings.General Settings.Stream Extraction Method.yt-dlp",
    ),
];

/// The built-in streams options, shown with the local API.
pub const BUILT_IN_STREAMS_OPTIONS: [SettingOption; 2] = [
    option(
        "auto",
        "Settings.General Settings.Built-in Streams.Automatic",
    ),
    option(
        "sabr",
        "Settings.General Settings.Built-in Streams.SABR Only",
    ),
];

/// The preferred video codec options.
pub const VIDEO_CODEC_OPTIONS: [SettingOption; 4] = [
    option("auto", "Settings.Player Settings.Default Quality.Auto"),
    SettingOption {
        value: "av1",
        label_key: "AV1",
        label_is_literal: true,
    },
    SettingOption {
        value: "vp9",
        label_key: "VP9",
        label_is_literal: true,
    },
    SettingOption {
        value: "h264",
        label_key: "H.264",
        label_is_literal: true,
    },
];

/// The web app only gets the local API from its browser extension, so
/// it shows the install hint; Electron and Capacitor builds do not,
/// and neither does a build that already supports the local API.
pub fn show_local_api_extension_hint(
    is_electron: bool,
    is_capacitor: bool,
    supports_local_api: bool,
) -> bool {
    !is_electron && !is_capacitor && !supports_local_api
}

/// The build and selection facts the template branches on.
/// `uses_invidious_instance` is the `apiBackends` verdict for the
/// preferred backend and its fallback setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderVisibility {
    pub supports_local_api: bool,
    pub supports_yt_dlp: bool,
    pub self_hosted_invidious: bool,
    pub backend_is_yattee: bool,
    pub uses_invidious_instance: bool,
}

/// Which rows and sections render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderRows {
    /// Fallback to the non-preferred backend switch.
    pub backend_fallback: bool,
    /// Stream extraction method select and its fallback switch.
    pub playback_engine: bool,
    /// Built-in streams select and the backup media server switch.
    pub built_in_streams: bool,
    /// Proxy videos through Invidious toggle. It hides whenever the
    /// current backend choice cannot reach an Invidious instance.
    pub proxy_videos: bool,
    /// Proxy videos through the Yattee server switch.
    pub yattee_proxy_videos: bool,
    /// The Invidious instance and credentials fields. A self-hosted
    /// server always uses its own instance, so they hide there.
    pub invidious_section: bool,
    /// The Yattee server fields and connection test.
    pub yattee_section: bool,
}

pub fn provider_rows(visibility: ProviderVisibility) -> ProviderRows {
    ProviderRows {
        backend_fallback: visibility.supports_local_api,
        playback_engine: visibility.supports_yt_dlp,
        built_in_streams: visibility.supports_local_api,
        proxy_videos: visibility.uses_invidious_instance,
        yattee_proxy_videos: visibility.backend_is_yattee,
        invidious_section: !visibility.self_hosted_invidious && visibility.uses_invidious_instance,
        yattee_section: visibility.backend_is_yattee,
    }
}

/// The proxy-videos toggle's shown value: forced off while the row
/// would be disabled, the saved setting otherwise.
pub fn proxy_videos_shown_value(show_as_disabled: bool, proxy_videos: bool) -> bool {
    !show_as_disabled && proxy_videos
}

/// A Yattee field edit: the value to keep and dispatch, with the
/// connection status cleared. Only the server URL is trimmed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YatteeFieldEdit {
    pub value: String,
    /// The store action the caller dispatches with `value`.
    pub dispatch: &'static str,
    pub clear_connection_status: bool,
}

pub fn yattee_server_url_input(value: &str) -> YatteeFieldEdit {
    YatteeFieldEdit {
        value: value.trim().to_string(),
        dispatch: "updateYatteeServerUrl",
        clear_connection_status: true,
    }
}

pub fn yattee_username_input(value: &str) -> YatteeFieldEdit {
    YatteeFieldEdit {
        value: value.to_string(),
        dispatch: "updateYatteeUsername",
        clear_connection_status: true,
    }
}

pub fn yattee_password_input(value: &str) -> YatteeFieldEdit {
    YatteeFieldEdit {
        value: value.to_string(),
        dispatch: "updateYatteePassword",
        clear_connection_status: true,
    }
}

/// How the connection check fetches on Capacitor: native HTTP may use
/// plain HTTP for the check, media still goes through the WebView
/// fetch, and HTTPS is required except on iOS. Other builds pass no
/// options at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YatteeCheckOptions {
    pub allow_http: bool,
    pub media_fetch_is_plain_fetch: bool,
    pub require_https: bool,
}

pub fn yattee_check_options(is_capacitor: bool, is_ios: bool) -> Option<YatteeCheckOptions> {
    is_capacitor.then_some(YatteeCheckOptions {
        allow_http: true,
        media_fetch_is_plain_fetch: true,
        require_https: !is_ios,
    })
}

/// Starting a connection test. A test already running swallows the
/// press, including the Enter key in any Yattee field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YatteeTestStart {
    Ignored,
    /// Show the testing status and run the check with the typed
    /// values, saved or not.
    Start {
        status_key: &'static str,
    },
}

pub fn start_yattee_test(already_testing: bool) -> YatteeTestStart {
    if already_testing {
        YatteeTestStart::Ignored
    } else {
        YatteeTestStart::Start {
            status_key: "Settings.General Settings.Yattee Server.Testing",
        }
    }
}

/// The status line after a connection test: a translation key with the
/// values it takes. The connected message is trimmed after
/// translation, which matters when the version is missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YatteeStatus {
    pub key: &'static str,
    pub version: Option<String>,
    pub status: Option<i64>,
    pub origins: Option<&'static str>,
    pub trim_translated: bool,
}

impl YatteeStatus {
    fn plain(key: &'static str) -> Self {
        Self {
            key,
            version: None,
            status: None,
            origins: None,
            trim_translated: false,
        }
    }
}

/// A successful check. A missing version becomes the empty string.
pub fn yattee_connected_status(version: Option<&str>) -> YatteeStatus {
    YatteeStatus {
        version: Some(version.unwrap_or_default().to_string()),
        trim_translated: true,
        ..YatteeStatus::plain("Settings.General Settings.Yattee Server.Connected")
    }
}

/// A failed check, by the checker's error name. Unknown names fall
/// through to the server error with the HTTP status; the HTTPS
/// message's key really lacks the `Settings.General Settings` prefix
/// the others have.
pub fn yattee_error_status(error: &str, status: Option<i64>) -> YatteeStatus {
    let key = match error {
        "invalid-url" => "Settings.General Settings.Yattee Server.Errors.Invalid URL",
        "unreachable" => "Settings.General Settings.Yattee Server.Errors.Unreachable",
        "cors" => "Settings.General Settings.Yattee Server.Errors.Media not allowed",
        "https-required" => "Yattee Server.Errors.HTTPS required",
        "not-yattee" => "Settings.General Settings.Yattee Server.Errors.Not a Yattee server",
        "credentials-required" => {
            "Settings.General Settings.Yattee Server.Errors.Credentials required"
        }
        "invalid-credentials" => {
            "Settings.General Settings.Yattee Server.Errors.Invalid credentials"
        }
        "rate-limited" => "Settings.General Settings.Yattee Server.Errors.Rate limited",
        _ => {
            return YatteeStatus {
                status,
                ..YatteeStatus::plain("Settings.General Settings.Yattee Server.Errors.Server error")
            };
        }
    };
    let mut result = YatteeStatus::plain(key);
    if error == "cors" {
        result.origins = Some(YATTEE_CORS_ORIGINS);
    }
    result
}

/// Leaving the settings with no current instance picks a random one
/// from the list; the caller makes the pick and commits it. An empty
/// list makes the original commit `undefined`.
pub fn pick_random_instance_on_unmount(current_instance: &str) -> bool {
    current_instance.is_empty()
}

/// The instance input's state: what the field shows, credentials and
/// all, and the address waiting for the debounce.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InvidiousInstanceInput {
    pub shown: String,
    pub pending: Option<String>,
}

/// Applying a typed address: credentials found in it are dispatched
/// first, then the instance becomes current.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplyInstance {
    /// Whether to dispatch `updateInvidiousInstanceCredentials` with
    /// the split-out credentials before committing the instance.
    pub dispatch_credentials_first: bool,
    pub instance: String,
}

pub fn apply_invidious_instance_input(instance: &str, has_credentials: bool) -> ApplyInstance {
    ApplyInstance {
        dispatch_credentials_first: has_credentials,
        instance: instance.to_string(),
    }
}

impl InvidiousInstanceInput {
    pub fn new(current_instance: &str) -> Self {
        Self {
            shown: current_instance.to_string(),
            pending: None,
        }
    }

    /// The current instance changed elsewhere: the field follows
    /// unless what it shows already names that instance once any
    /// credentials are split off. `shown_instance` is that split.
    pub fn follow_current_instance(&mut self, shown_instance: &str, instance: &str) {
        if shown_instance != instance {
            self.shown = instance.to_string();
        }
    }

    /// Typing keeps the raw text in the field and schedules the
    /// trimmed address: one trailing slash goes, unless the text is
    /// just a scheme and its slashes, which is kept as typed.
    pub fn handle_input(&mut self, input: &str) {
        self.shown = input.to_string();
        self.pending = Some(normalize_typed_instance(input));
    }

    /// The debounce fired: the pending address applies.
    pub fn debounce_fired(&mut self) -> Option<String> {
        self.pending.take()
    }

    /// Losing focus applies a pending address now, so credentials
    /// typed next belong to it, and then hides any credentials in
    /// the field: only the masked password field shows them.
    /// `split` is the split of the shown text into instance and
    /// whether it carried credentials.
    pub fn handle_blur(&mut self, split_instance: &str, split_has_credentials: bool) -> BlurPlan {
        let apply_now = self.pending.take();
        if split_has_credentials {
            self.shown = split_instance.to_string();
        }
        BlurPlan {
            cancel_debounce: apply_now.is_some(),
            apply_now,
        }
    }
}

/// What losing focus does with a pending address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlurPlan {
    pub cancel_debounce: bool,
    pub apply_now: Option<String>,
}

/// The typed address with one trailing slash removed, except a bare
/// `http:`/`https:` plus one or two slashes, which stays whole so
/// typing a URL does not fight the field.
pub fn normalize_typed_instance(input: &str) -> String {
    let bare_scheme = ["http:/", "http://", "https:/", "https://"].contains(&input);
    if bare_scheme {
        input.to_string()
    } else {
        input.strip_suffix('/').unwrap_or(input).to_string()
    }
}

/// The credentials to save for the current instance, or `None` (the
/// original's `null`) when both fields are empty. A password alone
/// still saves, with an empty username.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvidiousCredentials {
    pub instance: String,
    pub username: String,
    pub password: String,
}

pub fn invidious_credentials_to_save(
    current_instance_url: &str,
    username: &str,
    password: &str,
) -> Option<InvidiousCredentials> {
    if username.is_empty() && password.is_empty() {
        None
    } else {
        Some(InvidiousCredentials {
            instance: current_instance_url.to_string(),
            username: username.to_string(),
            password: password.to_string(),
        })
    }
}

/// The username and password fields from the saved credentials, empty
/// when none belong to the current instance.
pub fn invidious_credential_fields(saved: Option<&InvidiousCredentials>) -> (String, String) {
    match saved {
        Some(credentials) => (credentials.username.clone(), credentials.password.clone()),
        None => (String::new(), String::new()),
    }
}

/// The lines under the instance field about the default instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefaultInstanceNote {
    /// A default is set; the line names it.
    Set { key: &'static str, instance: String },
    /// No default: two lines, the second saying the current instance
    /// is randomized on startup.
    Unset { keys: [&'static str; 2] },
}

pub fn default_instance_note(default_instance: &str) -> DefaultInstanceNote {
    if default_instance.is_empty() {
        DefaultInstanceNote::Unset {
            keys: [
                "Settings.General Settings.No default instance has been set",
                "Settings.General Settings.Current instance will be randomized on startup",
            ],
        }
    } else {
        DefaultInstanceNote::Set {
            key: "Settings.General Settings.The currently set default instance is {instance}",
            instance: default_instance.to_string(),
        }
    }
}

/// Setting or clearing the default instance, with its toast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultInstanceAction {
    /// The value dispatched to `updateDefaultInvidiousInstance`.
    pub value: String,
    pub toast_key: &'static str,
    pub toast_icon: &'static str,
}

pub fn set_default_instance(current_instance: &str) -> DefaultInstanceAction {
    DefaultInstanceAction {
        value: current_instance.to_string(),
        toast_key: "Default Invidious instance has been set to {instance}",
        toast_icon: "check",
    }
}

pub fn clear_default_instance() -> DefaultInstanceAction {
    DefaultInstanceAction {
        value: String::new(),
        toast_key: "Default Invidious instance has been cleared",
        toast_icon: "trash",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_options_add_local_only_when_supported() {
        let values: Vec<&str> = backend_options(false)
            .iter()
            .map(|option| option.value)
            .collect();
        assert_eq!(values, ["invidious", "yattee"]);
        let values: Vec<&str> = backend_options(true)
            .iter()
            .map(|option| option.value)
            .collect();
        assert_eq!(values, ["invidious", "yattee", "local"]);
    }

    #[test]
    fn fixed_option_lists_keep_their_values() {
        let values: Vec<&str> = PLAYBACK_ENGINE_OPTIONS
            .iter()
            .map(|option| option.value)
            .collect();
        assert_eq!(values, ["built-in", "yt-dlp"]);
        let values: Vec<&str> = BUILT_IN_STREAMS_OPTIONS
            .iter()
            .map(|option| option.value)
            .collect();
        assert_eq!(values, ["auto", "sabr"]);
        let codecs: Vec<(&str, bool)> = VIDEO_CODEC_OPTIONS
            .iter()
            .map(|option| (option.value, option.label_is_literal))
            .collect();
        assert_eq!(
            codecs,
            [
                ("auto", false),
                ("av1", true),
                ("vp9", true),
                ("h264", true)
            ]
        );
    }

    #[test]
    fn extension_hint_only_for_the_plain_web_app() {
        assert!(show_local_api_extension_hint(false, false, false));
        assert!(!show_local_api_extension_hint(true, false, false));
        assert!(!show_local_api_extension_hint(false, true, false));
        assert!(!show_local_api_extension_hint(false, false, true));
    }

    #[test]
    fn rows_follow_build_and_backend() {
        let rows = provider_rows(ProviderVisibility {
            supports_local_api: true,
            supports_yt_dlp: true,
            self_hosted_invidious: false,
            backend_is_yattee: false,
            uses_invidious_instance: true,
        });
        assert!(rows.backend_fallback);
        assert!(rows.playback_engine);
        assert!(rows.built_in_streams);
        assert!(rows.proxy_videos);
        assert!(!rows.yattee_proxy_videos);
        assert!(rows.invidious_section);
        assert!(!rows.yattee_section);

        let yattee = provider_rows(ProviderVisibility {
            supports_local_api: false,
            supports_yt_dlp: false,
            self_hosted_invidious: true,
            backend_is_yattee: true,
            uses_invidious_instance: false,
        });
        assert!(!yattee.backend_fallback);
        assert!(!yattee.proxy_videos);
        assert!(yattee.yattee_proxy_videos);
        assert!(!yattee.invidious_section);
        assert!(yattee.yattee_section);
    }

    #[test]
    fn self_hosted_hides_the_invidious_section_even_when_used() {
        let rows = provider_rows(ProviderVisibility {
            supports_local_api: true,
            supports_yt_dlp: false,
            self_hosted_invidious: true,
            backend_is_yattee: false,
            uses_invidious_instance: true,
        });
        assert!(!rows.invidious_section);
        assert!(rows.proxy_videos);
        assert!(!proxy_videos_shown_value(true, true));
        assert!(proxy_videos_shown_value(false, true));
        assert!(!proxy_videos_shown_value(false, false));
    }

    #[test]
    fn yattee_fields_trim_only_the_url() {
        assert_eq!(
            yattee_server_url_input("  https://y.example  ").value,
            "https://y.example"
        );
        assert_eq!(yattee_username_input("  user  ").value, "  user  ");
        assert_eq!(yattee_password_input("  secret  ").value, "  secret  ");
        assert!(yattee_username_input("user").clear_connection_status);
        assert_eq!(
            yattee_password_input("secret").dispatch,
            "updateYatteePassword"
        );
    }

    #[test]
    fn yattee_check_options_depend_on_platform() {
        assert_eq!(yattee_check_options(false, false), None);
        assert_eq!(yattee_check_options(false, true), None);
        let android = yattee_check_options(true, false).expect("capacitor");
        assert!(android.allow_http);
        assert!(android.require_https);
        let ios = yattee_check_options(true, true).expect("capacitor");
        assert!(!ios.require_https);
        assert!(ios.media_fetch_is_plain_fetch);
    }

    #[test]
    fn yattee_test_ignores_a_second_start() {
        assert_eq!(start_yattee_test(true), YatteeTestStart::Ignored);
        assert!(matches!(
            start_yattee_test(false),
            YatteeTestStart::Start { .. }
        ));
    }

    #[test]
    fn yattee_status_messages() {
        let connected = yattee_connected_status(Some("1.2"));
        assert_eq!(connected.version.as_deref(), Some("1.2"));
        assert!(connected.trim_translated);
        assert_eq!(yattee_connected_status(None).version.as_deref(), Some(""));

        assert!(yattee_error_status("invalid-url", None)
            .key
            .ends_with("Invalid URL"));
        let cors = yattee_error_status("cors", None);
        assert_eq!(cors.origins, Some(YATTEE_CORS_ORIGINS));
        assert_eq!(
            yattee_error_status("https-required", None).key,
            "Yattee Server.Errors.HTTPS required"
        );
        let unknown = yattee_error_status("something-else", Some(503));
        assert!(unknown.key.ends_with("Server error"));
        assert_eq!(unknown.status, Some(503));
        assert_eq!(yattee_error_status("rate-limited", Some(429)).status, None);
    }

    #[test]
    fn typed_instance_loses_one_trailing_slash() {
        assert_eq!(
            normalize_typed_instance("https://a.example/"),
            "https://a.example"
        );
        assert_eq!(
            normalize_typed_instance("https://a.example//"),
            "https://a.example/"
        );
        assert_eq!(
            normalize_typed_instance("https://a.example"),
            "https://a.example"
        );
        assert_eq!(normalize_typed_instance("/"), "");
        assert_eq!(normalize_typed_instance(""), "");
    }

    #[test]
    fn bare_scheme_is_kept_as_typed() {
        for input in ["http:/", "http://", "https:/", "https://"] {
            assert_eq!(normalize_typed_instance(input), input);
        }
        // One slash more is no longer bare, so one comes off.
        assert_eq!(normalize_typed_instance("https:///"), "https://");
        assert_eq!(normalize_typed_instance("http:"), "http:");
        assert_eq!(normalize_typed_instance("HTTPS://"), "HTTPS:/");
    }

    #[test]
    fn instance_input_debounce_and_blur() {
        let mut input = InvidiousInstanceInput::new("https://a.example");
        input.handle_input("https://user:pass@b.example/");
        assert_eq!(input.shown, "https://user:pass@b.example/");
        assert_eq!(
            input.pending.as_deref(),
            Some("https://user:pass@b.example")
        );
        let blur = input.handle_blur("https://b.example", true);
        assert!(blur.cancel_debounce);
        assert_eq!(
            blur.apply_now.as_deref(),
            Some("https://user:pass@b.example")
        );
        // Credentials leave the field once it loses focus.
        assert_eq!(input.shown, "https://b.example");
        assert_eq!(input.pending, None);

        let mut quiet = InvidiousInstanceInput::new("https://a.example");
        let blur = quiet.handle_blur("https://a.example", false);
        assert!(!blur.cancel_debounce);
        assert_eq!(blur.apply_now, None);
        assert_eq!(quiet.shown, "https://a.example");
    }

    #[test]
    fn instance_input_follows_external_changes() {
        let mut input = InvidiousInstanceInput::new("https://a.example");
        input.shown = "https://user:pass@a.example".to_string();
        // The shown text already names the current instance.
        input.follow_current_instance("https://a.example", "https://a.example");
        assert_eq!(input.shown, "https://user:pass@a.example");
        input.follow_current_instance("https://a.example", "https://b.example");
        assert_eq!(input.shown, "https://b.example");
        assert_eq!(input.debounce_fired(), None);
        input.handle_input("https://c.example");
        assert_eq!(input.debounce_fired().as_deref(), Some("https://c.example"));
    }

    #[test]
    fn applying_an_instance_dispatches_credentials_first() {
        assert!(
            apply_invidious_instance_input("https://a.example", true).dispatch_credentials_first
        );
        assert!(
            !apply_invidious_instance_input("https://a.example", false).dispatch_credentials_first
        );
        assert!(pick_random_instance_on_unmount(""));
        assert!(!pick_random_instance_on_unmount("https://a.example"));
    }

    #[test]
    fn credentials_save_unless_both_fields_are_empty() {
        assert_eq!(
            invidious_credentials_to_save("https://a.example", "", ""),
            None
        );
        let password_only =
            invidious_credentials_to_save("https://a.example", "", "secret").expect("saved");
        assert_eq!(password_only.username, "");
        assert_eq!(password_only.instance, "https://a.example");
        assert_eq!(
            invidious_credential_fields(None),
            (String::new(), String::new())
        );
        assert_eq!(
            invidious_credential_fields(Some(&password_only)),
            (String::new(), "secret".to_string())
        );
    }

    #[test]
    fn default_instance_note_and_actions() {
        assert!(matches!(
            default_instance_note(""),
            DefaultInstanceNote::Unset { .. }
        ));
        match default_instance_note("https://a.example") {
            DefaultInstanceNote::Set { instance, .. } => {
                assert_eq!(instance, "https://a.example");
            }
            DefaultInstanceNote::Unset { .. } => panic!("expected a set default"),
        }
        assert_eq!(
            set_default_instance("https://a.example").toast_icon,
            "check"
        );
        assert_eq!(clear_default_instance().value, "");
        assert_eq!(clear_default_instance().toast_icon, "trash");
    }
}
