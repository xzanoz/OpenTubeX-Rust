//! Port of `src/tvos/stubs/capacitor-core.js`: the stand-in for
//! `@capacitor/core`. The tvOS core runs the iOS app's code paths, and
//! the app implements their plugins natively. Methods the app lacks
//! reject with Capacitor's UNIMPLEMENTED code, which shared code
//! already handles.
//!
//! Caller boundary: the native host (`callPlugin`, `hasPlugin`, event
//! delivery, JSON parsing and stringifying of plugin payloads, and
//! `crypto.randomUUID`) stays with the caller. This module carries the
//! shapes and decisions around it. Listener functions are ids here.

pub const PLATFORM: &str = "ios";
pub const HTTP_PLUGIN: &str = "IOSHttp";
pub const SYSTEM_BARS_PLUGIN: &str = "SystemBars";
pub const WEB_VIEW_PLUGIN: &str = "WebView";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExceptionCode {
    Unimplemented,
    Unavailable,
}

impl ExceptionCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ExceptionCode::Unimplemented => "UNIMPLEMENTED",
            ExceptionCode::Unavailable => "UNAVAILABLE",
        }
    }
}

/// A Capacitor exception. `data` is the opaque payload the native side
/// sent, kept as the caller read it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CapacitorException {
    pub message: String,
    pub code: Option<String>,
    pub data: Option<String>,
}

impl CapacitorException {
    pub fn new(message: &str, code: Option<&str>, data: Option<String>) -> Self {
        Self {
            message: message.to_string(),
            code: code.map(str::to_string),
            data,
        }
    }

    pub fn unimplemented(message: Option<&str>) -> Self {
        Self::new(
            message.unwrap_or("not implemented"),
            Some(ExceptionCode::Unimplemented.as_str()),
            None,
        )
    }

    pub fn unavailable(message: Option<&str>) -> Self {
        Self::new(
            message.unwrap_or("not available"),
            Some(ExceptionCode::Unavailable.as_str()),
            None,
        )
    }
}

/// The options JSON a plugin call sends: an absent options value
/// becomes an empty object.
pub fn plugin_options_json(options_json: Option<&str>) -> &str {
    options_json.unwrap_or("{}")
}

/// What a plugin call settles with. The caller parses the JSON strings;
/// an empty result resolves as `undefined`, and an error string carries
/// the exception's message, code and data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginCallOutcome {
    Resolve(Option<String>),
    Reject(String),
}

pub fn plugin_call_outcome(
    error_json: Option<&str>,
    result_json: Option<&str>,
) -> PluginCallOutcome {
    if let Some(error) = error_json.filter(|error| !error.is_empty()) {
        PluginCallOutcome::Reject(error.to_string())
    } else {
        PluginCallOutcome::Resolve(
            result_json
                .filter(|result| !result.is_empty())
                .map(str::to_string),
        )
    }
}

/// Plugin event listeners, keyed by `plugin.event`. Adding the same
/// listener twice keeps one registration, as a set does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginListeners {
    listeners: Vec<(String, Vec<u64>)>,
}

impl PluginListeners {
    pub fn new() -> Self {
        Self::default()
    }

    fn key(plugin: &str, event: &str) -> String {
        format!("{plugin}.{event}")
    }

    pub fn add(&mut self, plugin: &str, event: &str, listener: u64) {
        let key = Self::key(plugin, event);
        if let Some((_, listeners)) = self.listeners.iter_mut().find(|(name, _)| *name == key) {
            if !listeners.contains(&listener) {
                listeners.push(listener);
            }
        } else {
            self.listeners.push((key, vec![listener]));
        }
    }

    pub fn remove(&mut self, plugin: &str, event: &str, listener: u64) {
        let key = Self::key(plugin, event);
        if let Some((_, listeners)) = self.listeners.iter_mut().find(|(name, _)| *name == key) {
            listeners.retain(|existing| *existing != listener);
        }
    }

    /// Removes every listener of one plugin, across its events.
    pub fn remove_all(&mut self, plugin: &str) {
        let prefix = format!("{plugin}.");
        self.listeners.retain(|(key, _)| !key.starts_with(&prefix));
    }

    /// The listeners an event from the app reaches, in registration
    /// order. The caller parses the event data once per listener and
    /// logs a listener that throws, as the original does.
    pub fn listeners_for(&self, plugin: &str, event: &str) -> Vec<u64> {
        let key = Self::key(plugin, event);
        self.listeners
            .iter()
            .find(|(name, _)| *name == key)
            .map_or_else(Vec::new, |(_, listeners)| listeners.clone())
    }
}

/// A property read on a registered plugin proxy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginProperty<'a> {
    /// A symbol property.
    Symbol,
    Named(&'a str),
}

/// What reading a property of a registered plugin gives: symbols and
/// `then` are undefined (so the proxy is not thenable), the two
/// listener methods are built in, and everything else is a plugin call
/// of that name. Registered implementations are ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginAccess<'a> {
    Undefined,
    AddListener,
    RemoveAllListeners,
    Method(&'a str),
}

pub fn plugin_access(property: PluginProperty) -> PluginAccess {
    match property {
        PluginProperty::Symbol => PluginAccess::Undefined,
        PluginProperty::Named("then") => PluginAccess::Undefined,
        PluginProperty::Named("addListener") => PluginAccess::AddListener,
        PluginProperty::Named("removeAllListeners") => PluginAccess::RemoveAllListeners,
        PluginProperty::Named(name) => PluginAccess::Method(name),
    }
}

/// The platform the tvOS core reports: it runs the iOS app's code
/// paths.
pub fn platform() -> &'static str {
    PLATFORM
}

pub fn is_native_platform() -> bool {
    true
}

/// Whether a plugin is available is the native host's answer.
pub fn is_plugin_available(host_has_plugin: bool) -> bool {
    host_has_plugin
}

/// File paths pass through unchanged.
pub fn convert_file_src(path: &str) -> &str {
    path
}

/// The options of an HTTP request through the native plugin: the
/// caller's options with a fresh request id, replacing any they set.
/// The caller mints the id with `crypto.randomUUID`.
pub fn http_request_options(
    options: &[(String, String)],
    request_id: &str,
) -> Vec<(String, String)> {
    let mut options = options.to_vec();
    if let Some(existing) = options.iter_mut().find(|(key, _)| key == "requestId") {
        existing.1 = request_id.to_string();
    } else {
        options.push(("requestId".to_string(), request_id.to_string()));
    }
    options
}

/// The cookie store is empty and writes do nothing.
pub fn cookies() -> Vec<(String, String)> {
    Vec::new()
}

/// A web plugin's own listeners, by event. Unlike plugin listeners,
/// the same listener may be added more than once, and removing it
/// removes every registration.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebPlugin {
    listeners: Vec<(String, Vec<u64>)>,
}

impl WebPlugin {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_listener(&mut self, event: &str, listener: u64) {
        if let Some((_, listeners)) = self.listeners.iter_mut().find(|(name, _)| name == event) {
            listeners.push(listener);
        } else {
            self.listeners.push((event.to_string(), vec![listener]));
        }
    }

    pub fn remove_listener(&mut self, event: &str, listener: u64) {
        if let Some((_, listeners)) = self.listeners.iter_mut().find(|(name, _)| name == event) {
            listeners.retain(|existing| *existing != listener);
        }
    }

    pub fn remove_all_listeners(&mut self) {
        self.listeners.clear();
    }

    /// The listeners an event reaches, in registration order.
    pub fn notify_listeners(&self, event: &str) -> Vec<u64> {
        self.listeners
            .iter()
            .find(|(name, _)| name == event)
            .map_or_else(Vec::new, |(_, listeners)| listeners.clone())
    }

    pub fn unimplemented(&self, message: Option<&str>) -> CapacitorException {
        CapacitorException::unimplemented(message)
    }

    pub fn unavailable(&self, message: Option<&str>) -> CapacitorException {
        CapacitorException::unavailable(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemBarType {
    StatusBar,
    NavigationBar,
}

impl SystemBarType {
    pub fn as_str(self) -> &'static str {
        match self {
            SystemBarType::StatusBar => "StatusBar",
            SystemBarType::NavigationBar => "NavigationBar",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemBarsStyle {
    Dark,
    Light,
    Default,
}

impl SystemBarsStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            SystemBarsStyle::Dark => "DARK",
            SystemBarsStyle::Light => "LIGHT",
            SystemBarsStyle::Default => "DEFAULT",
        }
    }
}

/// A request init built from plugin options: the method defaults to
/// GET, headers and data pass through.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestInit {
    pub method: String,
    pub headers: Option<Vec<(String, String)>>,
    pub body: Option<String>,
}

pub fn build_request_init(
    method: Option<&str>,
    headers: Option<Vec<(String, String)>>,
    data: Option<String>,
) -> RequestInit {
    RequestInit {
        method: method.unwrap_or("GET").to_string(),
        headers,
        body: data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exceptions_carry_message_code_and_data() {
        let exception = CapacitorException::new(
            "no such plugin",
            Some(ExceptionCode::Unimplemented.as_str()),
            Some("{\"plugin\":\"X\"}".to_string()),
        );
        assert_eq!(exception.message, "no such plugin");
        assert_eq!(exception.code.as_deref(), Some("UNIMPLEMENTED"));
        assert_eq!(ExceptionCode::Unavailable.as_str(), "UNAVAILABLE");
        assert_eq!(
            CapacitorException::unimplemented(None).message,
            "not implemented"
        );
        assert_eq!(
            CapacitorException::unavailable(Some("gone"))
                .code
                .as_deref(),
            Some("UNAVAILABLE")
        );
    }

    #[test]
    fn plugin_calls_settle_from_the_native_answer() {
        assert_eq!(plugin_options_json(None), "{}");
        assert_eq!(plugin_options_json(Some("{\"a\":1}")), "{\"a\":1}");
        assert_eq!(
            plugin_call_outcome(None, Some("{\"ok\":true}")),
            PluginCallOutcome::Resolve(Some("{\"ok\":true}".to_string()))
        );
        assert_eq!(
            plugin_call_outcome(None, Some("")),
            PluginCallOutcome::Resolve(None)
        );
        assert_eq!(
            plugin_call_outcome(Some("{\"message\":\"x\"}"), Some("{}")),
            PluginCallOutcome::Reject("{\"message\":\"x\"}".to_string())
        );
    }

    #[test]
    fn plugin_listeners_are_a_set_per_event() {
        let mut listeners = PluginListeners::new();
        listeners.add("App", "pause", 1);
        listeners.add("App", "pause", 1);
        listeners.add("App", "pause", 2);
        listeners.add("App", "resume", 3);
        listeners.add("Other", "pause", 4);
        assert_eq!(listeners.listeners_for("App", "pause"), [1, 2]);
        listeners.remove("App", "pause", 1);
        assert_eq!(listeners.listeners_for("App", "pause"), [2]);
        listeners.remove_all("App");
        assert!(listeners.listeners_for("App", "resume").is_empty());
        assert_eq!(listeners.listeners_for("Other", "pause"), [4]);
        assert!(listeners.listeners_for("Missing", "pause").is_empty());
    }

    #[test]
    fn plugin_proxy_properties() {
        assert_eq!(
            plugin_access(PluginProperty::Symbol),
            PluginAccess::Undefined
        );
        assert_eq!(
            plugin_access(PluginProperty::Named("then")),
            PluginAccess::Undefined
        );
        assert_eq!(
            plugin_access(PluginProperty::Named("addListener")),
            PluginAccess::AddListener
        );
        assert_eq!(
            plugin_access(PluginProperty::Named("removeAllListeners")),
            PluginAccess::RemoveAllListeners
        );
        assert_eq!(
            plugin_access(PluginProperty::Named("getInfo")),
            PluginAccess::Method("getInfo")
        );
    }

    #[test]
    fn capacitor_reports_ios_native() {
        assert_eq!(platform(), "ios");
        assert!(is_native_platform());
        assert!(is_plugin_available(true));
        assert!(!is_plugin_available(false));
        assert_eq!(convert_file_src("/tmp/a.mp4"), "/tmp/a.mp4");
        assert!(cookies().is_empty());
    }

    #[test]
    fn http_requests_get_a_fresh_request_id() {
        let options = vec![
            ("url".to_string(), "https://example.com".to_string()),
            ("requestId".to_string(), "old".to_string()),
        ];
        let options = http_request_options(&options, "new-id");
        assert_eq!(options[1].1, "new-id");
        let options = http_request_options(&[], "id-1");
        assert_eq!(options, [("requestId".to_string(), "id-1".to_string())]);
    }

    #[test]
    fn web_plugin_listeners_allow_duplicates() {
        let mut plugin = WebPlugin::new();
        plugin.add_listener("change", 1);
        plugin.add_listener("change", 1);
        plugin.add_listener("change", 2);
        assert_eq!(plugin.notify_listeners("change"), [1, 1, 2]);
        plugin.remove_listener("change", 1);
        assert_eq!(plugin.notify_listeners("change"), [2]);
        plugin.remove_all_listeners();
        assert!(plugin.notify_listeners("change").is_empty());
        assert_eq!(plugin.unimplemented(None).message, "not implemented");
        assert_eq!(plugin.unavailable(None).message, "not available");
    }

    #[test]
    fn system_bars_and_request_init() {
        assert_eq!(SystemBarType::StatusBar.as_str(), "StatusBar");
        assert_eq!(SystemBarType::NavigationBar.as_str(), "NavigationBar");
        assert_eq!(SystemBarsStyle::Dark.as_str(), "DARK");
        assert_eq!(SystemBarsStyle::Light.as_str(), "LIGHT");
        assert_eq!(SystemBarsStyle::Default.as_str(), "DEFAULT");
        let init = build_request_init(None, None, None);
        assert_eq!(init.method, "GET");
        let init = build_request_init(
            Some("POST"),
            Some(vec![("x".to_string(), "y".to_string())]),
            Some("body".to_string()),
        );
        assert_eq!(init.method, "POST");
        assert_eq!(init.body.as_deref(), Some("body"));
    }
}
