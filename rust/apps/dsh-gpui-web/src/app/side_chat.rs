//! A session's chat in a tab of the right sidebar.
//!
//! The tab holds a second [`Hero`] that draws only the chat column and follows
//! its own session. Files, diffs, links and other sessions opened from it go to
//! the window's own [`Hero`], its host.

use dsh_client_ui_subagent::units::u156a::SubagentAddress;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::navigation::DraggedRow;
use dsh_ui_prelude::{ActiveTheme, Localize, icon};
use gpui::prelude::*;
use gpui::{
    AnimationExt, AnyElement, App, Context, Div, Entity, Focusable, SharedString, WeakEntity,
    Window, div, point, px,
};

use super::composer::scroll_gutter;
use super::panels::Tab;
use super::{Hero, motion};

mod reference;
pub(super) use reference::ReferenceDrop;

const NS: &str = "subagent";
/// Space on each side of a side chat's text.
const SIDE_INSET: f32 = 40.0;
const CONTENT_MAX: f32 = 880.0;
const CARD_MAX: f32 = 912.0;

/// What ties a side chat to the window it is in.
pub(super) struct Embedding {
    host: WeakEntity<Hero>,
    session: String,
    /// Width of the tab, as last laid out.
    pub(super) width: f32,
    /// The review page's conversation, which starts on the New Session screen.
    pub(super) review: Option<ReviewChat>,
}

#[cfg(test)]
impl Embedding {
    pub(super) fn fixture(host: WeakEntity<Hero>, session: String) -> Self {
        Self { host, session, width: 700.0, review: None }
    }
}

/// What the review page adds to the conversation it holds.
pub(super) struct ReviewChat {
    /// Headline until the first message.
    pub(super) headline: SharedString,
    /// Takes the Workspace picked before the first message.
    pub(super) moved: std::rc::Rc<dyn Fn(String, &mut Window, &mut App)>,
}

impl Hero {
    fn build_embedded(embedding: Embedding, window: &mut Window, cx: &mut Context<Self>) -> Entity<Self> {
        cx.new(|cx| {
            let owner = cx.weak_entity();
            cx.on_release(move |_, _| super::chat::forget_stats(&owner)).detach();
            Hero::build(Some(embedding), None, window, cx)
        })
    }

    /// Width of the chat column.
    ///
    /// Computed live from the same inputs as the layout solve rather than the
    /// render-time-published width statics: the docked width is a pure
    /// function of viewport and sidebar, so a published static necessarily
    /// lags one frame behind every resize and the composer shrinks onto the
    /// stale measurement. A fullscreen or auto-fullscreen dock overlays the
    /// column instead of consuming its width.
    pub(super) fn column_width(&self, window: &Window) -> f32 {
        match &self.embedding {
            Some(embedding) => embedding.width,
            None => {
                let viewport = f32::from(window.viewport_size().width);
                let sidebar = self.sidebar_width();
                let right = if self.dock_covers_main() {
                    0.0
                } else {
                    super::panels::right_width(viewport, sidebar)
                        * self.panels.visible_fraction(crate::platform::date_now())
                };
                (viewport - sidebar - right).max(0.0)
            }
        }
    }

    /// Width the transcript's text may take.
    pub(super) fn content_width(&self, window: &Window) -> f32 {
        let column = self.column_width(window);
        if self.embedded() {
            (column - scroll_gutter() - 2.0 * SIDE_INSET).clamp(0.0, CONTENT_MAX)
        } else {
            dsh_ui_prelude::metrics::conversation::chat_content_width(column)
        }
    }

    /// Width the message box may take.
    pub(super) fn card_width(&self, window: &Window) -> f32 {
        if self.embedded() {
            CARD_MAX
        } else {
            dsh_ui_prelude::metrics::composer::card_max_width(self.column_width(window))
        }
    }

    pub(super) fn embedded(&self) -> bool {
        self.embedding.is_some()
    }

    /// Run `action` on the window's own chat after the current update. Returns
    /// `false` without running it when this is that chat.
    pub(super) fn in_host(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(&mut Hero, &mut Window, &mut Context<Hero>) + 'static,
    ) -> bool {
        let Some(embedding) = &self.embedding else {
            return false;
        };
        let host = embedding.host.clone();
        window.defer(cx, move |window, cx| {
            let _ = host.update(cx, |hero, cx| action(hero, window, cx));
        });
        true
    }

    /// Open another session from a side chat in the main column.
    pub(super) fn leaves_side_chat(
        &self,
        id: Option<&str>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(embedding) = &self.embedding else {
            return false;
        };
        if id == Some(embedding.session.as_str()) {
            return false;
        }
        let Some(id) = id.map(str::to_owned) else {
            return true;
        };
        self.open_in_host(id, window, cx, |_, _, _| {})
    }

    /// Open the same durable address in the main column before acting on that chat.
    pub(super) fn open_in_host(
        &self,
        id: String,
        window: &Window,
        cx: &mut Context<Self>,
        after: impl FnOnce(&mut Hero, &mut Window, &mut Context<Hero>) + 'static,
    ) -> bool {
        let addresses = self.subagents.addresses_to(&id);
        self.in_host(window, cx, move |hero, window, cx| {
            for address in &addresses {
                hero.subagents.know(address);
            }
            hero.open_session(Some(&id), window, cx);
            if hero.turn.session.as_deref() == Some(id.as_str()) {
                after(hero, window, cx);
            }
        })
    }

    /// A chat for `session`, a subagent when it has an `address`.
    pub(super) fn new_side_chat(
        &self,
        session: String,
        address: Option<SubagentAddress>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Hero> {
        let embedding = Embedding {
            host: cx.weak_entity(),
            session: session.clone(),
            width: 0.0,
            review: None,
        };
        let address = address.or_else(|| self.subagents.address_of(&session));
        let chat = Self::build_embedded(embedding, window, cx);
        chat.update(cx, |chat, cx| {
            if let Some(address) = &address {
                for ancestor in self.subagents.addresses_to(&address.parent_session_id) {
                    chat.subagents.know(&ancestor);
                }
                chat.subagents.know(address);
                chat.read_subagents(&address.parent_session_id, window, cx);
            }
            chat.open_session(Some(&session), window, cx);
        });
        // The tab shows the session's title.
        cx.observe(&chat, |_, _, cx| cx.notify()).detach();
        chat
    }

    /// The review page's conversation in `session`, which was made in
    /// `workspace` just now when that is given.
    pub(super) fn new_review_chat(
        &mut self,
        session: String,
        workspace: Option<String>,
        headline: SharedString,
        moved: std::rc::Rc<dyn Fn(String, &mut Window, &mut App)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Hero> {
        let embedding = Embedding {
            host: cx.weak_entity(),
            session: session.clone(),
            width: 0.0,
            review: Some(ReviewChat { headline, moved }),
        };
        let blank = workspace.is_some() || self.sessions.blank(&session);
        let forge = self.forge_enabled;
        let workspace = workspace.or_else(|| {
            let holds = |row: &&super::Workspace| row.session_ids.contains(&session);
            self.workspaces.iter().find(holds).map(|row| row.workspace_id.clone())
        });
        let chat = Self::build_embedded(embedding, window, cx);
        chat.update(cx, |chat, cx| {
            chat.selected_workspace = workspace;
            chat.forge_enabled = forge;
            chat.open_session(Some(&session), window, cx);
            if blank {
                chat.turn.opening = false;
            }
        });
        chat
    }

    /// The empty Session a conversation about `repository` starts in: in the
    /// Workspace whose folder has its name, else in the latest one.
    pub(super) fn review_destination(&self, repository: &str) -> Option<super::review_page::chat::Destination> {
        let name = repository.to_lowercase();
        let named = |row: &&super::Workspace| super::review_page::chat::folder_name(&row.path) == name;
        let workspace = self
            .workspaces
            .iter()
            .find(named)
            .or_else(|| self.workspaces.iter().rev().max_by(|left, right| left.updated_at.cmp(&right.updated_at)))?;
        self.blank_destination(&workspace.workspace_id)
    }

    pub(super) fn blank_destination(&self, workspace: &str) -> Option<super::review_page::chat::Destination> {
        let preset = &self.presets.current;
        Some(super::review_page::chat::Destination {
            workspace: self.workspaces.iter().find(|row| row.workspace_id == workspace)?.workspace_id.clone(),
            blank: self.blank_in(workspace, preset).map(str::to_owned),
            preset: preset.clone(),
        })
    }

    /// The conversation of the review page, while it shows.
    fn review_chat(&self, cx: &App) -> Option<Entity<Hero>> {
        if self.pages.active != Some(super::pages::Panel::Review) {
            return None;
        }
        self.pages.review.as_ref()?.read(cx).chat()
    }

    /// Hand a Workspace picked on the New Session screen to the review page.
    pub(super) fn moves_review_chat(&mut self, workspace: Option<&str>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(moved) = self
            .embedding
            .as_ref()
            .and_then(|embedding| embedding.review.as_ref())
            .map(|review| review.moved.clone())
        else {
            return false;
        };
        self.workspace_open = false;
        if let Some(workspace) = workspace.filter(|id| self.selected_workspace.as_deref() != Some(id)) {
            moved(workspace.to_owned(), window, cx);
        }
        cx.notify();
        true
    }

    /// Show the chat of `session` in the right sidebar, in `pane` when given.
    pub(super) fn open_aside(
        &mut self,
        session: String,
        address: Option<SubagentAddress>,
        pane: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        {
            let (session, address) = (session.clone(), address.clone());
            if self.in_host(window, cx, move |hero, window, cx| {
                hero.open_aside(session, address, None, window, cx);
            }) {
                return;
            }
        }
        if self.header_menu == Some(super::header_menus::HeaderMenu::Panel) {
            self.set_environment_overlay(false);
        }
        if let Some(pane) = pane {
            self.panels.select_pane(pane);
        }
        if self.reveal_side_chat(&session, window, cx) {
            return;
        }
        let chat = self.new_side_chat(session, address, window, cx);
        // A drop on an open pane adds a tab beside its Start page.
        self.open_chat_tab_in(Tab::Chat(chat), pane.is_none(), window, cx);
    }

    /// The session of a side chat and, for a subagent, its address.
    pub(super) fn side_session(&self) -> Option<(String, Option<SubagentAddress>)> {
        let session = &self.embedding.as_ref()?.session;
        Some((session.clone(), self.subagents.address_of(session)))
    }

    pub(super) fn side_title(&self, cx: &App) -> SharedString {
        self.embedding
            .as_ref()
            .and_then(|embedding| {
                let session = &embedding.session;
                self.subagents
                    .title_of(session)
                    .or_else(|| self.sessions.title_of(session))
            })
            .unwrap_or_else(|| cx.t(NS, "sidebar.chat"))
    }

    /// Whether the message box of this chat has the focus.
    pub(super) fn composer_focused(&self, window: &Window, cx: &App) -> bool {
        self.composer
            .read(cx)
            .editor()
            .read(cx)
            .focus_handle(cx)
            .is_focused(window)
    }

    /// The side chat being written in.
    pub(super) fn focused_side_chat(&self, window: &Window, cx: &App) -> Option<Entity<Hero>> {
        self.panels
            .side_chats()
            .chain(self.review_chat(cx))
            .find(|chat| chat.read(cx).composer_focused(window, cx))
    }

    /// The whole content of a side chat's tab.
    pub(super) fn side_chat_body(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chat = cx.weak_entity();
        let shown = self.column_width(window);
        let measure = gpui::canvas(
            move |bounds, window, cx| {
                let width = f32::from(bounds.size.width);
                if (width - shown).abs() < 0.5 {
                    return;
                }
                window.defer(cx, move |window, cx| {
                    let _ = chat.update(cx, |chat, cx| {
                        if let Some(embedding) = &mut chat.embedding {
                            embedding.width = width;
                        }
                        chat.sync_composer(window, cx);
                        cx.notify();
                    });
                });
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0();
        let viewport = window.viewport_size();
        let over_window = |content: AnyElement| {
            gpui::deferred(
                gpui::anchored().position(point(px(0.0), px(0.0))).child(
                    div()
                        .relative()
                        .w(viewport.width)
                        .h(viewport.height)
                        .child(content),
                ),
            )
            .with_priority(3)
        };
        let review = self.embedding.as_ref().is_some_and(|embedding| embedding.review.is_some());
        if review {
            self.sync_session_forge(window, cx);
        }
        let body = (shown > 0.0).then(|| {
            if review && !self.conversing() {
                self.home(window, cx).into_any_element()
            } else {
                self.conversation(window, cx).into_any_element()
            }
        });
        div()
            .relative()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .child(measure)
            .children(body)
            .children(self.presented_menu(cx))
            .children(
                self.team_confirmation(cx)
                    .map(|view| over_window(view.into_any_element())),
            )
            .children(
                self.permission_confirmation(cx)
                    .map(|view| over_window(view.into_any_element())),
            )
            .children(
                self.lightbox(window, cx)
                    .map(|view| over_window(view.into_any_element())),
            )
            .map(|root| {
                let root = root.children(self.sketch_overlay(window, cx).map(over_window));
                root
            })
            .into_any_element()
    }

    /// The session row being dragged, when the right sidebar can show it.
    pub(super) fn dragged_aside(&self, cx: &App) -> Option<SharedString> {
        let open = self.turn.session.as_deref();
        if !cx.has_active_drag() || self.pages.active.is_some() {
            return None;
        }
        let id = self.sessions.list.read(cx).dragged_session()?;
        (Some(id.as_ref()) != open).then_some(id)
    }

    /// Shared DropZone card for the sidebar and the raised composer target.
    fn session_drop_card(over: bool, glyph: &'static str, label: SharedString, cx: &App) -> Div {
        let p = cx.theme().palette;
        let accent = p.alias_brand_primary_new_colorprimary_new_color;
        let ink = if over {
            p.alias_label_secondary
        } else {
            p.alias_label_tertiary
        };
        div()
            .relative()
            .size_full()
            .rounded(px(radius::LG))
            .backdrop_filter(px(6.0), 1.0)
            .bg(gpui::Hsla::from(p.alias_bg_base).alpha(0.72))
            .child(
                div()
                    .size_full()
                    .p(px(12.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .overflow_hidden()
                    .rounded(px(radius::LG))
                    .border(px(1.5))
                    .border_dashed()
                    .border_color(if over { accent } else { p.alias_border_l2 })
                    .when(over, |card| card.bg(gpui::Hsla::from(accent).alpha(0.08)))
                    .text_color(ink)
                    .text_size(px(13.0))
                    .line_height(px(18.2))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(icon(glyph).size(20.0).color(ink))
                    .child(div().truncate().child(label)),
            )
    }

    /// Where a dragged session can be dropped; the caller places it. `pane` is
    /// the docked pane it covers, `quiet` hides the card until the pointer is
    /// over it.
    pub(super) fn aside_target(
        &self,
        pane: Option<usize>,
        quiet: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let over = self.aside_over == Some(pane);
        let card = (!quiet || over).then(|| {
            Self::session_drop_card(over, "panel-right-outline", cx.t(NS, "open.sidebar"), cx)
        });
        div()
            .absolute()
            .p(px(8.0))
            .children(card.map(|card| {
                if motion::reduced() {
                    card.into_any_element()
                } else {
                    card.with_animation(
                        "aside-target",
                        gpui::Animation::new(std::time::Duration::from_millis(140))
                            .with_easing(|t| {
                                dsh_client_ui_core::layout::metrics::motion::cubic_bezier((0.0, 0.0, 0.58, 1.0), t)
                            }),
                        |card, progress| card.opacity(progress),
                    )
                    .into_any_element()
                }
            }))
            .on_drag_move::<DraggedRow>(cx.listener(
                move |hero, drag: &gpui::DragMoveEvent<DraggedRow>, _, cx| {
                    let inside = drag.bounds.contains(&drag.event.position);
                    let next = if inside {
                        Some(pane)
                    } else if hero.aside_over == Some(pane) {
                        None
                    } else {
                        return;
                    };
                    if hero.aside_over != next {
                        hero.aside_over = next;
                        hero.sessions
                            .list
                            .update(cx, |list, _| list.claim_drop(next.is_some()));
                        cx.notify();
                    }
                },
            ))
            .on_drop(cx.listener(move |hero, drag: &DraggedRow, window, cx| {
                hero.aside_over = None;
                if let Some(session) = drag.session() {
                    hero.open_aside(session.to_string(), None, pane, window, cx);
                }
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_client_ui_subagent::units::u156a::SubagentMode;
    use gpui::TestAppContext;

    #[gpui::test]
    fn inspecting_a_side_chat_keeps_the_child_and_its_parent_addressable(cx: &mut TestAppContext) {
        cx.update(|cx| dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En));
        let (main, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        let child = SubagentAddress {
            parent_session_id: "parent".into(),
            child_session_id: "child".into(),
            mode: SubagentMode::OneShot,
        };
        let parent = SubagentAddress {
            parent_session_id: "root".into(),
            child_session_id: "parent".into(),
            mode: SubagentMode::Continuable,
        };
        let side = main.update_in(cx, |hero, window, cx| {
            hero.subagents.know(&parent);
            let side = hero.new_side_chat("child".into(), Some(child.clone()), window, cx);
            hero.subagents.enter(Some("unrelated"));
            side
        });
        side.update_in(cx, |hero, window, cx| {
            assert_eq!(hero.turn.session.as_deref(), Some("child"));
            hero.inspect_record("fixture-call", window, cx);
        });
        cx.run_until_parked();
        main.update_in(cx, |hero, window, cx| {
            assert_eq!(hero.turn.session.as_deref(), Some("child"));
            assert_eq!(hero.subagents.address_of("child"), Some(child));
            assert_eq!(hero.subagents.ancestry("child"), ["root", "parent", "child"]);
            assert!(hero.trajectory.is_some());
            hero.open_session(Some("parent"), window, cx);
            assert_eq!(hero.turn.session.as_deref(), Some("parent"));
            assert_eq!(hero.subagents.address_of("parent"), Some(parent));
        });
    }
}
