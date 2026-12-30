//! The left column of "My plugins": its state, and what follows the plugin list.

use std::collections::BTreeSet;

use dsh_client_ui_plugin_manager::units::{
    u151a::{
        MineGesture, MineInput,
        mine_copy::mine_text,
        mine_model::{self, GroupId},
    },
    u153b::{effects::Action, navigation::View, protocol::UpdateKind},
};
use gpui::{AppContext as _, Context, Entity, ScrollHandle, Styled as _, Subscription, point, px};

use super::PluginManagerSurface;
use crate::platform::local_storage;
use dsh_ui_prelude::{
    ActiveTheme as _,
    composer::{ComposerInput, ComposerInputEvent, Draft},
    scrollbar::Scrollbar,
};

const WIDTH_KEY: &str = "dsh.plugin-manager.sidebar-width";

pub(super) struct MineState {
    width: f32,
    expanded: BTreeSet<GroupId>,
    query: String,
    search: Option<(Entity<ComposerInput>, Subscription)>,
    scroll: ScrollHandle,
    scrollbar: Scrollbar,
    /// Where a drag of the column's edge began, and the width it began with.
    resize: Option<(f32, f32)>,
    /// The last install marked by the manager, so its page opens once.
    opened: Option<String>,
    /// The "+" menu of the connectors' title.
    pub(super) menu_open: bool,
    /// Which refusal of a server's change is on screen, and the timer that takes it away.
    pub(super) refusal: Option<(u64, gpui::Task<()>)>,
}

impl Default for MineState {
    fn default() -> Self {
        let width = local_storage()
            .and_then(|storage| storage.get_item(WIDTH_KEY).ok().flatten())
            .and_then(|value| value.parse().ok())
            .map_or(mine_model::SIDEBAR_MIN, mine_model::clamp_width);
        Self {
            width,
            expanded: BTreeSet::new(),
            query: String::new(),
            search: None,
            scroll: ScrollHandle::new(),
            scrollbar: Scrollbar::default(),
            resize: None,
            opened: None,
            menu_open: false,
            refusal: None,
        }
    }
}

impl MineState {
    fn keep_width(&self) {
        if let Some(storage) = local_storage() {
            let _ = storage.set_item(WIDTH_KEY, &self.width.to_string());
        }
    }
}

impl PluginManagerSurface {
    /// The column as this frame draws it.
    pub(super) fn mine_input(&mut self, cx: &mut Context<Self>) -> MineInput {
        if self.mine.search.is_none() {
            let editor = self.input("", cx);
            let placeholder = mine_text(self.locale, "search");
            editor.update(cx, |editor, cx| {
                editor.inherit_text_size();
                editor.placeholder_color(|palette| palette.alias_label_tertiary);
                editor.set_placeholder(placeholder, cx);
            });
            let subscription = cx.subscribe(&editor, |this, editor, event, cx| {
                if matches!(event, ComposerInputEvent::DraftChanged) {
                    this.mine.query = editor.read(cx).draft().text().to_owned();
                    this.mine.scroll.set_offset(point(px(0.0), px(0.0)));
                    cx.notify();
                }
            });
            self.mine.search = Some((editor, subscription));
        }
        let theme = cx.theme();
        let scrollbar = self
            .mine
            .scrollbar
            .always(
                &self.mine.scroll,
                theme.scrollbar_thumb(dsh_ui_prelude::Elevation::L1, false),
                theme.scrollbar_thumb(dsh_ui_prelude::Elevation::L1, true),
            )
            .right(px(2.0));
        let scrollbar = gpui::IntoElement::into_any_element(scrollbar);
        let surface = cx.weak_entity();
        MineInput {
            width: self.mine.width,
            expanded: self.mine.expanded.clone(),
            query: self.mine.query.clone(),
            search: self.mine.search.as_ref().map(|(editor, _)| editor.clone()),
            scroll: self.mine.scroll.clone(),
            scrollbar: Some(scrollbar),
            resizing: self.mine.resize.is_some(),
            on: std::rc::Rc::new(move |gesture, _, cx| {
                let _ = surface.update(cx, |surface, cx| surface.mine_gesture(gesture, cx));
            }),
            section: None,
            detail: None,
        }
    }

    fn mine_gesture(&mut self, gesture: MineGesture, cx: &mut Context<Self>) {
        match gesture {
            MineGesture::ToggleGroup(id) => {
                // The old More page shows "Experimental" opened; closing it leaves that page.
                if self.navigation.view == View::More && id == GroupId::Experimental {
                    self.navigation.set_view(View::List);
                    self.mine.expanded.remove(&id);
                } else if !self.mine.expanded.remove(&id) {
                    self.mine.expanded.insert(id);
                }
            }
            MineGesture::ClearSearch => {
                self.mine.query.clear();
                self.mine.scroll.set_offset(point(px(0.0), px(0.0)));
                if let Some((editor, _)) = &self.mine.search {
                    editor.update(cx, |editor, cx| editor.set_draft(Draft::new(""), cx));
                }
            }
            MineGesture::ResizeStart(x) => self.mine.resize = Some((x, self.mine.width)),
            MineGesture::ResizeMove(x) => {
                let Some((from, width)) = self.mine.resize else {
                    return;
                };
                self.mine.width = mine_model::clamp_width(width + x - from);
            }
            MineGesture::ResizeEnd => {
                if self.mine.resize.take().is_some() {
                    self.mine.keep_width();
                }
            }
            MineGesture::Resize(width) => {
                self.mine.width = mine_model::clamp_width(width);
                self.mine.keep_width();
            }
        }
        cx.notify();
    }

    /// The plugin that is open, while the list still has it.
    pub(super) fn mine_open_package(&self) -> Option<String> {
        let (View::Package { name, .. } | View::Row { name, .. }) = &self.navigation.view else {
            return None;
        };
        let listed = self
            .manager
            .snapshot()
            .packages
            .iter()
            .any(|pkg| pkg.name == *name);
        listed.then(|| name.clone())
    }

    /// Follow a new read of the list: a removed plugin's page closes, and every
    /// registry plugin checks its versions, so that the update dots are right.
    pub(super) fn mine_follow_packages(
        &mut self,
        open_before: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let snapshot = self.manager.snapshot();
        if let Some(name) = open_before
            && !snapshot.packages.iter().any(|pkg| pkg.name == name)
        {
            self.navigation.set_view(View::List);
        }
        let unchecked = self
            .manager
            .snapshot()
            .packages
            .iter()
            .filter(|pkg| {
                pkg.installed
                    && pkg.update == Some(UpdateKind::Registry)
                    && !self.manager.snapshot().versions.contains_key(&pkg.name)
            })
            .map(|pkg| pkg.name.clone())
            .collect::<Vec<_>>();
        for name in unchecked {
            let effects = self
                .manager
                .act(Action::EnsureVersions(name), super::now_ms());
            self.run_effects(effects, cx);
        }
    }

    /// Open the page of a plugin an install has just added.
    pub(super) fn mine_open_installed(&mut self, name: String) {
        if self.navigation.tab == dsh_client_ui_plugin_manager::units::u151a::INSTALLED_TAB {
            self.navigation.set_view(View::Package {
                name,
                origin: Default::default(),
            });
        }
    }

    pub(super) fn mine_follow_highlight(&mut self) {
        let highlight = self.manager.snapshot().highlight.clone();
        if highlight != self.mine.opened {
            self.mine.opened.clone_from(&highlight);
            if let Some(name) = highlight {
                self.mine_open_installed(name);
            }
        }
    }
}
