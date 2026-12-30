//! The person's switch "Allow requests to use the system mouse and keyboard".
//! While it is off, the model cannot ask for the front or the real pointer,
//! and an approval given before ends.

use super::*;

pub const BLOCKED: &str = "SYSTEM_INPUT_BLOCKED";
/// The original's name for this setting.
const KEY: &str = "blockSystemInput";

pub(super) struct SystemInput {
    /// `None` keeps the switch in memory only.
    file: Option<PathBuf>,
    blocked: AtomicBool,
    writing: Mutex<()>,
}

impl SystemInput {
    /// No file, or a file without the setting, means allowed. A file that
    /// cannot be read means blocked: it may hold the person's "off".
    pub(super) fn load(file: Option<PathBuf>) -> Self {
        let blocked = match file.as_deref().map(std::fs::read) {
            None => false,
            Some(Err(error)) => error.kind() != std::io::ErrorKind::NotFound,
            Some(Ok(bytes)) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(Value::Object(settings)) => {
                    settings.get(KEY).is_some_and(|value| *value != false)
                }
                _ => true,
            },
        };
        Self {
            file,
            blocked: AtomicBool::new(blocked),
            writing: Mutex::default(),
        }
    }

    fn blocked(&self) -> bool {
        self.blocked.load(Ordering::Acquire)
    }

    /// Turning it off holds at once, also when it cannot be saved; turning it
    /// on holds only once it is saved.
    fn set(&self, blocked: bool) -> std::io::Result<()> {
        let _writing = self.writing.lock().unwrap();
        if blocked {
            self.blocked.store(true, Ordering::Release);
        }
        if let Some(file) = &self.file {
            let mut settings = std::fs::read(file)
                .ok()
                .and_then(|bytes| {
                    serde_json::from_slice::<serde_json::Map<String, Value>>(&bytes).ok()
                })
                .unwrap_or_default();
            settings.insert(KEY.into(), json!(blocked));
            if let Some(directory) = file.parent() {
                std::fs::create_dir_all(directory)?;
            }
            let next = file.with_extension("json.tmp");
            std::fs::write(&next, Value::Object(settings).to_string())?;
            std::fs::rename(next, file)?;
        }
        self.blocked.store(blocked, Ordering::Release);
        Ok(())
    }
}

/// What a call is told that would take the front while the switch is off.
pub(super) fn refused() -> HarnessError {
    HarnessError::harness(
        "The person turned off system mouse and keyboard requests, so use background input.",
        BLOCKED,
    )
}

impl ComputerUse {
    pub(super) fn system_input_allowed(&self) -> bool {
        crate::rollout::rollout().foreground && !self.system_input.blocked()
    }

    /// # Errors
    /// Nothing may take the front or the real pointer now.
    pub(super) fn check_system_input(&self) -> Result<(), HarnessError> {
        if !crate::rollout::rollout().foreground {
            return Err(failed(
                "Foreground control is turned off on this Mac. Use background input.".into(),
            ));
        }
        if self.system_input.blocked() {
            return Err(refused());
        }
        Ok(())
    }

    /// The switch, in the form the permission page reads. It cannot be turned
    /// on where foreground control is turned off for this Mac.
    pub fn system_input_configuration(&self) -> Value {
        json!({
            "blocked": !self.system_input_allowed(),
            "writable": crate::rollout::rollout().foreground,
        })
    }

    /// # Errors
    /// The setting is fixed on this Mac, or could not be saved.
    pub fn set_system_input_blocked(&self, blocked: bool) -> Result<(), String> {
        if !crate::rollout::rollout().foreground {
            return Err("Foreground control is turned off on this Mac.".into());
        }
        let saved = self.system_input.set(blocked);
        if blocked {
            live::withdraw_system_input(self);
            self.helper
                .send_detached(json!({ "method": "keep_front", "keep": false }));
        }
        saved.map_err(|error| format!("The setting was not saved: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_is_on_until_turned_off_and_is_kept() {
        let directory = std::env::temp_dir().join(format!("dsh-cua-switch-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&directory);
        let file = directory.join("settings.json");
        let load = || SystemInput::load(Some(file.clone()));
        assert!(!load().blocked(), "no file yet");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(&file, r#"{"other":1}"#).unwrap();
        assert!(!load().blocked(), "a file without the setting");
        load().set(true).unwrap();
        assert!(load().blocked());
        let saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(saved["other"], 1);
        load().set(false).unwrap();
        assert!(!load().blocked());
        std::fs::write(&file, "not json").unwrap();
        assert!(load().blocked(), "an unreadable file may hold an off");
        _ = std::fs::remove_dir_all(&directory);
    }
}
