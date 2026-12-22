//! The `Headers` class from `src/tvos/runtime/fetch.js`.
//!
//! Caller boundary: converting arbitrary JavaScript init values (a
//! `Headers`, an iterable of pairs, or a plain object) into name/value
//! pairs, and `forEach` callbacks with their `thisArg`, stay with the
//! caller. This module owns the case-insensitive multi-value store and
//! its iteration order. `Request`, `Response`, and `fetch` itself are
//! not ported here.

/// Header values keyed by lower-cased name, in first-insertion order
/// like the source `Map`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Headers {
    values: Vec<(String, Vec<String>)>,
}

impl Headers {
    pub fn new() -> Self {
        Self::default()
    }

    /// Constructor from pairs: each pair is appended, so repeated names
    /// accumulate (also how copying another `Headers` behaves, since it
    /// iterates its entries).
    pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut headers = Self::new();
        for (name, value) in pairs {
            headers.append(name, value);
        }
        headers
    }

    fn slot(&mut self, key: &str) -> &mut Vec<String> {
        if let Some(index) = self.values.iter().position(|(name, _)| name == key) {
            &mut self.values[index].1
        } else {
            self.values.push((key.to_string(), Vec::new()));
            &mut self.values.last_mut().expect("just pushed").1
        }
    }

    fn lookup(&self, name: &str) -> Option<&Vec<String>> {
        let key = name.to_lowercase();
        self.values
            .iter()
            .find(|(stored, _)| *stored == key)
            .map(|(_, values)| values)
    }

    pub fn append(&mut self, name: &str, value: &str) {
        self.slot(&name.to_lowercase()).push(value.to_string());
    }

    /// Replaces all values; an existing name keeps its insertion slot,
    /// as `Map.set` does.
    pub fn set(&mut self, name: &str, value: &str) {
        *self.slot(&name.to_lowercase()) = vec![value.to_string()];
    }

    /// All values joined with `", "`, or `None` when absent.
    pub fn get(&self, name: &str) -> Option<String> {
        self.lookup(name).map(|values| values.join(", "))
    }

    /// `set-cookie` values stay separate instead of joining.
    pub fn get_set_cookie(&self) -> Vec<String> {
        self.lookup("set-cookie").cloned().unwrap_or_default()
    }

    pub fn has(&self, name: &str) -> bool {
        self.lookup(name).is_some()
    }

    pub fn delete(&mut self, name: &str) {
        let key = name.to_lowercase();
        self.values.retain(|(stored, _)| *stored != key);
    }

    /// Entries sorted by name; each `set-cookie` value is its own
    /// entry, every other name yields its joined value once.
    pub fn entries(&self) -> Vec<(String, String)> {
        let mut names: Vec<&String> = self.values.iter().map(|(name, _)| name).collect();
        names.sort();
        let mut entries = Vec::new();
        for name in names {
            if name == "set-cookie" {
                for value in self.get_set_cookie() {
                    entries.push((name.clone(), value));
                }
            } else if let Some(value) = self.get(name) {
                entries.push((name.clone(), value));
            }
        }
        entries
    }

    /// One key per entry, so `set-cookie` repeats per value.
    pub fn keys(&self) -> Vec<String> {
        self.entries().into_iter().map(|(name, _)| name).collect()
    }

    pub fn values(&self) -> Vec<String> {
        self.entries().into_iter().map(|(_, value)| value).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_case_insensitive_and_values_join() {
        let mut headers = Headers::new();
        headers.append("Content-Type", "text/html");
        headers.append("content-type", "charset=utf-8");
        assert_eq!(
            headers.get("CONTENT-TYPE").as_deref(),
            Some("text/html, charset=utf-8")
        );
        assert!(headers.has("cOnTeNt-TyPe"));
        assert_eq!(headers.get("missing"), None);
    }

    #[test]
    fn set_replaces_and_delete_removes() {
        let mut headers = Headers::from_pairs([("x-a", "1"), ("x-a", "2"), ("x-b", "3")]);
        headers.set("X-A", "only");
        assert_eq!(headers.get("x-a").as_deref(), Some("only"));
        headers.delete("x-B");
        assert!(!headers.has("x-b"));
        headers.delete("x-b");
        assert_eq!(headers.entries(), vec![("x-a".into(), "only".into())]);
    }

    #[test]
    fn entries_sort_by_name_with_set_cookie_split() {
        let headers = Headers::from_pairs([
            ("z-last", "z"),
            ("set-cookie", "a=1"),
            ("accept", "text/html"),
            ("Set-Cookie", "b=2"),
        ]);
        assert_eq!(
            headers.entries(),
            vec![
                ("accept".into(), "text/html".into()),
                ("set-cookie".into(), "a=1".into()),
                ("set-cookie".into(), "b=2".into()),
                ("z-last".into(), "z".into()),
            ]
        );
        assert_eq!(headers.get_set_cookie(), vec!["a=1", "b=2"]);
        assert_eq!(
            headers.keys(),
            vec!["accept", "set-cookie", "set-cookie", "z-last"]
        );
        assert_eq!(headers.values(), vec!["text/html", "a=1", "b=2", "z"]);
        // `get` still joins set-cookie; only iteration splits it.
        assert_eq!(headers.get("set-cookie").as_deref(), Some("a=1, b=2"));
    }

    #[test]
    fn copying_through_entries_keeps_set_cookie_separate() {
        let original = Headers::from_pairs([("set-cookie", "a=1"), ("set-cookie", "b=2")]);
        let copy = Headers::from_pairs(
            original
                .entries()
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str())),
        );
        assert_eq!(copy.get_set_cookie(), vec!["a=1", "b=2"]);
    }

    #[test]
    fn empty_headers_have_no_entries() {
        let headers = Headers::new();
        assert!(headers.entries().is_empty());
        assert!(headers.get_set_cookie().is_empty());
        assert_eq!(headers.get("set-cookie"), None);
    }
}
