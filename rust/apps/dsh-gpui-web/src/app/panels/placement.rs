//! Where a tab a plugin opens goes: behind the shown one, in the place of
//! another, or in a pane of its own.

use gpui::{AppContext as _, Context, Window};
use serde_json::Value;

use super::{BrowserPane, Hero, Pane, Tab, TerminalPane, in_background, plugin_tab_id};

/// What a plugin's open asks beside the tab itself, noted before it opens.
pub(super) struct Placement {
    /// The shown tab and the sidebar stay as they are.
    pub(super) behind: bool,
    replaced: Option<Tab>,
    own_pane: bool,
    /// The tabs of both panes before the open, to tell a new one.
    before: Vec<Tab>,
    /// The place of the shown tab of the pane opened into.
    shown: usize,
}

/// `replaceTab: true` from a tab's own content means that tab.
pub(super) fn name_replaced(mut options: Value, surface_key: Option<&str>) -> Value {
    if let Some(key) = surface_key
        && options.get("replaceTab") == Some(&Value::Bool(true))
    {
        options["replaceTab"] = Value::String(plugin_tab_id(key));
    }
    options
}

impl Hero {
    pub(super) fn plan_placement(&mut self, options: &Value, cx: &Context<Self>) -> Placement {
        // A tab that has closed since is no place.
        let found = options
            .get("replaceTab")
            .and_then(Value::as_str)
            .and_then(|id| self.tab_of_plugins(id, cx));
        let replaced = found.map(|(pane, at)| {
            // The new tab comes to the pane of the one it replaces.
            self.panels.select_pane(pane);
            self.panels.panes[pane].tabs[at].clone()
        });
        let behind = replaced.is_none() && in_background(options);
        let own_pane = !behind
            && replaced.is_none()
            && options.get("preferNewPane") == Some(&Value::Bool(true));
        Placement {
            behind,
            replaced,
            own_pane,
            before: self
                .panels
                .panes
                .iter()
                .flat_map(|pane| pane.tabs.iter().cloned())
                .collect(),
            shown: self.panels.active,
        }
    }

    /// Move a tab that was just added to where the plugin wants it. A tab that
    /// was only shown again stays where it is.
    pub(super) fn settle_placement(
        &mut self,
        placement: Placement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if placement.replaced.is_none() && !placement.own_pane {
            return;
        }
        let Some(new) = self
            .panels
            .active_tab()
            .filter(|tab| !placement.before.contains(tab))
            .cloned()
        else {
            return;
        };
        let at = self.panels.active;
        if let Some(old) = placement.replaced {
            let pane = &mut self.panels;
            // It may be gone already: a Start page gives its place by itself.
            let Some(place) = pane.tabs.iter().position(|tab| *tab == old) else {
                return;
            };
            let new = pane.tabs.remove(at);
            // The new tab may have stood before it, in a Start page's place.
            let place = place - usize::from(at < place);
            let old = std::mem::replace(&mut pane.tabs[place], new);
            pane.active = place;
            self.release_tab(old, cx);
        } else {
            // Alone, or beside a Start page only, it needs no pane of its own.
            if self
                .panels
                .tabs
                .iter()
                .all(|tab| *tab == Tab::Start || *tab == new)
                || !self.can_split_right(window)
            {
                return;
            }
            self.panels.remove(at);
            self.panels.active = placement.shown.min(self.panels.tabs.len() - 1);
            self.panels.split = true;
            self.panels.panes[1] = Pane {
                tabs: vec![new],
                ..Pane::default()
            };
            self.focus_dock_pane(1, window, cx);
        }
        self.panels.prune_previews();
        self.activate_tab(self.panels.active, window, cx);
        self.sync_right_width(window);
        self.sync_composer(window, cx);
    }

    /// Add `tab` behind the shown one; the sidebar stays as it is.
    fn push_behind(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.panels.tabs.is_empty() {
            *self.panels = Pane::start();
        }
        if !self.panels.tabs.contains(&tab) {
            self.panels.tabs.push(tab);
            cx.notify();
        }
    }

    pub(super) fn open_terminal_behind(
        &mut self,
        shell_path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.file_scope() else {
            return;
        };
        let pane = cx.new(|cx| TerminalPane::start(session, shell_path, cx));
        self.follow_terminal(&pane, window, cx);
        self.push_behind(Tab::Terminal(pane), cx);
    }

    pub(super) fn open_browser_behind(
        &mut self,
        url: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = cx.new(|cx| BrowserPane::new(window, cx));
        if let Some(url) = url {
            pane.update(cx, |pane, cx| pane.load(url, cx));
        }
        Self::watch_browser(&pane, cx);
        self.push_behind(Tab::Browser(pane), cx);
    }

    pub(super) fn open_files_behind(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.push_behind(Tab::Files, cx);
        self.prepare_files(window, cx);
    }

    /// The tab of a file of this session, read once it is brought to the front.
    /// False for any other address.
    pub(super) fn open_file_behind(&mut self, address: &str, cx: &mut Context<Self>) -> bool {
        use dsh_client_ui_sidebar_documentpreview::units::u166a::workspace::{
            FileAddress, parse_file_address,
        };
        match parse_file_address(address) {
            Some(FileAddress::Session { session_id, path })
                if self.turn.session.as_deref() == Some(&session_id) =>
            {
                let path = self.workspace_relative(path);
                let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned();
                self.push_behind(
                    Tab::File {
                        path,
                        name: name.into(),
                    },
                    cx,
                );
                true
            }
            _ => false,
        }
    }

    /// End what a tab that was taken out of its pane ran.
    pub(super) fn release_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        match tab {
            Tab::Terminal(pane) => pane.update(cx, |pane, cx| pane.close(cx)),
            Tab::Changes { view, .. } => view.update(cx, |view, _| view.forget()),
            Tab::Chat(chat) => self.leave_side_chat(&chat, cx),
            _ => {}
        }
    }
}
