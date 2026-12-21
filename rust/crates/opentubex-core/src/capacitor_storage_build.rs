//! Capacitor storage replacement, ported from the
//! `NormalModuleReplacementPlugin` in `_scripts/rspack/capacitor.config.js`.
//! The unit tests below mirror `tests/unit/capacitor-storage-build.test.mjs`.
//!
//! Only NeDB's own `./storage.js` is swapped for the Android storage
//! implementation; every other module keeps its request untouched.

/// The request the bundler should use for `request` resolved from
/// `context`, given the Android storage module's path. Windows contexts
/// use backslashes, so separators are normalized before matching.
pub fn replaced_storage_request(
    context: &str,
    request: &str,
    android_storage_path: &str,
) -> String {
    // The plugin only fires for requests matching /^\.\/storage\.js$/.
    if request != "./storage.js" {
        return request.to_string();
    }
    let context = context.replace('\\', "/");
    if context.contains("@seald-io/nedb") && context.ends_with("/lib") {
        android_storage_path.to_string()
    } else {
        request.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANDROID_STORAGE: &str = "/project/src/datastores/androidStorage.js";

    #[test]
    fn capacitor_replaces_only_nedb_storage_with_slash_paths() {
        let context = ["project", "node_modules", "@seald-io", "nedb", "lib"].join("/");
        assert_eq!(
            replaced_storage_request(&context, "./storage.js", ANDROID_STORAGE),
            ANDROID_STORAGE
        );
        assert_eq!(
            replaced_storage_request(
                "project/node_modules/other/lib",
                "./storage.js",
                ANDROID_STORAGE
            ),
            "./storage.js"
        );
    }

    #[test]
    fn capacitor_replaces_only_nedb_storage_with_backslash_paths() {
        let context = ["project", "node_modules", "@seald-io", "nedb", "lib"].join("\\");
        assert_eq!(
            replaced_storage_request(&context, "./storage.js", ANDROID_STORAGE),
            ANDROID_STORAGE
        );
        assert_eq!(
            replaced_storage_request(
                "project/node_modules/other/lib",
                "./storage.js",
                ANDROID_STORAGE
            ),
            "./storage.js"
        );
    }
}
