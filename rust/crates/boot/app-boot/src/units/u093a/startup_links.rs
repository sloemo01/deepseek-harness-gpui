//! Readability of external package links for one launch. The probe reads no
//! package code and never changes a profile or a link target.

use dsh_prelude::{
    futures::{StreamExt, stream::FuturesUnordered},
    tokio,
};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, LazyLock, Mutex, Weak,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use super::profile::{normalize, symlinks_under};

pub const UNREADABLE_LINK: &str = "Couldn't be read when DSH started. Restart DSH to try again.";
const BUDGET: Duration = Duration::from_secs(3);

// Use the same runtime as the plugin worker, but do not load any plugins.
// A malformed manifest is for the usual reader to diagnose. Reading a declared
// patch must also succeed: the manifest alone might reside on a different disk.
const READ_FILES: &str = r#"
const fs = require('node:fs');
const path = require('node:path');
const dir = process.argv[1];
const raw = fs.readFileSync(path.join(dir, 'package.json'), 'utf8');
let manifest;
try { manifest = JSON.parse(raw); } catch { process.exit(0); }
const patch = manifest?.dsh?.bundle?.patch;
for (const file of Array.isArray(patch) ? patch : [patch]) {
  if (typeof file === 'string') fs.readFileSync(path.resolve(dir, file));
}
"#;

/// Directory entries discovered without opening the targets of their symlinks.
pub struct Probe {
    dir: PathBuf,
    links: Vec<PathBuf>,
    external: HashMap<PathBuf, Vec<(String, PathBuf)>>,
}

#[derive(Debug)]
struct Decision {
    links: Vec<PathBuf>,
    denied: BTreeSet<String>,
    paths: Vec<PathBuf>,
}

type Active = HashMap<PathBuf, Vec<Weak<Decision>>>;
static ACTIVE: LazyLock<Mutex<Active>> = LazyLock::new(Mutex::default);
static DENIALS: AtomicUsize = AtomicUsize::new(0);

/// Owning this value makes the launch's reads use the same decision. Other
/// profiles are not affected. Dropping the last launch lets the next test anew.
#[derive(Debug)]
pub struct CheckedLinks {
    dir: PathBuf,
    decision: Arc<Decision>,
}

impl Drop for CheckedLinks {
    fn drop(&mut self) {
        let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(checks) = active.get_mut(&self.dir) {
            checks.retain(|check| {
                check.strong_count() > 0 && check.as_ptr() != Arc::as_ptr(&self.decision)
            });
            if checks.is_empty() {
                active.remove(&self.dir);
            }
        }
        if !self.decision.denied.is_empty() {
            DENIALS.fetch_sub(1, Ordering::Release);
        }
    }
}

impl Probe {
    pub fn discover(dir: &Path, home: &Path) -> Self {
        let modules = dir.join("node_modules");
        let links = symlinks_under(&modules);
        let profiles = normalize(&home.join(super::profile::PROFILES_DIR));
        let external = links
            .iter()
            .filter_map(|link| {
                let target = std::fs::read_link(link).ok()?;
                let target = normalize(&link.parent()?.join(target));
                if target.starts_with(dir) || target.starts_with(&profiles) {
                    return None;
                }
                let name = link
                    .strip_prefix(&modules)
                    .ok()?
                    .iter()
                    .map(|part| part.to_str())
                    .collect::<Option<Vec<_>>>()?
                    .join("/");
                Some((target, name, link.clone()))
            })
            .fold(
                HashMap::<PathBuf, Vec<_>>::new(),
                |mut targets, (target, name, link)| {
                    targets.entry(target).or_default().push((name, link));
                    targets
                },
            );
        Self {
            dir: dir.to_path_buf(),
            links,
            external,
        }
    }

    pub fn has_external(&self) -> bool {
        !self.external.is_empty()
    }

    pub async fn check(self) -> CheckedLinks {
        self.check_with(BUDGET).await
    }

    async fn check_with(self, budget: Duration) -> CheckedLinks {
        let mut denied = BTreeSet::new();
        let mut paths = Vec::new();
        if self.has_external() {
            let node = std::env::var_os("DSH_NODE_EXECUTABLE")
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| "node".into());
            let deadline = tokio::time::Instant::now() + budget;
            let mut results = FuturesUnordered::new();
            for (target, links) in self.external {
                let mut command = tokio::process::Command::new(&node);
                command
                    .env_remove("NODE_OPTIONS")
                    .arg("-e")
                    .arg(READ_FILES)
                    .arg("--")
                    .arg(&target)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .kill_on_drop(true);
                let child = command.spawn();
                results.push(async move {
                    let readable = match child {
                        Ok(mut child) => {
                            match tokio::time::timeout_at(deadline, child.wait()).await {
                                Ok(Ok(status)) => status.success(),
                                _ => {
                                    // A child stuck in filesystem I/O may not exit yet. Send
                                    // the signal now; Tokio can reap it after startup continues.
                                    let _ = child.start_kill();
                                    false
                                }
                            }
                        }
                        Err(_) => false,
                    };
                    (readable, target, links)
                });
            }
            while let Some((readable, target, links)) = results.next().await {
                if !readable {
                    paths.push(target);
                    for (name, link) in links {
                        denied.insert(name);
                        paths.push(link);
                    }
                }
            }
        }
        let decision = Arc::new(Decision {
            links: self.links,
            denied,
            paths,
        });
        let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        active
            .entry(self.dir.clone())
            .or_default()
            .push(Arc::downgrade(&decision));
        if !decision.denied.is_empty() {
            DENIALS.fetch_add(1, Ordering::Release);
        }
        CheckedLinks {
            dir: self.dir,
            decision,
        }
    }
}

pub fn unreadable(dir: &Path, name: &str) -> bool {
    DENIALS.load(Ordering::Acquire) != 0
        && ACTIVE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(dir)
            .into_iter()
            .flatten()
            .filter_map(Weak::upgrade)
            .any(|decision| decision.denied.contains(name))
}

pub fn unreadable_path(path: &Path) -> bool {
    DENIALS.load(Ordering::Acquire) != 0
        && ACTIVE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .flatten()
            .filter_map(Weak::upgrade)
            .any(|decision| {
                decision
                    .paths
                    .iter()
                    .any(|blocked| path.starts_with(blocked))
            })
}

pub fn unavailable(dir: &Path) -> BTreeSet<String> {
    if DENIALS.load(Ordering::Acquire) == 0 {
        return BTreeSet::new();
    }
    ACTIVE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(dir)
        .into_iter()
        .flatten()
        .filter_map(Weak::upgrade)
        .flat_map(|decision| decision.denied.clone())
        .collect()
}

pub fn unavailable_paths(dir: &Path) -> Vec<PathBuf> {
    if DENIALS.load(Ordering::Acquire) == 0 {
        return Vec::new();
    }
    ACTIVE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(dir)
        .into_iter()
        .flatten()
        .filter_map(Weak::upgrade)
        .flat_map(|decision| decision.paths.clone())
        .collect()
}

pub(super) fn links(dir: &Path) -> Option<Vec<PathBuf>> {
    let decision = ACTIVE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(dir)?
        .iter()
        .rev()
        .find_map(Weak::upgrade)?;
    Some(decision.links.clone())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::units::u093a::{ComposeProfile, Platform, compose_profile, profile};
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn only_external_targets_need_a_helper_and_aliases_share_one() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("profiles/test");
        let modules = dir.join("node_modules");
        fs::create_dir_all(modules.join(".pnpm/a")).unwrap();
        symlink(".pnpm/a", modules.join("internal")).unwrap();
        assert!(!Probe::discover(&dir, root.path()).has_external());
        let outside = root.path().join("outside");
        symlink(&outside, modules.join("one")).unwrap();
        symlink(&outside, modules.join("two")).unwrap();
        let probe = Probe::discover(&dir, root.path());
        assert_eq!(probe.external.len(), 1);
        assert_eq!(probe.external[&outside].len(), 2);
    }

    #[tokio::test]
    async fn a_link_deadline_leaves_healthy_bundles_and_their_package_resolution_intact() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let dir = home.join("profiles/test");
        let install = root.path().join("install");
        let names = ["first-slow", "healthy", "second-slow"].map(str::to_owned);
        profile::init_profile(&dir, &names).unwrap();
        fs::create_dir_all(&install).unwrap();
        fs::write(install.join("package.json"), r#"{"name":"install"}"#).unwrap();
        fs::create_dir_all(dir.join("node_modules")).unwrap();
        for name in &names {
            let outside = root.path().join(name);
            fs::create_dir(&outside).unwrap();
            symlink(&outside, dir.join("node_modules").join(name)).unwrap();
            if name != "healthy" {
                assert!(
                    std::process::Command::new("mkfifo")
                        .arg(outside.join("package.json"))
                        .status()
                        .unwrap()
                        .success()
                );
                continue;
            }
            fs::write(
                outside.join("package.json"),
                r#"{"name":"healthy","dsh":{"bundle":{"patch":"patch.yml"}}}"#,
            )
            .unwrap();
            fs::write(
                outside.join("patch.yml"),
                "- insert:\n  - id: healthy-row\n    name: healthy\n",
            )
            .unwrap();
        }
        let before = fs::read(dir.join("package.json")).unwrap();
        let probe = Probe::discover(&dir, &home);
        assert!(probe.has_external());
        let _checked = tokio::time::timeout(Duration::from_secs(15), probe.check())
            .await
            .unwrap();
        // A later scan must not even retry a link whose files have become readable.
        for name in ["first-slow", "second-slow"] {
            let manifest = root.path().join(name).join("package.json");
            fs::remove_file(&manifest).unwrap();
            fs::write(
                &manifest,
                format!(r#"{{"name":"{name}","dsh":{{"bundle":{{"patch":"ok.yml"}}}}}}"#),
            )
            .unwrap();
            fs::write(manifest.with_file_name("ok.yml"), "[]\n").unwrap();
        }
        let settle = || {
            let composed = compose_profile(ComposeProfile {
                name: "test",
                home: &home,
                install_directory: &install,
                cwd: &dir,
                overlays: &[],
                default_only: false,
                platform: Platform::current(),
                admission: None,
            })
            .unwrap();
            assert_eq!(composed.tree.entries[0]["id"], "healthy-row");
            assert_eq!(composed.skipped_bundles.len(), 2);
            assert!(
                composed
                    .skipped_bundles
                    .iter()
                    .all(|bundle| bundle.reason == UNREADABLE_LINK)
            );
            let profile =
                profile::load_profile_directory("dsh", &dir, &install.join("package.json"), true)
                    .unwrap();
            let resolution = profile::create_runtime_resolution(
                &install.join("package.json"),
                Some(&profile),
                &home,
            )
            .unwrap();
            assert_eq!(
                resolution
                    .linked_roots
                    .iter()
                    .map(|root| root.name.as_str())
                    .collect::<Vec<_>>(),
                ["healthy"]
            );
        };
        settle();
        settle();
        assert_eq!(fs::read(dir.join("package.json")).unwrap(), before);
    }
}
