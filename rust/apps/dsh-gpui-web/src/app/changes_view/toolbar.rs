//! The two rows above the files, and the menus that open from them.

use std::rc::Rc;

use dsh_client_ui_primitives::units::u129a::switch;
use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, button};
use dsh_experimental_client_ui_forge::units::u044::types::ForgeFileLayer;
use dsh_experimental_client_ui_forge::units::u048a::changes_store::ChangesLens;
use dsh_experimental_client_ui_forge::units::u048a::format::format_ago;
use dsh_experimental_client_ui_forge::units::u048b::card::grouped;
use dsh_experimental_client_ui_forge::units::u050c::glyphs::change_request_glyph;
use dsh_experimental_client_ui_forge::units::u050c::status::ChangeRequestTone;
use dsh_ui_prelude::components::{hairline, truncated};
use dsh_ui_prelude::hint::{Side, hint};
use dsh_ui_prelude::menu_style::MenuStyle;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, icon};
use gpui::{
    AnyElement, App, ClickEvent, Context, Corner, FontWeight, SharedString, TextRun, Window,
    anchored, deferred, div, font, point, prelude::*, px,
};

use super::{ChangesView, Chosen, TREE_FROM, Tree, rows};
use crate::app::forge_panel::model::{self as panel, Pick};
use crate::app::forge_panel::{ForgeCopy, Source};
use crate::app::review_page::refresh_mark;
use crate::app::{menu, motion, press};

/// The one menu that can be open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Open {
    Commits,
    /// Which local changes show.
    Scope,
    /// The head branch picker of the local header.
    Head,
    /// The base branch picker of the local header.
    Base,
    Files,
    Lens,
    Filter,
    Options,
    /// The menu of one file's header.
    File(String),
    /// The menu of one comment, by its id.
    Comment(String),
    /// The other way to send the reply to one thread.
    Reply(String),
    /// Where the comment of a form on lines can go.
    Lines(String),
    /// The menu of a comment that was quoted or published.
    Record(usize),
}

impl Open {
    pub(super) fn id(&self) -> SharedString {
        match self {
            Self::Commits => "changes-menu-commits".into(),
            Self::Scope => "changes-menu-scope".into(),
            Self::Head => "changes-menu-head".into(),
            Self::Base => "changes-menu-base".into(),
            Self::Files => "changes-menu-files".into(),
            Self::Lens => "changes-menu-lens".into(),
            Self::Filter => "changes-menu-filter".into(),
            Self::Options => "changes-menu-options".into(),
            Self::File(key) => format!("changes-menu-{key}").into(),
            Self::Comment(id) => format!("changes-comment-{id}").into(),
            Self::Reply(id) => format!("changes-reply-{id}").into(),
            Self::Lines(id) => format!("changes-{id}").into(),
            Self::Record(index) => format!("changes-record-{index}").into(),
        }
    }
}

const LENSES: [(ChangesLens, &str); 4] = [
    (ChangesLens::All, "lens.all"),
    (
        ChangesLens::Layer(ForgeFileLayer::Interface),
        "lens.interface",
    ),
    (
        ChangesLens::Layer(ForgeFileLayer::Implementation),
        "lens.implementation",
    ),
    (ChangesLens::Layer(ForgeFileLayer::Test), "lens.test"),
];

/// Room a lens takes beside its name.
const SEGMENT: f32 = 11.0;

/// How much of the toolbar moves into the "…" menu, from nothing to the
/// switches of the view, then the test filter and at last the refresh.
fn fold(widths: [f32; 4], available: f32) -> usize {
    widths
        .iter()
        .position(|width| *width <= available)
        .unwrap_or(widths.len() - 1)
}

/// Width of one line of text in the interface font.
pub(in super::super) fn measure(text: &SharedString, size: f32, window: &Window, cx: &App) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: font(cx.theme().typography.text_family.clone()),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.clone(), px(size), &[run], None);
    f32::from(line.width)
}

impl ChangesView {
    pub(super) fn toggle_menu(&mut self, menu: Open, event: &ClickEvent, cx: &mut Context<Self>) {
        if press::closed_by(&menu.id(), event) {
            return;
        }
        self.commits.rejected = false;
        self.head_menu = None;
        self.base_menu = None;
        self.open = (self.open.as_ref() != Some(&menu)).then_some(menu);
        cx.notify();
    }

    pub(super) fn close_menu(&mut self, cx: &mut Context<Self>) {
        self.open = None;
        self.commits.rejected = false;
        self.head_menu = None;
        self.base_menu = None;
        cx.notify();
    }

    /// `content` as the open menu of the positioned control it is added to.
    pub(super) fn dropdown(
        &self,
        menu: &Open,
        end: bool,
        content: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = menu.id();
        let pressed = id.clone();
        let corner = if end {
            Corner::TopRight
        } else {
            Corner::TopLeft
        };
        let content = div().child(content).on_mouse_down_out(cx.listener(
            move |view, event: &gpui::MouseDownEvent, _, cx| {
                press::dismissed(pressed.clone(), event.position);
                view.close_menu(cx);
            },
        ));
        let below = if matches!(menu, Open::Comment(_)) {
            24.0
        } else {
            32.0
        };
        let seat = div().absolute().top_0();
        let seat = if end { seat.right_0() } else { seat.left_0() };
        seat.child(
            deferred(
                anchored()
                    .anchor(corner)
                    .offset(point(px(0.0), px(below)))
                    .snap_to_window_with_margin(px(12.0))
                    .child(motion::menu(id, content)),
            )
            .with_priority(2),
        )
        .into_any_element()
    }

    /// A 28px glyph button that opens `menu`, with its content while open.
    pub(super) fn tool(
        &self,
        glyph: &'static str,
        label: SharedString,
        menu: Open,
        content: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = content.is_some();
        let id = menu.id();
        let content = content.map(|content| self.dropdown(&menu, true, content, cx));
        glyph_button(id.clone(), glyph, open, cx)
            .on_click(
                cx.listener(move |view, event, _, cx| view.toggle_menu(menu.clone(), event, cx)),
            )
            .when(!open, |tool| {
                tool.child(
                    hint(format!("{id}-tip"), label, Side::Bottom)
                        .delay(500)
                        .align_end(),
                )
            })
            .children(content)
            .into_any_element()
    }

    /// A text button that opens `menu`.
    pub(super) fn trigger(
        &self,
        menu: Open,
        label: SharedString,
        enabled: bool,
        end: bool,
        code: bool,
        content: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let p = cx.theme().palette;
        let open = content.is_some();
        let content = content.map(|content| self.dropdown(&menu, end, content, cx));
        let filter = menu == Open::Filter;
        let active = filter && self.filters.chosen().is_some();
        let ink = if active {
            p.alias_state_business_primary
        } else if filter {
            p.alias_label_secondary
        } else if enabled {
            p.alias_label_primary
        } else {
            p.alias_label_tertiary
        };
        let id = menu.id();
        let debug_id = id.clone();
        div()
            .id(id)
            .debug_selector(move || debug_id.to_string())
            .relative()
            .flex()
            .items_center()
            .gap(px(4.0))
            .h(px(28.0))
            .pl(px(8.0))
            .pr(px(6.0))
            .min_w_0()
            .rounded(px(radius::SM))
            .text_color(ink)
            .when(open, |trigger| trigger.bg(p.alias_interactive_bg_hover))
            .when(filter, |trigger| {
                trigger
                    .max_w(px(220.))
                    .child(icon("layers-outline").size(14.).color(ink))
            })
            .when(active, |trigger| {
                trigger.bg(p.alias_state_business_tertiary)
            })
            .child(
                div()
                    .min_w_0()
                    .when(code, |label| {
                        label.font_family(cx.theme().typography.code_family.clone())
                    })
                    .child(truncated(label)),
            )
            .child(icon("chevron-down-outline").size(12.0).color(ink))
            .when(enabled, |trigger| {
                trigger
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(cx.listener(move |view, event, _, cx| {
                        view.toggle_menu(menu.clone(), event, cx);
                    }))
            })
            .children(content)
    }

    // ---- the header ----

    /// Page of the change request on its host.
    pub(super) fn page(&self) -> Option<String> {
        let Source::Change(url) = &self.source else {
            return None;
        };
        let snapshot = self
            .entry
            .as_ref()
            .and_then(|entry| entry.snapshot.as_ref());
        let page = snapshot
            .map(|snapshot| &snapshot.url)
            .filter(|page| !page.is_empty());
        Some(page.unwrap_or(url).clone())
    }

    /// Name of the code host.
    pub(super) fn forge(&self, _copy: ForgeCopy) -> String {
        let known = self.entry.as_ref().and_then(|entry| entry.forge.as_ref());
        known.map_or_else(
            || {
                let page = self.page().and_then(|page| url::Url::parse(&page).ok());
                page.and_then(|page| page.host_str().map(str::to_owned))
                    .unwrap_or_default()
            },
            |forge| forge.label.clone(),
        )
    }

    /// What the code host calls a change request.
    pub(super) fn noun(&self, copy: ForgeCopy) -> SharedString {
        let known = self.entry.as_ref().and_then(|entry| entry.forge.as_ref());
        let merges = known.is_some_and(|forge| {
            forge.change_request_noun == panel::ChangeRequestNoun::MergeRequest
        });
        copy.t(if merges {
            "noun.mergeRequest"
        } else {
            "noun.pullRequest"
        })
    }

    /// Text that can name the code host and its change requests.
    pub(super) fn words(
        &self,
        key: &str,
        params: &[(&str, &str)],
        copy: ForgeCopy,
    ) -> SharedString {
        let (forge, noun) = (self.forge(copy), self.noun(copy));
        let mut params = params.to_vec();
        params.extend([("forge", forge.as_str()), ("noun", noun.as_ref())]);
        copy.t_with(key, &params)
    }

    pub(super) fn header(&self, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let entry = self.entry.as_ref();
        let snapshot = entry.and_then(|entry| entry.snapshot.as_ref());
        let tone = match panel::tone_of(snapshot) {
            panel::Tone::Open => ChangeRequestTone::Open,
            panel::Tone::Blocked => ChangeRequestTone::Blocked,
            panel::Tone::Draft => ChangeRequestTone::Draft,
            panel::Tone::Merged => ChangeRequestTone::Merged,
            panel::Tone::Closed => ChangeRequestTone::Closed,
            panel::Tone::Unknown => ChangeRequestTone::Unknown,
        };
        let page = self.page().unwrap_or_default();
        let title = snapshot.map_or(page.clone(), |snapshot| snapshot.title.clone());
        let number = entry.and_then(panel::number_of);
        let on = copy.t_with("change.viewOn", &[("forge", &self.forge(copy))]);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .w_full()
            .min_h(px(44.0))
            .pl(px(14.0))
            .pr(px(8.0))
            .border_b(hairline())
            .border_color(p.alias_border_l3)
            .child(
                div()
                    .flex_none()
                    .child(change_request_glyph(tone, true, None, 16.0, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap(px(8.0))
                    .min_w_0()
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .font_weight(FontWeight::MEDIUM)
                            .child(truncated(title)),
                    )
                    .children(number.map(|number| {
                        div()
                            .flex_none()
                            .font_family(cx.theme().typography.code_family.clone())
                            .text_color(p.alias_label_tertiary)
                            .child(copy.t_with("change.number", &[("number", &number.to_string())]))
                    })),
            )
            .child(self.commit_trigger(copy, cx))
            .child(self.review_button(copy, cx))
            .child(
                glyph_button("changes-open-page".into(), "right-up-outline", false, cx)
                    .on_click(move |_, _, _| crate::platform::open_url(&page))
                    .child(
                        hint("changes-open-page-tip", on, Side::Bottom)
                            .delay(500)
                            .align_end(),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn commit_trigger(&self, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let label = commits_label(&self.commits.chosen, copy);
        let content = (self.open == Some(Open::Commits)).then(|| self.commit_menu(copy, cx));
        self.trigger(
            Open::Commits,
            label,
            true,
            true,
            self.commits.chosen != Chosen::All,
            content,
            cx,
        )
        .flex_none()
        .into_any_element()
    }

    fn commit_menu(&self, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let chosen = self.commits.chosen.range();
        let check = |shown: bool| {
            div().flex_none().size(px(14.0)).when(shown, |seat| {
                seat.child(
                    icon("check-outline")
                        .size(14.0)
                        .color(p.alias_state_business_primary),
                )
            })
        };
        let meta = |text: SharedString| {
            div()
                .flex_none()
                .text_size(px(11.0))
                .text_color(p.alias_label_tertiary)
                .child(text)
        };
        let row = |id: SharedString| {
            div()
                .id(id)
                .menu_row()
                .gap(px(8.0))
                .cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        };
        let status = || {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(8.0))
                .py(px(12.0))
                .text_color(p.alias_label_secondary)
        };
        let rows = div()
            .id("changes-commit-rows")
            .w_full()
            .max_h(px(360.0))
            .overflow_y_scroll();
        let rows = match &self.commits.listing {
            None if self.commits.failed => {
                let view = cx.weak_entity();
                let retry: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
                    let _ = view.update(cx, |view, cx| {
                        view.commits.read_for = None;
                        view.sync(cx);
                        cx.notify();
                    });
                });
                rows.child(
                    status()
                        .child(div().flex_1().child(copy.t("commits.failed")))
                        .child(button(
                            "changes-commits-retry",
                            copy.t("retry"),
                            ButtonVariant::Outline,
                            ButtonSize::Sm,
                            None,
                            false,
                            Some(retry),
                            cx,
                        )),
                )
            }
            None => rows.child(status().child(copy.t("commits.loading"))),
            Some(listing) => {
                let at = |sha: &str| listing.commits.iter().position(|commit| commit.sha == sha);
                let span = chosen.and_then(|range| Some(at(&range.from)?..=at(&range.to)?));
                let count = listing.commits.len().to_string();
                let now = crate::platform::date_now() as i64;
                rows.child(
                    row("changes-commits-all".into())
                        .child(div().flex_1().child(copy.t("commits.all")))
                        .child(meta(copy.t_with("commits.count", &[("count", &count)])))
                        .child(check(self.commits.chosen == Chosen::All))
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.commits.anchor = None;
                            view.choose_commits(Chosen::All, cx);
                        })),
                )
                .children(match &self.commits.chosen {
                    Chosen::UpTo(commit) => Some(
                        row("changes-commit-up-to".into())
                            .child(
                                div()
                                    .flex_none()
                                    .font_family(cx.theme().typography.code_family.clone())
                                    .text_color(p.alias_label_secondary)
                                    .child(short(commit)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(truncated(copy.t("commits.threadCommit"))),
                            )
                            .child(check(true))
                            .on_click(cx.listener(|view, _, _, cx| view.close_menu(cx))),
                    ),
                    _ => None,
                })
                .when(!listing.commits.is_empty(), |rows| {
                    rows.child(menu::label(copy.t("commits.shiftHint"), cx))
                })
                .children(listing.commits.iter().enumerate().map(|(ix, commit)| {
                    let sha = commit.sha.clone();
                    let ago = format_ago(&commit.authored_at, now, copy.locale.code());
                    row(format!("changes-commit-{sha}").into())
                        .child(
                            div()
                                .flex_none()
                                .font_family(cx.theme().typography.code_family.clone())
                                .text_color(p.alias_label_secondary)
                                .child(short(&sha)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(truncated(commit.title.clone())),
                        )
                        .child(meta(ago.unwrap_or_default().into()))
                        .child(check(span.as_ref().is_some_and(|span| span.contains(&ix))))
                        .on_click(cx.listener(move |view, event: &ClickEvent, _, cx| {
                            view.press_commit(&sha, event.modifiers().shift, cx);
                        }))
                }))
                .when(listing.truncated, |rows| {
                    rows.child(
                        div()
                            .p(px(8.0))
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(p.alias_label_tertiary)
                            .child(copy.t_with("commits.truncatedOldest", &[("count", &count)])),
                    )
                })
            }
        };
        menu::card(cx)
            .w(px(400.0))
            .text_size(px(12.0))
            .child(rows)
            .when(self.commits.rejected, |card| {
                card.child(
                    div()
                        .px(px(12.0))
                        .py(px(8.0))
                        .border_t(hairline())
                        .border_color(p.alias_border_l3)
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .text_color(p.alias_label_secondary)
                        .child(copy.t("commits.notLinear")),
                )
            })
            .into_any_element()
    }

    /// Show one commit, or with Shift those from the one pressed before.
    fn press_commit(&mut self, sha: &str, shift: bool, cx: &mut Context<Self>) {
        let Some(listing) = &self.commits.listing else {
            return;
        };
        let picked = panel::pick_commits(
            &listing.commits,
            self.commits.anchor.as_deref(),
            self.commits.chosen.range(),
            sha,
            shift,
        );
        match picked {
            Pick::NotLinear => {
                self.commits.rejected = true;
                cx.notify();
            }
            Pick::Unchanged => self.close_menu(cx),
            Pick::Range(range) => {
                if !shift || self.commits.anchor.as_deref() == Some(sha) {
                    self.commits.anchor = Some(sha.to_owned());
                }
                self.choose_commits(Chosen::Range(range), cx);
            }
        }
    }

    // ---- the toolbar ----

    pub(super) fn toolbar(
        &mut self,
        width: f32,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let shown: Vec<_> = if self.current().is_some() {
            self.shown.clone()
        } else {
            Vec::new()
        };
        let all = self.current().map_or(0, |data| data.files.len());
        let loading = self.current().is_none() && self.failure.is_none();
        let wide = width >= TREE_FROM;
        let beside = wide && all > 0 && self.tree != Tree::Hidden;
        let (additions, deletions) = shown.iter().fold((0, 0), |(added, deleted), file| {
            (added + file.additions, deleted + file.deletions)
        });

        let files_label = if loading {
            copy.t("diff.allFilesLoading")
        } else {
            copy.t_with("diff.allFiles", &[("count", &shown.len().to_string())])
        };
        let lens_label = copy.t(lens_key(&self.lens));
        let hide_label = copy.t("tests.hide");
        let has_files = all > 0;

        // What each part of the row needs, for the parts that can fold.
        let words = |text: &SharedString| measure(text, 12.0, window, cx);
        let files_width = words(&files_label) + 30.0;
        let lens_width = if has_files && !beside {
            words(&lens_label) + 34.0
        } else {
            0.0
        };
        let tests_width = if has_files {
            words(&hide_label) + 54.0
        } else {
            0.0
        };
        let digits = grouped(additions).len() + grouped(deletions).len() + 2;
        let totals_width = if shown.is_empty() {
            0.0
        } else {
            digits as f32 * 7.4 + 18.0
        };
        let [full, bare] = [true, false].map(|full| self.progress_text(full, copy));
        let ring =
            |text: &Option<SharedString>| text.as_ref().map_or(0.0, |text| words(text) + 32.0);
        let (full_width, bare_width) = (ring(&full), ring(&bare));
        let threads_width = match self.threads.count() {
            Some(count) => {
                words(&copy.t("thread.list")) + count.to_string().len() as f32 * 7.0 + 36.0
            }
            None => 0.0,
        };
        let tree_tool = if wide { 30.0 } else { 0.0 };
        let scope = self.scope();
        // A branch without a worktree has only the `branch` scope, so its
        // scope menu is hidden.
        let scope_shown = scope.is_some()
            && self
                .head
                .as_ref()
                .is_none_or(|head| head.worktree.is_some());
        let scope_width = if scope_shown {
            scope.map_or(0.0, |scope| words(&copy.t(scope.label_key())) + 34.0)
        } else {
            0.0
        };
        // The page around the review reads again by itself.
        let refreshes = self.session.is_some();
        let refresh_width = if refreshes { 30.0 } else { 0.0 };
        let has_filters = has_files && self.filters.available();
        let filter_label = self.filter_label(copy);
        let filter_width = if has_filters {
            (words(&filter_label) + 52.).min(224.)
        } else {
            0.
        };
        let picked = self.filters.chosen().is_some();
        let least = scope_width + files_width + lens_width + threads_width + tree_tool + 28.0;
        let kept = least + refresh_width;
        let row = if beside {
            width - self.tree_width
        } else {
            width
        } - 16.0;
        let folded = fold(
            [
                kept + tests_width + full_width + totals_width + 60.0 + filter_width,
                kept + tests_width + full_width + filter_width,
                kept + bare_width + if picked { filter_width } else { 0. },
                least + bare_width + if picked { filter_width } else { 0. },
            ],
            row,
        );

        let threads = self.threads_toggle(copy, cx);
        let files = {
            let content = (self.open == Some(Open::Files)).then(|| {
                menu::card(cx)
                    .w(px(360.0))
                    .child(
                        div()
                            .id("changes-files-menu")
                            .w_full()
                            .h(px(self.tree_height().min(420.0)))
                            .child(self.file_tree(copy, window, cx)),
                    )
                    .into_any_element()
            });
            let enabled = !shown.is_empty();
            self.trigger(Open::Files, files_label, enabled, false, false, content, cx)
        };
        let lens = (has_files && !beside).then(|| {
            let content = (self.open == Some(Open::Lens)).then(|| self.lens_menu(copy, cx));
            self.trigger(Open::Lens, lens_label, true, false, false, content, cx)
                .flex_none()
        });
        let filter = (has_filters && (picked || folded < 2)).then(|| {
            let content = (self.open == Some(Open::Filter)).then(|| {
                menu::surface(cx)
                    .child(self.filter_rows(copy, cx))
                    .into_any_element()
            });
            self.trigger(Open::Filter, filter_label, true, false, false, content, cx)
        });
        let tests = (has_files && folded < 2).then(|| {
            let view = cx.weak_entity();
            let toggle = move |_: bool, _: &mut Window, cx: &mut App| {
                let _ = view.update(cx, |view, cx| view.toggle_tests(cx));
            };
            div()
                .id("changes-hide-tests")
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .h(px(28.0))
                .px(px(4.0))
                .cursor_pointer()
                .text_color(p.alias_label_secondary)
                .child(switch(
                    "changes-tests-switch",
                    self.hide_tests,
                    Some(toggle),
                    cx,
                ))
                .child(
                    div()
                        .id("changes-tests-label")
                        .whitespace_nowrap()
                        .child(hide_label)
                        .on_click(cx.listener(|view, _, _, cx| view.toggle_tests(cx))),
                )
                .child(hint("changes-tests-tip", copy.t("tests.hideHint"), Side::Bottom).delay(500))
        });
        let progress = if folded < 2 { full } else { bare };
        let progress = progress.map(|text| self.progress(text, cx));
        let any_open = self.any_open();
        let views = folded == 0;
        let totals = (views && !shown.is_empty()).then(|| {
            div()
                .flex_none()
                .px(px(4.0))
                .child(rows::counts(additions, deletions, 0.0, cx))
        });
        let refresh = (refreshes && folded < 3).then(|| {
            let busy = self.running.is_some() && self.attempted != self.attempt;
            glyph_seat("changes-refresh".into(), false, cx)
                .child(refresh_mark(&format!("changes-refresh:{}", cx.entity_id()), busy, cx))
                .child(
                    hint("changes-refresh-tip", copy.t("diff.refresh"), Side::Bottom)
                        .delay(500)
                        .align_end()
                        .live(),
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    crate::app::live_mark::press(&format!("changes-refresh:{}", cx.entity_id()));
                    view.refresh(cx);
                }))
        });
        let scopes = if scope_shown {
            scope.map(|scope| self.scope_menu(scope, copy, cx))
        } else {
            None
        };
        let switches = views.then(|| {
            let all = glyph_button(
                "changes-expand-all".into(),
                "chevrons-up-down-outline",
                any_open,
                cx,
            )
            .child(
                hint(
                    "changes-expand-all-tip",
                    copy.t(expansion_key(any_open)),
                    Side::Bottom,
                )
                .delay(500)
                .live(),
            )
            .on_click(cx.listener(|view, _, _, cx| view.toggle_all(cx)));
            let split = turned_button(
                "changes-split".into(),
                "compare-split-outline",
                if self.split { 90.0 } else { 0.0 },
                self.split,
                cx,
            )
            .child(
                hint(
                    "changes-split-tip",
                    copy.t(if self.split {
                        "diff.unified"
                    } else {
                        "diff.split"
                    }),
                    Side::Bottom,
                )
                .delay(500)
                .live(),
            )
            .on_click(cx.listener(|view, _, _, cx| view.toggle_split(cx)));
            let glyph = if self.wrap {
                "nowrap-fill"
            } else {
                "wrap-fill"
            };
            let wrap = glyph_button("changes-wrap".into(), glyph, self.wrap, cx)
                .child(
                    hint(
                        "changes-wrap-tip",
                        copy.t(if self.wrap {
                            "diff.nowrap"
                        } else {
                            "diff.wrap"
                        }),
                        Side::Bottom,
                    )
                    .delay(500)
                    .align_end()
                    .live(),
                )
                .on_click(cx.listener(|view, _, _, cx| view.toggle_wrap(cx)));
            [all, split, wrap]
        });
        let more = (!views).then(|| {
            let content = (self.open == Some(Open::Options))
                .then(|| self.options_menu(folded, any_open, !shown.is_empty(), copy, cx));
            let label = copy.t("diff.moreOptions");
            self.tool("ellipsis-outline", label, Open::Options, content, cx)
        });
        let tree = (wide && has_files).then(|| {
            let key = match self.tree {
                Tree::Left => "diff.moveFileTreeRight",
                Tree::Right => "diff.hideFileTree",
                Tree::Hidden => "diff.showFileTreeLeft",
            };
            glyph_button(
                "changes-tree".into(),
                "workspace-tree-outline",
                self.tree != Tree::Hidden,
                cx,
            )
            .child(
                hint("changes-tree-tip", copy.t(key), Side::Bottom)
                    .delay(500)
                    .align_end()
                    .live(),
            )
            .on_click(cx.listener(|view, _, _, cx| {
                view.tree = match view.tree {
                    Tree::Left => Tree::Right,
                    Tree::Right => Tree::Hidden,
                    Tree::Hidden => Tree::Left,
                };
                cx.notify();
            }))
        });

        let main = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(4.0))
            .min_h(px(38.0))
            .px(px(8.0))
            .py(px(5.0))
            .children(scopes)
            .child(files)
            .children(lens)
            .children(filter)
            .children(tests)
            .child(div().flex_1())
            .children(threads)
            .children(progress)
            .children(totals)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(2.0))
                    .children(refresh)
                    .children(switches.into_iter().flatten())
                    .children(tree)
                    .children(more),
            );
        let cell = beside.then(|| {
            let edge = div()
                .flex()
                .flex_none()
                .items_center()
                .w(px(self.tree_width))
                .px(px(8.0))
                .border_color(p.alias_border_l3);
            let edge = if self.tree == Tree::Left {
                edge.border_r(hairline())
            } else {
                edge.border_l(hairline())
            };
            edge.child(self.lens_control(copy, window, cx))
        });
        let (left, right) = if self.tree == Tree::Left {
            (cell, None)
        } else {
            (None, cell)
        };
        div()
            .flex()
            .flex_none()
            .w_full()
            .border_b(hairline())
            .border_color(p.alias_border_l3)
            .children(left)
            .child(main)
            .children(right)
            .into_any_element()
    }

    fn toggle_tests(&mut self, cx: &mut Context<Self>) {
        self.hide_tests = !self.hide_tests;
        self.selection.clear();
        self.arrange();
        cx.notify();
    }

    fn toggle_split(&mut self, cx: &mut Context<Self>) {
        self.split = !self.split;
        self.redraw(cx);
    }

    fn toggle_wrap(&mut self, cx: &mut Context<Self>) {
        self.wrap = !self.wrap;
        self.slides.clear();
        self.redraw(cx);
    }

    fn choose_lens(&mut self, lens: ChangesLens, cx: &mut Context<Self>) {
        self.lens = lens;
        self.open = None;
        self.selection.clear();
        self.arrange();
        cx.notify();
    }

    /// How many files a lens shows. The test lens has no count and cannot be
    /// chosen while tests are hidden.
    fn lens_count(&self, lens: &ChangesLens) -> Option<usize> {
        if self.hide_tests && *lens == ChangesLens::Layer(ForgeFileLayer::Test) {
            return None;
        }
        let files = self.data.iter().flat_map(|data| &data.files);
        Some(files.filter(|file| self.passes(file, lens)).count())
    }

    fn lens_menu(&self, copy: ForgeCopy, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        menu::surface(cx)
            .children(LENSES.map(|(lens, key)| {
                let count = self.lens_count(&lens);
                let tone = count.map(|_| menu::Tone::Normal);
                menu::row(key, "", copy.t(key), Vec::new(), tone, cx)
                    .children(count.map(|count| {
                        div()
                            .ml(px(16.0))
                            .text_size(px(11.0))
                            .text_color(p.alias_label_tertiary)
                            .child(count.to_string())
                    }))
                    .child(menu::mark(self.lens == lens, cx))
                    .when(count.is_some(), |row| {
                        row.on_click(cx.listener(move |view, _, _, cx| {
                            view.choose_lens(lens.clone(), cx);
                        }))
                    })
            }))
            .into_any_element()
    }

    /// Width of the file tree that shows the names of all lenses above it.
    pub(super) fn lens_width(&self, copy: ForgeCopy, window: &Window, cx: &App) -> f32 {
        let labels: f32 = LENSES
            .iter()
            .map(|(_, key)| measure(&copy.t(key), 12.0, window, cx).ceil() + SEGMENT)
            .sum();
        labels + 24.0
    }

    /// The lenses side by side, above the file tree. The counts show while
    /// they fit.
    fn lens_control(
        &self,
        copy: ForgeCopy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let segments = LENSES.map(|(lens, key)| (self.lens_count(&lens), lens, copy.t(key)));
        let need: f32 = segments
            .iter()
            .map(|(count, _, label)| {
                let count = count.map_or(0.0, |count| count.to_string().len() as f32 * 7.0 + 4.0);
                measure(label, 12.0, window, cx).ceil() + count + SEGMENT
            })
            .sum();
        let counted = need + 4.0 <= self.tree_width - 16.0;
        self::segments(cx)
            .children(
                segments
                    .into_iter()
                    .enumerate()
                    .map(|(ix, (count, lens, label))| {
                        let chosen = self.lens == lens;
                        let tip = match count {
                            None => Some(copy.t("lens.testHidden")),
                            Some(count) if !counted => Some(format!("{label} {count}").into()),
                            Some(_) => None,
                        };
                        segment(
                            ("changes-lens", ix).into(),
                            label,
                            count,
                            counted,
                            chosen,
                            cx,
                        )
                        .children(tip.map(|tip| {
                            hint(format!("changes-lens-tip-{ix}"), tip, Side::Bottom).delay(500)
                        }))
                        .when(count.is_some(), |segment| {
                            segment.on_click(cx.listener(move |view, _, _, cx| {
                                view.choose_lens(lens.clone(), cx);
                            }))
                        })
                    }),
            )
            .into_any_element()
    }

    /// What the narrow toolbar has no room for.
    fn options_menu(
        &self,
        folded: usize,
        any_open: bool,
        has_files: bool,
        copy: ForgeCopy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let expand = menu::row(
            "changes-option-expand",
            "",
            copy.t(expansion_key(any_open)),
            Vec::new(),
            has_files.then_some(menu::Tone::Normal),
            cx,
        )
        .when(has_files, |row| {
            row.on_click(cx.listener(|view, _, _, cx| {
                view.open = None;
                view.toggle_all(cx);
            }))
        });
        let refresh = (self.session.is_some() && folded >= 3).then(|| {
            menu::row(
                "changes-option-refresh",
                "",
                copy.t("diff.refresh"),
                Vec::new(),
                Some(menu::Tone::Normal),
                cx,
            )
            .on_click(cx.listener(|view, _, _, cx| {
                view.open = None;
                view.refresh(cx);
            }))
        });
        menu::surface(cx)
            .children(refresh)
            .child(expand)
            .child(
                menu::choice(
                    "changes-option-split",
                    "",
                    copy.t("diff.splitAria"),
                    self.split,
                    cx,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    view.open = None;
                    view.toggle_split(cx);
                })),
            )
            .child(
                menu::choice(
                    "changes-option-wrap",
                    "",
                    copy.t("diff.wrapAria"),
                    self.wrap,
                    cx,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    view.open = None;
                    view.toggle_wrap(cx);
                })),
            )
            .when(
                folded >= 2
                    && self.filters.chosen().is_none()
                    && self.filters.available()
                    && self.current().is_some_and(|data| !data.files.is_empty()),
                |card| {
                    card.child(menu::separator(cx))
                        .child(self.filter_rows(copy, cx))
                },
            )
            .when(folded >= 2 && has_files, |card| {
                card.child(menu::separator(cx)).child(
                    menu::choice(
                        "changes-option-tests",
                        "",
                        copy.t("tests.hide"),
                        self.hide_tests,
                        cx,
                    )
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.open = None;
                        view.toggle_tests(cx);
                    })),
                )
            })
            .into_any_element()
    }

    // ---- what the files do not say ----

    pub(super) fn notices(&self, copy: ForgeCopy, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(data) = self.current() else {
            return Vec::new();
        };
        let p = cx.theme().palette;
        let strip = |text| strip(text, p);
        let retry = |id: &'static str, cx: &mut Context<Self>| {
            let view = cx.weak_entity();
            let run: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
                let _ = view.update(cx, |view, cx| view.refresh(cx));
            });
            button(
                id,
                copy.t("retry"),
                ButtonVariant::Outline,
                ButtonSize::Sm,
                None,
                false,
                Some(run),
                cx,
            )
            .into_any_element()
        };
        let mut notices = Vec::new();
        if let (Some(lens), Some((code, message))) = (self.filters.chosen(), &self.filters.failure)
        {
            let stale = code == "forgePanel/lens-stale";
            let label = match code.as_str() {
                "forgePanel/lens-stale" => "filterLens.stale",
                "forgePanel/lens-interrupted" => "filterLens.interrupted",
                _ => "filterLens.failed",
            };
            let text = copy.t_with(label, &[("lens", lens), ("message", message)]);
            let mut row = strip(text);
            for (clear, id, label) in [
                (
                    false,
                    "changes-filter-retry",
                    if stale { "diff.refresh" } else { "retry" },
                ),
                (true, "changes-filter-clear", "filterLens.clear"),
            ] {
                let owner = cx.weak_entity();
                let run: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
                    let _ = owner.update(cx, |view, cx| {
                        if clear {
                            view.choose_filter(None, cx);
                        } else if stale {
                            view.refresh(cx);
                        } else {
                            view.filters.failure = None;
                            cx.notify();
                        }
                    });
                });
                row = row.child(button(
                    id,
                    copy.t(label),
                    ButtonVariant::Outline,
                    ButtonSize::Sm,
                    None,
                    false,
                    Some(run),
                    cx,
                ));
            }
            notices.push(row.into_any_element());
        }
        if let Some((_, failure)) = self.failure.as_ref().filter(|(key, _)| *key == data.key) {
            let action = if self.base_failed() {
                let view = cx.weak_entity();
                let run: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
                    let _ = view.update(cx, |view, cx| view.use_automatic_base(cx));
                });
                Some(
                    button(
                        "changes-notice-automatic-base",
                        copy.t("diff.useAutomaticBase"),
                        ButtonVariant::Outline,
                        ButtonSize::Sm,
                        None,
                        false,
                        Some(run),
                        cx,
                    )
                    .into_any_element(),
                )
            } else if self.head_missing() {
                let view = cx.weak_entity();
                let run: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
                    let _ = view.update(cx, |view, cx| view.back_to_own_head(cx));
                });
                Some(
                    button(
                        "changes-notice-head-back",
                        copy.t("diff.head.back"),
                        ButtonVariant::Outline,
                        ButtonSize::Sm,
                        None,
                        false,
                        Some(run),
                        cx,
                    )
                    .into_any_element(),
                )
            } else {
                failure.retry().then(|| retry("changes-notice-retry", cx))
            };
            notices.push(
                strip(self.failure_text(*failure, copy))
                    .children(action)
                    .into_any_element(),
            );
        }
        if data.ahead > 0 {
            let count = data.ahead.to_string();
            notices.push(strip(copy.t_with("diff.stale", &[("count", &count)])).into_any_element());
        }
        if data.omitted > 0 {
            let count = data.omitted.to_string();
            let text = copy.t_with("diff.omitted", &[("count", &count)]);
            notices.push(strip(text).into_any_element());
        }
        if let Some(message) = self.viewed.failure() {
            let params = [("forge", self.forge(copy)), ("message", message.to_owned())];
            let params = params.each_ref().map(|(key, value)| (*key, value.as_str()));
            notices.push(
                strip(copy.t_with("viewed.readFailed", &params))
                    .child(retry("changes-marks-retry", cx))
                    .into_any_element(),
            );
        }
        if let Some(message) = self.threads.failure() {
            notices.push(
                strip(copy.t_with("thread.loadFailed", &[("message", &message)]))
                    .child(retry("changes-threads-retry", cx))
                    .into_any_element(),
            );
        }
        notices
    }
}

/// A line above the files that says what is wrong with them.
pub(super) fn strip(text: SharedString, p: dsh_ui_prelude::Palette) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .px(px(14.0))
        .py(px(8.0))
        .border_b(hairline())
        .border_color(p.alias_border_l3)
        .bg(p.alias_card_fill)
        .text_color(p.alias_label_secondary)
        .child(
            icon("info-outline")
                .size(14.0)
                .color(p.alias_label_secondary),
        )
        .child(div().flex_1().min_w_0().child(text))
}

fn lens_key(lens: &ChangesLens) -> &'static str {
    LENSES
        .iter()
        .find(|(known, _)| known == lens)
        .map_or("lens.all", |(_, key)| key)
}

fn expansion_key(any_open: bool) -> &'static str {
    if any_open {
        "diff.collapseAll"
    } else {
        "diff.expandAll"
    }
}

pub(super) fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

fn commits_label(chosen: &Chosen, copy: ForgeCopy) -> SharedString {
    match chosen {
        Chosen::All => copy.t("commits.all"),
        Chosen::UpTo(commit) => short(commit).into(),
        Chosen::Range(range) if range.from == range.to => short(&range.from).into(),
        Chosen::Range(range) => copy.t_with(
            "commits.range",
            &[("from", &short(&range.from)), ("to", &short(&range.to))],
        ),
    }
}

/// The track that holds choices side by side.
pub(super) fn segments(cx: &App) -> gpui::Div {
    div()
        .flex()
        .gap(px(2.0))
        .w_full()
        .h(px(28.0))
        .p(px(2.0))
        .rounded(px(radius::MD))
        .bg(cx.theme().palette.alias_interactive_bg_hover)
}

/// One choice of a track. Without a count it cannot be chosen.
pub(super) fn segment(
    id: gpui::ElementId,
    label: SharedString,
    count: Option<usize>,
    counted: bool,
    chosen: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    let p = theme.palette;
    let soft = theme.elevation_soft(p.alias_border_l1);
    let ink = match (chosen, count) {
        (_, None) => p.alias_label_tertiary,
        (true, _) => p.alias_label_primary,
        (false, _) => p.alias_label_secondary,
    };
    div()
        .id(id)
        .relative()
        .flex()
        .flex_auto()
        .min_w_0()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .px(px(4.0))
        .rounded(px(radius::SM))
        .text_color(ink)
        .when(chosen, |segment| {
            segment.bg(p.alias_bg_layer_1).shadow(soft)
        })
        .when(count.is_some(), |segment| {
            segment
                .cursor_pointer()
                .hover(move |style| style.text_color(p.alias_label_primary))
        })
        .child(div().min_w_0().child(truncated(label)))
        .children(count.filter(|_| counted).map(|count| {
            div()
                .flex_none()
                .text_size(px(11.0))
                .text_color(p.alias_label_tertiary)
                .child(count.to_string())
        }))
}

/// A 28px button that holds one glyph. `pressed` shows it switched on.
pub(super) fn glyph_button(
    id: SharedString,
    glyph: &'static str,
    pressed: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    turned_button(id, glyph, 0.0, pressed, cx)
}

/// A glyph button whose glyph is turned clockwise by `degrees`.
fn turned_button(
    id: SharedString,
    glyph: &'static str,
    degrees: f32,
    pressed: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let ink = if pressed {
        p.alias_label_primary
    } else {
        p.alias_label_secondary
    };
    glyph_seat(id, pressed, cx).child(icon(glyph).size(15.0).rotate(degrees).color(ink))
}

/// A glyph button without its glyph.
fn glyph_seat(id: SharedString, pressed: bool, cx: &App) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .when(pressed, |tool| tool.bg(p.alias_interactive_bg_hover))
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_toolbar_folds_only_as_far_as_it_must() {
        let widths = [500.0, 360.0, 240.0, 210.0];
        assert_eq!(fold(widths, 500.0), 0);
        assert_eq!(fold(widths, 499.0), 1);
        assert_eq!(fold(widths, 300.0), 2);
        assert_eq!(fold(widths, 239.0), 3);
        assert_eq!(fold(widths, 100.0), 3, "nothing is left to fold");
    }
}
