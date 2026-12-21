//! Port of `src/renderer/helpers/player/overrideShakaMethods.js`.
//! Tests mirror `tests/unit/override-shaka-methods.test.mjs`.
//! The caller models the prototype's own properties and the instance's own
//! properties; equal prototype values are the compiled aliases of a method.

use std::collections::HashMap;

/// One Shaka instance: prototype properties plus its own overrides.
pub struct ShakaInstance<T> {
    prototype: Vec<(String, T)>,
    own: HashMap<String, T>,
}

impl<T: Clone + PartialEq> ShakaInstance<T> {
    pub fn new(prototype: Vec<(String, T)>) -> Self {
        Self {
            prototype,
            own: HashMap::new(),
        }
    }

    /// Own property first, then the prototype's, as in JS lookup.
    pub fn get(&self, name: &str) -> Option<&T> {
        self.own.get(name).or_else(|| {
            self.prototype
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value)
        })
    }

    pub fn has_own(&self, name: &str) -> bool {
        self.own.contains_key(name)
    }

    /// Override exported methods and their compiled aliases on this
    /// instance only. The returned token restores the prior state.
    pub fn override_methods(&mut self, methods: Vec<(String, T)>) -> ShakaOverride<T> {
        let mut originals: Vec<(String, Option<T>)> = Vec::new();
        for (name, replacement) in methods {
            let original = self.get(&name).cloned();
            let mut aliases = vec![name];
            if let Some(original) = &original {
                for (alias, value) in &self.prototype {
                    if value == original && !aliases.contains(alias) {
                        aliases.push(alias.clone());
                    }
                }
            }
            for alias in aliases {
                if !originals.iter().any(|(key, _)| key == &alias) {
                    originals.push((alias.clone(), self.own.get(&alias).cloned()));
                }
                self.own.insert(alias, replacement.clone());
            }
        }
        ShakaOverride { originals }
    }
}

/// The restore closure returned by the JS `overrideShakaMethods`.
pub struct ShakaOverride<T> {
    originals: Vec<(String, Option<T>)>,
}

impl<T> ShakaOverride<T> {
    pub fn restore(self, instance: &mut ShakaInstance<T>) {
        for (name, descriptor) in self.originals {
            match descriptor {
                Some(value) => {
                    instance.own.insert(name, value);
                }
                None => {
                    instance.own.remove(&name);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiled_fullscreen_calls_use_native_methods_without_changing_other_players() {
        // `false` is the original method's result, `true` the native one's;
        // both prototype names hold the same original, so they are aliases.
        let prototype = vec![
            ("isFullScreenEnabled".to_string(), false),
            ("a".to_string(), false),
        ];
        let mut native = ShakaInstance::new(prototype.clone());
        let other = ShakaInstance::new(prototype);

        let restore = native.override_methods(vec![("isFullScreenEnabled".to_string(), true)]);
        assert_eq!(native.get("isFullScreenEnabled"), Some(&true));
        assert_eq!(native.get("a"), Some(&true));
        assert_eq!(other.get("a"), Some(&false));

        restore.restore(&mut native);
        assert_eq!(native.get("a"), Some(&false));
        assert!(!native.has_own("a"));
    }
}
