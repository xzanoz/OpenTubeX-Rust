//! Pure rules of
//! `src/renderer/components/Settings/Subscriptions/RssHubFeedPrompt.vue`:
//! service ranking/labels, selection matching, route parameter
//! presets, and the load-services generation guard.
//!
//! Caller boundary: Vue rendering, i18n, the store, fetching
//! instances/services, URL building (`buildRssHubFeedUrl`), focus,
//! and emit stay with the caller.

pub const INSTANCE_PLACEHOLDER: &str = "https://rsshub.example.com";

/// One RSSHub service as the caller fetched it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub id: String,
    pub name: String,
    pub url: String,
}

/// Search rank: name starting with the query first, then a word
/// in the name starting with it, then a plain substring match,
/// then no match. Words split on whitespace and `-_.·:()`.
pub fn service_rank(name: &str, query: &str) -> u8 {
    let name = name.to_lowercase();
    if name.starts_with(query) {
        0
    } else if name
        .split(|c: char| c.is_whitespace() || "-_.·:()".contains(c))
        .any(|word| word.starts_with(query))
    {
        1
    } else if name.contains(query) {
        2
    } else {
        3
    }
}

/// Ranked services for the suggestion list. An empty query, or a
/// service already selected, keeps the original order; sorting is
/// stable within a rank.
pub fn ranked_services<'a>(
    services: &'a [Service],
    service_text: &str,
    has_selection: bool,
) -> Vec<&'a Service> {
    let query = service_text.trim().to_lowercase();
    if query.is_empty() || has_selection {
        return services.iter().collect();
    }
    let mut ranked: Vec<(u8, &Service)> = services
        .iter()
        .map(|item| (service_rank(&item.name, &query), item))
        .collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, item)| item).collect()
}

/// Display label: `name (url)` when a URL exists, else the name.
/// Services sharing that label get ` · id` appended so they can
/// be told apart.
pub fn service_labels(services: &[Service]) -> Vec<String> {
    let base: Vec<String> = services
        .iter()
        .map(|item| {
            if item.url.is_empty() {
                item.name.clone()
            } else {
                format!("{} ({})", item.name, item.url)
            }
        })
        .collect();
    services
        .iter()
        .zip(&base)
        .map(|(item, label)| {
            if base.iter().filter(|other| *other == label).count() > 1 {
                format!("{label} · {}", item.id)
            } else {
                label.clone()
            }
        })
        .collect()
}

/// Instance suggestion text: host plus path (trailing slash
/// stripped) joined with the location, empty parts dropped. The
/// caller parses the URL; a root path becomes empty.
pub fn instance_display_text(host: &str, pathname: &str, location: &str) -> String {
    let path = pathname.strip_suffix('/').unwrap_or(pathname);
    [format!("{host}{path}"), location.to_string()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Picking a service: exact label or name match (case-insensitive,
/// trimmed) wins; otherwise the best-ranked label containing the
/// query. Empty query or no match selects nothing.
pub fn select_service<'a>(
    services: &'a [Service],
    labels: &[String],
    text: &str,
) -> Option<&'a Service> {
    let query = text.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }
    if let Some(found) = services
        .iter()
        .zip(labels)
        .find(|(item, label)| label.to_lowercase() == query || item.name.to_lowercase() == query)
    {
        return Some(found.0);
    }
    // Ranked order for the fallback, as in `rankedServices`.
    let mut ranked: Vec<(u8, usize)> = services
        .iter()
        .enumerate()
        .map(|(index, item)| (service_rank(&item.name, &query), index))
        .collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked
        .into_iter()
        .find(|(_, index)| labels[*index].to_lowercase().contains(&query))
        .map(|(_, index)| &services[index])
}

/// Editing the service text away from the selected label starts a
/// new search and clears the selection.
pub fn editing_clears_selection(has_selection: bool, text: &str, selected_label: &str) -> bool {
    has_selection && text != selected_label
}

/// One route parameter as the caller fetched it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub optional: bool,
    pub default: String,
    pub options: Vec<(String, String)>, // (value, label)
}

/// Options for a select parameter: an optional parameter whose
/// default is not among the options gains a leading unset option
/// (value `""`, caller-localized label).
pub fn parameter_options(parameter: &Parameter, not_set_label: &str) -> Vec<(String, String)> {
    if parameter.optional
        && !parameter
            .options
            .iter()
            .any(|(value, _)| *value == parameter.default)
    {
        let mut options = vec![(String::new(), not_set_label.to_string())];
        options.extend(parameter.options.iter().cloned());
        options
    } else {
        parameter.options.clone()
    }
}

/// Preset values when a route is selected: only parameters with
/// options get one, preset to the option matching the default,
/// else the first option (which may be the unset option).
pub fn route_presets(parameters: &[Parameter], not_set_label: &str) -> Vec<(String, String)> {
    parameters
        .iter()
        .filter(|parameter| !parameter.options.is_empty())
        .map(|parameter| {
            let options = parameter_options(parameter, not_set_label);
            let preset = options
                .iter()
                .find(|(value, _)| *value == parameter.default)
                .unwrap_or(&options[0]);
            (parameter.name.clone(), preset.0.clone())
        })
        .collect()
}

/// Parameter label: optional parameters are marked as such by the
/// caller-localized wrapper; required ones show the bare name.
pub fn parameter_is_optional_label(optional: bool) -> bool {
    optional
}

/// Load-services guard: reloading the same instance is skipped
/// while loading or once services are present.
pub fn load_services_skipped(
    normalized_url: Option<&str>,
    current_instance: &str,
    loading: bool,
    service_count: usize,
) -> bool {
    normalized_url == Some(current_instance) && (loading || service_count > 0)
}

/// An invalid instance errors only when the user typed something.
pub fn invalid_instance_errors(instance_text: &str) -> bool {
    !instance_text.trim().is_empty()
}

/// A finishing request applies only if its generation is still
/// current; unmount bumps the generation so a late finish cannot
/// save its instance.
pub fn generation_current(request_generation: u64, current_generation: u64) -> bool {
    request_generation == current_generation
}

/// Service input is disabled until services exist; its placeholder
/// switches while loading. Add-feed is disabled without a URL.
pub fn service_input_disabled(service_count: usize) -> bool {
    service_count == 0
}

pub fn add_feed_disabled(feed_url: Option<&str>) -> bool {
    feed_url.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(id: &str, name: &str, url: &str) -> Service {
        Service {
            id: id.into(),
            name: name.into(),
            url: url.into(),
        }
    }

    #[test]
    fn ranking() {
        assert_eq!(service_rank("YouTube", "you"), 0);
        assert_eq!(service_rank("RSS YouTube", "you"), 1);
        assert_eq!(service_rank("MyYouTube", "you"), 2);
        assert_eq!(service_rank("Vimeo", "you"), 3);
        let services = vec![
            service("a", "Vimeo", ""),
            service("b", "MyYouTube", ""),
            service("c", "YouTube", ""),
        ];
        let ranked = ranked_services(&services, " you ", false);
        let ids: Vec<&str> = ranked.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["c", "b", "a"]);
        assert_eq!(ranked_services(&services, "", false).len(), 3);
        assert_eq!(ranked_services(&services, "you", true)[0].id, "a");
    }

    #[test]
    fn labels_and_selection() {
        let services = vec![
            service("one", "News", "https://example.com"),
            service("two", "News", "https://example.com"),
            service("three", "Blog", ""),
        ];
        let labels = service_labels(&services);
        assert_eq!(labels[0], "News (https://example.com) · one");
        assert_eq!(labels[2], "Blog");
        assert_eq!(
            select_service(&services, &labels, " blog ").unwrap().id,
            "three"
        );
        assert_eq!(
            select_service(&services, &labels, "news").unwrap().id,
            "one"
        );
        assert!(select_service(&services, &labels, "").is_none());
        assert!(select_service(&services, &labels, "zzz").is_none());
        assert!(editing_clears_selection(true, "x", "Blog"));
        assert!(!editing_clears_selection(true, "Blog", "Blog"));
        assert_eq!(
            instance_display_text("rsshub.example.com", "/feed/", "DE"),
            "rsshub.example.com/feed DE"
        );
        assert_eq!(instance_display_text("host", "/", ""), "host");
    }

    #[test]
    fn parameters_and_guards() {
        let optional = Parameter {
            name: "lang".into(),
            optional: true,
            default: "missing".into(),
            options: vec![("en".into(), "English".into())],
        };
        let required = Parameter {
            name: "id".into(),
            optional: false,
            default: "x".into(),
            options: vec![("x".into(), "X".into()), ("y".into(), "Y".into())],
        };
        let free = Parameter {
            name: "q".into(),
            optional: false,
            default: String::new(),
            options: vec![],
        };
        assert_eq!(parameter_options(&optional, "Not set")[0].0, "");
        assert_eq!(parameter_options(&required, "Not set").len(), 2);
        assert_eq!(
            route_presets(&[optional, required, free], "Not set"),
            vec![
                ("lang".to_string(), String::new()),
                ("id".to_string(), "x".to_string())
            ]
        );
        assert!(load_services_skipped(Some("u"), "u", true, 0));
        assert!(load_services_skipped(Some("u"), "u", false, 3));
        assert!(!load_services_skipped(Some("u"), "u", false, 0));
        assert!(!load_services_skipped(None, "", false, 3));
        assert!(invalid_instance_errors(" nope "));
        assert!(!invalid_instance_errors("  "));
        assert!(generation_current(2, 2));
        assert!(!generation_current(2, 3));
        assert!(service_input_disabled(0));
        assert!(add_feed_disabled(None));
        assert!(!add_feed_disabled(Some("https://example.com/feed")));
    }
}
