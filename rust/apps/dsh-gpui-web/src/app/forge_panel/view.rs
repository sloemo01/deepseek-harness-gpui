//! The change request section of the chat header’s session panel.

use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button};
use dsh_ui_prelude::{ActiveTheme, Localize, components::truncated, icon, metrics::radius};
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};

use super::copy::ForgeCopy;
use super::model::{self, CardNotice, ChangeRequest, Ci, Tone, sign_in_need};
use super::{ForgePanel, copy};
use crate::app::clip;
use crate::app::live_mark::{self, live_mark};

/// Most cards the section shows before its fold row.
const FOLD_LIMIT: usize = 3;

fn secondary(cx: &gpui::App) -> gpui::Rgba {
    cx.theme().palette.alias_label_secondary
}

fn tertiary(cx: &gpui::App) -> gpui::Rgba {
    cx.theme().palette.alias_label_tertiary
}

/// A small icon-only control.
fn chip(
    id: impl Into<gpui::ElementId>,
    glyph: &'static str,
    color: gpui::Rgba,
) -> gpui::Stateful<gpui::Div> {
    chip_base(id).child(icon(glyph).size(15.0).color(color))
}

fn chip_base(id: impl Into<gpui::ElementId>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.0))
        .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 6.0)), px(dsh_ui_prelude::touch::pick(0.0, 6.0)))
        .rounded(px(radius::SM))
        .cursor_pointer()
}

/// The line one card and one environment row share.
fn line(id: impl Into<gpui::ElementId>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .min_w_0()
        .h(px(dsh_ui_prelude::touch::row(28.0)))
        .px(px(12.0))
        .rounded(px(radius::SM))
}

/// The tone's glyph and colour.
fn tone_glyph(tone: Tone, cx: &gpui::App) -> (&'static str, gpui::Rgba) {
    let p = cx.theme().palette;
    match tone {
        Tone::Open => ("branch-outline", p.alias_label_secondary),
        Tone::Blocked => ("warning-triangle-outline", p.alias_state_error_primary),
        Tone::Draft => ("plan-outline", p.alias_label_secondary),
        Tone::Merged => ("check-circle-outline", p.alias_state_success_primary),
        Tone::Closed => ("close-circle-fill", p.alias_label_tertiary),
        Tone::Unknown => ("question-outline", p.alias_label_tertiary),
    }
}

/// The combined check outcome as a glyph.
fn checks_glyph(ci: Ci) -> Option<(&'static str, bool)> {
    match ci {
        Ci::None => None,
        Ci::Running => Some(("loading-outline", false)),
        Ci::Passed => Some(("check-circle-fill", false)),
        Ci::Failed(_) | Ci::Cancelled(_) => Some(("warning-triangle-outline", true)),
    }
}

impl ForgePanel {
    /// The change requests section: its cards and a sign-in row.
    fn cards(
        &mut self,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let state = self.state.as_ref()?;
        if !model::section_visible(state) {
            return None;
        }
        let need = sign_in_need(state);
        let entries = &state.change_requests;
        let foldable = entries.len() > FOLD_LIMIT;
        let shown: Vec<&ChangeRequest> = if foldable && !self.unfolded {
            entries.iter().take(FOLD_LIMIT).collect()
        } else {
            entries.iter().collect()
        };
        let defaults = model::default_expanded(entries);
        self.cards
            .retain(|url, _| entries.iter().any(|entry| &entry.url == url));
        let mut section = div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(2.0));
        if let Some(need) = need {
            section = section.child(self.sign_in_row(&need, copy, cx));
        }
        for entry in shown {
            let expanded = self
                .expanded
                .get(&entry.url)
                .copied()
                .unwrap_or_else(|| defaults.contains(&entry.url));
            if expanded
                && model::card_notice(entry).is_none()
                && let Some(full) = self.wire.as_ref().and_then(|wire| {
                    wire.change_requests
                        .iter()
                        .find(|item| item.url == entry.url)
                })
                && full.snapshot.is_some()
                && full.r#ref.is_some()
            {
                let panel = cx.weak_entity();
                let controls = self.cards.entry(entry.url.clone()).or_insert_with(|| {
                    cx.new(|cx| {
                        crate::app::review_page::ReviewPage::for_card(
                            panel,
                            self.session.clone(),
                            entry.url.clone(),
                            window,
                            cx,
                        )
                    })
                });
                controls.update(cx, |page, cx| page.card_snapshot(full, cx));
            } else if expanded {
                self.cards.remove(&entry.url);
            }
            section = section.child(self.card(entry, expanded, copy, cx));
        }
        if foldable {
            let count = entries.len() - FOLD_LIMIT;
            let label = if self.unfolded {
                copy.t("fold.less")
            } else {
                copy.t_with("fold.more", &[("count", &count.to_string())])
            };
            let hover = cx.theme().palette.alias_label_primary;
            section = section.child(
                div()
                    .id("forge-fold")
                    .flex()
                    .items_center()
                    .h(px(26.0))
                    .px(px(12.0))
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .text_color(secondary(cx))
                    .hover(move |style| style.text_color(hover))
                    .on_click(cx.listener(|panel, _, _, cx| {
                        panel.unfolded = !panel.unfolded;
                        cx.notify();
                    }))
                    .child(label),
            );
        }
        Some(section.into_any_element())
    }

    /// The row that offers the host sign-in.
    fn sign_in_row(
        &self,
        need: &model::SignInNeed<'_>,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let title = need.title(copy);
        let command = need.command().map(str::to_owned);
        let reason = need.reason().map(str::to_owned);
        let mut trailing: Option<AnyElement> = None;
        if let Some(command) = command.clone() {
            let owner = cx.entity().downgrade();
            let key = format!("forge-signin-copy:{}:{command}", self.session);
            trailing = Some(
                button(
                    "forge-signin-copy",
                    clip::label(&key, copy.t("signin.copyShort"), cx.t("common", "copied")),
                    ButtonVariant::Outline,
                    ButtonSize::Sm,
                    None,
                    false,
                    Some(Rc::new(move |_, cx: &mut gpui::App| {
                        let owner = owner.clone();
                        clip::copy_with(&key, &command, cx, move |cx| {
                            let _ = owner.update(cx, |_, cx| cx.notify());
                        });
                    })),
                    cx,
                )
                .into_any_element(),
            );
        } else if let Some(reason) = reason {
            trailing = Some(
                div()
                    .flex_none()
                    .text_size(px(11.0))
                    .text_color(tertiary(cx))
                    .child(truncated(SharedString::from(reason)))
                    .into_any_element(),
            );
        }
        let mut body = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .w_full()
            .min_w_0()
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(radius::SM))
            .bg(p.alias_bg_layer_1)
            .child(
                div().flex_none().child(
                    icon("warning-triangle-outline")
                        .size(15.0)
                        .color(p.alias_state_warn_label),
                ),
            );
        if let Some(command) = command.as_ref() {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.alias_label_primary)
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(tertiary(cx))
                            .child(command.clone()),
                    ),
            );
        } else {
            body = body.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.0))
                    .text_color(p.alias_label_primary)
                    .child(title),
            );
        }
        if let Some(trailing) = trailing {
            body = body.child(div().flex_none().child(trailing));
        }
        body.into_any_element()
    }

    /// One change request card.
    fn card(
        &self,
        entry: &ChangeRequest,
        expanded: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let snapshot = entry.snapshot.as_ref();
        let tone = model::tone_of(snapshot);
        let (glyph, color) = tone_glyph(tone, cx);
        let status_key = format!("forge-status:{}:{}", self.session, entry.url);
        let status = self.card_marks.get(&entry.url).map_or_else(Default::default, |marks| marks.status);
        let number = model::number_of(entry);
        let url = snapshot.map_or(entry.url.as_str(), |snapshot| snapshot.url.as_str());
        let title = snapshot
            .map(|snapshot| snapshot.title.clone())
            .unwrap_or_else(|| entry.url.trim_start_matches("https://").to_owned());
        let notice = model::card_notice(entry);
        let name = model::name_of(entry, copy);
        let now = crate::platform::date_now();
        let serves = entry.reference.is_some() && snapshot.is_some();
        let hover = p.alias_interactive_bg_hover;
        let mut head = line(SharedString::from(format!("forge-card-{url}")))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_mouse_down(gpui::MouseButton::Middle, {
                let link = url.to_owned();
                move |_, _, cx| {
                    cx.stop_propagation();
                    crate::platform::open_url(&link);
                }
            })
            .on_click(cx.listener({
                let url = url.to_owned();
                let binding = entry.url.clone();
                move |panel, event: &gpui::ClickEvent, _, cx| {
                    if serves && !event.modifiers().platform && !event.modifiers().control {
                        panel.show(binding.clone(), cx);
                    } else {
                        panel.open_link(&url);
                    }
                    cx.notify();
                }
            }))
            .child(div().flex_none().child(live_mark(&status_key, glyph, status.moves(), 15.0, color.into())))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(12.5))
                    .text_color(p.alias_label_primary)
                    .child(truncated(title.clone())),
            );
        if let Some(number) = number {
            head = head.child(
                div()
                    .flex_none()
                    .text_size(px(11.0))
                    .text_color(tertiary(cx))
                    .child(copy.t_with("change.number", &[("number", &number.to_string())])),
            );
        }
        if notice.is_none()
            && let Some(snapshot) = snapshot
        {
            let ci = model::ci_summary(snapshot);
            if let Some((glyph, warn)) = checks_glyph(ci) {
                head = head.child(
                    div()
                        .flex_none()
                        .child(icon(glyph).size(13.0).color(if warn {
                            p.alias_state_error_primary
                        } else {
                            tertiary(cx)
                        })),
                );
            }
            let chevron = if expanded {
                "chevron-down-outline"
            } else {
                "chevron-right-outline"
            };
            head = head.child(
                div()
                    .id(SharedString::from(format!("forge-expand-{url}")))
                    .flex_none()
                    .cursor_pointer()
                    .on_click(cx.listener({
                        let url = entry.url.clone();
                        move |panel, _, _, cx| {
                            cx.stop_propagation();
                            panel.expanded.insert(url.clone(), !expanded);
                            cx.notify();
                        }
                    }))
                    .child(icon(chevron).size(13.0).color(tertiary(cx))),
            );
        }
        head = head.child(self.card_actions(entry, snapshot, name.clone(), expanded, cx));
        let mut card = div()
            .id(SharedString::from(format!("session-request-{}", entry.url)))
            .flex()
            .flex_col()
            .w_full()
            .rounded(px(radius::SM))
            .when(expanded, |card| card.bg(p.alias_bg_layer_1))
            .child(head);
        if let Some(notice) = notice {
            let (text, retry) = match notice {
                CardNotice::Unserved => (copy.t("change.unserved"), false),
                CardNotice::Retry(key) => (copy.t(key), true),
            };
            let owner = cx.entity().downgrade();
            let target = url.to_owned();
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .pb(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.5))
                            .text_color(secondary(cx))
                            .child(text),
                    )
                    .child(button(
                        SharedString::from(format!("forge-notice-{target}")),
                        copy.t(if retry { "retry" } else { "change.view" }),
                        ButtonVariant::Outline,
                        ButtonSize::Sm,
                        None,
                        false,
                        Some(Rc::new(move |_, cx: &mut gpui::App| {
                            let target = target.clone();
                            let _ = owner.update(cx, |panel, cx| {
                                if retry {
                                    panel.refresh(cx);
                                } else {
                                    panel.open_link(&target);
                                }
                            });
                        })),
                        cx,
                    )),
            );
        }
        if expanded
            && notice.is_none()
            && let Some(snapshot) = snapshot
        {
            card = card.child(self.card_details(entry, snapshot, now, copy, cx));
        }
        card.into_any_element()
    }

    /// The open, copy, ready, and remove actions of one card.
    fn card_actions(
        &self,
        entry: &ChangeRequest,
        snapshot: Option<&model::Snapshot>,
        name: String,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let url = entry.url.clone();
        let ready = snapshot.is_some_and(|s| s.state == model::ChangeRequestState::Open && s.draft)
            && !(expanded && self.cards.contains_key(&url));
        let serves = entry.reference.is_some() && snapshot.is_some();
        let mut menu = div()
            .id(SharedString::from(format!("forge-actions-{url}")))
            .on_click(|_, _, cx| cx.stop_propagation())
            .flex()
            .flex_none()
            .items_center();
        let open_url = snapshot.map_or_else(|| url.clone(), |s| s.url.clone());
        menu = menu.child(
            chip(
                SharedString::from(format!("forge-open-{url}")),
                "right-up-outline",
                secondary(cx),
            )
            .on_click(move |_, _, _| {
                crate::platform::open_url(&open_url);
            }),
        );
        let copier = cx.entity().downgrade();
        let copy_url = snapshot.map_or_else(|| url.clone(), |s| s.url.clone());
        let copy_key = format!("forge-copy:{}:{url}", self.session);
        menu = menu.child(
            chip_base(SharedString::from(format!("forge-copy-{url}")))
                .child(clip::mark(&copy_key, 15.0, secondary(cx)))
                .on_click(move |_, _, cx| {
                    let copier = copier.clone();
                    clip::copy_with(&copy_key, &copy_url, cx, move |cx| {
                        let _ = copier.update(cx, |_, cx| cx.notify());
                    });
                }),
        );
        if serves {
            let viewer = cx.entity().downgrade();
            let view_url = url.clone();
            let key = format!("forge-changes:{}:{url}", self.session);
            let changes = self.card_marks.get(&url).map_or_else(Default::default, |marks| marks.changes);
            menu = menu.child(
                chip_base(SharedString::from(format!("forge-changes-{url}")))
                    .child(live_mark(&key, "files-diff-outline", changes.with_press(&key), 15.0, secondary(cx).into()))
                    .on_click(move |_, _, cx| {
                        live_mark::press(&key);
                        let _ = viewer.update(cx, |panel, cx| {
                            panel.show(view_url.clone(), cx);
                            cx.notify();
                        });
                    }),
            );
        }
        if ready {
            let marker = cx.entity().downgrade();
            let ready_url = url.clone();
            let ready_name = name.clone();
            menu = menu.child(
                chip(
                    SharedString::from(format!("forge-ready-{url}")),
                    "check-circle-outline",
                    secondary(cx),
                )
                .on_click(move |_, _, cx| {
                    let url = ready_url.clone();
                    let name = ready_name.clone();
                    let _ = marker.update(cx, |panel, cx| panel.mark_ready(url, name, cx));
                }),
            );
        }
        let remover = cx.entity().downgrade();
        let remove_url = url.clone();
        let remove_name = name.clone();
        menu = menu.child(
            chip(
                SharedString::from(format!("forge-remove-{url}")),
                "close-outline",
                secondary(cx),
            )
            .on_click(move |_, _, cx| {
                let url = remove_url.clone();
                let name = remove_name.clone();
                let _ = remover.update(cx, |panel, cx| panel.dismiss(url, name, cx));
            }),
        );
        menu.into_any_element()
    }

    /// The facts of one expanded card.
    fn card_details(
        &self,
        entry: &ChangeRequest,
        snapshot: &model::Snapshot,
        now: f64,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let fact = |id: &'static str, label: SharedString, value: SharedString| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(22.0))
                .child(
                    div()
                        .flex_none()
                        .w(px(72.0))
                        .text_size(px(11.0))
                        .text_color(tertiary(cx))
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(11.5))
                        .text_color(p.alias_label_secondary)
                        .child(value),
                )
        };
        let review = copy.t(match snapshot.review() {
            model::ReviewDecision::Approved => "change.review.approved",
            model::ReviewDecision::ChangesRequested => "change.review.changesRequested",
            model::ReviewDecision::ReviewRequired => "change.review.required",
            model::ReviewDecision::None => "change.review.none",
        });
        let merge = copy.t_with(
            if snapshot.mergeability == model::Mergeability::Conflicting {
                "change.merge.conflicting"
            } else if snapshot.mergeability == model::Mergeability::Mergeable {
                "change.merge.mergeable"
            } else {
                "change.merge.unknown"
            },
            &[("base", &snapshot.base_branch)],
        );
        let diff = format!("+{} −{}", snapshot.additions, snapshot.deletions);
        let mut changes = div()
            .id(SharedString::from(format!(
                "forge-card-changes-{}",
                entry.url
            )))
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(22.0))
            .child(
                div()
                    .flex_none()
                    .w(px(72.0))
                    .text_size(px(11.0))
                    .text_color(tertiary(cx))
                    .child(copy.t("change.row.changes")),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(11.5))
                    .text_color(p.alias_label_secondary)
                    .child(diff),
            );
        if let Some(count) = model::thread_count(snapshot) {
            changes = changes.child(
                div()
                    .flex_none()
                    .text_size(px(11.0))
                    .text_color(tertiary(cx))
                    .child(copy.t_with("change.threads", &[("count", &count)])),
            );
        }
        let owner = cx.entity().downgrade();
        let url = entry.url.clone();
        let serves = entry.reference.is_some();
        let changes = changes
            .when(serves, |row| row.cursor_pointer())
            .on_click(move |_, _, cx| {
                let owner = owner.clone();
                let url = url.clone();
                let _ = owner.update(cx, |panel, cx| panel.show(url.clone(), cx));
            });
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(1.0))
            .px(px(12.0))
            .pb(px(6.0))
            .when_some(self.cards.get(&entry.url), |row, controls| {
                row.child(controls.clone())
            })
            .when(!self.cards.contains_key(&entry.url), |row| {
                row.child(fact(
                    "forge-fact-checks",
                    copy.t("change.row.checks"),
                    model::status_text(snapshot, now, copy),
                ))
                .child(fact(
                    "forge-fact-review",
                    copy.t("change.row.review"),
                    review,
                ))
                .child(fact(
                    "forge-fact-merge",
                    copy.t("change.row.merge"),
                    merge,
                ))
            })
            .child(changes)
            .into_any_element()
    }
}

impl Render for ForgePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cards = self.cards(copy(cx), window, cx);
        div()
            .id("forge-panel")
            .debug_selector(|| "session-change-requests".into())
            .w_full()
            // The Session panel draws the title row above.
            .px(px(4.0))
            .pt(px(2.0))
            .text_size(px(13.0))
            .text_color(cx.theme().palette.alias_label_primary)
            .children(cards)
    }
}
