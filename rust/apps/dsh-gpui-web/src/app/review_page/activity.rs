//! What happened to the open change request, and the field that adds a comment.

use dsh_client_ui_primitives::units::u146c::atoms::{self, ButtonSize, ButtonVariant};
use dsh_experimental_client_ui_forge::units::u044::types::{ForgeCommentAuthor, ReviewVerdict};
use dsh_experimental_client_ui_forge::units::u048a::format::format_ago;
use dsh_experimental_client_ui_forge::units::u050c::glyphs::change_request_glyph;
use dsh_experimental_client_ui_forge::units::u050c::status::ChangeRequestTone;
use dsh_ui_prelude::components::hairline;
use dsh_ui_prelude::hint::shortcut_keys;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{
    AnyElement, App, Context, Focusable, FontWeight, Hsla, SharedString, Window, div, prelude::*,
    px, relative,
};

use super::detail::{notice, open_on};
use super::list::fold_chevron;
use super::model::{self, ActivityItem, ActivityKind, ActivityLine, Tab};
use super::status::avatar;
use super::{Detail, ReviewPage, bar, now};
use crate::app::forge_panel::ForgeCopy;
use crate::app::md::Mentions;

/// Stands for the actor in a translated sentence, so the name can be set apart.
const ACTOR: &str = "\u{0}";
/// Height a long comment is cut to.
const CLAMP: f32 = 120.0;

/// Whether a comment starts cut short.
fn long(body: &str) -> bool {
    body.chars().count() > 400 || body.lines().count() > 6
}

/// How the actor is named.
fn name(actor: Option<&ForgeCommentAuthor>, copy: ForgeCopy) -> SharedString {
    actor.map_or_else(
        || copy.t("thread.deletedAuthor"),
        |actor| actor.login.clone().into(),
    )
}

/// One line before it is drawn.
struct Line {
    id: String,
    glyph: AnyElement,
    text: AnyElement,
    at: String,
    nested: bool,
    end: Option<AnyElement>,
}

impl ReviewPage {
    /// The activity, or nothing for a code host that tells none.
    pub(super) fn render_activity(
        &self,
        detail: &Detail,
        mentions: &Mentions,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let p = cx.theme().palette;
        if matches!(detail.activity.value, Some(None)) {
            return None;
        }
        let section = div()
            .mt(px(24.0))
            .pt(px(20.0))
            .border_t(hairline())
            .border_color(p.alias_border_l3)
            .children(detail.activity.failure.as_ref().map(|message| {
                notice(
                    copy.t_with("reviewPage.activity.failed", &[("message", message)]),
                    cx,
                )
                .mb(px(8.0))
                .child(
                    atoms::button(
                        "review-activity-retry",
                        copy.t("retry"),
                        ButtonVariant::Outline,
                        ButtonSize::Sm,
                        None,
                        false,
                        None,
                        cx,
                    )
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.reread(|detail| detail.activity.key = None, cx);
                    })),
                )
            }));
        let Some(Some(activity)) = &detail.activity.value else {
            let failed = detail.activity.failure.is_some();
            return Some(
                section
                    .when(!failed, |section| section.child(skeleton(cx)))
                    .into_any_element(),
            );
        };
        let url = detail.url.clone();
        let mut lines = div().flex().flex_col().gap(px(2.0)).mx(px(-8.0));
        let mut at = 0;
        for line in model::activity_lines(&activity.items) {
            match line {
                ActivityLine::One(item) => {
                    lines = lines.child(self.event(detail, item, at, mentions, copy, cx));
                    at += 1;
                }
                ActivityLine::Commits(run) => {
                    lines = lines.child(self.commits(detail, run, copy, cx));
                    at += run.len();
                }
            }
        }
        Some(
            section
                .when(activity.truncated, |section| {
                    section.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_baseline()
                            .gap(px(8.0))
                            .mb(px(8.0))
                            .text_size(px(12.0))
                            .text_color(p.alias_label_tertiary)
                            .child(copy.t("reviewPage.activity.older"))
                            .child(
                                div()
                                    .id("review-activity-older")
                                    .text_color(p.alias_link)
                                    .cursor_pointer()
                                    .on_click(move |_, _, _| crate::platform::open_url(&url))
                                    .child(open_on(copy, detail.forge_label())),
                            ),
                    )
                })
                .when(activity.items.is_empty(), |section| {
                    section.child(
                        div()
                            .text_color(p.alias_label_tertiary)
                            .child(copy.t("reviewPage.activity.empty")),
                    )
                })
                .child(lines)
                .when(activity.viewer_can_comment, |section| {
                    section.child(self.comment_field(detail, copy, window, cx))
                })
                .into_any_element(),
        )
    }

    /// Several commits in a row under one line.
    fn commits(
        &self,
        detail: &Detail,
        run: &[ActivityItem],
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let first = match &run[0].kind {
            ActivityKind::Commit { sha, .. } => sha.clone(),
            _ => String::new(),
        };
        let open = detail.runs.contains(&first);
        let count = copy.t_with(
            "reviewPage.activity.commits",
            &[("count", &run.len().to_string())],
        );
        let key = first.clone();
        let head = line(
            Line {
                id: format!("commits-{first}"),
                glyph: mark("commit-outline", p.alias_label_tertiary.into()),
                text: strong(count),
                at: run[run.len() - 1].at.clone(),
                nested: false,
                end: Some(fold_chevron(
                    &format!("commits-{first}"),
                    open,
                    p.alias_label_tertiary.into(),
                )),
            },
            true,
            copy,
            cx,
        )
        .on_click(cx.listener(move |page, _, _, cx| {
            if let Some(detail) = &mut page.detail
                && !detail.runs.remove(&key)
            {
                detail.runs.insert(key.clone());
            }
            cx.notify();
        }));
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(head)
            .when(open, |lines| {
                lines.children(run.iter().filter_map(|item| match &item.kind {
                    ActivityKind::Commit { sha, title } => {
                        Some(self.commit(sha, title, &item.at, true, copy, cx))
                    }
                    _ => None,
                }))
            })
            .into_any_element()
    }

    /// One commit. The line opens its changes.
    fn commit(
        &self,
        sha: &str,
        title: &str,
        at: &str,
        nested: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let short: String = sha.chars().take(7).collect();
        let text = SharedString::from(title.to_owned());
        line(
            Line {
                id: format!("commit-{sha}"),
                glyph: mark("commit-outline", p.alias_label_tertiary.into()),
                text: if nested {
                    text.into_any_element()
                } else {
                    strong(text)
                },
                at: at.to_owned(),
                nested,
                end: Some(
                    div()
                        .font_family(cx.theme().typography.code_family.clone())
                        .child(short)
                        .into_any_element(),
                ),
            },
            true,
            copy,
            cx,
        )
        .on_click({
            let sha = sha.to_owned();
            cx.listener(move |page, _, _, cx| page.show_commit(&sha, cx))
        })
        .into_any_element()
    }

    /// One event other than a run of commits.
    fn event(
        &self,
        detail: &Detail,
        item: &ActivityItem,
        at: usize,
        mentions: &Mentions,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let quiet: Hsla = p.alias_label_tertiary.into();
        let says = |key: &str| copy.t_with(key, &[("actor", ACTOR)]).to_string();
        let request = |tone: ChangeRequestTone, tinted: bool, cx: &App| {
            change_request_glyph(tone, tinted, None, 16.0, cx).into_any_element()
        };
        let (glyph, text) = match &item.kind {
            ActivityKind::Comment { body } => {
                return self.comment(detail, item, body, at, mentions, copy, cx);
            }
            ActivityKind::Commit { sha, title } => {
                return self.commit(sha, title, &item.at, false, copy, cx);
            }
            ActivityKind::Review {
                verdict,
                body,
                comments,
            } => {
                let (glyph, color, key) = match verdict {
                    ReviewVerdict::Approved => (
                        "check-circle-outline",
                        p.alias_state_success_primary.into(),
                        "reviewPage.activity.approved",
                    ),
                    ReviewVerdict::ChangesRequested => (
                        "edit-outline",
                        p.alias_state_error_primary.into(),
                        "reviewPage.activity.changesRequested",
                    ),
                    ReviewVerdict::Commented => {
                        ("eye-outline", quiet, "reviewPage.activity.commented")
                    }
                    ReviewVerdict::Dismissed => {
                        ("close-circle-fill", quiet, "reviewPage.activity.dismissed")
                    }
                };
                let mut text = says(key);
                let inline = *comments > 0;
                if inline {
                    let count = comments.to_string();
                    text.push_str(" · ");
                    text.push_str(&copy.t_with("reviewPage.activity.inline", &[("count", &count)]));
                }
                let head = line(
                    Line {
                        id: format!("event-{at}"),
                        glyph: mark(glyph, color),
                        text: sentence(&text, item.actor.as_ref(), copy, cx),
                        at: item.at.clone(),
                        nested: false,
                        end: inline.then(|| {
                            copy.t("reviewPage.activity.viewInChanges")
                                .into_any_element()
                        }),
                    },
                    inline,
                    copy,
                    cx,
                )
                .when(inline, |line| {
                    line.on_click(cx.listener(|page, _, _, cx| page.set_tab(Tab::Changes, cx)))
                });
                return div()
                    .child(head)
                    .when(!body.trim().is_empty(), |review| {
                        review.child(self.comment(detail, item, body, at, mentions, copy, cx))
                    })
                    .into_any_element();
            }
            ActivityKind::Merged => (
                request(ChangeRequestTone::Merged, true, cx),
                says("reviewPage.activity.merged"),
            ),
            ActivityKind::Closed => (
                request(ChangeRequestTone::Closed, true, cx),
                says("reviewPage.activity.closed"),
            ),
            ActivityKind::Reopened => (
                request(ChangeRequestTone::Open, true, cx),
                says("reviewPage.activity.reopened"),
            ),
            ActivityKind::ReadyForReview => (
                mark("eye-outline", quiet),
                says("reviewPage.activity.readyForReview"),
            ),
            ActivityKind::ConvertedToDraft => (
                request(ChangeRequestTone::Draft, false, cx),
                says("reviewPage.activity.convertedToDraft"),
            ),
            ActivityKind::ForcePushed => (
                mark("branch-outline", quiet),
                says("reviewPage.activity.forcePushed"),
            ),
            ActivityKind::AutoMergeEnabled => (
                mark("check-circle-outline", quiet),
                says("reviewPage.activity.autoMergeEnabled"),
            ),
            ActivityKind::AutoMergeDisabled => (
                mark("clock-outline", quiet),
                says("reviewPage.activity.autoMergeDisabled"),
            ),
            ActivityKind::ReviewRequested { reviewer } => (
                mark("user-outline", quiet),
                match reviewer {
                    Some(reviewer) => copy
                        .t_with(
                            "reviewPage.activity.reviewRequested",
                            &[("actor", ACTOR), ("reviewer", reviewer)],
                        )
                        .to_string(),
                    None => says("reviewPage.activity.reviewRequestedUnnamed"),
                },
            ),
            ActivityKind::Renamed { from, to } => (
                mark("edit-outline", quiet),
                copy.t_with(
                    "reviewPage.activity.renamed",
                    &[("actor", ACTOR), ("from", from), ("to", to)],
                )
                .to_string(),
            ),
            ActivityKind::Other { text } => {
                (mark("clock-outline", quiet), format!("{ACTOR} {text}"))
            }
        };
        line(
            Line {
                id: format!("event-{at}"),
                glyph,
                text: sentence(&text, item.actor.as_ref(), copy, cx),
                at: item.at.clone(),
                nested: false,
                end: None,
            },
            false,
            copy,
            cx,
        )
        .into_any_element()
    }

    /// A comment with its author and time. A long one starts cut short.
    #[allow(clippy::too_many_arguments)]
    fn comment(
        &self,
        detail: &Detail,
        item: &ActivityItem,
        body: &str,
        at: usize,
        mentions: &Mentions,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let cut = long(body);
        let open = detail.opened.contains(&at);
        let actor = item.actor.as_ref();
        let login = name(actor, copy);
        let text = model::description_markdown(body, &Default::default());
        let id = format!("review-comment-{at}");
        let fade: Hsla = p.alias_bg_base.into();
        div()
            .mx(px(8.0))
            .my(px(6.0))
            .px(px(12.0))
            .py(px(10.0))
            .border(hairline())
            .border_color(p.alias_border_l3)
            .rounded(px(radius::MD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .mb(px(6.0))
                    .child(avatar(
                        actor.and_then(|actor| actor.avatar_url.as_deref()),
                        &login,
                        20.0,
                        cx,
                    ))
                    .child(strong(login))
                    .when(actor.is_some_and(|actor| actor.bot), |head| {
                        head.child(
                            div()
                                .px(px(6.0))
                                .rounded_full()
                                .bg(p.alias_card_fill)
                                .text_size(px(11.0))
                                .line_height(px(16.0))
                                .text_color(p.alias_label_tertiary)
                                .child(copy.t("thread.bot")),
                        )
                    })
                    .child(time(&item.at, copy, cx)),
            )
            .child(
                div()
                    .relative()
                    .when(cut && !open, |body| body.max_h(px(CLAMP)).overflow_hidden())
                    .child(crate::app::md::render_compact_with(
                        &text, &id, mentions, cx,
                    ))
                    .when(cut && !open, |body| {
                        body.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(px(CLAMP * 0.4))
                                .bg(gpui::linear_gradient(
                                    180.0,
                                    gpui::linear_color_stop(fade.opacity(0.0), 0.0),
                                    gpui::linear_color_stop(fade, 1.0),
                                )),
                        )
                    }),
            )
            .when(cut, |card| {
                card.child(
                    div()
                        .id(SharedString::from(format!("{id}-more")))
                        .mt(px(4.0))
                        .text_size(px(12.0))
                        .text_color(p.alias_link)
                        .cursor_pointer()
                        .on_click(cx.listener(move |page, _, _, cx| {
                            if let Some(detail) = &mut page.detail
                                && !detail.opened.remove(&at)
                            {
                                detail.opened.insert(at);
                            }
                            cx.notify();
                        }))
                        .child(copy.t(if open {
                            "thread.collapse"
                        } else {
                            "thread.expand"
                        })),
                )
            })
            .into_any_element()
    }

    /// The field that adds a comment. It keeps its text until the Host saved it.
    fn comment_field(
        &self,
        detail: &Detail,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let focused = detail.comment.focus_handle(cx).is_focused(window);
        let blank = detail.comment.read(cx).draft().text().trim().is_empty();
        let busy = detail.comment_busy;
        let ring: Hsla = p.alias_state_business_primary.into();
        let hint = match detail.forge_label() {
            Some(forge) => copy.t_with("reviewPage.activity.commentHint", &[("forge", forge)]),
            None => copy.t("reviewPage.activity.commentHintPlain"),
        };
        let keys = if gpui::is_macos() {
            ["⌘", "Enter"]
        } else {
            ["Ctrl", "Enter"]
        };
        let send = copy.t(if busy {
            "reviewPage.activity.commenting"
        } else {
            "reviewPage.activity.comment"
        });
        div()
            .mt(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .border(hairline())
                    .border_color(if focused {
                        ring
                    } else {
                        p.alias_border_l3.into()
                    })
                    .rounded(px(radius::MD))
                    .bg(p.alias_bg_layer_1)
                    .when(focused, |field| {
                        field.shadow(vec![gpui::BoxShadow {
                            color: ring.opacity(0.16),
                            offset: gpui::point(px(0.0), px(0.0)),
                            blur_radius: px(0.0),
                            spread_radius: px(3.0),
                        }])
                    })
                    .child(
                        div()
                            .id("review-comment-field")
                            .min_h(px(76.0))
                            .max_h(px(240.0))
                            .px(px(12.0))
                            .pt(px(10.0))
                            .pb(px(4.0))
                            .overflow_y_scroll()
                            .track_scroll(&detail.comment_scroll)
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .cursor_text()
                            .on_click(cx.listener(|page, _, window, cx| {
                                if let Some(detail) = &page.detail {
                                    window.focus(&detail.comment.focus_handle(cx));
                                }
                            }))
                            .when(busy, |field| field.opacity(0.6))
                            .child(detail.comment.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .pt(px(6.0))
                            .pr(px(6.0))
                            .pb(px(6.0))
                            .pl(px(12.0))
                            .text_size(px(12.0))
                            .text_color(p.alias_label_tertiary)
                            .child(div().flex_1().min_w_0().child(hint))
                            .child(shortcut_keys(keys.map(str::to_owned).to_vec(), cx))
                            .child(
                                atoms::button(
                                    "review-comment-send",
                                    send,
                                    ButtonVariant::Primary,
                                    ButtonSize::Sm,
                                    None,
                                    busy || blank,
                                    None,
                                    cx,
                                )
                                .min_w(px(56.0))
                                .on_click(cx.listener(|page, _, _, cx| page.post_comment(cx))),
                            ),
                    ),
            )
            .children(detail.comment_failure.clone().map(|failure| {
                div()
                    .mt(px(6.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_state_error_primary)
                    .child(failure)
            }))
            .into_any_element()
    }
}

fn mark(glyph: &'static str, color: Hsla) -> AnyElement {
    icon(glyph).size(16.0).color(color).into_any_element()
}

fn strong(text: impl IntoElement) -> AnyElement {
    div()
        .min_w_0()
        .font_weight(FontWeight::MEDIUM)
        .child(text)
        .into_any_element()
}

/// A translated sentence with the actor's name set apart from the rest.
fn sentence(
    text: &str,
    actor: Option<&ForgeCommentAuthor>,
    copy: ForgeCopy,
    cx: &App,
) -> AnyElement {
    let name = name(actor, copy);
    let (before, after) = text.split_once(ACTOR).unwrap_or(("", text));
    let start = before.len();
    let full = format!("{before}{name}{after}");
    let quiet: Hsla = cx.theme().palette.alias_label_secondary.into();
    let highlight = |color, weight| gpui::HighlightStyle {
        color,
        font_weight: weight,
        ..Default::default()
    };
    let end = start + name.len();
    let len = full.len();
    gpui::StyledText::new(full)
        .with_highlights([
            (start..end, highlight(None, Some(FontWeight::MEDIUM))),
            (end..len, highlight(Some(quiet), None)),
        ])
        .into_any_element()
}

fn time(iso: &str, copy: ForgeCopy, cx: &App) -> gpui::Div {
    div()
        .flex_none()
        .whitespace_nowrap()
        .text_size(px(12.0))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .children(format_ago(iso, now(), copy.locale.code()))
}

fn line(line: Line, opens: bool, copy: ForgeCopy, cx: &App) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(SharedString::from(format!("review-line-{}", line.id)))
        .flex()
        .items_start()
        .gap(px(8.0))
        .w_full()
        .px(px(8.0))
        .py(px(5.0))
        .when(line.nested, |row| row.pl(px(32.0)))
        .rounded(px(radius::SM))
        .when(opens, |row| {
            row.cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        })
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(20.0))
                .child(line.glyph),
        )
        .child(div().flex_shrink().min_w_0().child(line.text))
        .child(time(&line.at, copy, cx))
        .children(line.end.map(|end| {
            div()
                .flex()
                .flex_1()
                .justify_end()
                .items_center()
                .h(px(20.0))
                .pl(px(8.0))
                .whitespace_nowrap()
                .text_size(px(12.0))
                .text_color(p.alias_label_tertiary)
                .child(end)
        }))
}

/// Lines that stand in for the activity until it is read.
pub(super) fn skeleton(cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let row = |width: f32| {
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(30.0))
            .child(bar(px(16.0).into(), 16.0, cx).rounded(px(8.0)))
            .child(div().flex_1().child(bar(relative(width), 10.0, cx)))
    };
    div()
        .child(row(0.34))
        .child(row(0.52))
        .child(
            div()
                .my(px(6.0))
                .px(px(12.0))
                .py(px(10.0))
                .border(hairline())
                .border_color(p.alias_border_l3)
                .rounded(px(radius::MD))
                .child(bar(px(96.0).into(), 10.0, cx).my(px(5.0)))
                .child(bar(relative(0.94), 10.0, cx).my(px(5.0)))
                .child(bar(relative(0.60), 10.0, cx).my(px(5.0))),
        )
        .child(row(0.40))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_is_long_by_its_characters_or_its_lines() {
        assert!(!long("short"));
        assert!(long(&"x".repeat(401)));
        assert!(!long("1\n2\n3\n4\n5\n6"));
        assert!(long("1\n2\n3\n4\n5\n6\n7"));
    }
}
