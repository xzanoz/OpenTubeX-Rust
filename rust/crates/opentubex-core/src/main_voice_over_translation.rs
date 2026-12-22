//! Port of `src/main/voiceOverTranslation.js`: the main-process
//! wiring that builds the voice-over translation request function
//! from the shared client factory.
//!
//! Caller boundary: Electron's `net` module, the actual fetch, and
//! `createVoiceOverTranslationClient` from `../voiceOverTranslation`
//! stay with the caller. This module only records which transport
//! is injected and under which name the result is exported. There
//! is no JavaScript unit test for this module, so the tests below
//! follow its rules. Preserved quirk: the transport is Electron's
//! network stack on purpose, because it follows the app's proxy
//! configuration, unlike a plain global fetch.

/// The one name this module exports.
pub const EXPORT_NAME: &str = "requestVoiceOverTranslation";
/// The factory the export is built with, from
/// `../voiceOverTranslation`.
pub const FACTORY_NAME: &str = "createVoiceOverTranslationClient";
/// Where the factory is imported from, relative to `src/main/`.
pub const FACTORY_MODULE: &str = "../voiceOverTranslation";

/// The fetch implementation handed to the factory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    /// `(input, init) => net.fetch(input, init)`, Electron's
    /// network stack, which follows the app's proxy configuration.
    ElectronNet,
    /// A plain global fetch, which the source deliberately does
    /// not use.
    GlobalFetch,
}

impl Transport {
    /// Whether requests through this transport follow the app's
    /// proxy configuration.
    pub fn follows_app_proxy(self) -> bool {
        self == Transport::ElectronNet
    }
}

/// The wiring the source performs at module load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wiring {
    pub export_name: &'static str,
    pub factory_name: &'static str,
    pub factory_module: &'static str,
    pub transport: Transport,
}

/// `requestVoiceOverTranslation = createVoiceOverTranslationClient(
/// (input, init) => net.fetch(input, init))`.
pub fn wiring() -> Wiring {
    Wiring {
        export_name: EXPORT_NAME,
        factory_name: FACTORY_NAME,
        factory_module: FACTORY_MODULE,
        transport: Transport::ElectronNet,
    }
}

/// The transport injected for an export of this module, if the
/// name is exported at all.
pub fn transport_for_export(name: &str) -> Option<Transport> {
    (name == EXPORT_NAME).then_some(wiring().transport)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_one_request_function_from_the_shared_factory() {
        let wiring = wiring();
        assert_eq!(wiring.export_name, "requestVoiceOverTranslation");
        assert_eq!(wiring.factory_name, "createVoiceOverTranslationClient");
        assert_eq!(wiring.factory_module, "../voiceOverTranslation");
    }

    #[test]
    fn the_transport_is_electron_net_so_the_proxy_is_followed() {
        assert_eq!(wiring().transport, Transport::ElectronNet);
        assert!(wiring().transport.follows_app_proxy());
        assert!(!Transport::GlobalFetch.follows_app_proxy());
    }

    #[test]
    fn only_the_exported_name_has_a_transport() {
        assert_eq!(
            transport_for_export("requestVoiceOverTranslation"),
            Some(Transport::ElectronNet)
        );
        assert_eq!(
            transport_for_export("createVoiceOverTranslationClient"),
            None
        );
        assert_eq!(transport_for_export(""), None);
    }
}
