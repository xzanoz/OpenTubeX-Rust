//! Port of `src/renderer/helpers/capacitorPlugins.js`.
//!
//! Caller boundary: Capacitor's own `registerPlugin` stays with the
//! caller, which supplies it as the `create` closure; this module keeps
//! only the register-once cache, so modules that load at different
//! times share one proxy per name instead of registering it twice,
//! which Capacitor rejects. No JavaScript test covers this file, so
//! the tests follow the branches of the source.

/// The plugin cache, keyed by plugin name in registration order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginRegistry<T> {
    plugins: Vec<(String, T)>,
}

impl<T> PluginRegistry<T> {
    pub fn new() -> Self {
        Self {
            plugins: Vec::new(),
        }
    }

    /// The plugin registered under `name`, registering it through
    /// `create` first if this name has not been seen yet.
    pub fn register_plugin_once(&mut self, name: &str, create: impl FnOnce(&str) -> T) -> &T {
        if let Some(index) = self.plugins.iter().position(|(known, _)| known == name) {
            return &self.plugins[index].1;
        }
        self.plugins.push((name.to_string(), create(name)));
        &self.plugins.last().expect("just pushed").1
    }

    /// Whether `name` has already been registered.
    pub fn contains(&self, name: &str) -> bool {
        self.plugins.iter().any(|(known, _)| known == name)
    }

    /// How many distinct plugins have been registered.
    pub fn len(&self) -> usize {
        self.plugins.len()
    }

    pub fn is_empty(&self) -> bool {
        self.plugins.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn registers_each_name_once_and_shares_the_proxy() {
        let created = Cell::new(0);
        let mut registry = PluginRegistry::new();
        assert!(registry.is_empty());

        let first = *registry.register_plugin_once("AndroidShare", |name| {
            created.set(created.get() + 1);
            name.len()
        });
        let second = *registry.register_plugin_once("AndroidShare", |_| {
            created.set(created.get() + 1);
            0
        });
        assert_eq!(first, "AndroidShare".len());
        assert_eq!(second, first);
        assert_eq!(created.get(), 1);
        assert!(registry.contains("AndroidShare"));
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn distinct_names_register_separately() {
        let mut registry = PluginRegistry::new();
        assert_eq!(*registry.register_plugin_once("A", str::len), 1);
        assert_eq!(*registry.register_plugin_once("Longer", str::len), 6);
        assert!(!registry.contains("Missing"));
        assert_eq!(registry.len(), 2);
    }
}
