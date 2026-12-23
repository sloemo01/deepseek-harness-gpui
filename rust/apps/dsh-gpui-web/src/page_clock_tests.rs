//! The standard library's clock panics in a browser, and a page that panicked
//! draws nothing more. Code of the page takes the clock from `gpui` or
//! `web_time`, in this package and in every one the page is built from.
use std::path::{Path, PathBuf};

/// Code that no page runs, apart from modules marked so where they are named:
/// the host's half of a shared package, and what is compiled for the Mac alone.
const NATIVE_ONLY: &[&str] = &[
    "dsh-gpui-web/src/inspection.rs", "ui-account-notifications/src/units/u140a/platform/mod.rs",
    "client-ui-forge/src/units/u044/git.rs", "timeline/src/units/u053a", "timeline/src/units/u074b/clock.rs",
];

/// The folders of the packages that `package` puts in a page, itself among them.
fn packages(package: PathBuf, found: &mut Vec<PathBuf>) {
    let package = package.canonicalize().unwrap();
    if found.contains(&package) {
        return;
    }
    let manifest = std::fs::read_to_string(package.join("Cargo.toml")).unwrap();
    found.push(package.clone());
    let mut linked = false;
    for line in manifest.lines() {
        if line.starts_with('[') {
            linked = line == "[dependencies]" || line == r#"[target.'cfg(target_arch = "wasm32")'.dependencies]"#;
        } else if linked && !line.contains("optional = true")
            && let Some((_, path)) = line.split_once("path = \"")
        {
            packages(package.join(path.split('"').next().unwrap()), found);
        }
    }
}

fn sources(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.contains("native") || name.contains("tests") {
        } else if path.is_dir() {
            sources(&path, out);
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
}

/// The modules `file` leaves out of a page, as files or folders.
fn left_out(file: &Path) -> Vec<PathBuf> {
    let code = std::fs::read_to_string(file).unwrap();
    let (folder, stem) = (file.parent().unwrap(), file.file_stem().unwrap().to_string_lossy().into_owned());
    let folder = if ["lib", "mod"].contains(&stem.as_str()) { folder.to_owned() } else { folder.join(stem) };
    ["#[cfg(not(target_arch = \"wasm32\"))]\n", "#[cfg(target_os = \"macos\")]\n"]
        .iter()
        .flat_map(|mark| code.split(mark).skip(1))
        .filter_map(|rest| rest.lines().next()?.trim().strip_suffix(';')?.split_once("mod "))
        .flat_map(|(_, name)| [folder.join(name), folder.join(format!("{name}.rs"))])
        .collect()
}

/// Whether `code` takes the clock from the standard library, tests aside.
fn reads_the_system_clock(code: &str) -> bool {
    let tests = code.match_indices("#[cfg(test)]\n").find(|(at, mark)| {
        let next = code[at + mark.len()..].lines().next().unwrap_or_default();
        next.contains("mod ") && next.ends_with('{')
    });
    let code = &code[..tests.map_or(code.len(), |(at, _)| at)];
    let clock = |text: &str| {
        text.split(|c: char| !c.is_alphanumeric()).any(|word| word == "Instant" || word == "SystemTime")
    };
    let imported = code.split("use std::").skip(1).any(|rest| {
        let list = rest.split(';').next().unwrap();
        list.contains("time::") && clock(list)
    });
    imported || ["Instant", "SystemTime"].iter().any(|kind| code.contains(&format!("std::time::{kind}::now")))
}

#[test]
fn code_of_the_page_never_reads_the_system_clock() {
    assert!(reads_the_system_clock("use std::{cell::Cell, time::{Duration, Instant}};"));
    assert!(reads_the_system_clock("let at = std::time::SystemTime::now();"));
    assert!(!reads_the_system_clock("use std::{rc::Rc, time::Duration};\nuse web_time::Instant;"));
    assert!(!reads_the_system_clock("fn a() {}\n#[cfg(test)]\nmod checks {\nuse std::time::Instant;\n}"));

    let mut folders = Vec::new();
    packages(PathBuf::from(env!("CARGO_MANIFEST_DIR")), &mut folders);
    let mut files = Vec::new();
    folders.iter().for_each(|folder| sources(&folder.join("src"), &mut files));
    assert!(folders.len() > 40 && files.len() > 400, "{} packages, {} files", folders.len(), files.len());
    let out: Vec<_> = files.iter().flat_map(|file| left_out(file)).collect();
    files.retain(|file| !out.iter().any(|out| file.starts_with(out)));
    files.retain(|file| !NATIVE_ONLY.iter().any(|native| file.to_string_lossy().contains(native)));
    files.retain(|file| reads_the_system_clock(&std::fs::read_to_string(file).unwrap()));
    assert!(files.is_empty(), "{files:#?}");
}
