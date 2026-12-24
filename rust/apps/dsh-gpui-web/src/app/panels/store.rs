//! The right sidebar's layout of each session in the browser's storage, so that
//! a reload brings back its tabs, split and floating panel.
//!
//! Plans and compaction summaries hold text of this window only and are left
//! out. The original client keeps its own layouts under another key.

use gpui::{App, AppContext, Context, Window, point, px};
use serde::{Deserialize, Serialize};

use dsh_client_ui_subagent::units::u156a::SubagentAddress;

use super::super::subagents::{mode_of, mode_tag};
use super::super::forge_panel;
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
    float: Option<String>,
    float_position: Option<(f32, f32)>,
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

impl SavedPane {
    fn of(pane: &Pane, waiting: &[SavedTerminal], index: usize, cx: &App) -> Self {
        let mut saved = Self {
            tabs: Vec::new(),
            active: 0,
        };
        for (ix, tab) in pane.tabs.iter().enumerate() {
            let waits = waiting
                .iter()
                .find(|terminal| terminal.pane == index && terminal.tab == ix);
            let tab = match tab {
                Tab::Start => waits.map_or(SavedTab::Start, |terminal| SavedTab::Terminal {
                    id: terminal.id.clone(),
                }),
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
                #[cfg(any(windows, target_os = "macos", target_arch = "wasm32"))]
                Tab::Live(_) => continue,
                // The panel belongs to the open Session; it opens again from the dock.
                Tab::Timeline(_) => continue,
                Tab::Browser(browser) => SavedTab::Browser {
                    url: browser.read(cx).url(),
                },
                Tab::Terminal(terminal) => SavedTab::Terminal {
                    id: terminal.read(cx).terminal_id().to_owned(),
                },
                Tab::Chat(chat) => {
                    let Some((session, address)) = chat.read(cx).side_session() else {
                        continue;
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
                        continue;
                    };
                    SavedTab::Changes {
                        key: key.clone(),
                        session: session.to_owned(),
                        source: view.source().encode(),
                    }
                }
                Tab::Plan { .. } | Tab::Compaction { .. } => continue,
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
        if panels.split_drag.is_some() || panels.float_drag.is_some() {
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
        if empty && panels.float.is_none() && panels.stored.is_empty() {
            return;
        }
        let saved = SavedPanels {
            open: panels.open && !empty,
            fullscreen: panels.fullscreen && !empty,
            split,
            split_fraction: panels.split_fraction,
            selected,
            panes,
            float: panels.float.clone(),
            float_position: panels
                .float_pos
                .map(|at| (f32::from(at.x), f32::from(at.y))),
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
        let Ok(saved) = serde_json::from_str::<SavedPanels>(&text) else {
            forget(session);
            return None;
        };
        let mut panels = Panels {
            stored: text,
            fullscreen: saved.fullscreen,
            split_fraction: saved.split_fraction,
            float: saved.float,
            float_pos: saved.float_position.map(|(x, y)| point(px(x), px(y))),
            ..Panels::default()
        };
        for (index, pane) in saved.panes.into_iter().take(panels.panes.len()).enumerate() {
            let mut tabs = Vec::with_capacity(pane.tabs.len());
            for tab in pane.tabs {
                tabs.push(match tab {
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
                            continue;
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
                        Tab::Chat(Self::new_side_chat(session, address, window, cx))
                    }
                    SavedTab::Terminal { id } => {
                        panels.saved_terminals.push(SavedTerminal {
                            pane: index,
                            tab: tabs.len(),
                            id,
                        });
                        Tab::Start
                    }
                });
            }
            panels.panes[index].active = pane.active.min(tabs.len().saturating_sub(1));
            panels.panes[index].tabs = tabs;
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
