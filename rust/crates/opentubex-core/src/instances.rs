//! Port of `_scripts/generate/instances.js`, the filter and mapping
//! that turn the Invidious instance list into
//! `static/invidious-instances.json`. There is no JS unit test for
//! this script; the tests below cover the branches of the source.
//!
//! Caller boundary: the caller fetches the instance list from
//! `INSTANCES_API_URL`, parses the JSON pairs into `InstanceEntry`
//! values, and writes `instances_json` to `INSTANCES_OUTPUT_PATH`.
//! This module only decides which instances are kept and how the
//! kept ones are shaped.

/// Where the source script downloads the instance list from.
pub const INSTANCES_API_URL: &str = "https://api.invidious.io/instances.json";

/// Where the source script writes the filtered list, relative to the
/// repository root it runs from.
pub const INSTANCES_OUTPUT_PATH: &str = "././static/invidious-instances.json";

/// One `[name, details]` pair of the downloaded list, reduced to the
/// fields the script reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceEntry {
    /// The instance name, such as its host; onion and i2p names are
    /// dropped.
    pub name: String,
    /// The instance address (`uri` in the download).
    pub uri: String,
    /// Whether the instance serves the API (`api`); instances without
    /// it are dropped.
    pub api: bool,
    /// Whether the instance allows cross-origin requests (`cors`).
    pub cors: bool,
}

/// One kept instance, as written to the JSON file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    /// The instance address with one trailing slash removed.
    pub url: String,
    /// Whether the instance allows cross-origin requests.
    pub cors: bool,
}

/// Keeps the instances that are neither onion nor i2p addresses and
/// that serve the API, in the order they were downloaded.
pub fn filter_instances(entries: &[InstanceEntry]) -> Vec<Instance> {
    entries
        .iter()
        .filter(|entry| !entry.name.contains(".onion") && !entry.name.contains(".i2p") && entry.api)
        .map(|entry| Instance {
            // The source replaces one trailing slash, not all of them.
            url: entry
                .uri
                .strip_suffix('/')
                .unwrap_or(&entry.uri)
                .to_string(),
            cors: entry.cors,
        })
        .collect()
}

/// The file content: `JSON.stringify(data, null, 2)`, so two-space
/// indentation and no trailing newline.
pub fn instances_json(instances: &[Instance]) -> String {
    if instances.is_empty() {
        return "[]".to_string();
    }
    let mut json = String::from("[\n");
    for (index, instance) in instances.iter().enumerate() {
        json.push_str("  {\n    \"url\": ");
        push_json_string(&mut json, &instance.url);
        json.push_str(",\n    \"cors\": ");
        json.push_str(if instance.cors { "true" } else { "false" });
        json.push_str("\n  }");
        if index + 1 < instances.len() {
            json.push(',');
        }
        json.push('\n');
    }
    json.push(']');
    json
}

fn push_json_string(json: &mut String, value: &str) {
    json.push('"');
    for ch in value.chars() {
        match ch {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            '\n' => json.push_str("\\n"),
            '\r' => json.push_str("\\r"),
            '\t' => json.push_str("\\t"),
            '\u{08}' => json.push_str("\\b"),
            '\u{0c}' => json.push_str("\\f"),
            ch if (ch as u32) < 0x20 => {
                json.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch => json.push(ch),
        }
    }
    json.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, uri: &str, api: bool, cors: bool) -> InstanceEntry {
        InstanceEntry {
            name: name.to_string(),
            uri: uri.to_string(),
            api,
            cors,
        }
    }

    #[test]
    fn onion_i2p_and_api_less_instances_are_dropped() {
        let entries = vec![
            entry("inv.example.com", "https://inv.example.com/", true, true),
            entry("abc.onion", "http://abc.onion/", true, true),
            entry("xyz.i2p", "http://xyz.i2p/", true, false),
            entry(
                "noapi.example.com",
                "https://noapi.example.com/",
                false,
                true,
            ),
        ];
        assert_eq!(
            filter_instances(&entries),
            vec![Instance {
                url: "https://inv.example.com".to_string(),
                cors: true,
            }]
        );
    }

    #[test]
    fn only_one_trailing_slash_is_removed() {
        let entries = vec![
            entry("a.example.com", "https://a.example.com", true, false),
            entry("b.example.com", "https://b.example.com//", true, false),
        ];
        let kept = filter_instances(&entries);
        assert_eq!(kept[0].url, "https://a.example.com");
        assert_eq!(kept[1].url, "https://b.example.com/");
        assert!(!kept[0].cors);
    }

    #[test]
    fn json_matches_stringify_with_two_space_indent() {
        let instances = vec![
            Instance {
                url: "https://inv.example.com".to_string(),
                cors: true,
            },
            Instance {
                url: "https://other.example.com".to_string(),
                cors: false,
            },
        ];
        assert_eq!(
            instances_json(&instances),
            "[\n  {\n    \"url\": \"https://inv.example.com\",\n    \"cors\": true\n  },\n  {\n    \"url\": \"https://other.example.com\",\n    \"cors\": false\n  }\n]"
        );
        assert_eq!(instances_json(&[]), "[]");
    }

    #[test]
    fn json_escapes_like_stringify() {
        let instances = vec![Instance {
            url: "https://example.com/\"\\\n".to_string(),
            cors: true,
        }];
        assert!(instances_json(&instances).contains("\\\"\\\\\\n"));
    }
}
