//! Port of `tests/helpers/group-store-module.mjs`.
//!
//! The helper loads a groups store module (such as
//! `subscription-groups.js`) into a `node:vm` sandbox with its imports
//! stripped and the group helpers injected, so unit tests can exercise
//! the store logic without the renderer. Reading the files and running
//! the sandbox stay with the caller; this module keeps the source
//! transform, the combined source, and the sandbox defaults. There is
//! no JS unit test for the helper itself; the tests below come from the
//! source branches.

/// The shared module every groups store module is combined with.
pub const GROUP_MODULE_FILE: &str = "group-module.js";

/// Where the store modules live, relative to the repository root.
pub const STORE_MODULES_DIR: &str = "src/renderer/store/modules";

/// The locale the sandbox's `i18n` stub reports.
pub const DEFAULT_LOCALE: &str = "en";

/// Names injected into the sandbox before the caller's context: the
/// group helpers, the platform globals, and the `i18n`/`localStorage`
/// stubs. A caller context key of the same name overrides the default.
pub const SANDBOX_DEFAULT_KEYS: [&str; 8] = [
    "applyMemberChanges",
    "normalizeIds",
    "sortGroupsByName",
    "crypto",
    "console",
    "Intl",
    "i18n",
    "localStorage",
];

/// The sandbox `localStorage` stub: reads miss, writes are dropped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LocalStorageStub;

impl LocalStorageStub {
    pub fn get_item(&self, _key: &str) -> Option<String> {
        None
    }

    pub fn set_item(&self, _key: &str, _value: &str) {}

    pub fn remove_item(&self, _key: &str) {}
}

/// Removes the import statements the sandbox cannot resolve: every
/// `import ... from '...'` starting at a line start, through the newline
/// after the quoted path. The match is lazy across lines, so a
/// multi-line named import goes in one piece and the first
/// ` from '...'` ends it.
fn strip_imports(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    loop {
        // Find the next line that starts with `import`.
        let mut search_from = 0;
        let import_at = loop {
            match rest[search_from..].find("import") {
                Some(found) => {
                    let index = search_from + found;
                    if index == 0 || rest.as_bytes()[index - 1] == b'\n' {
                        break Some(index);
                    }
                    search_from = index + 6;
                }
                None => break None,
            }
        };
        let Some(index) = import_at else {
            out.push_str(rest);
            return out;
        };
        // The lazy `[\s\S]*? from ['"][^'"]+['"]\n` tail.
        let tail = &rest[index + 6..];
        let mut end = None;
        let mut from_search = 0;
        while let Some(found) = tail[from_search..].find(" from ") {
            let quote_at = from_search + found + 6;
            let quote = tail.as_bytes().get(quote_at).copied();
            if quote == Some(b'\'') || quote == Some(b'"') {
                let path_start = quote_at + 1;
                if let Some(close) = tail[path_start..]
                    .find(['\'', '"'])
                    .map(|offset| path_start + offset)
                {
                    // [^'"]+ needs at least one path character and a
                    // newline must follow; the regex's opening and
                    // closing quotes need not match.
                    if close > path_start && tail.as_bytes().get(close + 1) == Some(&b'\n') {
                        end = Some(index + 6 + close + 2);
                        break;
                    }
                }
            }
            from_search += found + 6;
        }
        match end {
            Some(end) => {
                out.push_str(&rest[..index]);
                rest = &rest[end..];
            }
            None => {
                // Not an import statement the regex would match; keep it
                // and look for the next one after it.
                out.push_str(&rest[..index + 6]);
                rest = &rest[index + 6..];
            }
        }
    }
}

/// Strips the module syntax the sandbox cannot run: imports removed,
/// `export` dropped before function declarations, and the first
/// `export default` turned into the `storeModule` assignment the caller
/// reads back.
pub fn without_imports(source: &str) -> String {
    let stripped = strip_imports(source);
    let mut out = String::with_capacity(stripped.len());
    let mut default_replaced = false;
    for line in stripped.split_inclusive('\n') {
        if let Some(rest) = line.strip_prefix("export function") {
            out.push_str("function");
            out.push_str(rest);
        } else if !default_replaced {
            if let Some(rest) = line.strip_prefix("export default ") {
                out.push_str("globalThis.storeModule = ");
                out.push_str(rest);
                default_replaced = true;
            } else {
                out.push_str(line);
            }
        } else {
            out.push_str(line);
        }
    }
    out
}

/// The source the sandbox runs: the shared group module, a newline, then
/// the store module, both transformed.
pub fn combined_source(group_module: &str, store_module: &str) -> String {
    format!(
        "{}\n{}",
        without_imports(group_module),
        without_imports(store_module)
    )
}

/// The sandbox's keys after the caller's context is spread over the
/// defaults: an overriding key keeps its default position, new keys
/// append in context order, as object spread does.
pub fn sandbox_keys(context_keys: &[&str]) -> Vec<String> {
    let mut keys: Vec<String> = SANDBOX_DEFAULT_KEYS
        .iter()
        .map(|key| key.to_string())
        .collect();
    for key in context_keys {
        if !keys.iter().any(|existing| existing == key) {
            keys.push(key.to_string());
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_single_and_multi_line_imports() {
        let source =
            "import { a } from './a.js'\nimport {\n  b,\n  c\n} from \"./b.js\"\nconst x = 1\n";
        assert_eq!(without_imports(source), "const x = 1\n");
    }

    #[test]
    fn keeps_imports_the_regex_would_not_match() {
        // No trailing newline after the path, and a bare side-effect
        // import has no `from`, so both survive.
        assert_eq!(
            without_imports("import { a } from './a.js'"),
            "import { a } from './a.js'"
        );
        assert_eq!(
            without_imports("import './side-effect.js'\nconst x = 1\n"),
            "import './side-effect.js'\nconst x = 1\n"
        );
        // Indented imports are not at a line start.
        assert_eq!(
            without_imports("  import { a } from './a.js'\n"),
            "  import { a } from './a.js'\n"
        );
    }

    #[test]
    fn rewrites_exports_for_the_sandbox() {
        let source = "export function make() {}\nexport default { make }\nexport default other\n";
        assert_eq!(
            without_imports(source),
            "function make() {}\nglobalThis.storeModule = { make }\nexport default other\n"
        );
    }

    #[test]
    fn combines_the_group_module_and_the_store_module() {
        assert_eq!(
            combined_source(
                "import { a } from './a.js'\nexport function group() {}\n",
                "export default {}\n"
            ),
            "function group() {}\n\nglobalThis.storeModule = {}\n"
        );
    }

    #[test]
    fn context_overrides_keep_default_positions() {
        let keys = sandbox_keys(&["localStorage", "extra"]);
        assert_eq!(keys.len(), SANDBOX_DEFAULT_KEYS.len() + 1);
        assert_eq!(keys[7], "localStorage");
        assert_eq!(keys[keys.len() - 1], "extra");
        let stub = LocalStorageStub;
        assert_eq!(stub.get_item("anything"), None);
        stub.set_item("k", "v");
        stub.remove_item("k");
        assert_eq!(stub.get_item("k"), None);
    }
}
