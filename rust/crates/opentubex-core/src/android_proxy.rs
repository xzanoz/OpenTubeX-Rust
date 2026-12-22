//! Android proxy settings, ported from
//! `src/renderer/helpers/androidProxy.js`. The unit tests below mirror
//! `tests/unit/android-proxy.test.mjs`.
//!
//! The caller owns the Capacitor plugin: it passes the settings and
//! platform flags in, applies the [`ConfigureAndroidProxy`] decision
//! through the plugin, and maps a read-back configuration through
//! [`read_android_proxy_settings`]. Serializing edits and saving them
//! belong to the settings store, as in the JS.

pub const ANDROID_PROXY_SETTING_KEYS: [&str; 6] = [
    "useProxy",
    "proxyProtocol",
    "proxyHostname",
    "proxyPort",
    "proxyUsername",
    "proxyPassword",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AndroidProxySettings {
    pub use_proxy: bool,
    pub proxy_protocol: String,
    pub proxy_hostname: String,
    pub proxy_port: String,
    pub proxy_username: String,
    pub proxy_password: String,
}

/// The shape the native plugin takes and returns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AndroidProxyConfiguration {
    pub enabled: bool,
    pub protocol: String,
    pub hostname: String,
    pub port: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigureAndroidProxy {
    /// Reject with this message.
    Reject(String),
    /// No plugin on this platform; resolve without doing anything.
    NoPlugin,
    Configure(AndroidProxyConfiguration),
}

pub fn configure_android_proxy(
    settings: &AndroidProxySettings,
    is_ios: bool,
    has_plugin: bool,
) -> ConfigureAndroidProxy {
    if is_ios && settings.use_proxy {
        return ConfigureAndroidProxy::Reject(
            "Proxy configuration is unavailable on iOS".to_string(),
        );
    }
    if !has_plugin {
        return ConfigureAndroidProxy::NoPlugin;
    }
    ConfigureAndroidProxy::Configure(AndroidProxyConfiguration {
        enabled: settings.use_proxy,
        protocol: settings.proxy_protocol.clone(),
        hostname: settings.proxy_hostname.clone(),
        port: settings.proxy_port.clone(),
        username: settings.proxy_username.clone(),
        password: settings.proxy_password.clone(),
    })
}

/// Startup reads the native persisted proxy instead of applying stale
/// renderer settings. `None` when there is no plugin.
pub fn read_android_proxy_settings(
    configuration: Option<AndroidProxyConfiguration>,
) -> Option<AndroidProxySettings> {
    configuration.map(|configuration| AndroidProxySettings {
        use_proxy: configuration.enabled,
        proxy_protocol: configuration.protocol,
        proxy_hostname: configuration.hostname,
        proxy_port: configuration.port,
        proxy_username: configuration.username,
        proxy_password: configuration.password,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> AndroidProxySettings {
        AndroidProxySettings {
            use_proxy: true,
            proxy_protocol: "socks5".into(),
            proxy_hostname: "proxy.example".into(),
            proxy_port: "1080".into(),
            proxy_username: String::new(),
            proxy_password: String::new(),
        }
    }

    #[test]
    fn setting_keys_cover_every_field() {
        assert_eq!(
            ANDROID_PROXY_SETTING_KEYS,
            [
                "useProxy",
                "proxyProtocol",
                "proxyHostname",
                "proxyPort",
                "proxyUsername",
                "proxyPassword"
            ]
        );
    }

    #[test]
    fn configure_maps_settings_to_the_native_shape() {
        assert_eq!(
            configure_android_proxy(&settings(), false, true),
            ConfigureAndroidProxy::Configure(AndroidProxyConfiguration {
                enabled: true,
                protocol: "socks5".into(),
                hostname: "proxy.example".into(),
                port: "1080".into(),
                username: String::new(),
                password: String::new(),
            })
        );
    }

    #[test]
    fn ios_rejects_an_enabled_proxy_and_no_plugin_is_a_no_op() {
        assert_eq!(
            configure_android_proxy(&settings(), true, false),
            ConfigureAndroidProxy::Reject("Proxy configuration is unavailable on iOS".into())
        );
        let disabled = AndroidProxySettings {
            use_proxy: false,
            ..settings()
        };
        assert_eq!(
            configure_android_proxy(&disabled, true, false),
            ConfigureAndroidProxy::NoPlugin
        );
        assert_eq!(
            configure_android_proxy(&settings(), false, false),
            ConfigureAndroidProxy::NoPlugin
        );
    }

    #[test]
    fn read_back_maps_the_native_configuration_to_settings() {
        let configuration = AndroidProxyConfiguration {
            enabled: true,
            protocol: "socks5".into(),
            hostname: "proxy.example".into(),
            port: "1080".into(),
            username: String::new(),
            password: String::new(),
        };
        assert_eq!(
            read_android_proxy_settings(Some(configuration)),
            Some(settings())
        );
        assert_eq!(read_android_proxy_settings(None), None);
    }
}
