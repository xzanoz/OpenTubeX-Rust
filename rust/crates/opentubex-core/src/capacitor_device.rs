//! Capacitor device info, ported from
//! `src/renderer/helpers/capacitorDevice.js`.
//! The unit tests below mirror `tests/unit/capacitor-device.test.mjs`.
//!
//! There is no Capacitor here: the caller fetches the device info (and,
//! on Android, our architecture) and this module combines them.

/// Device details as Capacitor's Device plugin reports them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub name: Option<String>,
    pub model: String,
    pub platform: String,
    pub os_version: String,
}

/// The combined device info the app shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapacitorDeviceInfo {
    pub name: String,
    pub platform: String,
    pub architecture: String,
    pub release: String,
}

/// Only Android has our architecture lookup; other platforms report an
/// empty architecture without asking.
pub fn needs_architecture(platform: &str) -> bool {
    platform == "android"
}

pub fn combine_device_info(info: DeviceInfo, architecture: String) -> CapacitorDeviceInfo {
    let name = match info.name {
        Some(name) if !name.trim().is_empty() => name.trim().to_owned(),
        _ => info.model,
    };
    CapacitorDeviceInfo {
        name,
        platform: info.platform,
        architecture,
        release: info.os_version,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(name: Option<&str>) -> DeviceInfo {
        DeviceInfo {
            name: name.map(str::to_owned),
            model: "Pixel 9".to_owned(),
            platform: "android".to_owned(),
            os_version: "16".to_owned(),
        }
    }

    #[test]
    fn combines_capacitor_device_details_with_our_android_architecture() {
        let mut architecture_requests = 0;
        let architecture = if needs_architecture("android") {
            architecture_requests += 1;
            "arm64-v8a".to_owned()
        } else {
            String::new()
        };
        assert_eq!(
            combine_device_info(pixel(Some("  My Pixel  ")), architecture),
            CapacitorDeviceInfo {
                name: "My Pixel".to_owned(),
                platform: "android".to_owned(),
                architecture: "arm64-v8a".to_owned(),
                release: "16".to_owned(),
            }
        );
        assert_eq!(architecture_requests, 1);
    }

    #[test]
    fn falls_back_to_the_device_model_for_a_missing_name() {
        assert_eq!(
            combine_device_info(pixel(None), String::new()).name,
            "Pixel 9"
        );
    }
}
