//! Exposes the workspace package version and the build label the sidebar shows.
//!
//! `DSH_PACKAGE_VERSION` is the root `package.json` version; `DSH_BUILD_LABEL`
//! appends the short git revision (`<version>-<sha>`), or equals the version
//! when git is unavailable.

use std::process::Command;

fn main() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../package.json");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rerun-if-changed=../../../.git/HEAD");
    let version = std::fs::read_to_string(&manifest)
        .ok()
        .and_then(|text| {
            let rest = text.split("\"version\"").nth(1)?;
            let start = rest.find('"')? + 1;
            let end = start + rest[start..].find('"')?;
            Some(rest[start..end].to_owned())
        })
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
    let sha = Command::new("git")
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .filter(|sha| !sha.is_empty());
    let label = match sha {
        Some(sha) => format!("{version}-{sha}"),
        None => version.clone(),
    };
    println!("cargo:rustc-env=DSH_PACKAGE_VERSION={version}");
    println!("cargo:rustc-env=DSH_BUILD_LABEL={label}");
}
