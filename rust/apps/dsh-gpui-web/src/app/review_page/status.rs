//! The status column of the open change request: what stands in the way of the
//! merge, its checks, its reviewers, and what it links to.

use dsh_client_ui_primitives::units::u131b::controls::ongoing_spinner;
use dsh_client_ui_primitives::units::u146c::atoms::{self, ButtonSize, ButtonVariant};
use dsh_experimental_client_ui_forge::units::u044::types::{
    BranchUpdateMethod, ChangeRequestCheck, ChangeRequestSnapshot, ChangeRequestState, CheckState,
    ChecksRollup, Mergeability, ReviewDecision, ReviewerKind,
};
use dsh_experimental_client_ui_forge::units::u048b::{card, card_ui, overview};
use dsh_experimental_client_ui_forge::units::u050c::glyphs::{change_request_glyph, check_glyph};
use dsh_experimental_client_ui_forge::units::u050c::status::{ChangeRequestTone, check_counts};
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::menu_style::MenuStyle;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{AnyElement, App, Context, FontWeight, Rgba, SharedString, Window, div, prelude::*, px};

use super::{Action, Detail, Menu, ReviewPage, below, now};
use crate::app::forge_panel::ForgeCopy;
use crate::app::menu;
use crate::app::message_images::Picture;

/// Checks and reviewers listed before the rest is asked for.
const LISTED: usize = 5;

/// The overall outcome an open change request shows on the status button.
pub(super) fn overall(snapshot: &ChangeRequestSnapshot) -> CheckState {
    if snapshot.checks_rollup == ChecksRollup::Failure
        || snapshot.review_decision == ReviewDecision::ChangesRequested
        || snapshot.mergeability == Mergeability::Conflicting
    {
        return CheckState::Failure;
    }
    let awaited = snapshot.review_decision == ReviewDecision::ReviewRequired
        || (snapshot.review_decision == ReviewDecision::None
            && snapshot.reviewers.iter().any(|reviewer| reviewer.requested));
    if snapshot.checks_rollup == ChecksRollup::Pending || awaited {
        CheckState::Pending
    } else {
        CheckState::Success
    }
}

/// Why the code host would not merge now.
pub(super) fn blockers(snapshot: &ChangeRequestSnapshot) -> Vec<&'static str> {
    let found: Vec<_> = [
        (
            snapshot.mergeability == Mergeability::Conflicting,
            "change.blocked.conflict",
        ),
        (
            snapshot.review_decision == ReviewDecision::ChangesRequested,
            "change.blocked.changesRequested",
        ),
        (
            snapshot.review_decision == ReviewDecision::ReviewRequired,
            "change.blocked.reviewRequired",
        ),
        (
            snapshot.checks_rollup == ChecksRollup::Failure,
            "change.blocked.checksFailed",
        ),
        (
            snapshot.checks_rollup == ChecksRollup::Pending,
            "change.blocked.checksPending",
        ),
    ]
    .into_iter()
    .filter_map(|(applies, key)| applies.then_some(key))
    .collect();
    if found.is_empty() {
        vec!["change.blocked.other"]
    } else {
        found
    }
}

/// The review outcome in words, naming who is asked while nobody decided.
fn review_words(snapshot: &ChangeRequestSnapshot, copy: ForgeCopy) -> SharedString {
    let mut asked = snapshot
        .reviewers
        .iter()
        .filter(|reviewer| reviewer.requested);
    match asked
        .next()
        .filter(|_| snapshot.review_decision == ReviewDecision::None)
    {
        None => copy.t(card::review_key(snapshot.review_decision)),
        Some(first) => match asked.count() {
            0 => copy.t_with("change.review.waiting", &[("login", &first.login)]),
            more => copy.t_with(
                "change.review.waitingMore",
                &[("login", &first.login), ("count", &more.to_string())],
            ),
        },
    }
}

/// The picture of an account, or the first letter of its name.
pub(in crate::app) fn avatar(url: Option<&str>, login: &str, size: f32, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    if let Some(picture) = url.and_then(Picture::remote)
        && let Ok(Some(loaded)) = picture.loaded(None, cx)
    {
        return gpui::img(loaded.square().clone())
            .flex_none()
            .size(px(size))
            .rounded_full()
            .into_any_element();
    }
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded_full()
        .bg(p.alias_interactive_bg_active)
        .text_size(px(10.0))
        .line_height(px(10.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.alias_label_secondary)
        .child(overview::avatar_initial(login))
        .into_any_element()
}

fn tone_color(tone: Option<&str>, plain: Rgba, cx: &App) -> Rgba {
    let p = cx.theme().palette;
    match tone {
        Some("error") => p.alias_state_error_primary,
        Some("success") => p.alias_state_success_primary,
        _ => plain,
    }
}

/// One 30px line with its icon in the column of the avatars.
fn line(id: impl Into<SharedString>, mark: AnyElement) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .min_h(px(30.0))
        .px(px(8.0))
        .rounded(px(radius::SM))
        .child(
            div()
                .flex()
                .flex_none()
                .justify_center()
                .w(px(20.0))
                .child(mark),
        )
}

fn pressable(line: gpui::Stateful<gpui::Div>, cx: &App) -> gpui::Stateful<gpui::Div> {
    let hover = cx.theme().palette.alias_interactive_bg_hover;
    line.cursor_pointer().hover(move |style| style.bg(hover))
}

fn card(error: bool, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    let fill: gpui::Hsla = p.alias_state_error_primary.into();
    div()
        .flex()
        .flex_col()
        .p(px(4.0))
        .rounded(px(radius::MD))
        .border(hairline())
        .border_color(if error {
            gpui::transparent_black()
        } else {
            p.alias_border_l3.into()
        })
        .when(error, |card| card.bg(fill.opacity(0.08)))
}

/// A block with a heading and a summary at the heading's end.
fn block(title: SharedString, summary: Option<(SharedString, Rgba)>, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_col()
        .rounded(px(radius::MD))
        .border(hairline())
        .border_color(p.alias_border_l3)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .min_h(px(34.0))
                .px(px(12.0))
                .text_size(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .text_color(p.alias_label_secondary)
                        .child(title),
                )
                .children(summary.map(|(text, color)| truncated(text).text_color(color))),
        )
}

impl ReviewPage {
    pub(super) fn render_status(
        &self,
        detail: &Detail,
        snapshot: &ChangeRequestSnapshot,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = cx.theme().palette;
        let locale = copy.locale.code();
        let column = div().flex().flex_col().gap(px(12.0)).w_full().min_w_0();
        let threads = (self.card.is_none() && (snapshot.unresolved_threads > 0 || snapshot.threads_truncated)).then(|| {
            let count = format!(
                "{}{}",
                snapshot.unresolved_threads,
                if snapshot.threads_truncated { "+" } else { "" }
            );
            pressable(
                line(
                    "review-threads",
                    card_ui::thread_glyph(16.0, cx).into_any_element(),
                ),
                cx,
            )
            .on_click(cx.listener(|page, _, _, cx| page.set_tab(super::Tab::Changes, cx)))
            .child(
                div()
                    .flex_1()
                    .text_color(p.alias_label_secondary)
                    .child(copy.t_with("change.threads", &[("count", &count)])),
            )
            .child(
                icon("chevron-right-outline")
                    .size(12.0)
                    .color(p.alias_label_tertiary),
            )
        });
        if snapshot.state != ChangeRequestState::Open {
            let tone = if snapshot.state == ChangeRequestState::Merged {
                ChangeRequestTone::Merged
            } else {
                ChangeRequestTone::Closed
            };
            return column
                .child(
                    card(false, cx)
                        .child(
                            line(
                                "review-finished",
                                change_request_glyph(tone, false, None, 16.0, cx)
                                    .into_any_element(),
                            )
                            .child(
                                div()
                                    .text_color(p.alias_label_secondary)
                                    .child(card::finished(snapshot, now(), locale)),
                            ),
                        )
                        .children(threads),
                )
                .when(self.card.is_none() && !snapshot.reviewers.is_empty(), |column| {
                    column.child(self.reviewers(detail, snapshot, copy, window, cx))
                });
        }
        let issues = self.issues(snapshot, copy, cx);
        column
            .child(
                card(snapshot.mergeability == Mergeability::Conflicting, cx)
                    .child(self.merge_row(detail, snapshot, copy, cx)),
            )
            .child(self.checks(detail, snapshot, copy, cx))
            .child(self.reviewers(detail, snapshot, copy, window, cx))
            .when(threads.is_some() || issues.is_some(), |column| {
                column.child(card(false, cx).children(threads).children(issues))
            })
    }

    /// Conflicts with the base, and the menu that brings the branch up to it.
    fn merge_row(
        &self,
        detail: &Detail,
        snapshot: &ChangeRequestSnapshot,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let locale = copy.locale.code();
        let behind = !snapshot.branch_updates.is_empty();
        let text =
            overview::merge_row_text(&card::merge_state_text(snapshot, locale), snapshot, locale);
        let tone = (snapshot.mergeability == Mergeability::Conflicting).then_some("error");
        let glyph = change_request_glyph(ChangeRequestTone::Merged, false, None, 16.0, cx);
        let row = line("review-merge-state", glyph.into_any_element()).child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(tone_color(tone, p.alias_label_secondary, cx))
                .child(text),
        );
        if !behind {
            return row.into_any_element();
        }
        let busy = detail.busy.contains(&Action::Branch);
        let open = self.menu == Some(Menu::Branch);
        let menu = open.then(|| {
            let content = self.branch_menu(detail, snapshot, copy, cx);
            below(Menu::Branch, px(30.0), true, content, cx)
        });
        div()
            .relative()
            .child(
                pressable(row, cx)
                    .when(busy, |row| row.opacity(0.5))
                    .when(!busy, |row| {
                        row.on_click(cx.listener(|page, event, window, cx| {
                            page.toggle_menu(Menu::Branch, event, window, cx);
                        }))
                    })
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(12.0))
                            .text_color(p.alias_link)
                            .child(copy.t("branch.update")),
                    )
                    .child(
                        icon("chevron-right-outline")
                            .size(12.0)
                            .color(p.alias_label_tertiary),
                    ),
            )
            .children(menu)
            .into_any_element()
    }

    fn branch_menu(
        &self,
        detail: &Detail,
        snapshot: &ChangeRequestSnapshot,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (head, base) = (snapshot.head_branch.as_str(), snapshot.base_branch.as_str());
        let chosen = detail
            .branch
            .filter(|method| snapshot.branch_updates.contains(method))
            .unwrap_or(snapshot.branch_updates[0]);
        let mut rows = menu::surface(cx).child(menu::label(
            copy.t_with("branch.updateTitle", &[("head", head), ("base", base)]),
            cx,
        ));
        for &method in &snapshot.branch_updates {
            let (id, label, note) = match method {
                BranchUpdateMethod::Merge => {
                    ("branch-merge", "branch.method.merge", "branch.note.merge")
                }
                BranchUpdateMethod::Rebase => (
                    "branch-rebase",
                    "branch.method.rebase",
                    "branch.note.rebase",
                ),
            };
            rows = rows.child(
                noted_choice(
                    id,
                    copy.t(label),
                    copy.t_with(note, &[("base", base)]),
                    method == chosen,
                    cx,
                )
                .on_click(cx.listener(move |page, _, _, cx| {
                    if let Some(detail) = &mut page.detail {
                        detail.branch = Some(method);
                    }
                    cx.notify();
                })),
            );
        }
        let stale = detail.confirmed.as_deref() != Some(snapshot.head_sha.as_str());
        rows.child(menu::separator(cx))
            .child(
                confirm_row(
                    "branch-confirm",
                    copy.t(if stale {
                        "branch.changed"
                    } else {
                        "branch.confirm"
                    }),
                    stale,
                    cx,
                )
                .when(!stale, |row| {
                    row.on_click(cx.listener(move |page, _, _, cx| page.update_branch(chosen, cx)))
                }),
            )
            .into_any_element()
    }

    fn check_line(
        &self,
        check: &ChangeRequestCheck,
        at: usize,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let row = line(
            format!("review-check-{at}"),
            check_glyph(check.state, 14.0, cx).into_any_element(),
        )
        .child(truncated(check.name.clone()).flex_1())
        .child(
            div()
                .flex_none()
                .text_size(px(12.0))
                .text_color(p.alias_label_tertiary)
                .child(overview::check_time(check, copy.locale.code())),
        );
        match check.url.clone() {
            Some(url) => pressable(row, cx)
                .on_click(move |_, _, _| crate::platform::open_url(&url))
                .into_any_element(),
            None => row.into_any_element(),
        }
    }

    fn checks(
        &self,
        detail: &Detail,
        snapshot: &ChangeRequestSnapshot,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let shown = detail.displayed(snapshot);
        let none = shown.checks.is_empty() && !shown.checks_truncated;
        let failed = !shown.checks_truncated && check_counts(&shown.checks).failed > 0;
        let summary: SharedString = if none {
            copy.t("change.ci.none")
        } else {
            overview::checks_value(shown, copy.locale.code()).into()
        };
        let color = if failed {
            p.alias_state_error_primary
        } else {
            p.alias_label_primary
        };
        let section = block(copy.t("change.row.checks"), Some((summary, color)), cx);
        if none {
            return section.into_any_element();
        }
        let attention = overview::check_groups(&shown.checks, true);
        let mut list = div().flex().flex_col().px(px(4.0)).pb(px(4.0));
        let mut listed = 0;
        if detail.all_checks {
            let quiet = overview::check_groups(&shown.checks, false);
            for group in attention.iter().chain(&quiet) {
                list = list.child(
                    div()
                        .px(px(8.0))
                        .pt(px(6.0))
                        .pb(px(2.0))
                        .text_size(px(11.0))
                        .line_height(px(15.0))
                        .text_color(p.alias_label_tertiary)
                        .child(format!(
                            "{} · {}",
                            copy.t(group.group.label_key()),
                            group.checks.len()
                        )),
                );
                for check in &group.checks {
                    list = list.child(self.check_line(check, listed, copy, cx));
                    listed += 1;
                }
            }
        } else {
            for check in attention
                .iter()
                .flat_map(|group| &group.checks)
                .take(LISTED)
            {
                list = list.child(self.check_line(check, listed, copy, cx));
                listed += 1;
            }
        }
        // A cut list is completed in the background.
        if snapshot.checks_truncated && shown.checks_truncated {
            list =
                list.child(match &detail.checks.failure {
                    Some(message) => div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(8.0))
                        .py(px(6.0))
                        .text_size(px(12.0))
                        .text_color(p.alias_label_secondary)
                        .child(div().flex_1().min_w_0().child(
                            copy.t_with("change.checks.loadFailed", &[("message", message)]),
                        ))
                        .child(
                            atoms::button(
                                "review-checks-retry",
                                copy.t("retry"),
                                ButtonVariant::Outline,
                                ButtonSize::Sm,
                                None,
                                false,
                                None,
                                cx,
                            )
                            .on_click(cx.listener(|page, _, _, cx| {
                                page.reread(|detail| detail.checks.key = None, cx);
                            })),
                        ),
                    None => waiting("review-checks-loading", copy.t("change.checks.loading"), cx),
                });
        }
        if detail.all_checks || shown.checks.len() > listed {
            list = list.child(
                fold(
                    "review-all-checks",
                    detail.all_checks,
                    shown.checks.len(),
                    copy,
                    cx,
                )
                .on_click(cx.listener(|page, _, _, cx| {
                    if let Some(detail) = &mut page.detail {
                        detail.all_checks = !detail.all_checks;
                    }
                    cx.notify();
                })),
            );
        }
        if overview::rerun_of(shown, true) {
            let busy = detail.busy.contains(&Action::Rerun);
            list = list.child(
                pressable(
                    line(
                        "review-rerun",
                        icon("refresh-outline")
                            .size(14.0)
                            .color(p.alias_link)
                            .into_any_element(),
                    ),
                    cx,
                )
                .text_size(px(12.0))
                .text_color(p.alias_link)
                .when(busy, |line| line.opacity(0.5))
                .on_click(cx.listener(|page, _, _, cx| page.rerun_checks(cx)))
                .child(copy.t("checks.rerunFailed")),
            );
        }
        section.child(list).into_any_element()
    }

    fn reviewers(
        &self,
        detail: &Detail,
        snapshot: &ChangeRequestSnapshot,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let locale = copy.locale.code();
        let ongoing = snapshot.state == ChangeRequestState::Open;
        let (_, tone) = card::review_outcome(snapshot, locale);
        let outcome = ongoing.then(|| {
            (
                review_words(snapshot, copy),
                tone_color(tone, p.alias_label_primary, cx),
            )
        });
        let section = block(copy.t("change.row.review"), outcome, cx);
        let asks = ongoing && snapshot.can_request_reviews;
        if snapshot.reviewers.is_empty() && !snapshot.reviewers_truncated && !asks {
            return section.into_any_element();
        }
        let total = snapshot.reviewers.len();
        let listed = if detail.all_reviewers { total } else { LISTED };
        let mut list = div().flex().flex_col().px(px(4.0)).pb(px(4.0));
        for reviewer in snapshot.reviewers.iter().take(listed) {
            let facts = overview::reviewer_line(reviewer, &snapshot.head_sha, locale);
            let outcome = if facts.pending {
                Some((copy.t("reviewers.pending"), p.alias_state_warn_label))
            } else {
                facts.outcome.map(|(text, tone)| {
                    (text.into(), tone_color(tone, p.alias_label_secondary, cx))
                })
            };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .min_h(px(32.0))
                    .px(px(8.0))
                    .text_size(px(12.0))
                    .child(avatar(
                        reviewer.avatar_url.as_deref(),
                        &reviewer.login,
                        20.0,
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(6.0))
                            .child(truncated(facts.login))
                            .children(facts.kind.map(|kind| {
                                div()
                                    .flex_none()
                                    .text_size(px(11.0))
                                    .text_color(p.alias_label_tertiary)
                                    .child(kind)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_baseline()
                            .gap(px(4.0))
                            .children(
                                outcome.map(|(text, color)| div().text_color(color).child(text)),
                            )
                            .when(facts.older, |outcome| {
                                outcome.child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(p.alias_label_tertiary)
                                        .child(format!("· {}", copy.t("reviewers.older"))),
                                )
                            }),
                    ),
            );
        }
        if total > LISTED {
            list = list.child(
                fold(
                    "review-all-reviewers",
                    detail.all_reviewers,
                    total,
                    copy,
                    cx,
                )
                .on_click(cx.listener(|page, _, _, cx| {
                    if let Some(detail) = &mut page.detail {
                        detail.all_reviewers = !detail.all_reviewers;
                    }
                    cx.notify();
                })),
            );
        }
        if snapshot.reviewers_truncated {
            let url = snapshot.url.clone();
            list = list.child(
                div()
                    .id("review-more-reviewers")
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(radius::SM))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_tertiary)
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(move |_, _, _| crate::platform::open_url(&url))
                    .child(copy.t("reviewers.truncated")),
            );
        }
        if asks {
            let busy = detail.busy.contains(&Action::Reviewers);
            let menu = (self.menu == Some(Menu::Reviewers)).then(|| {
                let content = self.reviewer_menu(detail, snapshot, copy, window, cx);
                below(Menu::Reviewers, px(30.0), false, content, cx)
            });
            list = list.child(
                div()
                    .relative()
                    .child(
                        pressable(
                            line(
                                "review-request",
                                icon("plus-outline")
                                    .size(14.0)
                                    .color(p.alias_link)
                                    .into_any_element(),
                            ),
                            cx,
                        )
                        .text_size(px(12.0))
                        .text_color(p.alias_link)
                        .when(busy, |line| line.opacity(0.5))
                        .when(!busy, |line| {
                            line.on_click(cx.listener(|page, event, window, cx| {
                                page.toggle_menu(Menu::Reviewers, event, window, cx);
                            }))
                        })
                        .child(copy.t("reviewPage.requestReview")),
                    )
                    .children(menu),
            );
        }
        section.child(list).into_any_element()
    }

    /// The people who can be asked: those who reviewed before, or a search.
    fn reviewer_menu(
        &self,
        detail: &Detail,
        snapshot: &ChangeRequestSnapshot,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let mut rows = menu::surface(cx).w(px(260.0));
        let Some(people) = &detail.people else {
            for reviewer in overview::reviewers_to_ask_again(&snapshot.reviewers) {
                let (kind, login) = (reviewer.kind, reviewer.login.clone());
                let mark = avatar(reviewer.avatar_url.as_deref(), &login, 16.0, cx);
                rows = rows.child(
                    person(
                        format!("review-again-{login}"),
                        mark,
                        div().child(copy.t_with("reviewers.rerequestAria", &[("login", &login)])),
                        cx,
                    )
                    .on_click(
                        cx.listener(move |page, _, _, cx| page.request_review(kind, &login, cx)),
                    ),
                );
            }
            return rows
                .child(
                    menu::row(
                        "review-ask-more",
                        "search-outline",
                        copy.t("reviewers.requestMore"),
                        Vec::new(),
                        Some(menu::Tone::Normal),
                        cx,
                    )
                    .on_click(cx.listener(|page, _, window, cx| page.search_people(window, cx))),
                )
                .into_any_element();
        };
        let body: Vec<AnyElement> = match (&people.list.value, &people.list.failure) {
            (_, Some(_)) => vec![
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_secondary)
                    .child(copy.t("reviewers.loadFailed"))
                    .child(
                        atoms::button(
                            "review-people-retry",
                            copy.t("retry"),
                            ButtonVariant::Outline,
                            ButtonSize::Sm,
                            None,
                            false,
                            None,
                            cx,
                        )
                        .on_click(cx.listener(|page, _, _, cx| {
                            if let Some(people) = page.people() {
                                people.list.key = None;
                            }
                            page.list_people(cx);
                        })),
                    )
                    .into_any_element(),
            ],
            (None, None) => vec![
                waiting("review-people-loading", copy.t("reviewers.loading"), cx)
                    .into_any_element(),
            ],
            (Some(found), None) if found.is_empty() => vec![
                div()
                    .px(px(8.0))
                    .py(px(6.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_secondary)
                    .child(copy.t("reviewers.empty"))
                    .into_any_element(),
            ],
            (Some(found), None) => found
                .iter()
                .map(|candidate| {
                    let login = candidate.login.clone();
                    let name = candidate.name.clone().filter(|name| *name != login);
                    let text = div()
                        .flex()
                        .items_baseline()
                        .gap(px(6.0))
                        .min_w_0()
                        .child(truncated(login.clone()))
                        .children(name.map(|name| {
                            truncated(name)
                                .text_size(px(11.0))
                                .text_color(p.alias_label_tertiary)
                        }))
                        .when(candidate.suggested, |text| {
                            text.child(
                                div()
                                    .flex_none()
                                    .px(px(5.0))
                                    .rounded(px(4.0))
                                    .bg(p.alias_interactive_bg_hover)
                                    .text_size(px(11.0))
                                    .line_height(px(17.0))
                                    .text_color(p.alias_label_secondary)
                                    .child(copy.t("reviewers.suggested")),
                            )
                        });
                    person(
                        format!("review-person-{login}"),
                        avatar(candidate.avatar_url.as_deref(), &login, 16.0, cx),
                        text,
                        cx,
                    )
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.request_review(ReviewerKind::User, &login, cx);
                    }))
                    .into_any_element()
                })
                .collect(),
        };
        let field = super::list::search_box(people.input.clone(), window, cx);
        rows.child(div().p(px(4.0)).pb(px(6.0)).child(field))
            .child(
                div()
                    .id("review-people")
                    .flex()
                    .flex_col()
                    .max_h(px(280.0))
                    .overflow_y_scroll()
                    .children(body),
            )
            .into_any_element()
    }

    fn issues(
        &self,
        snapshot: &ChangeRequestSnapshot,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if snapshot.closing_issues.is_empty() {
            return None;
        }
        let p = cx.theme().palette;
        let links = snapshot
            .closing_issues
            .iter()
            .enumerate()
            .map(|(at, issue)| {
                let url = issue.url.clone();
                div()
                    .flex()
                    .when(at > 0, |link| link.child(copy.t("issues.separator")))
                    .child(
                        div()
                            .id(SharedString::from(format!("review-issue-{at}")))
                            .relative()
                            .text_color(p.alias_link)
                            .cursor_pointer()
                            .hover(|style| style.underline())
                            .on_click(move |_, _, _| crate::platform::open_url(&url))
                            .child(overview::issue_label(issue, snapshot))
                            .child(
                                hint(
                                    format!("review-issue-{at}-tip"),
                                    issue.title.clone(),
                                    Side::Top,
                                )
                                .delay(500),
                            ),
                    )
            });
        Some(
            line(
                "review-issues",
                card_ui::issue_glyph(16.0, cx).into_any_element(),
            )
            .text_color(p.alias_label_secondary)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .flex_1()
                    .min_w_0()
                    .gap_x(px(4.0))
                    .child(copy.t("issues.label"))
                    .child(div().flex().flex_wrap().children(links))
                    .when(snapshot.closing_issues_truncated, |value| {
                        value.child(copy.t("issues.more"))
                    }),
            )
            .into_any_element(),
        )
    }
}

/// A spinner with the words of what is read.
fn waiting(id: &'static str, text: SharedString, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(8.0))
        .py(px(6.0))
        .text_size(px(12.0))
        .text_color(p.alias_label_secondary)
        .child(ongoing_spinner(
            12.0,
            p.alias_label_tertiary.into(),
            crate::platform::reduced_motion(),
            id,
        ))
        .child(text)
}

fn fold(
    id: &'static str,
    open: bool,
    total: usize,
    copy: ForgeCopy,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let glyph = if open {
        "chevron-up-outline"
    } else {
        "chevron-down-outline"
    };
    pressable(
        line(
            id,
            icon(glyph)
                .size(12.0)
                .color(p.alias_label_tertiary)
                .into_any_element(),
        ),
        cx,
    )
    .text_size(px(12.0))
    .text_color(p.alias_label_tertiary)
    .child(if open {
        copy.t("fold.less")
    } else {
        copy.t_with("reviewPage.showAll", &[("count", &total.to_string())])
    })
}

fn person(id: String, mark: AnyElement, text: gpui::Div, cx: &App) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(SharedString::from(id))
        .menu_row()
        .cursor_pointer()
        .text_color(p.alias_label_primary)
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .child(mark)
        .child(text.flex_1().min_w_0())
}

/// A row to choose with a line under its name that says what it does.
pub(super) fn noted_choice(
    id: &'static str,
    label: SharedString,
    note: SharedString,
    chosen: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .menu_row()
        .cursor_pointer()
        .text_color(p.alias_label_primary)
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(label)
                .child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(p.alias_label_tertiary)
                        .child(note),
                ),
        )
        .child(menu::mark(chosen, cx))
}

/// The last row of a menu whose choice is confirmed separately.
pub(super) fn confirm_row(
    id: &'static str,
    label: SharedString,
    disabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .menu_row()
        .text_color(p.alias_label_primary)
        .map(|row| {
            if disabled {
                row.opacity(0.4).cursor_not_allowed()
            } else {
                row.cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            }
        })
        .child(div().flex_1().min_w_0().child(label))
}
