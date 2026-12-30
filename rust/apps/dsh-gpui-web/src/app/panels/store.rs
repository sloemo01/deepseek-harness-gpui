//! The right sidebar's layout of each session in the browser's storage, so that
//! a reload brings back its tabs, split and floating windows.
//!
//! Plans and compaction summaries hold text of this window only and are left
//! out. The original client keeps its own layouts under another key.

use gpui::{App, AppContext, Context, Window};
use serde::{Deserialize, Serialize};

use dsh_client_ui_subagent::units::u156a::SubagentAddress;

use super::super::subagents::{mode_of, mode_tag};
use super::super::forge_panel;
use super::float::Rect;
use super::{BrowserPane, Hero, Pane, Panels, Tab, TerminalPane, WebTerminalInfo};

const PREFIX: &str = "dsh.sidebar-right.gpui.v1.";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedPanels {
    open: bool,
    fullscreen: bool,
    split: bool,
    split_fraction: Option<f32>,
    selected: usize,
    panes: Vec<SavedPane>,
    #[serde(default)]
    floats: Vec<SavedFloat>,
    /// The one floating file preview of an earlier layout.
    #[serde(default, skip_serializing)]
    float: Option<String>,
    #[serde(default, skip_serializing)]
    float_position: Option<(f32, f32)>,
}

#[derive(Serialize, Deserialize)]
struct SavedFloat {
    tab: SavedTab,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl SavedPanels {
    /// The floating windows, the one of an earlier layout among them.
    fn take_floats(&mut self) -> Vec<SavedFloat> {
        let mut floats = std::mem::take(&mut self.floats);
        if let Some(path) = self.float.take() {
            let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned();
            let (x, y) = self.float_position.unwrap_or((160.0, 120.0));
            let rect = Rect::at(x, y);
            floats.push(SavedFloat {
                tab: SavedTab::File { path, name },
                x,
                y,
                width: rect.width,
                height: rect.height,
            });
        }
        floats
    }
}

#[derive(Serialize, Deserialize)]
struct SavedPane {
    tabs: Vec<SavedTab>,
    active: usize,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum SavedTab {
    Start,
    Files,
    File {
        path: String,
        name: String,
    },
    Diff {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        seq: i64,
        index: usize,
        #[serde(default)]
        turn: u64,
        /// The turn's changed files as `(display, path, added, deleted)`.
        #[serde(default)]
        files: Vec<(String, String, u64, u64)>,
        #[serde(default)]
        split: Option<bool>,
        #[serde(default)]
        wrap: bool,
    },
    Browser {
        url: Option<String>,
    },
    Terminal {
        id: String,
    },
    /// A plugin tab; it shows once the plugin runtime has booted.
    Plugin {
        key: String,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tab_kind: Option<String>,
    },
    /// A subagent's chat names its parent and mode.
    Chat {
        session: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        child_of: Option<(String, String)>,
    },
    /// A forge changes view of one Session and source; it shows once its bundle lists.
    Changes {
        key: String,
        session: String,
        source: String,
    },
}

/// A terminal of a saved layout. Its tab shows the Start page until the Host
/// lists the terminals it still runs.
pub(super) struct SavedTerminal {
    /// The window that waits for it, in place of a pane's tab.
    float: Option<u64>,
    pane: usize,
    tab: usize,
    id: String,
}

fn storage() -> Option<crate::platform::Storage> {
    crate::platform::local_storage()
}

/// Drop the saved layout of a deleted session.
pub(in crate::app) fn forget(session: &str) {
    if let Some(storage) = storage() {
        let _ = storage.remove_item(&format!("{PREFIX}{session}"));
    }
}

impl SavedTab {
    /// `None` for a tab that is not stored. `waiting` names the saved terminal
    /// whose tab this still is.
    fn of(tab: &Tab, waiting: Option<&str>, cx: &App) -> Option<Self> {
        Some(match tab {
                Tab::Start => waiting.map_or(SavedTab::Start, |id| SavedTab::Terminal { id: id.to_owned() }),
                Tab::Files => SavedTab::Files,
                Tab::Plugin { key, title, kind } => SavedTab::Plugin {
                    key: key.clone(),
                    title: title.to_string(),
                    tab_kind: kind.clone(),
                },
                Tab::File { path, name } => SavedTab::File {
                    path: path.clone(),
                    name: name.to_string(),
                },
                Tab::Diff {
                    session,
                    seq,
                    turn,
                    index,
                    files,
                    split,
                    wrap,
                    ..
                } => SavedTab::Diff {
                    session: session.clone(),
                    seq: *seq,
                    index: *index,
                    turn: *turn,
                    files: files
                        .iter()
                        .map(|file| (file.display.to_string(), file.path.to_string(), file.added, file.deleted))
                        .collect(),
                    split: Some(*split),
                    wrap: *wrap,
                },
                // Live state is never stored; a restart shows no viewer.
                #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
                Tab::Live(_) => return None,
                // The panel belongs to the open Session; it opens again from the dock.
                Tab::Timeline(_) => return None,
                Tab::Browser(browser) => SavedTab::Browser {
                    url: browser.read(cx).url(),
                },
                Tab::Terminal(terminal) => SavedTab::Terminal {
                    id: terminal.read(cx).terminal_id().to_owned(),
                },
                Tab::Chat(chat) => {
                    let Some((session, address)) = chat.read(cx).side_session() else {
                        return None;
                    };
                    SavedTab::Chat {
                        session,
                        child_of: address.map(|address| {
                            (address.parent_session_id, mode_tag(address.mode).to_owned())
                        }),
                    }
                }
                Tab::Changes { key, view } => {
                    let view = view.read(cx);
                    let Some(session) = view.session_id() else {
                        return None;
                    };
                    SavedTab::Changes {
                        key: key.clone(),
                        session: session.to_owned(),
                        source: view.source().encode(),
                    }
                }
                Tab::Plan { .. } | Tab::Compaction { .. } => return None,
            })
    }
}

impl SavedPane {
    fn of(pane: &Pane, waiting: &[SavedTerminal], index: usize, cx: &App) -> Self {
        let mut saved = Self {
            tabs: Vec::new(),
            active: 0,
        };
        for (ix, tab) in pane.tabs.iter().enumerate() {
            let waits = waiting
                .iter()
                .find(|terminal| terminal.float.is_none() && terminal.pane == index && terminal.tab == ix);
            let id = waits.map(|terminal| terminal.id.as_str());
            let Some(tab) = SavedTab::of(tab, id, cx) else {
                continue;
            };
            if ix <= pane.active {
                saved.active = saved.tabs.len();
            }
            saved.tabs.push(tab);
        }
        saved
    }
}

impl Hero {
    /// Save the shown session's layout when it changed.
    pub(in crate::app) fn store_panels(&mut self, cx: &App) {
        let panels = &self.panels;
        let Some(session) = &self.turn.session else {
            return;
        };
        if panels.split_drag.is_some() || panels.floats.dragging() {
            return;
        }
        let mut panes: Vec<SavedPane> = panels
            .panes
            .iter()
            .enumerate()
            .map(|(index, pane)| SavedPane::of(pane, &panels.saved_terminals, index, cx))
            .collect();
        let mut split = panels.split;
        let mut selected = panels.selected;
        if split && let Some(empty) = panes.iter().position(|pane| pane.tabs.is_empty()) {
            panes.swap(0, 1 - empty);
            split = false;
            selected = 0;
        }
        let empty = panes[0].tabs.is_empty();
        if empty && panels.floats.list.is_empty() && panels.stored.is_empty() {
            return;
        }
        let saved = SavedPanels {
            open: panels.open && !empty,
            fullscreen: panels.fullscreen && !empty,
            split,
            split_fraction: panels.split_fraction,
            selected,
            panes,
            floats: panels
                .floats
                .list
                .iter()
                .filter_map(|float| {
                    let waiting = panels
                        .saved_terminals
                        .iter()
                        .find(|terminal| terminal.float == Some(float.id));
                    let tab = SavedTab::of(&float.tab, waiting.map(|terminal| terminal.id.as_str()), cx)?;
                    let Rect { x, y, width, height } = float.rect;
                    Some(SavedFloat { tab, x, y, width, height })
                })
                .collect(),
            float: None,
            float_position: None,
        };
        let Ok(text) = serde_json::to_string(&saved) else {
            return;
        };
        if text == panels.stored {
            return;
        }
        if let Some(storage) = storage()
            && let Err(error) = storage.set_item(&format!("{PREFIX}{session}"), &text)
        {
            log::warn!("The sidebar layout was not saved: {error:?}");
        }
        self.panels.stored = text;
    }

    fn load_tab(&mut self, tab: SavedTab, window: &mut Window, cx: &mut Context<Self>) -> Option<Tab> {
        Some(match tab {
                    SavedTab::Start => Tab::Start,
                    SavedTab::Files => Tab::Files,
                    SavedTab::Plugin { key, title, tab_kind } => Tab::Plugin {
                        key,
                        title: title.into(),
                        kind: tab_kind,
                    },
                    SavedTab::File { path, name } => Tab::File {
                        path,
                        name: name.into(),
                    },
                    SavedTab::Diff {
                        session,
                        seq,
                        index,
                        turn,
                        files,
                        split,
                        wrap,
                    } => Tab::Diff {
                        session,
                        seq,
                        index,
                        turn,
                        files: std::rc::Rc::new(
                            files
                                .into_iter()
                                .map(|(display, path, added, deleted)| super::super::activity::ChangedFile {
                                    display: display.into(),
                                    path: path.into(),
                                    added,
                                    deleted,
                                    uncounted: None,
                                })
                                .collect(),
                        ),
                        split: split.unwrap_or(true),
                        wrap,
                        scroll: Default::default(),
                    },
                    SavedTab::Browser { url } => {
                        let browser = cx.new(|cx| BrowserPane::new(window, cx));
                        if let Some(url) = url {
                            browser.update(cx, |browser, cx| browser.load(&url, cx));
                        }
                        Self::watch_browser(&browser, cx);
                        Tab::Browser(browser)
                    }
                    SavedTab::Changes { session, source, .. } => {
                        let Some(source) = forge_panel::Source::decode(&source) else {
                            return None;
                        };
                        Tab::Changes {
                            key: source.tab(),
                            view: self.changes_of(session, source, window, cx),
                        }
                    }
                    SavedTab::Chat { session, child_of } => {
                        let address = child_of.map(|(parent, mode)| SubagentAddress {
                            parent_session_id: parent,
                            child_session_id: session.clone(),
                            mode: mode_of(&mode),
                        });
                        Tab::Chat(self.new_side_chat(session, address, window, cx))
                    }
                    // The Start page until the Host lists it.
                    SavedTab::Terminal { .. } => Tab::Start,
        })
    }

    /// The saved layout of `session`. `None` when there is none to read.
    pub(super) fn stored_panels(
        &mut self,
        session: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Panels> {
        let text = storage()?
            .get_item(&format!("{PREFIX}{session}"))
            .ok()
            .flatten()?;
        let Ok(mut saved) = serde_json::from_str::<SavedPanels>(&text) else {
            forget(session);
            return None;
        };
        let mut panels = Panels {
            stored: text,
            fullscreen: saved.fullscreen,
            split_fraction: saved.split_fraction,
            ..Panels::default()
        };
        let floats = saved.take_floats();
        for (index, pane) in saved.panes.into_iter().take(panels.panes.len()).enumerate() {
            let mut tabs = Vec::with_capacity(pane.tabs.len());
            for tab in pane.tabs {
                let terminal = match &tab {
                    SavedTab::Terminal { id } => Some(id.clone()),
                    _ => None,
                };
                let Some(tab) = self.load_tab(tab, window, cx) else {
                    continue;
                };
                if let Some(id) = terminal {
                    panels.saved_terminals.push(SavedTerminal {
                        float: None,
                        pane: index,
                        tab: tabs.len(),
                        id,
                    });
                }
                tabs.push(tab);
            }
            panels.panes[index].active = pane.active.min(tabs.len().saturating_sub(1));
            panels.panes[index].tabs = tabs;
        }
        for float in floats {
            let terminal = match &float.tab {
                SavedTab::Terminal { id } => Some(id.clone()),
                _ => None,
            };
            let Some(tab) = self.load_tab(float.tab, window, cx) else {
                continue;
            };
            let rect = Rect {
                x: float.x,
                y: float.y,
                width: float.width,
                height: float.height,
            };
            let window_id = panels.floats.add(tab, rect, Some(cx.focus_handle()));
            if let Some(id) = terminal {
                panels.saved_terminals.push(SavedTerminal {
                    float: Some(window_id),
                    pane: 0,
                    tab: 0,
                    id,
                });
            }
        }
        panels.open = saved.open && !panels.panes[0].tabs.is_empty();
        panels.split = saved.split && !panels.panes[1].tabs.is_empty();
        panels.selected = if panels.split {
            saved.selected.min(1)
        } else {
            0
        };
        Some(panels)
    }

    /// Give the saved terminals their tabs back. The tab of one that ended keeps
    /// the Start page when it is the pane's only tab, and closes otherwise.
    pub(super) fn restore_terminals(
        &mut self,
        session: &str,
        terminals: &[WebTerminalInfo],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // From the last tab on, so that closing one leaves the other places valid.
        for saved in std::mem::take(&mut self.panels.saved_terminals)
            .into_iter()
            .rev()
        {
            if let Some(float) = saved.float {
                if !matches!(self.panels.floats.get(float), Some(open) if open.tab == Tab::Start) {
                    continue;
                }
                if let Some(info) = terminals.iter().find(|info| info.id == saved.id) {
                    let (session, info) = (session.to_owned(), info.clone());
                    let terminal = cx.new(|cx| TerminalPane::attach(session, info, cx));
                    self.follow_terminal(&terminal, window, cx);
                    if let Some(open) = self.panels.floats.list.iter_mut().find(|open| open.id == float) {
                        open.tab = Tab::Terminal(terminal);
                    }
                } else {
                    self.panels.floats.remove(float);
                }
                cx.notify();
                continue;
            }
            if self.panels.panes[saved.pane].tabs.get(saved.tab) != Some(&Tab::Start) {
                continue;
            }
            if let Some(info) = terminals.iter().find(|info| info.id == saved.id) {
                let (session, info) = (session.to_owned(), info.clone());
                let terminal = cx.new(|cx| TerminalPane::attach(session, info, cx));
                self.follow_terminal(&terminal, window, cx);
                self.panels.panes[saved.pane].tabs[saved.tab] = Tab::Terminal(terminal);
            } else if self.panels.panes[saved.pane].tabs.len() > 1 {
                self.panels.panes[saved.pane].remove(saved.tab);
            }
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_floating_file_of_an_earlier_layout_opens_as_a_window() {
        let old = r#"{"open":false,"fullscreen":false,"split":false,"splitFraction":null,"selected":0,
            "panes":[{"tabs":[],"active":0}],"float":"notes/a.md","floatPosition":[40.0,50.0]}"#;
        let mut saved: SavedPanels = serde_json::from_str(old).unwrap();
        let floats = saved.take_floats();
        assert_eq!(floats.len(), 1);
        assert!(matches!(&floats[0].tab, SavedTab::File { path, name } if path == "notes/a.md" && name == "a.md"));
        assert_eq!((floats[0].x, floats[0].y, floats[0].width, floats[0].height), (40.0, 50.0, 380.0, 300.0));
        saved.floats = floats;
        let text = serde_json::to_string(&saved).unwrap();
        assert!(!text.contains("floatPosition"));
        let mut again: SavedPanels = serde_json::from_str(&text).unwrap();
        assert_eq!(again.take_floats().len(), 1);
    }
}
