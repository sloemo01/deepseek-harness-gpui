//! The application bundle behind the permission chip.
//!
//! The chip shows the application the macOS provider reported
//! (`launchApplication`), never a path this client invents, so the bundle the
//! user drags into System Settings is the one macOS checks.

use std::path::{Path, PathBuf};

/// Bundle suffix macOS uses for application directories.
pub(super) const APP_SUFFIX: &str = ".app";

/// The application bundle that contains `path`, when it names one.
///
/// A path may be the bundle itself or anything inside it, such as
/// `Contents/MacOS/dsh-native`; the last `.app` component ends the bundle.
pub(super) fn bundle_path(path: &str) -> Option<PathBuf> {
    let mut bundle = PathBuf::new();
    let mut deepest = None;
    for component in Path::new(path).components() {
        bundle.push(component);
        if component
            .as_os_str()
            .to_string_lossy()
            .ends_with(APP_SUFFIX)
        {
            deepest = Some(bundle.clone());
        }
    }
    deepest
}

/// The existing application bundle at `path`.
///
/// Returns `None` for a path outside a bundle and for a bundle that is not a
/// directory on disk; a drag item must point at a file the drop target can read.
pub(super) fn existing_application(path: &str) -> Option<PathBuf> {
    bundle_path(path).filter(|bundle| bundle.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bundle_is_found_from_its_executable_or_itself() {
        let bundle = Some(PathBuf::from("/Applications/DSH.app"));
        assert_eq!(bundle_path("/Applications/DSH.app/Contents/Helpers/dsh-computer-use"), bundle);
        assert_eq!(bundle_path("/Applications/DSH.app"), bundle);
        // A bundle inside another one is the one macOS checks.
        assert_eq!(
            bundle_path("/Applications/DSH.app/Contents/Inner.app/Contents/MacOS/inner"),
            Some(PathBuf::from("/Applications/DSH.app/Contents/Inner.app"))
        );
        assert_eq!(bundle_path("/usr/bin/true"), None);
        assert_eq!(bundle_path(""), None);
    }

    #[test]
    fn only_an_existing_bundle_can_be_dragged() {
        let root = std::env::temp_dir().join(format!("dsh-cua-bundle-{}", std::process::id()));
        let bundle = root.join("DSH Computer Use.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        let executable = bundle.join("Contents/MacOS/dsh-cua-native");
        std::fs::write(&executable, b"binary").unwrap();

        assert_eq!(existing_application(&executable.to_string_lossy()), Some(bundle));

        // A path outside a bundle, and a bundle that is only a file, have none.
        assert_eq!(existing_application("/usr/bin/true"), None);
        let plain = root.join("plain");
        std::fs::write(&plain, b"x").unwrap();
        assert_eq!(existing_application(&plain.to_string_lossy()), None);

        std::fs::remove_dir_all(&root).unwrap();
    }
}
