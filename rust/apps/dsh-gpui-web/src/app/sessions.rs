//! Session history in the shared GPUI navigation list.

use dsh_ui_prelude::{
    ActiveTheme, Localize,
    locale::ns,
    metrics::{radius, sidebar},
    navigation::{
        NavigationEvent, NavigationList, NavigationMode, NavigationRow, SessionActivity, SessionRow,
    },
};
use gpui::{
    Context, Entity, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px,
};
use serde::Deserialize;
use serde_json::json;

use super::Hero;
use crate::transport;

const MAX_SESSIONS: usize = 128;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SessionSummary {
    pub(super) session_id: SharedString,
    cwd: Option<String>,
    #[serde(default)]
    updated_at: i64,
    #[serde(default)]
    running: bool,
    #[serde(default)]
    blank: bool,
    projections: Option<ProjectionHints>,
}

#[derive(Deserialize)]
struct ProjectionHints {
    values: ProjectionValues,
}

#[derive(Deserialize)]
struct ProjectionValues {
    title: Option<SharedString>,
}

#[derive(Deserialize)]
struct SessionList {
    items: Vec<SessionSummary>,
}

pub(super) struct Sessions {
    pub(super) open: bool,
    loading: bool,
    failed: bool,
    items: Vec<SessionSummary>,
    list: Entity<NavigationList>,
}

impl Sessions {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Hero>) -> Self {
        let list = cx.new(|cx| NavigationList::new(NavigationMode::Tree, Vec::new(), cx));
        cx.subscribe_in(&list, window, |hero, _, event, window, cx| match event {
            NavigationEvent::OpenSession(id) => hero.open_session(Some(id.as_ref()), window, cx),
            NavigationEvent::Dismiss => {
                hero.sessions.open = false;
                cx.notify();
            }
            _ => {}
        })
        .detach();
        Self {
            open: false,
            loading: false,
            failed: false,
            items: Vec::new(),
            list,
        }
    }
}

impl Hero {
    pub(super) fn refresh_sessions(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.sessions.loading {
            return;
        }
        self.sessions.loading = true;
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<SessionList>("session/list", json!({})).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                hero.sessions.loading = false;
                hero.sessions.failed = result.is_err();
                match result {
                    Ok(mut list) => {
                        list.items.sort_unstable_by(|a, b| {
                            b.updated_at
                                .cmp(&a.updated_at)
                                .then_with(|| a.session_id.as_ref().cmp(b.session_id.as_ref()))
                        });
                        hero.sessions.items.clear();
                        hero.sessions
                            .items
                            .extend(list.items.into_iter().take(MAX_SESSIONS));
                    }
                    Err(error) => log::warn!("{error}"),
                }
                hero.publish_sessions(window, cx);
            });
        })
        .detach();
    }

    pub(super) fn publish_sessions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fallback = cx.t(ns::WORKSPACE, "actions.newSession");
        let workspace_path = self
            .workspaces
            .iter()
            .find(|workspace| self.selected_workspace.as_deref() == Some(&workspace.workspace_id))
            .map(|workspace| workspace.path.as_str());
        let rows: Vec<_> = self
            .sessions
            .items
            .iter()
            .filter(|row| workspace_path.is_none() || row.cwd.as_deref() == workspace_path)
            .map(|row| {
                let title = row
                    .projections
                    .as_ref()
                    .and_then(|hints| hints.values.title.as_ref())
                    .filter(|title| !title.trim().is_empty())
                    .cloned()
                    .unwrap_or_else(|| {
                        if row.blank {
                            fallback.clone()
                        } else {
                            row.session_id.clone()
                        }
                    });
                NavigationRow::Session {
                    id: row.session_id.clone(),
                    title,
                    depth: 0,
                    row: SessionRow {
                        selected: self.turn.session.as_deref() == Some(row.session_id.as_ref()),
                        blank: row.blank,
                        activity: if row.running {
                            SessionActivity::Running
                        } else {
                            SessionActivity::Idle
                        },
                        ..SessionRow::default()
                    },
                }
            })
            .collect();
        crate::diagnostics::set_session_rows(rows.len());
        self.sessions
            .list
            .update(cx, |list, cx| list.replace_rows(rows, window, cx));
        cx.notify();
    }

    pub(super) fn session_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .absolute()
            .top(px(12.))
            .left(px(12.))
            .text_size(px(sidebar::FONT_SIZE))
            .text_color(p.alias_label_primary)
            .child(
                div()
                    .id("toggle-sessions")
                    .px(px(sidebar::INLINE_PADDING))
                    .h(px(sidebar::ICON_BUTTON))
                    .flex()
                    .items_center()
                    .rounded(px(radius::PILL))
                    .cursor_pointer()
                    .bg(p.alias_bg_layer_1)
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(|hero, _, window, cx| {
                        hero.sessions.open = !hero.sessions.open;
                        if hero.sessions.open {
                            hero.refresh_sessions(window, cx);
                        }
                        cx.notify();
                    }))
                    .child("Sessions"),
            )
            .when(self.sessions.open, |sidebar| {
                sidebar.child(
                    div()
                        .absolute()
                        .top(px(36.))
                        .left(px(0.))
                        .w(px(240.))
                        .max_h(px(560.))
                        .occlude()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .p(px(8.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(p.alias_border_l2)
                        .bg(p.alias_bg_layer_2)
                        .shadow_lg()
                        .child(
                            div()
                                .id("new-session")
                                .flex()
                                .items_center()
                                .h(px(sidebar::NEW_SESSION_HEIGHT))
                                .px(px(sidebar::NEW_SESSION_PADDING_X))
                                .rounded(px(8.))
                                .cursor_pointer()
                                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                                .on_click(cx.listener(|hero, _, window, cx| {
                                    hero.open_session(None, window, cx)
                                }))
                                .child(cx.t(ns::WORKSPACE, "actions.newSession")),
                        )
                        .when(self.sessions.failed, |panel| {
                            panel.child(cx.t(ns::COMMON, "load.failed"))
                        })
                        .child(self.sessions.list.clone()),
                )
            })
    }
}
