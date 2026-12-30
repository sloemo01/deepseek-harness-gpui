//! The note a live update keeps while it has a package out of the profile.
//!
//! A live update removes the installed package before it installs the next
//! one. The profile files from before are written down first, so that a failed
//! update, or the next start after DSH ended in the middle, can put them back.

use super::install_spec::pinned_git_origin;
use super::manager::restore_profile_files;
use crate::units::u094c::operations::{
    PackageOperationOptions, install_saved_files, recorded_run_active,
};
use dsh_prelude::tracing;
use dsh_util_atomic_write::{
    FileLockOptions, WriteFileAtomicOptions, with_file_lock, write_file_atomic,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// How long one repair run may take while the start waits for it.
const START_RUN_MS: u64 = 60_000;
const START_LOCK_MS: u64 = 10_000;

fn record_path(dir: &Path) -> PathBuf {
    dir.join(".plugin-manager").join("update.json")
}

/// Forget an unfinished update: the profile is about to be changed by something else.
pub(crate) fn discard(dir: &Path) {
    let _ = fs::remove_file(record_path(dir));
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateRecord {
    pub name: String,
    /// The version that ran before.
    pub from: String,
    /// The version, or the pinned Git spec, the update installs.
    pub target: String,
    pub manifest: Option<String>,
    pub lockfile: Option<String>,
}

impl UpdateRecord {
    pub(crate) async fn write(&self, dir: &Path) -> Result<(), String> {
        write_file_atomic(
            record_path(dir),
            serde_json::to_string(self).map_err(|error| error.to_string())?,
            WriteFileAtomicOptions {
                mode: 0o600,
                dir_mode: Some(0o700),
            },
        )
        .await
        .map_err(|error| error.to_string())
    }

    /// Put the profile files and the packages they name back. The package
    /// manager's store has them, so the first run asks no registry.
    pub(crate) async fn restore(
        &self,
        dir: &Path,
        options: &PackageOperationOptions,
    ) -> Result<(), String> {
        let files = [
            (dir.join("package.json"), self.manifest.clone()),
            (dir.join("pnpm-lock.yaml"), self.lockfile.clone()),
        ];
        restore_profile_files(&files).await?;
        let locked = self.lockfile.is_some();
        let installed = install_saved_files(dir, options, locked, true).await
            || install_saved_files(dir, options, locked, false).await;
        restore_profile_files(&files).await?;
        if !installed {
            return Err(format!(
                "pnpm could not install {}@{} again; package.json and pnpm-lock.yaml are restored",
                self.name, self.from
            ));
        }
        let path = dir
            .join("node_modules")
            .join(&self.name)
            .join("package.json");
        let version = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|manifest| manifest.get("version")?.as_str().map(str::to_owned));
        if version.as_deref() != Some(self.from.as_str()) {
            return Err(format!(
                "{} is {} where {} ran before",
                self.name,
                version.as_deref().unwrap_or("not installed"),
                self.from
            ));
        }
        Ok(())
    }

    /// Whether the profile differs from the saved files only in what the
    /// update itself does to its one package.
    fn left_by_update(&self, dir: &Path) -> Result<bool, String> {
        let read = |name: &str| match fs::read_to_string(dir.join(name)) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        };
        let (Some(saved), Some(current)) = (self.manifest.as_deref(), read("package.json")?) else {
            return Ok(false);
        };
        let (saved, saved_spec) = without_package(saved, &self.name)?;
        let (current, spec) = without_package(&current, &self.name)?;
        let own_spec = spec.is_none_or(|spec| {
            Some(&spec) == saved_spec.as_ref()
                || spec == self.target
                || same_git_commit(&spec, &self.target)
        });
        let lockfile = read("pnpm-lock.yaml")?;
        Ok(saved == current
            && own_spec
            && other_locked(self.lockfile.as_deref(), &self.name)
                == other_locked(lockfile.as_deref(), &self.name))
    }
}

/// A manifest without one package's dependency and selection, and that dependency's spec.
fn without_package(text: &str, name: &str) -> Result<(Value, Option<String>), String> {
    let mut manifest: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let mut spec = None;
    if let Some(object) = manifest.as_object_mut() {
        if let Some(dependencies) = object
            .get_mut("dependencies")
            .and_then(Value::as_object_mut)
        {
            spec = dependencies
                .remove(name)
                .and_then(|value| value.as_str().map(str::to_owned));
            if dependencies.is_empty() {
                object.remove("dependencies");
            }
        }
    }
    if let Some(bundles) = manifest
        .pointer_mut("/dsh/profile/bundles")
        .and_then(Value::as_array_mut)
    {
        bundles.retain(|bundle| bundle.as_str() != Some(name));
    }
    Ok((manifest, spec))
}

/// pnpm may save a Git spec in another form than it was asked with.
fn same_git_commit(saved: &str, target: &str) -> bool {
    let (Some((_, saved_commit)), Some((_, commit))) =
        (saved.rsplit_once('#'), target.rsplit_once('#'))
    else {
        return false;
    };
    saved_commit == commit && pinned_git_origin(saved) == pinned_git_origin(target)
}

/// The lockfile's entries for the profile's direct dependencies other than `name`.
fn other_locked(lockfile: Option<&str>, name: &str) -> Vec<String> {
    let mut entries = Vec::new();
    let mut inside = false;
    let mut own = false;
    for line in lockfile.unwrap_or_default().lines() {
        if !line.starts_with(' ') && !line.is_empty() {
            inside = line == "importers:";
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if !inside || indent < 6 {
            continue;
        }
        if indent == 6 {
            own = line.trim().trim_end_matches(':').trim_matches(['\'', '"']) == name;
        }
        if !own {
            entries.push(line.to_owned());
        }
    }
    entries
}

/// Undo a live update that DSH did not finish. A start calls this before it
/// reads the plugins; without a record it looks up one file.
pub async fn recover_interrupted_update(dir: &Path) {
    let options = PackageOperationOptions {
        idle_timeout_ms: Some(START_RUN_MS),
        ..PackageOperationOptions::default()
    };
    recover_with(dir, &options).await;
}

pub(crate) async fn recover_with(dir: &Path, options: &PackageOperationOptions) {
    let path = record_path(dir);
    if !path.exists() {
        return;
    }
    let outcome = with_file_lock(
        dir.join("package.json"),
        || async {
            let record: UpdateRecord = fs::read(&path)
                .map_err(|error| error.to_string())
                .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|error| error.to_string()))
                .map_err(|error| format!("its record cannot be read: {error}"))?;
            // A package run that outlived DSH may still be writing.
            if recorded_run_active(dir).await? {
                return Err("an earlier package run is still going".to_owned());
            }
            if !record.left_by_update(dir)? {
                tracing::warn!(
                    "the unfinished update of {} is dropped: the profile has changed since",
                    record.name
                );
                discard(dir);
                return Ok(());
            }
            record.restore(dir, options).await?;
            discard(dir);
            Ok::<(), String>(())
        },
        FileLockOptions {
            wait_ms: Some(START_LOCK_MS),
        },
    )
    .await;
    if let Err(error) = outcome {
        tracing::warn!("an unfinished plugin update was not undone: {error}");
    }
}
