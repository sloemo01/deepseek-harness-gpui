//! Keyboard shortcut reference and editor (Ctrl/Cmd+/ and Settings >
//! Shortcuts). Overrides persist in the oracle's `dsh.keybindings.v1`
//! localStorage document (`web:<platform>` profile) so both clients agree.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use dsh_client_ui_shortcuts::units::u142c::{
    self as ui, Chord, ConfigStatus, Group, Modifier, Platform, ReferenceView, Row, SaveResult, Snapshot,
    Write, WriteEvent, gpui_key_identity,
};
use dsh_ui_prelude::{Catalog, Locale, Localize};
use gpui::{App, AppContext, Context, Entity, Keystroke, Subscription, Window};
use serde_json::{Value, json};

use super::Hero;

const STORAGE_KEY: &str = "dsh.keybindings.v1";

/// Bound to Control on every platform, unlike the other defaults.
const TERMINAL_NEW: &str = "terminal.new";

/// One editable command: id, English label, search aliases and default key.
struct Command {
    id: &'static str,
    label: &'static str,
    aliases: &'static [&'static str],
    code: &'static str,
    extra: Option<Modifier>,
}

/// The Browser tab command. The desktop app binds Cmd/Ctrl+T; a web page adds
/// Alt because the browser keeps Cmd/Ctrl+T for its own tabs.
const BROWSER_COMMAND: Command = Command {
    id: "browser.new",
    label: "Browser",
    aliases: &["browser", "new browser tab"],
    code: "KeyT",
    extra: if cfg!(target_arch = "wasm32") {
        Some(Modifier::Alt)
    } else {
        None
    },
};

/// Commands only the desktop app has.
#[cfg(not(target_arch = "wasm32"))]
const DESKTOP_COMMANDS: &[Command] = &[
    #[cfg(all(target_os = "macos", feature = "agentation"))]
    Command {
        id: "ui.annotate",
        label: "Annotate the app's UI",
        aliases: &["annotate ui", "ui feedback", "inspector"],
        code: "KeyI",
        extra: Some(Modifier::Shift),
    },
];
#[cfg(target_arch = "wasm32")]
const DESKTOP_COMMANDS: &[Command] = &[];

/// Every editable command this client offers.
/// The interface language.
fn locale(cx: &App) -> Locale {
    cx.global::<Catalog>().locale()
}

/// The command's name in the interface language, from the page that owns it.
fn label(command: &Command, cx: &App) -> String {
    let (namespace, key) = match command.id {
        "browser.new" => ("sidebarBrowser", "type.label"),
        "shortcuts.open" => ("shortcuts", "open"),
        "session.new" => ("sidebar", "session.new"),
        "sidebar.left.toggle" => ("shortcuts.layout", "toggle"),
        "session.search" => ("workspace", "search.sessions.aria"),
        "workspace.add" => ("workspace", "workspace.add"),
        "session.rename" => ("workspace", "rename.session.title"),
        "session.fork" => ("workspace", "menu.fork"),
        "session.archive" => ("workspace", "menu.archiveSession"),
        "settings.open" => ("settings", "shortcut.open"),
        "workspace.openLocal" => ("open-in-app", "open.tooltip"),
        "sidebar.right.toggle" => ("sidebarRight", "command.toggle"),
        "workspace.files" => ("sidebarFiles", "guide.title"),
        TERMINAL_NEW => ("sidebarTerminal", "new"),
        "pane.split" => ("sidebarRight", "dock.splitPane"),
        "pane.fullscreen.toggle" => ("sidebarRight", "command.fullscreen"),
        "page.refresh" => ("sidebarRight", "command.refresh"),
        "page.close" => ("sidebarRight", "command.close"),
        "session.toggleRead" => ("workspace", "shortcut.toggleRead"),
        _ => return command.label.to_owned(),
    };
    cx.t(namespace, key).to_string()
}

fn commands() -> impl Iterator<Item = &'static Command> {
    COMMANDS
        .iter()
        .chain([&BROWSER_COMMAND])
        .chain(DESKTOP_COMMANDS)
}

const COMMANDS: &[Command] = &[
    Command {
        id: "shortcuts.open",
        label: "Open keyboard shortcuts",
        aliases: &["shortcuts", "keyboard shortcuts"],
        code: "Slash",
        extra: None,
    },
    Command {
        id: "session.new",
        label: "New Session",
        aliases: &["new chat"],
        code: "KeyN",
        extra: Some(Modifier::Alt),
    },
    Command {
        id: "sidebar.left.toggle",
        label: "Toggle left sidebar",
        aliases: &["sidebar"],
        code: "KeyB",
        extra: Some(Modifier::Alt),
    },
    Command {
        id: "session.search",
        label: "Search sessions",
        aliases: &[],
        code: "KeyK",
        extra: Some(Modifier::Alt),
    },
    Command {
        id: "workspace.add",
        label: "Add workspace",
        aliases: &["open folder"],
        code: "KeyO",
        extra: Some(Modifier::Alt),
    },
    Command {
        id: "session.rename",
        label: "Rename session",
        aliases: &[],
        code: "KeyG",
        extra: Some(Modifier::Alt),
    },
    Command {
        id: "session.fork",
        label: "Fork session",
        aliases: &["fork session"],
        code: "KeyF",
        extra: Some(Modifier::Shift),
    },
    Command {
        id: "session.archive",
        label: "Archive session",
        aliases: &[],
        code: "KeyA",
        extra: Some(Modifier::Alt),
    },
    Command {
        id: "settings.open",
        label: "Open settings",
        aliases: &["settings", "preferences"],
        code: "Comma",
        extra: Some(Modifier::Alt),
    },
    Command {
        id: "workspace.openLocal",
        label: "Open locally",
        aliases: &["open workspace locally", "open in app"],
        code: "KeyO",
        extra: Some(Modifier::Shift),
    },
    Command {
        id: "sidebar.right.toggle",
        label: "Toggle right sidebar",
        aliases: &["right sidebar"],
        code: "KeyB",
        extra: Some(Modifier::Shift),
    },
    Command {
        id: "workspace.files",
        label: "Workspace files",
        aliases: &["workspace files", "files"],
        code: "KeyP",
        extra: Some(Modifier::Alt),
    },
    Command {
        id: TERMINAL_NEW,
        label: "New terminal",
        aliases: &["new terminal", "shell"],
        code: "Backquote",
        extra: None,
    },
    Command {
        id: "pane.split",
        label: "Split",
        aliases: &["split", "panel"],
        code: "Backslash",
        extra: None,
    },
    Command {
        id: "pane.fullscreen.toggle",
        label: "Toggle panel fullscreen",
        aliases: &["fullscreen", "panel"],
        code: "Enter",
        extra: Some(Modifier::Alt),
    },
    Command {
        id: "page.refresh",
        label: "Refresh current page",
        aliases: &["refresh", "page"],
        code: "KeyR",
        extra: Some(Modifier::Alt),
    },
    Command {
        id: "page.close",
        label: "Close current page or window",
        aliases: &["close", "page"],
        code: "KeyW",
        extra: Some(Modifier::Alt),
    },
    Command {
        id: "session.toggleRead",
        label: "Toggle read/unread",
        aliases: &["mark as read", "mark as unread"],
        code: "KeyU",
        extra: Some(Modifier::Shift),
    },
];

thread_local! {
    static CURRENT: RefCell<Option<Rc<RefCell<State>>>> = const { RefCell::new(None) };
}

/// Effective keycap labels of command `id`; empty when it is unbound.
pub(super) fn keys(id: &str) -> Vec<String> {
    if dsh_ui_prelude::touch::is() {
        return Vec::new();
    }
    CURRENT.with_borrow(|state| {
        let Some(state) = state else {
            return Vec::new();
        };
        let state = state.borrow();
        commands()
            .find(|command| command.id == id)
            .and_then(|command| state.effective(command))
            .map_or_else(Vec::new, |chord| ui::present_chord(&chord, state.platform).0)
    })
}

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
    let platform = crate::platform::os_platform().to_lowercase();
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
    let mut modifiers = BTreeSet::from([if command.id == TERMINAL_NEW {
        Modifier::Control
    } else {
        primary(platform)
    }]);
    if let Some(extra) = command.extra {
        modifiers.insert(extra);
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

fn storage() -> Option<crate::platform::Storage> {
    crate::platform::local_storage()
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
            None if self.platform == Platform::Linux && command.id != "shortcuts.open" => None,
            None if self.platform == Platform::Mac && command.id == "page.refresh" => None,
            None => Some(default_chord(command, self.platform)),
        }
    }

    fn overrides(&self) -> usize {
        self.document["profiles"][profile(self.platform)]
            .as_object()
            .map_or(0, |map| map.len())
    }

    fn snapshot(&self, cx: &App) -> Snapshot {
        let mut rows: Vec<Row> = commands()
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
                    label(command, cx),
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
        rows.extend(ui::fixed_commands(locale(cx)).into_iter().map(|fixed| {
            Row::fixed(
                fixed.id,
                fixed.label,
                fixed.group,
                fixed.keys.iter().map(|key| (*key).to_string()).collect(),
            )
        }));
        // Composer and approval keys the original registers as fixed rows of its own plugins.
        let composer_and_approval: [(&str, &str, Group, &[&str]); 8] = [
            (
                "fixed.input.a-queue",
                "Use the complementary Queue / Steer action",
                Group::Input,
                &["Ctrl", "Enter"],
            ),
            ("fixed.input.b-reference", "Open reference menu", Group::Input, &["@"]),
            ("fixed.input.c-newline", "New line", Group::Input, &["Shift", "Enter"]),
            ("fixed.input.d-send", "Send message", Group::Input, &["Enter"]),
            ("fixed.input.e-command", "Open command menu", Group::Input, &["/"]),
            ("response.stop", "Stop generating", Group::Input, &["Esc", "Esc"]),
            ("fixed.approval.allow", "Allow", Group::Approval, &["Enter"]),
            ("fixed.approval.reject", "Reject", Group::Approval, &["Esc"]),
        ];
        rows.extend(composer_and_approval.into_iter().map(|(id, label, group, keys)| {
            Row::fixed(
                id,
                label,
                group,
                keys.iter().map(|key| (*key).to_string()).collect(),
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
        if chord.second_code.is_some() {
            return (Some("unsupported-key"), Vec::new());
        }
        if chord
            .modifiers
            .iter()
            .all(|modifier| *modifier == Modifier::Shift)
        {
            return (Some("modifier-required"), Vec::new());
        }
        let conflicts = commands()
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
    pub(super) fn dispatch_shortcut(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let identity = gpui_key_identity(key);
        if identity.composition || identity.alt_graph {
            return false;
        }
        let modifiers = [
            (key.modifiers.control, Modifier::Control),
            (key.modifiers.platform, Modifier::Meta),
            (key.modifiers.alt, Modifier::Alt),
            (key.modifiers.shift, Modifier::Shift),
        ]
        .into_iter()
        .filter_map(|(held, modifier)| held.then_some(modifier))
        .collect::<BTreeSet<_>>();
        let command = {
            let shortcuts = self.shortcuts.state.borrow();
            commands()
                .find(|command| {
                    shortcuts.effective(command).is_some_and(|chord| {
                        chord.second_code.is_none()
                            && chord.code == identity.code
                            && chord.modifiers == modifiers
                    })
                })
                .map(|command| command.id)
        };
        let shortcuts = self.shortcuts.view.read(cx);
        if shortcuts.is_open() {
            if shortcuts.recording_active()
                || !matches!(command, Some("page.close" | "shortcuts.open"))
            {
                return false;
            }
            self.shortcuts.view.update(cx, |view, cx| view.close_reference(window, cx));
            return true;
        }
        if self.settings.open {
            return match command {
                Some("page.close") => {
                    self.close_settings_from(window, cx);
                    true
                }
                Some("shortcuts.open") => {
                    self.open_shortcuts(window, cx);
                    true
                }
                _ => false,
            };
        }
        if self.quick_search_open() && command == Some("session.search") {
            self.close_search(window, cx);
            return true;
        }
        if self.overlay_open() {
            return false;
        }
        let session = || {
            self.turn
                .session
                .clone()
                .filter(|_| self.pages.active.is_none())
        };
        match command {
            Some("shortcuts.open") => self.open_shortcuts(window, cx),
            Some("settings.open") => self.open_settings(window, cx),
            Some("session.new") => self.open_session(None, window, cx),
            Some("session.search") => self.open_search(window, cx),
            Some("workspace.add") => self.open_add_workspace(window, cx),
            Some("sidebar.left.toggle") => self.toggle_sidebar(window, cx),
            Some("sidebar.right.toggle") if session().is_some() => self.toggle_right(window, cx),
            Some(id @ ("pane.split" | "pane.fullscreen.toggle" | "page.close" | "page.refresh")) => {
                return self.right_panel_shortcut(id, window, cx);
            }
            Some("workspace.files") if session().is_some() => self.open_files_command(window, cx),
            Some(TERMINAL_NEW) if session().is_some() => self.open_terminal(None, window, cx),
            // The Browser needs no session; the home page offers it on its Start page.
            Some("browser.new") => self.open_browser(window, cx),
            #[cfg(all(target_os = "macos", feature = "agentation"))]
            Some("ui.annotate") => super::ui_feedback::toggle(window, cx),
            Some("session.fork") if session().is_some() && !self.turn_running() => {
                self.fork_session(None, window, cx)
            }
            Some("session.rename") => {
                let Some(session) = session() else {
                    return false;
                };
                self.open_rename(session, window, cx);
            }
            Some("session.archive") if !self.turn_running() => {
                let Some(session) =
                    session().filter(|session| !self.sessions.archived.contains(session))
                else {
                    return false;
                };
                self.archive_session(session, window, cx);
            }
            Some("session.toggleRead") => {
                let Some(session) =
                    session().filter(|session| !self.sessions.archived.contains(session))
                else {
                    return false;
                };
                let Some(read) = self.sessions.reads.get(&session) else {
                    return false;
                };
                self.mark_unread(session, !read.unread(), window, cx);
            }
            _ => return false,
        }
        true
    }

    pub(super) fn new_shortcuts(window: &mut Window, cx: &mut Context<Self>) -> Shortcuts {
        let platform = detect_platform();
        let shared = CURRENT.with_borrow(Clone::clone);
        let state = shared.unwrap_or_else(|| {
            Rc::new(RefCell::new(State {
                platform,
                document: load_document(),
                revision: 1,
            }))
        });
        CURRENT.set(Some(Rc::clone(&state)));
        let validate_state = Rc::clone(&state);
        let validate: Rc<dyn Fn(&str, &Chord) -> (Option<&'static str>, Vec<String>)> =
            Rc::new(move |id, chord| validate_state.borrow().validate(id, chord));
        let describe: Rc<dyn Fn(&Chord) -> String> =
            Rc::new(move |chord| ui::present_chord(chord, platform).0.concat());
        let view = cx.new(|cx| {
            ReferenceView::for_runtime(
                ui::Runtime::Web,
                locale(cx),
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
        let snapshot = state.borrow().snapshot(cx);
        view.update(cx, |view, cx| {
            view.project(snapshot, locale(cx), window, cx)
        });
        Shortcuts {
            view,
            state,
            _subscription: subscription,
        }
    }

    pub(super) fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.shortcuts.view.clone();
        // The language may have changed since the names were read.
        let snapshot = self.shortcuts.state.borrow().snapshot(cx);
        view.update(cx, |view, cx| {
            view.project(snapshot, locale(cx), window, cx);
            view.show(window, cx);
        });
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
        let snapshot = state.borrow().snapshot(cx);
        let view = self.shortcuts.view.clone();
        view.update(cx, |view, cx| {
            view.project(snapshot, locale(cx), window, cx);
            view.settle(&write, result, window, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::BorrowAppContext as _;

    /// Each command has a name in every language, and the English one is the
    /// name it is searched by.
    #[gpui::test]
    fn every_command_is_named_in_the_interface_language(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            Catalog::init(cx, Locale::En);
            for command in COMMANDS.iter().chain([&BROWSER_COMMAND]) {
                assert_eq!(label(command, cx).to_lowercase(), command.label.to_lowercase());
            }
            for locale in Locale::ALL.into_iter().filter(|locale| *locale != Locale::En) {
                cx.update_global::<Catalog, _>(|catalog, _| catalog.set_locale(locale));
                let named = COMMANDS.iter().filter(|command| label(command, cx) != command.label);
                assert_eq!(named.count(), COMMANDS.len(), "{}", locale.code());
            }
        });
    }
}
