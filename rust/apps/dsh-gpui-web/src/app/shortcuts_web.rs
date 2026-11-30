//! Keyboard shortcut reference and editor (Ctrl/Cmd+/ and Settings >
//! Shortcuts). Overrides persist in the oracle's `dsh.keybindings.v1`
//! localStorage document (`web:<platform>` profile) so both clients agree.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use dsh_client_ui_shortcuts::units::u142c::{
    self as ui, Chord, ConfigStatus, Modifier, Platform, ReferenceView, Row, SaveResult, Snapshot,
    Write, WriteEvent, gpui_key_identity,
};
use dsh_ui_prelude::Locale;
use gpui::{AppContext, Context, Entity, Subscription, Window};
use serde_json::{Value, json};

use super::Hero;

const STORAGE_KEY: &str = "dsh.keybindings.v1";

/// One editable command: id, English label, search aliases and default key.
struct Command {
    id: &'static str,
    label: &'static str,
    aliases: &'static [&'static str],
    code: &'static str,
    shift: bool,
}

const COMMANDS: [Command; 3] = [
    Command {
        id: "shortcuts.open",
        label: "Show keyboard shortcuts",
        aliases: &["shortcuts", "keyboard shortcuts"],
        code: "Slash",
        shift: false,
    },
    Command {
        id: "settings.open",
        label: "Open settings",
        aliases: &["settings", "preferences"],
        code: "Comma",
        shift: false,
    },
    Command {
        id: "session.fork",
        label: "Fork session",
        aliases: &["fork session"],
        code: "KeyF",
        shift: true,
    },
];

/// The dialog entity and its accepted override document.
pub(super) struct Shortcuts {
    pub(super) view: Entity<ReferenceView>,
    state: Rc<RefCell<State>>,
    _subscription: Subscription,
}

/// Accepted override document shared with the dialog's validate callback.
struct State {
    platform: Platform,
    document: Value,
    revision: u64,
}

fn detect_platform() -> Platform {
    let platform = web_sys::window()
        .and_then(|window| js_sys::Reflect::get(&window.navigator(), &"platform".into()).ok())
        .and_then(|value| value.as_string())
        .unwrap_or_default()
        .to_lowercase();
    if platform.contains("mac") {
        Platform::Mac
    } else if platform.contains("win") {
        Platform::Windows
    } else {
        Platform::Linux
    }
}

fn profile(platform: Platform) -> &'static str {
    match platform {
        Platform::Mac => "web:macos",
        Platform::Windows => "web:windows",
        Platform::Linux => "web:linux",
    }
}

fn primary(platform: Platform) -> Modifier {
    if platform == Platform::Mac {
        Modifier::Meta
    } else {
        Modifier::Control
    }
}

fn default_chord(command: &Command, platform: Platform) -> Chord {
    let mut modifiers = BTreeSet::from([primary(platform)]);
    if command.shift {
        modifiers.insert(Modifier::Shift);
    }
    Chord {
        code: command.code.into(),
        second_code: None,
        modifiers,
    }
}

fn chord_json(chord: &Chord) -> Value {
    let modifiers: Vec<&str> = chord
        .modifiers
        .iter()
        .map(|modifier| modifier.as_str())
        .collect();
    let mut value = json!({"code": chord.code, "modifiers": modifiers});
    if let Some(second) = &chord.second_code {
        value["secondCode"] = json!(second);
    }
    value
}

fn json_chord(value: &Value, platform: Platform) -> Option<Chord> {
    let mut modifiers = BTreeSet::new();
    for modifier in value.get("modifiers")?.as_array()? {
        modifiers.insert(match modifier.as_str()? {
            "primary" => primary(platform),
            "control" => Modifier::Control,
            "alt" => Modifier::Alt,
            "shift" => Modifier::Shift,
            "meta" => Modifier::Meta,
            _ => return None,
        });
    }
    Some(Chord {
        code: value.get("code")?.as_str()?.to_owned(),
        second_code: value
            .get("secondCode")
            .and_then(Value::as_str)
            .map(str::to_owned),
        modifiers,
    })
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn load_document() -> Value {
    storage()
        .and_then(|storage| storage.get_item(STORAGE_KEY).ok().flatten())
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .filter(|document| document.get("profiles").is_some_and(Value::is_object))
        .unwrap_or_else(|| json!({"schemaVersion": 2, "profiles": {}}))
}

impl State {
    /// Effective chord for `id`: the override (`Some(None)` = unbound) or the default.
    fn effective(&self, command: &Command) -> Option<Chord> {
        match self.document["profiles"][profile(self.platform)].get(command.id) {
            Some(Value::Null) => None,
            Some(value) => json_chord(value, self.platform),
            None => Some(default_chord(command, self.platform)),
        }
    }

    fn overrides(&self) -> usize {
        self.document["profiles"][profile(self.platform)]
            .as_object()
            .map_or(0, |map| map.len())
    }

    fn snapshot(&self) -> Snapshot {
        let mut rows: Vec<Row> = COMMANDS
            .iter()
            .map(|command| {
                let chord = self.effective(command);
                let (keys, aria) = chord
                    .as_ref()
                    .map(|chord| ui::present_chord(chord, self.platform))
                    .map_or((Vec::new(), None), |(keys, aria)| (keys, aria));
                let modified = self.document["profiles"][profile(self.platform)]
                    .get(command.id)
                    .is_some();
                Row::catalog(
                    command.id,
                    command.label,
                    keys,
                    command
                        .aliases
                        .iter()
                        .map(|alias| (*alias).to_owned())
                        .collect(),
                    aria,
                    modified,
                    chord.is_some(),
                )
            })
            .collect();
        rows.extend(ui::fixed_commands(Locale::En).into_iter().map(|fixed| {
            Row::fixed(
                fixed.id,
                fixed.label,
                fixed.group,
                fixed.keys.iter().map(|key| (*key).to_string()).collect(),
            )
        }));
        rows.sort_by(|left, right| ui::row_sort_key(&left.id).cmp(&ui::row_sort_key(&right.id)));
        Snapshot {
            rows,
            revision: self.revision,
            status: ConfigStatus::Ready,
            error: None,
            using_defaults: self.overrides() == 0,
            modified_count: self.overrides(),
        }
    }

    /// Conflicts and validity of a recorder candidate for command `id`.
    fn validate(&self, id: &str, chord: &Chord) -> (Option<&'static str>, Vec<String>) {
        let Some(chord) = ui::normalize_chord(chord) else {
            return (Some("unsupported-key"), Vec::new());
        };
        if chord.modifiers.is_empty() && chord.second_code.is_none() {
            return (Some("modifier-required"), Vec::new());
        }
        let conflicts = COMMANDS
            .iter()
            .filter(|command| command.id != id)
            .filter(|command| self.effective(command).is_some_and(|other| other == chord))
            .map(|command| command.id.to_owned())
            .collect();
        (None, conflicts)
    }

    fn persist(&mut self, document: Value) -> bool {
        let Some(storage) = storage() else {
            return false;
        };
        if storage
            .set_item(STORAGE_KEY, &document.to_string())
            .is_err()
        {
            return false;
        }
        self.document = document;
        self.revision += 1;
        true
    }
}

fn write_revision(write: &Write) -> u64 {
    match write {
        Write::Set { revision, .. }
        | Write::Reset { revision, .. }
        | Write::ResetAll { revision } => *revision,
    }
}

impl Hero {
    pub(super) fn new_shortcuts(window: &mut Window, cx: &mut Context<Self>) -> Shortcuts {
        let platform = detect_platform();
        let state = Rc::new(RefCell::new(State {
            platform,
            document: load_document(),
            revision: 1,
        }));
        let validate_state = Rc::clone(&state);
        let validate: Rc<dyn Fn(&str, &Chord) -> (Option<&'static str>, Vec<String>)> =
            Rc::new(move |id, chord| validate_state.borrow().validate(id, chord));
        let describe: Rc<dyn Fn(&Chord) -> String> =
            Rc::new(move |chord| ui::present_chord(chord, platform).0.concat());
        let view = cx.new(|cx| {
            ReferenceView::for_runtime(
                ui::Runtime::Web,
                Locale::En,
                platform,
                Rc::new(gpui_key_identity),
                describe,
                validate,
                cx,
            )
        });
        let subscription =
            cx.subscribe_in(&view, window, |hero, _, event: &WriteEvent, window, cx| {
                hero.apply_shortcut_write(event.write.clone(), window, cx);
            });
        let snapshot = state.borrow().snapshot();
        view.update(cx, |view, cx| {
            view.project(snapshot, Locale::En, window, cx)
        });
        Shortcuts {
            view,
            state,
            _subscription: subscription,
        }
    }

    pub(super) fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.shortcuts.view.clone();
        view.update(cx, |view, cx| view.show(window, cx));
        cx.notify();
    }

    fn apply_shortcut_write(&mut self, write: Write, window: &mut Window, cx: &mut Context<Self>) {
        let state = Rc::clone(&self.shortcuts.state);
        let mut shortcuts = state.borrow_mut();
        let result = if write_revision(&write) != shortcuts.revision {
            SaveResult::Stale
        } else {
            let mut document = shortcuts.document.clone();
            let key = profile(shortcuts.platform);
            let mut map = document["profiles"][key]
                .as_object()
                .cloned()
                .unwrap_or_default();
            let mut conflict = None;
            match &write {
                Write::Set { id, binding, .. } => {
                    if let Some(chord) = binding {
                        let (issue, conflicts) = shortcuts.validate(id, chord);
                        if issue.is_some() || !conflicts.is_empty() {
                            conflict = Some(SaveResult::Conflict { issue, conflicts });
                        }
                    }
                    map.insert(id.clone(), binding.as_ref().map_or(Value::Null, chord_json));
                }
                Write::Reset { id, .. } => {
                    map.remove(id);
                }
                Write::ResetAll { .. } => map.clear(),
            }
            document["profiles"][key] = Value::Object(map);
            match conflict {
                Some(conflict) => conflict,
                None if shortcuts.persist(document) => SaveResult::Saved,
                None => SaveResult::WriteFailed,
            }
        };
        drop(shortcuts);
        let snapshot = state.borrow().snapshot();
        let view = self.shortcuts.view.clone();
        view.update(cx, |view, cx| {
            view.project(snapshot, Locale::En, window, cx);
            view.settle(&write, result, window, cx);
        });
    }
}
