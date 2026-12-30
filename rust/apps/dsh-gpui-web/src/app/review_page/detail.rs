//! The open change request: its header, the tabs, and the summary tab.

use std::cell::Cell;
use std::rc::Rc;

use dsh_client_ui_primitives::units::u146c::atoms::{self, ButtonSize, ButtonVariant};
use dsh_experimental_client_ui_forge::units::u044::types::{
    ChangeRequestAutoMerge, ChangeRequestLabel, ChangeRequestResult, ChangeRequestSnapshot,
    ChangeRequestState, ChangeRequestStateChange, CheckState, MergeMethod,
};
use dsh_experimental_client_ui_forge::units::u048a::format::format_ago;
use dsh_experimental_client_ui_forge::units::u048b::card;
use dsh_experimental_client_ui_forge::units::u050c::glyphs::{change_request_glyph, check_glyph};
use dsh_experimental_client_ui_forge::units::u050c::status::ChangeRequestTone;
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Elevation, icon};
use gpui::{
    AnyElement, App, Context, FontWeight, Hsla, SharedString, Window, canvas, div, prelude::*, px,
    relative,
};

use super::list::{centered, glyph_row, icon_button, refresh_mark};
use super::model::{self, Tab};
use super::status::{blockers, confirm_row, noted_choice, overall};
use super::{Action, DOCKED, Detail, FOLD_AFTER, Menu, ReviewPage, bar, below, failure_key, now};
use crate::app::forge_panel::{self, ForgeCopy};
use crate::app::menu;

/// Bar width below which the link actions fold into one menu.
const LINKS_FOLD: f32 = 719.0;
/// Padding on each side of the detail.
const SIDE: f32 = 20.0;
/// Space between two labels.
const LABEL_GAP: f32 = 4.0;

/// How the code host is named where it is opened.
pub(super) fn open_on(copy: ForgeCopy, forge: Option<&str>) -> SharedString {
    match forge {
        Some(forge) => copy.t_with("change.viewOn", &[("forge", forge)]),
        None => copy.t("change.view"),
    }
}

/// The mark of a known site, else of a link that leaves the app.
fn forge_mark(forge: Option<&str>, color: Hsla) -> AnyElement {
    let glyph = match forge {
        Some("github" | "gitlab") => "globe-outline",
        _ => "right-up-outline",
    };
    icon(glyph).size(16.0).color(color).into_any_element()
}

/// How many labels fit, with room for the count of the rest.
fn fitting(widths: &[f32], available: f32, more: f32) -> usize {
    if widths.iter().sum::<f32>() <= available {
        return widths.len();
    }
    let mut used = 0.0;
    widths
        .iter()
        .take_while(|width| {
            used += **width;
            used + more <= available
        })
        .count()
}

/// The host's colour of a label, with text that reads on it.
fn label_colors(color: Option<&str>) -> Option<(Hsla, Hsla)> {
    let color = color.filter(|color| color.len() == 6)?;
    let value = u32::from_str_radix(color, 16).ok()?;
    let part = |shift: u32| ((value >> shift) & 0xff) as f32;
    let luminance = (0.299 * part(16) + 0.587 * part(8) + 0.114 * part(0)) / 255.0;
    let ink = if luminance > 0.6 {
        0x1f_23_28
    } else {
        0xff_ff_ff
    };
    Some((gpui::rgb(value).into(), gpui::rgb(ink).into()))
}

fn method_keys(method: MergeMethod) -> (&'static str, &'static str) {
    match method {
        MergeMethod::Merge => ("change.mergeMethod.merge", "change.mergeNote.merge"),
        MergeMethod::Squash => ("change.mergeMethod.squash", "change.mergeNote.squash"),
        MergeMethod::Rebase => ("change.mergeMethod.rebase", "change.mergeNote.rebase"),
    }
}

/// The state a change leads to.
fn state_after(change: ChangeRequestStateChange) -> ChangeRequestTone {
    match change {
        ChangeRequestStateChange::Ready | ChangeRequestStateChange::Reopen => {
            ChangeRequestTone::Open
        }
        ChangeRequestStateChange::Draft => ChangeRequestTone::Draft,
        ChangeRequestStateChange::Close => ChangeRequestTone::Closed,
    }
}

impl ReviewPage {
    pub(super) fn render_detail(
        &mut self,
        width: f32,
        two: bool,
        with_list: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let copy = forge_panel::copy(cx);
        let Some(mut detail) = self.detail.take() else {
            return centered(cx)
                .size_full()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.alias_label_primary)
                        .child(copy.t("reviewPage.select")),
                )
                .child(
                    div()
                        .max_w(px(420.0))
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_tertiary)
                        .child(copy.t("reviewPage.selectHint")),
                )
                .into_any_element();
        };
        if !two {
            fold_by_scroll(&mut detail, self.choices.tab);
        }
        let failure =
            detail
                .frame
                .as_ref()
                .and_then(|frame| match &frame.update.as_ref()?.result {
                    ChangeRequestResult::Failure { failure } => Some(failure.clone()),
                    ChangeRequestResult::Snapshot { .. } => None,
                });
        let failed = detail.stopped.is_some() || failure.is_some();
        let shown = match detail.snapshot().cloned() {
            Some(snapshot) => {
                self.read_detail(&detail, &snapshot, width, two, copy, window, cx)
            }
            None if failed => {
                let body = self.failed_detail(&detail, failure, copy, cx);
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .child(
                        self.bar()
                            .px(px(SIDE))
                            .pt(px(9.0))
                            .children(self.list_control(two, copy, cx))
                            .child(div().flex_1())
                            .child(self.link_actions(&detail, width, copy, cx)),
                    )
                    .child(body)
                    .into_any_element()
            }
            None => self.unread_detail(&detail, width, two, copy, cx),
        };
        self.detail = Some(detail);
        shown
    }

    /// The first row of the header.
    fn bar(&self) -> gpui::Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .min_h(px(32.0))
    }

    /// The button that folds the list away, or that goes back to it.
    fn list_control(&self, two: bool, copy: ForgeCopy, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = cx.theme().palette;
        let hidden = self.choices.list_hidden;
        let named = !two || hidden;
        let name = named.then(|| {
            div()
                .flex_none()
                .whitespace_nowrap()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.alias_label_primary)
                .child(copy.t("reviewPage.title"))
        });
        let (id, glyph, tip) = if !two {
            ("review-back", "chevron-left-outline", "reviewPage.back")
        } else if hidden {
            (
                "review-list-toggle",
                "list-panel-outline",
                "reviewPage.showList",
            )
        } else {
            (
                "review-list-toggle",
                "list-panel-outline",
                "reviewPage.hideList",
            )
        };
        vec![
            icon_button(id, cx)
                .when(named, |button| button.w_auto().gap(px(6.0)).px(px(6.0)))
                .child(icon(glyph).size(16.0).color(p.alias_label_secondary))
                .children(name)
                .child(hint(format!("{id}-tip"), copy.t(tip), Side::Bottom))
                .on_click(cx.listener(move |page, _, _, cx| {
                    if two {
                        page.choices.list_hidden = !page.choices.list_hidden;
                        cx.notify();
                    } else {
                        page.back(cx);
                    }
                }))
                .into_any_element(),
        ]
    }

    fn failed_detail(
        &self,
        detail: &Detail,
        failure: Option<dsh_experimental_client_ui_forge::units::u044::types::ForgeFailure>,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let unrecognized = detail
            .stopped
            .as_ref()
            .is_some_and(|stopped| stopped.code.as_deref() == Some("forgePanel/unrecognized-url"));
        let (title, hint) = if unrecognized {
            (
                copy.t("reviewPage.unrecognized"),
                Some(copy.t("reviewPage.unrecognizedHint")),
            )
        } else {
            match failure {
                Some(failure) => (
                    copy.t(failure_key(failure.code)),
                    (!failure.message.is_empty()).then(|| failure.message.into()),
                ),
                None => (copy.t("reviewPage.loadFailed"), None),
            }
        };
        let button = |id: &'static str, label: SharedString, cx: &App| {
            atoms::button(
                id,
                label,
                ButtonVariant::Outline,
                ButtonSize::Sm,
                None,
                false,
                None,
                cx,
            )
        };
        let url = detail.url.clone();
        let actions = div().flex().gap(px(8.0)).mt(px(8.0)).map(|actions| {
            if unrecognized {
                actions.child(
                    button("review-add-host", copy.t("reviewPage.addHost"), cx).on_click(
                        cx.listener(|_, _, _, cx| cx.emit(super::ReviewEvent::HostSettings)),
                    ),
                )
            } else {
                actions
                    .child(
                        button("review-detail-retry", copy.t("retry"), cx)
                            .on_click(cx.listener(|page, _, _, cx| page.refresh_detail(cx))),
                    )
                    .child(
                        button(
                            "review-detail-open",
                            open_on(copy, detail.forge_label()),
                            cx,
                        )
                        .on_click(move |_, _, _| crate::platform::open_url(&url)),
                    )
            }
        });
        centered(cx)
            .flex_1()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.alias_label_primary)
                    .child(title),
            )
            .children(hint.map(|hint: SharedString| {
                div()
                    .max_w(px(420.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .child(hint)
            }))
            .child(actions)
            .into_any_element()
    }

    /// The layout of the detail in grey bars, before the first read.
    fn unread_detail(
        &self,
        detail: &Detail,
        width: f32,
        two: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let docked = width >= DOCKED && !self.choices.status_hidden;
        let side = if two { SIDE } else { 12.0 };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .flex_none()
                    .px(px(side))
                    .pt(px(9.0))
                    .border_b(hairline())
                    .border_color(p.alias_border_l3)
                    .child(
                        self.bar()
                            .children(self.list_control(two, copy, cx))
                            .child(bar(px(82.0).into(), 22.0, cx).rounded(px(11.0)))
                            .child(bar(px(150.0).into(), 10.0, cx))
                            .child(div().flex_1())
                            .child(self.link_actions(detail, width, copy, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(28.0))
                            .mt(px(8.0))
                            .mb(px(4.0))
                            .child(bar(relative(0.62), 14.0, cx)),
                    )
                    .child(div().flex().items_center().h(px(20.0)).child(bar(
                        relative(0.46),
                        8.0,
                        cx,
                    )))
                    .child(
                        div()
                            .flex()
                            .gap(px(4.0))
                            .mt(px(8.0))
                            .children((0..3).map(|_| {
                                div()
                                    .flex()
                                    .items_center()
                                    .h(px(38.0))
                                    .px(px(10.0))
                                    .child(bar(px(28.0).into(), 10.0, cx))
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .gap(px(24.0))
                    .px(px(side))
                    .py(px(16.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(description_skeleton(cx))
                            .child(
                                div()
                                    .mt(px(24.0))
                                    .pt(px(20.0))
                                    .border_t(hairline())
                                    .border_color(p.alias_border_l3)
                                    .child(super::activity::skeleton(cx)),
                            ),
                    )
                    .when(docked, |row| {
                        row.child(status_skeleton(status_width(width), cx))
                    }),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn read_detail(
        &mut self,
        detail: &Detail,
        snapshot: &ChangeRequestSnapshot,
        width: f32,
        two: bool,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let tab = self.choices.tab;
        let side = if two { SIDE } else { 12.0 };
        let docks = tab == Tab::Summary && width >= DOCKED;
        let status_shown = if docks {
            !self.choices.status_hidden
        } else {
            detail.floating
        };
        let folded = !two && detail.folded;
        let time = |iso: &str| format_ago(iso, now(), copy.locale.code());
        let mut facts: Vec<SharedString> = snapshot
            .author
            .clone()
            .map(Into::into)
            .into_iter()
            .collect();
        facts.extend(
            detail
                .description
                .value
                .as_ref()
                .and_then(|description| time(&description.created_at))
                .map(|time| copy.t_with("reviewPage.created", &[("time", &time)])),
        );
        facts.extend(
            time(&snapshot.updated_at)
                .map(|time| copy.t_with("reviewPage.updated", &[("time", &time)])),
        );
        let branches = format!("{} → {}", snapshot.head_branch, snapshot.base_branch);
        let mono = cx.theme().typography.code_family.clone();
        let heading = (!folded).then(|| {
            div()
                .child(
                    div()
                        .mt(px(8.0))
                        .mb(px(4.0))
                        .text_size(px(if two { 20.0 } else { 17.0 }))
                        .line_height(px(if two { 28.0 } else { 24.0 }))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(snapshot.title.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_x(px(6.0))
                        .text_size(px(12.0))
                        .text_color(p.alias_label_tertiary)
                        .children(
                            facts
                                .into_iter()
                                .map(|fact| div().flex().gap(px(6.0)).child(fact).child("·")),
                        )
                        .child(div().min_w_0().font_family(mono).child(branches)),
                )
        });
        let header = div()
            .flex_none()
            .px(px(side))
            .pt(px(9.0))
            .border_b(hairline())
            .border_color(p.alias_border_l3)
            .child(
                self.bar()
                    .children(self.list_control(two, copy, cx))
                    .child(self.state_chip(detail, snapshot, copy, cx))
                    .child(repository_link(detail, snapshot))
                    .child(labels(detail, copy, window, cx))
                    .children(self.primary(detail, snapshot, copy, cx))
                    .child(self.link_actions(detail, width, copy, cx))
                    .when(!two, |bar| {
                        let (glyph, tip) = if detail.folded {
                            ("chevron-down-outline", "reviewPage.unfoldHeader")
                        } else {
                            ("chevron-up-outline", "reviewPage.foldHeader")
                        };
                        bar.child(
                            icon_button("review-fold", cx)
                                .child(icon(glyph).size(16.0).color(p.alias_label_secondary))
                                .child(
                                    hint("review-fold-tip", copy.t(tip), Side::Bottom).align_end(),
                                )
                                .on_click(cx.listener(|page, _, _, cx| {
                                    if let Some(detail) = &mut page.detail {
                                        detail.folded = !detail.folded;
                                        detail.fold_from = -f32::from(detail.scroll.offset().y);
                                        detail.fold_kept = detail.folded;
                                    }
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .children(heading)
            .child(self.tabs(&detail.url, snapshot, docks, status_shown, copy, cx));
        let body = match tab {
            Tab::Summary => self.summary(
                detail,
                snapshot,
                width,
                side,
                docks && status_shown,
                copy,
                window,
                cx,
            ),
            Tab::Changes => div()
                .size_full()
                .children(detail.changes.clone())
                .into_any_element(),
            Tab::Chat => self.chat_tab(detail, cx),
        };
        let floating = (!docks && detail.floating).then(|| {
            div()
                .id("review-status-float")
                .absolute()
                .top(px(8.0))
                .right(px(12.0))
                .w(px(340.0_f32.min(width - 24.0)))
                .max_h(relative(0.96))
                .p(px(10.0))
                .overflow_y_scroll()
                .occlude()
                .rounded(px(radius::LG))
                .bg(p.alias_bg_layer_1)
                .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
                .on_mouse_down_out(cx.listener(|page, event: &gpui::MouseDownEvent, _, cx| {
                    // A menu of the panel stands outside it.
                    if page.menu.is_some() {
                        return;
                    }
                    crate::app::press::dismissed("review-status", event.position);
                    if let Some(detail) = &mut page.detail {
                        detail.floating = false;
                    }
                    cx.notify();
                }))
                .child(self.render_status(detail, snapshot, copy, window, cx))
        });
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(body)
                    .children(floating),
            )
            .into_any_element()
    }

    /// How many quotes wait in the conversation since its tab last showed.
    fn unseen_badge(&self, url: &str, copy: ForgeCopy, cx: &App) -> Option<AnyElement> {
        let count = self.unseen_quotes.get(url)?.to_string();
        let p = cx.theme().palette;
        let label = copy.t_with("reviewPage.chatQuotes", &[("count", &count)]);
        Some(
            div()
                .id("review-tab-chat-quotes")
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .min_w(px(16.0))
                .h(px(16.0))
                .px(px(4.0))
                .rounded(px(8.0))
                .bg(p.alias_state_business_primary)
                .text_color(p.alias_label_primary_foreground)
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(px(16.0))
                .child(count)
                .child(hint("review-tab-chat-quotes-tip", label, Side::Bottom).delay(500))
                .into_any_element(),
        )
    }

    fn tabs(
        &self,
        url: &str,
        snapshot: &ChangeRequestSnapshot,
        docks: bool,
        status_shown: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let tab = |value: Tab, id: &'static str, label: AnyElement, cx: &mut Context<Self>| {
            let chosen = self.choices.tab == value;
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(10.0))
                .py(px(8.0))
                .border_b_2()
                .border_color(if chosen {
                    p.alias_label_primary.into()
                } else {
                    gpui::transparent_black()
                })
                .text_color(if chosen {
                    p.alias_label_primary
                } else {
                    p.alias_label_secondary
                })
                .when(chosen, |tab| tab.font_weight(FontWeight::SEMIBOLD))
                .cursor_pointer()
                .on_click(cx.listener(move |page, _, _, cx| page.set_tab(value, cx)))
                .child(label)
        };
        let mark = if snapshot.state == ChangeRequestState::Open {
            overall(snapshot)
        } else {
            CheckState::Neutral
        };
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .mt(px(8.0))
            .child(tab(
                Tab::Summary,
                "review-tab-summary",
                copy.t("reviewPage.tab.summary").into_any_element(),
                cx,
            ))
            .child(tab(
                Tab::Changes,
                "review-tab-changes",
                div()
                    .flex()
                    .gap(px(6.0))
                    .child(copy.t("reviewPage.tab.changes"))
                    .child(
                        div()
                            .text_color(p.alias_state_success_primary)
                            .child(format!("+{}", card::grouped(snapshot.additions))),
                    )
                    .child(
                        div()
                            .text_color(p.alias_state_error_primary)
                            .child(format!("−{}", card::grouped(snapshot.deletions))),
                    )
                    .into_any_element(),
                cx,
            ))
            .child(
                tab(
                    Tab::Chat,
                    "review-tab-chat",
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(copy.t("reviewPage.tab.chat"))
                        .children(self.unseen_badge(url, copy, cx))
                        .into_any_element(),
                    cx,
                )
                .on_click(cx.listener(|page, _, window, cx| {
                    page.open_chat(window, cx);
                })),
            )
            .child(div().flex_1())
            .child(
                icon_button("review-status-toggle", cx)
                    .border(hairline())
                    .border_color(p.alias_border_l2)
                    .when(status_shown, |button| {
                        button.bg(p.alias_interactive_bg_hover)
                    })
                    .child(check_glyph(mark, 16.0, cx))
                    .when(!status_shown, |button| {
                        button.child(
                            hint("review-status-tip", copy.t("change.status"), Side::Bottom)
                                .align_end()
                                .delay(500),
                        )
                    })
                    .on_click(cx.listener(move |page, event, _, cx| {
                        if docks {
                            page.choices.status_hidden = !page.choices.status_hidden;
                        } else if !crate::app::press::closed_by("review-status", event)
                            && let Some(detail) = &mut page.detail
                        {
                            detail.floating = !detail.floating;
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn summary(
        &self,
        detail: &Detail,
        snapshot: &ChangeRequestSnapshot,
        width: f32,
        side: f32,
        docked: bool,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let scrollbar = detail
            .bar
            .clone()
            .always(
                &detail.scroll,
                theme.scrollbar_thumb(Elevation::L1, false),
                theme.scrollbar_thumb(Elevation::L1, true),
            )
            .right(px(2.0));
        let aside = if docked {
            status_width(width) + 24.0
        } else {
            0.0
        };
        let column = width - 2.0 * side - aside;
        let mentions = self.mentions(column);
        div()
            .relative()
            .flex()
            .size_full()
            .child(
                div()
                    .id("review-summary")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .track_scroll(&detail.scroll)
                    .on_scroll_wheel(cx.listener(|_, _, window, cx| {
                        // The header folds by where the content came to rest.
                        cx.on_next_frame(window, |_, _, cx| cx.notify());
                    }))
                    .pt(px(16.0))
                    .pb(px(24.0))
                    .pl(px(side))
                    .pr(px(if docked { 24.0 } else { side }))
                    .child(self.description(detail, &mentions, copy, cx))
                    .children(self.render_activity(detail, &mentions, copy, window, cx)),
            )
            .when(docked, |row| {
                row.child(
                    div()
                        .id("review-status-dock")
                        .flex_none()
                        .w(px(status_width(width) + side))
                        .max_h_full()
                        .overflow_y_scroll()
                        .py(px(16.0))
                        .pr(px(side))
                        .child(self.render_status(detail, snapshot, copy, window, cx)),
                )
            })
            .child(scrollbar)
            .into_any_element()
    }

    /// What Markdown from the code host links to and shows.
    fn mentions(&self, column: f32) -> crate::app::md::Mentions {
        crate::app::md::Mentions::hosted(self.hero.clone(), column)
    }

    fn description(
        &self,
        detail: &Detail,
        mentions: &crate::app::md::Mentions,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let Some(description) = &detail.description.value else {
            let Some(message) = &detail.description.failure else {
                return description_skeleton(cx);
            };
            return notice(
                copy.t_with("reviewPage.descriptionFailed", &[("message", message)]),
                cx,
            )
            .child(
                atoms::button(
                    "review-description-retry",
                    copy.t("retry"),
                    ButtonVariant::Outline,
                    ButtonSize::Sm,
                    None,
                    false,
                    None,
                    cx,
                )
                .on_click(cx.listener(|page, _, _, cx| {
                    page.reread(|detail| detail.description = Default::default(), cx);
                })),
            )
            .into_any_element();
        };
        let markdown = model::description_markdown(&description.body, &description.images);
        if markdown.trim().is_empty() {
            return div()
                .text_color(p.alias_label_tertiary)
                .child(copy.t("reviewPage.descriptionEmpty"))
                .into_any_element();
        }
        crate::app::md::render(&markdown, "review-description", mentions, cx)
    }

    fn state_chip(
        &self,
        detail: &Detail,
        snapshot: &ChangeRequestSnapshot,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let life = match snapshot.state {
            ChangeRequestState::Open if snapshot.draft => ChangeRequestTone::Draft,
            state => model::state_tone(state),
        };
        let ink: Option<Hsla> = match life {
            ChangeRequestTone::Open => Some(p.alias_state_success_primary.into()),
            ChangeRequestTone::Merged => Some(p.alias_label_primary_bluish.into()),
            ChangeRequestTone::Closed => Some(p.alias_state_error_primary.into()),
            _ => None,
        };
        let chip = div()
            .id("review-state")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .pt(px(2.0))
            .pb(px(2.0))
            .pl(px(8.0))
            .pr(px(10.0))
            .rounded_full()
            .text_size(px(12.0))
            .text_color(ink.unwrap_or(p.alias_label_secondary.into()))
            .bg(ink.map_or(p.alias_card_fill.into(), |ink| ink.opacity(0.12)))
            .child(change_request_glyph(life, true, None, 14.0, cx))
            .child(div().whitespace_nowrap().child(copy.t(life.label_key())));
        if snapshot.state_changes.is_empty() {
            return chip.into_any_element();
        }
        let busy = detail.busy.contains(&Action::State);
        let menu = (self.menu == Some(Menu::State)).then(|| {
            let content = self.state_menu(detail, snapshot, life, copy, cx);
            below(Menu::State, px(24.0), false, content, cx)
        });
        div()
            .relative()
            .flex_none()
            .child(
                chip.child(icon("chevron-down-outline").size(12.0))
                    .when(busy, |chip| chip.opacity(0.5))
                    .when(!busy, |chip| {
                        chip.cursor_pointer()
                            .on_click(cx.listener(|page, event, window, cx| {
                                page.toggle_menu(Menu::State, event, window, cx);
                            }))
                    }),
            )
            .children(menu)
            .into_any_element()
    }

    /// The states the change request can take. Closing asks once more.
    fn state_menu(
        &self,
        detail: &Detail,
        snapshot: &ChangeRequestSnapshot,
        life: ChangeRequestTone,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut rows = menu::surface(cx);
        for state in [
            ChangeRequestTone::Draft,
            ChangeRequestTone::Open,
            ChangeRequestTone::Closed,
        ] {
            let change = snapshot
                .state_changes
                .iter()
                .copied()
                .find(|change| state_after(*change) == state);
            if state != life && change.is_none() {
                continue;
            }
            let chosen = if detail.closing {
                state == ChangeRequestTone::Closed
            } else {
                state == life
            };
            rows = rows.child(
                menu::choice(state.label_key(), "", copy.t(state.label_key()), chosen, cx)
                    .on_click(cx.listener(move |page, _, _, cx| match change {
                        Some(ChangeRequestStateChange::Close) | None => {
                            if let Some(detail) = &mut page.detail {
                                detail.closing = change.is_some();
                            }
                            cx.notify();
                        }
                        Some(change) => page.change_state(change, cx),
                    })),
            );
        }
        rows.when(detail.closing, |rows| {
            let name = number_name(detail, copy);
            let label = copy.t_with("reviewPage.closeConfirm", &[("name", &name)]);
            rows.child(menu::separator(cx)).child(
                menu::row(
                    "review-close-confirm",
                    "",
                    label,
                    Vec::new(),
                    Some(menu::Tone::Danger),
                    cx,
                )
                .on_click(cx.listener(|page, _, _, cx| {
                    page.change_state(ChangeRequestStateChange::Close, cx)
                })),
            )
        })
        .into_any_element()
    }

    /// The one main action: mark ready, merge, or merge automatically.
    pub(super) fn primary(
        &self,
        detail: &Detail,
        snapshot: &ChangeRequestSnapshot,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if snapshot.state != ChangeRequestState::Open {
            return None;
        }
        let p = cx.theme().palette;
        let action =
            |id: &'static str, label: AnyElement, variant: ButtonVariant, busy: bool, cx: &App| {
                atoms::button(id, label, variant, ButtonSize::Sm, None, busy, None, cx)
                    .flex_none()
                    .h(px(32.0))
                    .px(px(14.0))
                    .text_size(px(13.0))
                    .line_height(px(20.0))
            };
        if snapshot.draft {
            let busy = detail.busy.contains(&Action::State);
            return Some(
                action(
                    "review-ready",
                    copy.t("change.markReady").into_any_element(),
                    ButtonVariant::Outline,
                    busy,
                    cx,
                )
                .when(!busy, |button| {
                    button.on_click(cx.listener(|page, _, _, cx| page.mark_ready(cx)))
                })
                .into_any_element(),
            );
        }
        let busy = detail.busy.contains(&Action::Primary);
        let auto = snapshot.auto_merge.as_ref();
        let offers = !snapshot.merge_methods.is_empty();
        let (kind, key) = if snapshot.merge_ready && offers {
            (Primary::Merge, "change.merge")
        } else if let Some(auto) = auto.filter(|auto| auto.enabled) {
            (Primary::On(auto.clone()), "change.autoMergeOn")
        } else if auto.is_some_and(|auto| auto.can_enable) && offers {
            (Primary::Auto, "change.autoMerge")
        } else {
            let separator = copy.t("issues.separator");
            let reason = blockers(snapshot)
                .into_iter()
                .map(|key| copy.t(key).to_string())
                .collect::<Vec<_>>()
                .join(&separator);
            return Some(
                action(
                    "review-blocked",
                    copy.t("change.merge").into_any_element(),
                    ButtonVariant::Primary,
                    false,
                    cx,
                )
                .relative()
                .opacity(0.4)
                .cursor_not_allowed()
                .child(hint("review-blocked-tip", reason, Side::Bottom).align_end())
                .into_any_element(),
            );
        };
        let open = self.menu == Some(Menu::Primary);
        let variant = if matches!(kind, Primary::Merge) {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Outline
        };
        let ink: Hsla = if matches!(kind, Primary::Merge) {
            p.alias_label_primary_foreground.into()
        } else {
            p.alias_label_primary.into()
        };
        let label = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .when(!matches!(kind, Primary::Merge), |label| {
                label.child(icon("clock-outline").size(14.0).color(ink))
            })
            .child(copy.t(key))
            .child(
                icon("triangle-right-fill")
                    .size(10.0)
                    .color(ink)
                    .rotate(if open { 270.0 } else { 90.0 }),
            );
        let menu = open.then(|| {
            let content = match &kind {
                Primary::On(auto) => self.auto_merge_menu(snapshot, auto, copy, cx),
                kind => self.merge_menu(detail, snapshot, matches!(kind, Primary::Auto), copy, cx),
            };
            below(Menu::Primary, px(32.0), true, content, cx)
        });
        Some(
            div()
                .relative()
                .flex_none()
                .child(
                    action(
                        "review-primary-action",
                        label.into_any_element(),
                        variant,
                        busy,
                        cx,
                    )
                    .when(!busy, |button| {
                        button.on_click(cx.listener(|page, event, window, cx| {
                            page.toggle_menu(Menu::Primary, event, window, cx);
                        }))
                    }),
                )
                .children(menu)
                .into_any_element(),
        )
    }

    fn merge_menu(
        &self,
        detail: &Detail,
        snapshot: &ChangeRequestSnapshot,
        auto: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let base = snapshot.base_branch.as_str();
        let name = number_name(detail, copy);
        let chosen = detail
            .merge
            .filter(|method| snapshot.merge_methods.contains(method))
            .unwrap_or(snapshot.merge_methods[0]);
        let title = if auto {
            "change.autoMergeTitle"
        } else {
            "change.mergeTitle"
        };
        let mut rows = menu::surface(cx).min_w(px(240.0)).child(menu::label(
            copy.t_with(title, &[("name", &name), ("base", base)]),
            cx,
        ));
        for &method in &snapshot.merge_methods {
            let (label, note) = method_keys(method);
            rows = rows.child(
                noted_choice(
                    label,
                    copy.t(label),
                    copy.t_with(note, &[("base", base)]),
                    method == chosen,
                    cx,
                )
                .on_click(cx.listener(move |page, _, _, cx| {
                    if let Some(detail) = &mut page.detail {
                        detail.merge = Some(method);
                    }
                    cx.notify();
                })),
            );
        }
        // The confirmation counts for the head the reader saw.
        let stale = detail.confirmed.as_deref() != Some(snapshot.head_sha.as_str());
        let confirm = if stale {
            "change.mergeChanged"
        } else if auto {
            "change.autoMergeConfirm"
        } else {
            "change.mergeConfirm"
        };
        rows.child(menu::separator(cx))
            .child(
                confirm_row("review-merge-confirm", copy.t(confirm), stale, cx).when(
                    !stale,
                    |row| {
                        row.on_click(
                            cx.listener(move |page, _, _, cx| page.merge(chosen, auto, cx)),
                        )
                    },
                ),
            )
            .into_any_element()
    }

    fn auto_merge_menu(
        &self,
        snapshot: &ChangeRequestSnapshot,
        auto: &ChangeRequestAutoMerge,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let method = auto.method.map(|method| {
            let method = copy.t(method_keys(method).0);
            copy.t_with("change.autoMergeMethod", &[("method", &method)])
        });
        let by = auto
            .enabled_by
            .as_deref()
            .map(|login| copy.t_with("change.autoMergeBy", &[("login", login)]));
        let facts: Vec<String> = method
            .into_iter()
            .chain(by)
            .map(|fact| fact.to_string())
            .collect();
        menu::surface(cx)
            .child(menu::label(
                copy.t_with(
                    "change.autoMergeOnTitle",
                    &[("base", &snapshot.base_branch)],
                ),
                cx,
            ))
            .when(!facts.is_empty(), |rows| {
                rows.child(menu::label(facts.join(" · ").into(), cx))
            })
            .when(auto.can_disable, |rows| {
                rows.child(menu::separator(cx)).child(
                    confirm_row(
                        "review-auto-cancel",
                        copy.t("change.autoMergeCancel"),
                        false,
                        cx,
                    )
                    .on_click(cx.listener(|page, _, _, cx| page.cancel_auto_merge(cx))),
                )
            })
            .into_any_element()
    }

    /// Open on the host, copy the link, read again: three buttons, or one menu
    /// where the header is narrow.
    fn link_actions(
        &self,
        detail: &Detail,
        width: f32,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let ink: Hsla = p.alias_label_secondary.into();
        let url = detail
            .snapshot()
            .map_or_else(|| detail.url.clone(), |snapshot| snapshot.url.clone());
        let forge = detail
            .frame
            .as_ref()
            .and_then(|frame| frame.forge.as_ref())
            .map(|forge| forge.forge.as_str());
        let label = open_on(copy, detail.forge_label());
        let reading = detail.busy.contains(&Action::Refresh);
        if width - 2.0 * SIDE <= LINKS_FOLD {
            let open = self.menu == Some(Menu::More);
            let menu = open.then(|| {
                let size = 14.0;
                let content = menu::surface(cx)
                    .child(
                        glyph_row("review-more-open", forge_mark(forge, ink), label, cx).on_click(
                            cx.listener(move |page, _, _, cx| {
                                page.close_menu(cx);
                                crate::platform::open_url(&url);
                            }),
                        ),
                    )
                    .child(
                        glyph_row(
                            "review-more-copy",
                            icon("copy-outline")
                                .size(size)
                                .color(ink)
                                .into_any_element(),
                            copy.t("change.copy"),
                            cx,
                        )
                        .on_click(cx.listener(|page, _, _, cx| {
                            page.close_menu(cx);
                            page.copy_link(cx);
                        })),
                    )
                    .child(
                        glyph_row(
                            "review-more-refresh",
                            icon("refresh-outline")
                                .size(size)
                                .color(ink)
                                .into_any_element(),
                            copy.t("reviewPage.refresh"),
                            cx,
                        )
                        .on_click(cx.listener(|page, _, _, cx| {
                            page.close_menu(cx);
                            page.refresh_detail(cx);
                        })),
                    );
                below(Menu::More, px(28.0), true, content, cx)
            });
            return div()
                .relative()
                .flex_none()
                .child(
                    icon_button("review-more", cx)
                        .when(open, |button| button.bg(p.alias_interactive_bg_hover))
                        .child(icon("ellipsis-outline").size(16.0).color(ink))
                        .when(!open, |button| {
                            button.child(
                                hint("review-more-tip", copy.t("reviewPage.more"), Side::Bottom)
                                    .align_end(),
                            )
                        })
                        .on_click(cx.listener(|page, event, window, cx| {
                            page.toggle_menu(Menu::More, event, window, cx);
                        })),
                )
                .children(menu)
                .into_any_element();
        }
        use crate::app::clip;
        let copy_key = format!("review-copy:{:?}:{}", cx.entity().entity_id(), detail.url);
        let copied = clip::copied(&copy_key);
        let copy_mark = clip::mark(&copy_key, 16.0, if copied { p.alias_state_success_primary.into() } else { ink });
        let copy_url = detail.url.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .child(
                icon_button("review-open-host", cx)
                    .child(forge_mark(forge, ink))
                    .child(hint("review-open-host-tip", label, Side::Bottom))
                    .on_click(move |_, _, _| crate::platform::open_url(&url)),
            )
            .child(
                icon_button("review-copy", cx)
                    .child(copy_mark)
                    .child(
                        hint(
                            "review-copy-tip",
                            copy.t(if copied {
                                "reviewPage.copied"
                            } else {
                                "reviewPage.copyLink"
                            }),
                            Side::Bottom,
                        )
                        .live(),
                    )
                    .on_click(move |_, window, cx| clip::copy(&copy_key, copy_url.clone(), window, cx)),
            )
            .child(
                icon_button("review-detail-refresh", cx)
                    .child(refresh_mark(&format!("review-detail-refresh:{}", cx.entity_id()), reading, cx))
                    .child(
                        hint(
                            "review-detail-refresh-tip",
                            copy.t("reviewPage.refresh"),
                            Side::Bottom,
                        )
                        .align_end(),
                    )
                    .on_click(cx.listener(|page, _, _, cx| {
                        crate::app::live_mark::press(&format!("review-detail-refresh:{}", cx.entity_id()));
                        page.refresh_detail(cx);
                    })),
            )
            .into_any_element()
    }
}

/// What the main action of an open change request does.
enum Primary {
    Merge,
    Auto,
    On(ChangeRequestAutoMerge),
}

/// `#12`, as menus name the change request.
fn number_name(detail: &Detail, copy: ForgeCopy) -> String {
    let number = detail.frame.as_ref().map_or(0, |frame| frame.r#ref.number);
    copy.t_with("change.number", &[("number", &number.to_string())])
        .to_string()
}

/// Fold the one-column header once the summary scrolled down, and unfold it at
/// the top. A fold by the button stays until the content scrolls on.
fn fold_by_scroll(detail: &mut Detail, tab: Tab) {
    if tab != Tab::Summary {
        return;
    }
    let top = -f32::from(detail.scroll.offset().y);
    let room = f32::from(detail.scroll.max_offset().height);
    if detail.folded {
        if top <= 0.0 && (!detail.fold_kept || detail.fold_from > 0.0) {
            detail.folded = false;
            detail.fold_from = 0.0;
        }
        if top > 0.0 {
            detail.fold_kept = false;
        }
        return;
    }
    detail.fold_from = detail.fold_from.min(top);
    // The fold makes the view taller; content that could not stay here then
    // would unfold the header again.
    if top > detail.fold_from + FOLD_AFTER && room - 80.0 >= top {
        detail.folded = true;
        detail.fold_kept = false;
    }
}

/// Width of the status column beside the summary.
fn status_width(width: f32) -> f32 {
    ((width - 2.0 * SIDE - 24.0) / 3.0).clamp(280.0, 340.0)
}

fn repository_link(detail: &Detail, snapshot: &ChangeRequestSnapshot) -> AnyElement {
    let Some(frame) = &detail.frame else {
        return div().into_any_element();
    };
    let repository = &frame.r#ref.repository;
    let url = snapshot.url.clone();
    div()
        .id("review-repository")
        .flex()
        .flex_shrink()
        .min_w(px(72.0))
        .gap(px(4.0))
        .text_size(px(12.0))
        .cursor_pointer()
        .hover(|style| style.underline())
        .on_click(move |_, _, _| crate::platform::open_url(&url))
        .child(truncated(format!(
            "{}/{}",
            repository.owner, repository.name
        )))
        .child(div().flex_none().child(format!("#{}", frame.r#ref.number)))
        .into_any_element()
}

/// The labels that fit in the rest of the row, and how many more there are.
fn labels(
    detail: &Detail,
    copy: ForgeCopy,
    window: &mut Window,
    cx: &mut Context<ReviewPage>,
) -> AnyElement {
    let slot = div()
        .relative()
        .flex()
        .flex_1()
        .min_w_0()
        .gap(px(LABEL_GAP))
        .overflow_hidden();
    let (room, page) = (detail.label_room.clone(), cx.weak_entity());
    let slot = slot.child(
        canvas(
            move |bounds, window, _| {
                let width = f32::from(bounds.size.width);
                if (room.replace(width) - width).abs() > 0.5 {
                    window.on_next_frame(move |_, cx| {
                        let _ = page.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0(),
    );
    let Some(description) = detail
        .description
        .value
        .as_ref()
        .filter(|one| !one.labels.is_empty())
    else {
        return slot.into_any_element();
    };
    let p = cx.theme().palette;
    let measure = |text: &str| {
        let run = gpui::TextRun {
            len: text.len(),
            font: gpui::font(cx.theme().typography.text_family.clone()),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = SharedString::from(text.replace('\n', " "));
        f32::from(
            window
                .text_system()
                .shape_line(text, px(12.0), &[run], None)
                .width,
        ) + 17.0
            + LABEL_GAP
    };
    let all = &description.labels;
    let widths: Vec<f32> = all.iter().map(|label| measure(&label.name)).collect();
    let shown = fitting(&widths, detail.label_room.get() + LABEL_GAP, measure("+99"));
    let hidden = all.len() - shown;
    let names = all
        .iter()
        .map(|label| label.name.as_str())
        .collect::<Vec<_>>()
        .join(&copy.t("reviewPage.labelSeparator"));
    let pill = || {
        div()
            .flex_none()
            .px(px(8.0))
            .border(hairline())
            .border_color(p.alias_border_l2)
            .rounded_full()
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_secondary)
            .whitespace_nowrap()
    };
    let label = |label: &ChangeRequestLabel| {
        pill()
            .when_some(label_colors(label.color.as_deref()), |pill, (fill, ink)| {
                pill.bg(fill)
                    .text_color(ink)
                    .border_color(gpui::transparent_black())
            })
            .child(label.name.clone())
    };
    let key = if description.labels_truncated {
        "reviewPage.labelsMoreTruncated"
    } else {
        "reviewPage.labelsMore"
    };
    slot.children(all.iter().take(shown).map(label))
        .when(hidden > 0 || description.labels_truncated, |slot| {
            slot.child(
                pill()
                    .id("review-labels-more")
                    .relative()
                    .child(copy.t_with(key, &[("count", &hidden.to_string())]))
                    .child(hint("review-labels-tip", names, Side::Bottom).max_width(360.0)),
            )
        })
        .into_any_element()
}

/// A failure beside content that stays.
pub(super) fn notice(text: SharedString, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(10.0))
        .py(px(8.0))
        .rounded(px(radius::SM))
        .bg(p.alias_card_fill)
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(p.alias_label_secondary)
        .child(div().flex_1().min_w_0().child(text))
}

fn description_skeleton(cx: &App) -> AnyElement {
    let line = |width: f32| bar(relative(width), 10.0, cx).my(px(6.0));
    div()
        .children([0.96, 1.0, 0.88, 0.54].map(line))
        .child(div().h(px(10.0)))
        .children([0.92, 0.70, 0.38].map(line))
        .into_any_element()
}

fn status_skeleton(width: f32, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let blocks: [(bool, &[f32]); 4] = [
        (false, &[0.58]),
        (true, &[0.46, 0.62, 0.40]),
        (true, &[0.34, 0.30]),
        (false, &[0.28]),
    ];
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(width))
        .gap(px(12.0))
        .children(blocks.map(|(headed, rows)| {
            div()
                .p(px(4.0))
                .border(hairline())
                .border_color(p.alias_border_l3)
                .rounded(px(radius::MD))
                .when(headed, |block| {
                    block.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .h(px(30.0))
                            .px(px(8.0))
                            .child(bar(px(56.0).into(), 10.0, cx))
                            .child(bar(px(112.0).into(), 10.0, cx)),
                    )
                })
                .children(rows.iter().map(|row| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .h(px(30.0))
                        .px(px(8.0))
                        .child(bar(px(20.0).into(), 20.0, cx).rounded(px(10.0)))
                        .child(div().flex_1().child(bar(relative(*row), 10.0, cx)))
                }))
        }))
        .into_any_element()
}

/// The measured width left for labels.
pub(super) type LabelRoom = Rc<Cell<f32>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_leave_room_for_the_count_of_the_hidden_ones() {
        assert_eq!(fitting(&[40.0, 40.0], 80.0, 20.0), 2);
        assert_eq!(fitting(&[40.0, 40.0, 40.0], 100.0, 20.0), 2);
        assert_eq!(fitting(&[40.0, 40.0, 40.0], 99.0, 20.0), 1);
        assert_eq!(fitting(&[40.0], 10.0, 20.0), 0);
    }

    #[test]
    fn label_text_reads_on_the_color_of_the_host() {
        let ink = |color| label_colors(Some(color)).unwrap().1;
        assert_eq!(ink("ffffff"), gpui::rgb(0x1f_23_28).into());
        assert_eq!(ink("000000"), gpui::rgb(0xff_ff_ff).into());
        assert!(label_colors(Some("red")).is_none());
        assert!(label_colors(None).is_none());
    }
}
