//! The pure logic of `src/renderer/helpers/polyfills.js`, for engines
//! without `AbortSignal.any`, `Promise.withResolvers`, or `URL.parse` /
//! `URL.canParse` (Android WebViews before Chrome 126, such as Huawei's).
//! The caller owns the real `AbortSignal`s, promises, and `URL` objects and
//! drives these state machines from their events; reasons and values are
//! carried as plain strings/values here. The `AbortSignal.any` tests below
//! mirror `tests/unit/polyfills.test.mjs`; the other two polyfills have no
//! JS tests, so their tests follow the source directly.

/// One source signal of a combined signal, as the caller reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct AbortSource {
    pub aborted: bool,
    pub reason: Option<String>,
}

/// `AbortSignal.any(sources)`: the combined signal aborts with the first
/// source's reason, and aborting releases the listeners on the others, so
/// a long-lived source does not keep listeners of finished requests.
#[derive(Debug, PartialEq)]
pub struct CombinedAbort {
    pub aborted: bool,
    pub reason: Option<String>,
    /// Sources still holding a listener for this combined signal.
    pub listening: Vec<bool>,
}

impl CombinedAbort {
    pub fn any(sources: &[AbortSource]) -> Self {
        if let Some(aborted) = sources.iter().find(|source| source.aborted) {
            // Already aborted: no listeners are ever attached.
            return Self {
                aborted: true,
                reason: aborted.reason.clone(),
                listening: vec![false; sources.len()],
            };
        }
        Self {
            aborted: false,
            reason: None,
            listening: vec![true; sources.len()],
        }
    }

    /// Source `index` fired its abort event with `reason`. The first abort
    /// wins; later ones change nothing.
    pub fn source_aborted(&mut self, index: usize, reason: Option<String>) {
        if self.aborted || !self.listening.get(index).copied().unwrap_or(false) {
            return;
        }
        for listening in &mut self.listening {
            *listening = false;
        }
        self.aborted = true;
        self.reason = reason;
    }
}

/// `Promise.withResolvers()`: a promise plus its settle functions. Like a
/// real promise, only the first settle counts.
#[derive(Debug, PartialEq)]
pub enum Deferred<T, E> {
    Pending,
    Resolved(T),
    Rejected(E),
}

impl<T, E> Deferred<T, E> {
    pub fn new() -> Self {
        Self::Pending
    }

    pub fn resolve(&mut self, value: T) {
        if matches!(self, Self::Pending) {
            *self = Self::Resolved(value);
        }
    }

    pub fn reject(&mut self, reason: E) {
        if matches!(self, Self::Pending) {
            *self = Self::Rejected(reason);
        }
    }
}

impl<T, E> Default for Deferred<T, E> {
    fn default() -> Self {
        Self::new()
    }
}

fn scheme_of(url: &str) -> Option<&str> {
    let colon = url.find(':')?;
    let scheme = &url[..colon];
    let mut chars = scheme.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then_some(scheme)
}

fn is_absolute_url(url: &str) -> bool {
    // Whitespace and control characters make the URL constructor throw.
    if url.is_empty() || url.chars().any(|c| c.is_control() || c == ' ') {
        return false;
    }
    match scheme_of(url) {
        // Hierarchical schemes need a host, as in the URL constructor.
        Some("http" | "https" | "ws" | "wss" | "ftp") => url
            .split("://")
            .nth(1)
            .is_some_and(|rest| !rest.split(['/', '?', '#']).next().unwrap_or("").is_empty()),
        Some(_) => true,
        None => false,
    }
}

/// `URL.parse(url, base)`: the resolved URL, or `None` where the URL
/// constructor would throw. Resolution covers absolute URLs and the
/// common relative forms; the caller keeps the real `URL` object.
pub fn url_parse(url: &str, base: Option<&str>) -> Option<String> {
    if is_absolute_url(url) {
        return Some(url.to_string());
    }
    let base = base.filter(|base| is_absolute_url(base))?;
    if url.chars().any(|c| c.is_control() || c == ' ') {
        return None;
    }
    if let Some(rest) = url.strip_prefix("//") {
        let scheme = scheme_of(base)?;
        let resolved = format!("{scheme}://{rest}");
        return is_absolute_url(&resolved).then_some(resolved);
    }
    let (origin, path) = match base.split_once("://") {
        Some((scheme, rest)) => {
            let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
            (format!("{scheme}://{host}"), format!("/{path}"))
        }
        None => return None,
    };
    if url.starts_with('/') {
        return Some(format!("{origin}{url}"));
    }
    if url.is_empty() || url.starts_with(['?', '#']) {
        let base_path = path.split(['?', '#']).next().unwrap_or("");
        return Some(format!("{origin}{base_path}{url}"));
    }
    let directory = path.rsplit_once('/').map_or("/", |(dir, _)| dir);
    Some(format!("{origin}{directory}/{url}"))
}

/// `URL.canParse(url, base)`.
pub fn url_can_parse(url: &str, base: Option<&str>) -> bool {
    url_parse(url, base).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(aborted: bool, reason: Option<&str>) -> AbortSource {
        AbortSource {
            aborted,
            reason: reason.map(str::to_string),
        }
    }

    #[test]
    fn any_aborts_with_the_first_source_reason_and_releases_the_others() {
        let mut combined = CombinedAbort::any(&[source(false, None), source(false, None)]);
        assert!(!combined.aborted);
        assert_eq!(combined.listening, vec![true, true]);

        combined.source_aborted(0, Some("cancelled".to_string()));
        assert!(combined.aborted);
        assert_eq!(combined.reason.as_deref(), Some("cancelled"));
        // A long-lived source must not keep listeners of finished requests.
        assert_eq!(combined.listening, vec![false, false]);

        combined.source_aborted(1, Some("shutdown".to_string()));
        assert_eq!(combined.reason.as_deref(), Some("cancelled"));
    }

    #[test]
    fn any_returns_an_aborted_signal_for_an_aborted_source() {
        let combined = CombinedAbort::any(&[source(false, None), source(true, Some("gone"))]);
        assert!(combined.aborted);
        assert_eq!(combined.reason.as_deref(), Some("gone"));
        assert_eq!(combined.listening, vec![false, false]);
    }

    #[test]
    fn with_resolvers_settles_once() {
        let mut deferred = Deferred::<i32, &str>::new();
        deferred.resolve(1);
        deferred.reject("late");
        deferred.resolve(2);
        assert_eq!(deferred, Deferred::Resolved(1));

        let mut rejected = Deferred::<i32, &str>::new();
        rejected.reject("no");
        rejected.resolve(1);
        assert_eq!(rejected, Deferred::Rejected("no"));
    }

    #[test]
    fn url_parse_and_can_parse() {
        assert_eq!(
            url_parse("https://example.test/a", None).as_deref(),
            Some("https://example.test/a")
        );
        assert_eq!(url_parse("not a url", None), None);
        assert_eq!(
            url_parse("b", Some("https://example.test/a/page")).as_deref(),
            Some("https://example.test/a/b")
        );
        assert!(url_can_parse("/a", Some("https://example.test/")));
        assert!(!url_can_parse("/a", None));
        assert!(!url_can_parse("https://", None));
    }
}
