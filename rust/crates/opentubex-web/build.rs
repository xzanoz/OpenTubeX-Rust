//! About shows the product version from the root
//! `package.json`, not this crate's own version.

use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let package = manifest.join("../../../package.json");
    println!("cargo:rerun-if-changed={}", package.display());
    let version = std::fs::read_to_string(&package)
        .ok()
        .and_then(|text| {
            text.split("\"version\": \"")
                .nth(1)
                .map(|rest| rest.split('"').next().unwrap_or_default().to_owned())
        })
        .filter(|version| !version.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
    println!("cargo:rustc-env=OPENTUBEX_VERSION={version}");
}
