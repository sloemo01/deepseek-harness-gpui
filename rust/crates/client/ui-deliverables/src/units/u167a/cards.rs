//! Native turn-tail changed-files and delivered-file cards.

use std::{rc::Rc, time::Duration};

use dsh_prelude::futures::future::LocalBoxFuture;

use crate::units::u167a::foundation::{
    ActiveTheme, FocusRing, InputModality, Locale,
    gpui::{
        Animation, AnimationExt, AnyElement, App, ClickEvent, Context, ElementId, Entity,
        FocusHandle, KeyDownEvent, MouseButton, Render, SharedString, Timer, Window, div,
        prelude::*, px,
    },
    icon,
};

use super::{
    diff::{ChangesDiffState, DiffHighlighter, FileDiffView, Retry},
    host::{PresentedHostState, PresentedOpenPhase},
    locales,
    turn::PresentedPath,
    wire::{
        ChangesSummary, WorkspaceChangedFile, basename, file_extension, grouped_count,
        resolve_workspace_path,
    },
};

pub const COLLAPSED_ROWS: usize = 4;
pub const COLLAPSED_PRESENTED_COUNT: usize = 4;
/// Hover dwell shared by every changed-file preview anchor.
pub const PREVIEW_OPEN_DELAY_MS: u64 = 500;

pub type OpenReview = Rc<dyn Fn(usize, &mut Window, &mut App)>;
pub type LoadChangesDiff = Rc<dyn Fn(i64, usize)>;
pub type DiffStateAt = Rc<dyn Fn(i64, usize) -> Option<ChangesDiffState>>;
pub type OpenPreview = Rc<dyn Fn(String, &mut Window, &mut App)>;
/// Execute one delivery's native action through its authorized Session event
/// coordinates. This is the callback `openPresented` closes over in the oracle;
/// the per-file `onAction` owner member derives from it.
pub type OpenPresented = Rc<
    dyn Fn(
        String,
        i64,
        i64,
        super::wire::PresentedAction,
        Option<String>,
    ) -> LocalBoxFuture<'static, super::host::PresentedOpenOutcome>,
>;
pub type ReloadPresentedHost = Rc<dyn Fn(&mut Window, &mut App)>;
pub type RenderFileActions =
    Rc<dyn Fn(super::review::FileActionOwner, &mut Window, &mut App) -> AnyElement>;
/// Native adapter for the oracle file context-menu trigger. The point is the
/// pointer's window coordinate; keyboard-triggered menus are the integration's
/// responsibility because GPUI has no DOM contextmenu event.
pub type OpenFileContextMenu = Rc<
    dyn Fn(
        String,
        crate::units::u167a::foundation::gpui::Point<crate::units::u167a::foundation::gpui::Pixels>,
        &mut Window,
        &mut App,
    ),
>;

/// Compact product tooltip matching the shared primitive surface.
pub struct TextTooltip(pub SharedString);

impl Render for TextTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.theme().palette;
        div()
            .rounded(px(8.0))
            .max_w(px(360.0))
            .px(px(8.0))
            .py(px(4.0))
            .text_size(px(12.0))
            .bg(palette.alias_tooltip_bg)
            .text_color(palette.alias_tooltip_label)
            .child(self.0.clone())
    }
}

use dsh_client_ui_primitives::units::u129a::{
    ButtonKind, ButtonSize, FileTypeIcon, button,
    classify_file_type as classify_primitive_file_type,
    geometry::{POINTER_GRACE_MS, PREVIEW_FADE_MS},
};
pub use dsh_client_ui_primitives::units::u129a::{CodeFileType, FileType};

/// Exact path classification of the oracle `FileTypeIcon`: detailed code
/// filename/prefix/suffix/extension rules precede the traditional document
/// types. The optional project-file context is absent here exactly as in the
/// oracle delivery and changed-file call sites.
pub fn classify_file_type(path: &str) -> FileType {
    classify_primitive_file_type(path, None)
}

fn file_type_icon(path: &str, size: f32, cx: &App) -> AnyElement {
    FileTypeIcon::path(path)
        .size(size)
        .render(cx)
        .into_any_element()
}

fn exact_file_type_kind_icon(kind: FileType, size: f32, cx: &App) -> AnyElement {
    FileTypeIcon::kind(kind)
        .size(size)
        .render(cx)
        .into_any_element()
}

fn count_pair(added: i64, deleted: i64, locale: Locale, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .gap(px(6.0))
        .child(
            div()
                .text_color(p.alias_state_success_primary)
                .child(locales::tr(
                    locale,
                    "changes.added",
                    &[("count", grouped_count(added))],
                )),
        )
        .child(
            div()
                .text_color(p.alias_state_error_primary)
                .child(locales::tr(
                    locale,
                    "changes.deleted",
                    &[("count", grouped_count(deleted))],
                )),
        )
        .into_any_element()
}

fn file_counts(file: &WorkspaceChangedFile, locale: Locale, cx: &App) -> AnyElement {
    if file.binary {
        return div()
            .child(locales::message(locale, "changes.binary"))
            .into_any_element();
    }
    if file.oversized {
        return div()
            .child(locales::message(locale, "changes.oversized"))
            .into_any_element();
    }
    count_pair(file.added, file.deleted, locale, cx)
}

/// The changed-files card. Hovering a header/row for 500ms opens its native
/// preview overlay; moving away cancels dwell or dismisses the card.
pub struct ChangedFilesCard {
    pub seq: i64,
    pub summary: ChangesSummary,
    pub locale: Locale,
    expanded: bool,
    preview_index: Option<usize>,
    preview_generation: u64,
    close_generation: u64,
    fade_generation: u64,
    preview_closing: bool,
    preview_inside: bool,
    preview_entity: Option<Entity<FileDiffView>>,
    preview_entity_index: Option<usize>,
    header_hovered: bool,
    focus_handles: std::collections::HashMap<String, FocusHandle>,
    open_review: OpenReview,
    load_diff: LoadChangesDiff,
    diff_state: DiffStateAt,
    highlighter: Option<DiffHighlighter>,
}

impl ChangedFilesCard {
    pub fn new(
        seq: i64,
        summary: ChangesSummary,
        locale: Locale,
        open_review: OpenReview,
        load_diff: LoadChangesDiff,
        diff_state: DiffStateAt,
        highlighter: Option<DiffHighlighter>,
    ) -> Self {
        Self {
            seq,
            summary,
            locale,
            expanded: false,
            preview_index: None,
            preview_generation: 0,
            close_generation: 0,
            fade_generation: 0,
            preview_closing: false,
            preview_inside: false,
            preview_entity: None,
            preview_entity_index: None,
            header_hovered: false,
            focus_handles: std::collections::HashMap::new(),
            open_review,
            load_diff,
            diff_state,
            highlighter,
        }
    }

    fn focus_handle(&mut self, key: String, cx: &mut Context<Self>) -> FocusHandle {
        self.focus_handles
            .entry(key)
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    fn cancel_close(&mut self) {
        self.close_generation = self.close_generation.wrapping_add(1);
        self.fade_generation = self.fade_generation.wrapping_add(1);
        self.preview_closing = false;
    }

    fn arm_preview(&mut self, index: usize, cx: &mut Context<Self>) {
        self.cancel_close();
        if self.preview_index == Some(index) {
            cx.notify();
            return;
        }
        self.preview_generation = self.preview_generation.wrapping_add(1);
        let generation = self.preview_generation;
        let load = self.load_diff.clone();
        let seq = self.seq;
        cx.spawn(async move |this, cx| {
            Timer::after(Duration::from_millis(PREVIEW_OPEN_DELAY_MS)).await;
            let _ = this.update(cx, |card, cx| {
                if card.preview_generation == generation {
                    card.preview_index = Some(index);
                    card.preview_closing = false;
                    load(seq, index);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Begin the variant-aware close: the preview remains mounted for its
    /// 100ms opacity fade, exactly as the oracle HoverCard does.
    fn cancel_preview(&mut self, cx: &mut Context<Self>) {
        self.preview_generation = self.preview_generation.wrapping_add(1);
        self.close_generation = self.close_generation.wrapping_add(1);
        self.preview_inside = false;
        if self.preview_index.is_some() && !self.preview_closing {
            self.preview_closing = true;
            self.fade_generation = self.fade_generation.wrapping_add(1);
            let generation = self.fade_generation;
            cx.spawn(async move |this, cx| {
                Timer::after(Duration::from_millis(PREVIEW_FADE_MS)).await;
                let _ = this.update(cx, |card, cx| {
                    if card.fade_generation == generation && card.preview_closing {
                        card.preview_index = None;
                        card.preview_closing = false;
                        cx.notify();
                    }
                });
            })
            .detach();
            cx.notify();
        }
    }

    /// The oracle closes on pointer leave only after the shared 200ms pointer
    /// grace, so the 8px gap between a row/header and the absolutely positioned
    /// card does not make the preview unreachable.
    fn schedule_close_preview(&mut self, cx: &mut Context<Self>) {
        self.close_generation = self.close_generation.wrapping_add(1);
        let generation = self.close_generation;
        cx.spawn(async move |this, cx| {
            Timer::after(Duration::from_millis(POINTER_GRACE_MS)).await;
            let _ = this.update(cx, |card, cx| {
                if card.close_generation == generation && !card.preview_inside {
                    card.cancel_preview(cx);
                }
            });
        })
        .detach();
    }

    fn retain_preview(&mut self) {
        self.preview_inside = true;
        self.cancel_close();
    }

    fn leave_preview(&mut self, cx: &mut Context<Self>) {
        self.preview_inside = false;
        self.schedule_close_preview(cx);
    }

    fn set_header_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.header_hovered != hovered {
            self.header_hovered = hovered;
            cx.notify();
        }
    }
}

impl Render for ChangedFilesCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let ty = theme.typography.clone();
        let locale = self.locale;
        let file_count = self.summary.files.len();
        let foldable_count = file_count > COLLAPSED_ROWS;
        let visible_row_count = if foldable_count && !self.expanded {
            COLLAPSED_ROWS.min(file_count)
        } else {
            file_count
        };
        let header_focus = self.focus_handle("header".into(), cx);
        let row_focuses = (0..visible_row_count)
            .map(|index| self.focus_handle(format!("row-{index}"), cx))
            .collect::<Vec<_>>();
        let toggle_focus = foldable_count.then(|| self.focus_handle("toggle".into(), cx));
        let single = (self.summary.total == 1)
            .then(|| self.summary.files.first())
            .flatten();
        let foldable = self.summary.files.len() > COLLAPSED_ROWS;
        let rows = if foldable && !self.expanded {
            &self.summary.files[..COLLAPSED_ROWS.min(self.summary.files.len())]
        } else {
            self.summary.files.as_slice()
        };
        let title = if let Some(file) = single {
            locales::tr(
                locale,
                "changes.singleTitle",
                &[("name", basename(&file.path).to_owned())],
            )
        } else {
            locales::tr(
                locale,
                "changes.title",
                &[("count", self.summary.total.to_string())],
            )
        };
        let stat = single.map_or_else(
            || count_pair(self.summary.added, self.summary.deleted, locale, cx),
            |file| file_counts(file, locale, cx),
        );
        let open_review = self.open_review.clone();
        let header_keyboard_focused = header_focus.is_focused(window)
            && InputModality::current(cx) == InputModality::Keyboard;
        let key_open_review = open_review.clone();
        let mut header = div()
            .id("changed-files-header")
            .flex()
            .items_center()
            .gap(px(10.0))
            .w_full()
            .min_w_0()
            .h(px(60.0))
            .px(px(10.0))
            .py(px(8.0))
            .bg(p.alias_card_fill)
            .cursor_pointer()
            .track_focus(&header_focus)
            .tab_index(0)
            .focus_ring(cx);
        // `button.header` fades `background-color` over 120 ms.
        let mut header = dsh_ui_prelude::hover_fade::fade_bg(header, "changed-files-header", p.alias_card_fill.into(), p.alias_card_fill_hover.into(), 120, window)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(40.0))
                    .rounded(px(10.0))
                    .border(px(0.5))
                    .border_color(p.alias_border_l1)
                    .bg(p.alias_card_tile_fill)
                    .child(if single.is_some() {
                        file_type_icon(&single.expect("single checked").path, 20.0, cx)
                            .into_any_element()
                    } else {
                        exact_file_type_kind_icon(FileType::Code, 20.0, cx)
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.0))
                            .font_weight(crate::units::u167a::foundation::gpui::FontWeight::MEDIUM)
                            .line_height(px(20.0))
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .text_size(px(10.0))
                            .line_height(px(16.0))
                            .font_family(ty.code_family.clone())
                            .text_color(p.alias_label_tertiary)
                            .child(if self.header_hovered || header_keyboard_focused {
                                div()
                                    .child(locales::message(locale, "presented.preview"))
                                    .into_any_element()
                            } else {
                                stat
                            }),
                    ),
            )
            .on_click(move |_, window, cx| open_review(0, window, cx))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.cancel_preview(cx);
                    return;
                }
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    window.prevent_default();
                    cx.stop_propagation();
                    key_open_review(0, window, cx);
                }
            }));
        let single_header = single.is_some();
        header = header.on_hover(cx.listener(move |this, over: &bool, window, cx| {
            this.set_header_hovered(*over, cx);
            if single_header {
                if *over {
                    this.preview_inside = false;
                    this.arm_preview(0, cx);
                } else {
                    this.schedule_close_preview(cx);
                }
            }
            let _ = window;
        }));
        let mut card = div()
            .relative()
            .flex()
            .flex_col()
            .min_w_0()
            .mt(px(4.0))
            .overflow_hidden()
            .border(px(0.5))
            .border_color(if single.is_some() {
                p.alias_border_l1
            } else {
                p.alias_border_l2
            })
            .rounded(px(16.0))
            .bg(p.alias_bg_layer_1)
            .text_color(p.alias_label_primary)
            .font_family(ty.text_family.clone())
            .child(header);
        if single.is_none() {
            let mut list = div()
                .flex()
                .flex_col()
                .border_t(px(0.5))
                .border_color(p.alias_border_l2);
            for (index, file) in rows.iter().enumerate() {
                let open_review = self.open_review.clone();
                let row_focus = row_focuses[index].clone();
                let key_open_review = open_review.clone();
                list = list.child(
                    div()
                        .id(("changed-file-row", index))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .w_full()
                        .min_w_0()
                        .min_h(px(24.0))
                        .pl(px(14.0))
                        .pr(px(18.0))
                        .py(px(7.0))
                        .text_size(px(11.0))
                        .line_height(px(18.0))
                        .font_family(ty.code_family.clone())
                        .text_color(p.alias_label_tertiary)
                        .cursor_pointer()
                        .track_focus(&row_focus)
                        .tab_index(0)
                        .focus_ring(cx)
                        .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_family(ty.text_family.clone())
                                .text_size(px(12.0))
                                .child(file.display.clone()),
                        )
                        .child(file_counts(file, locale, cx))
                        .on_click(move |_, window, cx| open_review(index, window, cx))
                        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key == "escape" {
                                window.prevent_default();
                                cx.stop_propagation();
                                this.cancel_preview(cx);
                                return;
                            }
                            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                window.prevent_default();
                                cx.stop_propagation();
                                key_open_review(index, window, cx);
                            }
                        }))
                        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                            if *over {
                                this.preview_inside = false;
                                this.arm_preview(index, cx);
                            } else {
                                this.schedule_close_preview(cx);
                            }
                        })),
                );
            }
            card = card.child(list);
        }
        if foldable {
            let expanded = self.expanded;
            let toggle_focus = toggle_focus.expect("foldable toggle focus initialized");
            card = card.child(
                div()
                    .id("changed-files-toggle")
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .w_full()
                    .pl(px(14.0))
                    .pr(px(18.0))
                    .py(px(10.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .cursor_pointer()
                    .track_focus(&toggle_focus)
                    .tab_index(0)
                    .focus_ring(cx)
                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    .child(if expanded {
                        locales::message(locale, "changes.collapse").to_owned()
                    } else {
                        locales::tr(
                            locale,
                            "changes.all",
                            &[("count", self.summary.files.len().to_string())],
                        )
                    })
                    .child(
                        icon(if expanded {
                            "chevron-up-outline"
                        } else {
                            "chevron-down-outline"
                        })
                        .size(14.0),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.expanded = !this.expanded;
                        cx.notify();
                    }))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.expanded = !this.expanded;
                            cx.notify();
                        }
                    })),
            );
        }
        if let Some(index) = self.preview_index {
            let file = &self.summary.files[index.min(self.summary.files.len().saturating_sub(1))];
            let display = resolve_workspace_path(Some(&self.summary.cwd), &file.path);
            let state = (self.diff_state)(self.seq, index);
            let retry: Retry = {
                let load = self.load_diff.clone();
                let seq = self.seq;
                Rc::new(move |_, _| load(seq, index))
            };
            if self.preview_entity_index != Some(index) || self.preview_entity.is_none() {
                self.preview_entity = Some(cx.new(|_| {
                    FileDiffView::new(
                        state.clone(),
                        false,
                        false,
                        retry,
                        locale,
                        self.highlighter.clone(),
                    )
                }));
                self.preview_entity_index = Some(index);
            }
            let preview_entity = self
                .preview_entity
                .as_ref()
                .expect("preview entity initialized")
                .clone();
            preview_entity.update(cx, |view, cx| view.set_state(state, cx));
            let mut preview = div()
                .id("changed-file-hover-preview")
                .absolute()
                .left(px(24.0))
                .right(px(24.0))
                .top(px(if single.is_some() {
                    68.0
                } else {
                    60.0 + (index as f32 + 1.0) * 24.0 + 8.0
                }))
                .max_h(px(420.0))
                .overflow_hidden()
                .rounded(px(16.0))
                .bg(p.alias_bg_layer_1)
                .shadow(cx.theme().elevation_panel(p.alias_border_l2))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(6.0))
                        .h(px(38.0))
                        .pl(px(8.0))
                        .pr(px(6.0))
                        .border_b(px(0.5))
                        .border_color(p.alias_border_l3)
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .font_family(ty.code_family.clone())
                                .text_size(px(12.0))
                                .line_height(px(20.0))
                                .text_color(p.alias_label_tertiary)
                                .child(display),
                        ),
                )
                .child(preview_entity);
            preview = preview.on_hover(cx.listener(|this, over: &bool, _, cx| {
                if *over {
                    this.retain_preview();
                } else {
                    this.leave_preview(cx);
                }
            }));
            let closing = self.preview_closing;
            let base_id: ElementId = ("changed-file-preview", index).into();
            let animation_id: ElementId = (base_id, if closing { "close" } else { "open" }).into();
            let preview = preview.with_animation(
                animation_id,
                Animation::new(Duration::from_millis(PREVIEW_FADE_MS)),
                move |preview, delta| preview.opacity(if closing { 1.0 - delta } else { delta }),
            );
            card =
                card.child(crate::units::u167a::foundation::gpui::deferred(preview).priority(20));
        }
        card
    }
}

fn card_description(description: Option<&str>, fallback: String) -> String {
    let Some(description) = description else {
        return fallback;
    };
    let mut text = description.to_owned();
    for (open, close) in [('(', ')'), ('（', '）')] {
        let end = text.trim_end();
        let Some(close_at) = end.rfind(close) else {
            continue;
        };
        if close_at != end.len() - close.len_utf8() {
            continue;
        }
        let before_close = &end[..close_at];
        let Some(open_at) = before_close.rfind(open) else {
            continue;
        };
        let inside = &before_close[open_at + open.len_utf8()..];
        if inside.contains(open) || inside.contains(close) {
            continue;
        }
        text = before_close[..open_at].trim_end().to_owned();
        break;
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        fallback
    } else {
        trimmed.to_owned()
    }
}

pub struct DeliveredFilesCard {
    pub files: Vec<PresentedPath>,
    pub session_id: String,
    pub cwd: Option<String>,
    pub host: PresentedHostState,
    pub phases: std::collections::HashMap<String, PresentedOpenPhase>,
    pub locale: Locale,
    expanded: bool,
    narrow: bool,
    hovered_file: Option<(i64, i64)>,
    focus_handles: std::collections::HashMap<(i64, i64), FocusHandle>,
    toggle_focus: Option<FocusHandle>,
    open_preview: OpenPreview,
    open_presented: OpenPresented,
    reload_host: Option<ReloadPresentedHost>,
    render_actions: Option<RenderFileActions>,
    context_menu: Option<OpenFileContextMenu>,
}

impl DeliveredFilesCard {
    pub fn new(
        files: Vec<PresentedPath>,
        session_id: String,
        cwd: Option<String>,
        host: PresentedHostState,
        phases: std::collections::HashMap<String, PresentedOpenPhase>,
        locale: Locale,
        open_preview: OpenPreview,
        open_presented: OpenPresented,
        render_actions: Option<RenderFileActions>,
    ) -> Self {
        Self {
            files,
            session_id,
            cwd,
            host,
            phases,
            locale,
            expanded: false,
            narrow: false,
            hovered_file: None,
            focus_handles: std::collections::HashMap::new(),
            toggle_focus: None,
            open_preview,
            open_presented,
            reload_host: None,
            render_actions,
            context_menu: None,
        }
    }

    pub fn with_reload_host(mut self, reload: Option<ReloadPresentedHost>) -> Self {
        self.reload_host = reload;
        self
    }

    pub fn with_context_menu(mut self, open: Option<OpenFileContextMenu>) -> Self {
        self.context_menu = open;
        self
    }
}

impl Render for DeliveredFilesCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let ty = theme.typography.clone();
        let locale = self.locale;
        let weak = cx.weak_entity();
        let width_probe = div()
            .absolute()
            .left_0()
            .right_0()
            .h(px(1.0))
            .opacity(0.0)
            .on_children_prepainted(move |bounds, window, cx| {
                let Some(bounds) = bounds.first().copied() else {
                    return;
                };
                let weak = weak.clone();
                window.defer(cx, move |_, cx| {
                    let _ = weak.update(cx, |card, cx| {
                        let width: f32 = bounds.size.width.into();
                        let narrow = width <= 620.0;
                        if card.narrow != narrow {
                            card.narrow = narrow;
                            cx.notify();
                        }
                    });
                });
            })
            .child(div().size_full());
        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .w_full()
            .min_w_0()
            .mt(px(4.0))
            .font_family(ty.text_family.clone())
            .child(width_probe);
        if matches!(self.host, PresentedHostState::Error) {
            root = root.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_secondary)
                    .child(locales::message(locale, "presented.hostError"))
                    .when_some(self.reload_host.clone(), |row, reload| {
                        row.child(button(
                            "presented-host-retry",
                            ButtonKind::Ghost,
                            ButtonSize::Small,
                            locales::message(locale, "presented.retry"),
                            Some(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                reload(window, cx)
                            }),
                            cx,
                        ))
                    }),
            );
        } else if matches!(&self.host, PresentedHostState::Host(host) if !host.available) {
            root = root.child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_secondary)
                    .child(locales::message(locale, "presented.unavailable")),
            );
        }
        let collapsible = self.files.len() > COLLAPSED_PRESENTED_COUNT;
        let files = if collapsible && !self.expanded {
            &self.files[..COLLAPSED_PRESENTED_COUNT]
        } else {
            self.files.as_slice()
        };
        let mut grid = div()
            .grid()
            .grid_cols(if self.files.len() == 1 || self.narrow {
                1
            } else {
                2
            })
            .gap(px(10.0))
            .min_w_0();
        for file in files {
            let url = super::wire::presented_file_url(&self.session_id, file.seq, file.index);
            let phase = self.phases.get(&url).copied();
            let name = basename(&file.path).to_owned();
            let extension = file_extension(&name).to_uppercase();
            let metadata = if extension.is_empty() {
                locales::message(locale, "presented.file").to_owned()
            } else {
                extension
            };
            let host_manager = match &self.host {
                PresentedHostState::Host(host) => host.file_manager,
                _ => None,
            };
            let status = if phase.is_none() {
                card_description(file.description.as_deref(), metadata)
            } else {
                let key = match (phase, host_manager) {
                    (Some(PresentedOpenPhase::Opening), _) => "presented.opening",
                    (
                        Some(PresentedOpenPhase::Revealing),
                        Some(super::wire::FileManager::Directory) | None,
                    ) => "presented.directoryOpening",
                    (Some(PresentedOpenPhase::Revealing), _) => "presented.revealing",
                    (Some(PresentedOpenPhase::Error), _) => "presented.error",
                    (
                        Some(PresentedOpenPhase::RevealError),
                        Some(super::wire::FileManager::Directory) | None,
                    ) => "presented.directoryError",
                    (Some(PresentedOpenPhase::RevealError), _) => "presented.revealError",
                    (Some(PresentedOpenPhase::NativeUnavailable), _) => {
                        "presented.nativeUnavailable"
                    }
                    (None, _) => unreachable!(),
                };
                locales::message(locale, key).to_owned()
            };
            let resolved = resolve_workspace_path(self.cwd.as_deref(), &file.path);
            let open_preview = self.open_preview.clone();
            let preview_path = file.path.clone();
            let error = matches!(
                phase,
                Some(
                    PresentedOpenPhase::Error
                        | PresentedOpenPhase::RevealError
                        | PresentedOpenPhase::NativeUnavailable
                )
            );
            let actions_el = self.render_actions.as_ref().map(|render_actions| {
                let open_presented = self.open_presented.clone();
                let session_id = self.session_id.clone();
                let seq = file.seq;
                let index = file.index;
                let owner = super::review::FileActionOwner {
                    action_url: url,
                    available: matches!(&self.host, PresentedHostState::Host(host) if host.available),
                    pending: matches!(
                        phase,
                        Some(PresentedOpenPhase::Opening | PresentedOpenPhase::Revealing)
                    ),
                    on_action: Rc::new(move |action, application| {
                        open_presented(
                            session_id.clone(),
                            seq,
                            index,
                            action,
                            application,
                        )
                    }),
                };
                render_actions(owner, window, cx)
            });
            let hovered = self.hovered_file == Some((file.seq, file.index));
            let description_text = if phase.is_none() && hovered {
                locales::message(locale, "presented.preview").to_owned()
            } else {
                status
            };
            let file_key = (file.seq, file.index);
            if !self.focus_handles.contains_key(&file_key) {
                self.focus_handles.insert(file_key, cx.focus_handle());
            }
            let focus_handle = self
                .focus_handles
                .get(&file_key)
                .expect("file focus handle initialized")
                .clone();
            let key_open_preview = open_preview.clone();
            let key_preview_path = file.path.clone();
            let card = div()
                .id(("presented-file", (file.seq * 1_000_000 + file.index) as u64))
                .relative()
                .flex()
                .items_center()
                .gap(px(10.0))
                .min_w_0()
                .h(px(60.0))
                .px(px(10.0))
                .py(px(8.0))
                .overflow_hidden()
                .border(px(0.5))
                .border_color(p.alias_border_l1)
                .rounded(px(16.0))
                .bg(p.alias_card_fill)
                .cursor_pointer()
                .track_focus(&focus_handle)
                .tab_index(0)
                .focus_ring(cx);
            // `.file` fades `background-color` over 120 ms.
            let card = dsh_ui_prelude::hover_fade::fade_bg(card, format!("presented-file-{}-{}", file.seq, file.index), p.alias_card_fill.into(), p.alias_card_fill_hover.into(), 120, window)
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(40.0))
                        .rounded(px(10.0))
                        .border(px(0.5))
                        .border_color(p.alias_border_l1)
                        .bg(p.alias_card_tile_fill)
                        .text_color(p.alias_link)
                        .child(file_type_icon(&file.path, 20.0, cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .flex_col()
                                .justify_center()
                                .gap(px(2.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(13.0))
                                        .font_weight(crate::units::u167a::foundation::gpui::FontWeight::MEDIUM)
                                        .line_height(px(20.0))
                                        .child(name),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(10.0))
                                        .line_height(px(16.0))
                                        .text_color(if error { p.alias_state_error_primary } else { p.alias_label_tertiary })
                                        .child(description_text),
                                ),
                        )
                        .when_some(actions_el, |body, actions| {
                            body.child(
                                div()
                                    .id(("presented-actions", (file.seq * 1_000_000 + file.index) as u64))
                                    .flex_none()
                                    .on_click(|_, _, cx| cx.stop_propagation())
                                    .child(actions),
                            )
                        }),
                )
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    let next = if *over { Some(file_key) } else { None };
                    if this.hovered_file != next {
                        this.hovered_file = next;
                        cx.notify();
                    }
                }))
                .on_click(move |_, window, cx| open_preview(preview_path.clone(), window, cx))
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        window.prevent_default();
                        cx.stop_propagation();
                        key_open_preview(key_preview_path.clone(), window, cx);
                    }
                });
            let card = if let Some(open_menu) = self.context_menu.clone() {
                let menu_path = file.path.clone();
                card.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                    cx.stop_propagation();
                    open_menu(menu_path.clone(), event.position, window, cx);
                })
            } else {
                card
            };
            let tooltip_path: SharedString = resolved.clone().into();
            let card =
                card.tooltip(move |_, cx| cx.new(|_| TextTooltip(tooltip_path.clone())).into());
            grid = grid.child(card);
        }
        root = root.child(grid);
        if collapsible {
            let expanded = self.expanded;
            if self.toggle_focus.is_none() {
                self.toggle_focus = Some(cx.focus_handle());
            }
            let toggle_focus = self.toggle_focus.clone().expect("toggle focus initialized");
            root = root.child(
                div()
                    .id("presented-toggle")
                    .mx_auto()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(11.0))
                    .py(px(1.0))
                    .rounded(px(8.0))
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_tertiary)
                    .cursor_pointer()
                    .track_focus(&toggle_focus)
                    .tab_index(0)
                    .focus_ring(cx)
                    .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                    .child(if expanded {
                        locales::message(locale, "presented.collapse").to_owned()
                    } else {
                        locales::tr(
                            locale,
                            "presented.all",
                            &[("count", self.files.len().to_string())],
                        )
                    })
                    .child(
                        icon(if expanded {
                            "chevron-up-outline"
                        } else {
                            "chevron-down-outline"
                        })
                        .size(14.0),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.expanded = !this.expanded;
                        cx.notify();
                    }))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.expanded = !this.expanded;
                            cx.notify();
                        }
                    })),
            );
        }
        root
    }
}

/// Composite turn-tail: changed-files card first when its served summary lists
/// files, then declared deliveries. The integration updates it from the stores.
pub struct DeliverablesTailView {
    pub changes: Option<(i64, Entity<ChangedFilesCard>)>,
    pub delivered: Option<Entity<DeliveredFilesCard>>,
}

impl Render for DeliverablesTailView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .when_some(
                self.changes.as_ref().map(|(_, card)| card.clone()),
                |d, card| d.child(card),
            )
            .when_some(
                self.delivered.as_ref().map(|card| card.clone()),
                |d, card| d.child(card),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_types_match_traditional_oracle_rules() {
        assert_eq!(classify_file_type("x/README"), FileType::Markdown);
        assert_eq!(classify_file_type("x/book.xlsx"), FileType::Excel);
        assert_eq!(classify_file_type("x/page.HTM"), FileType::Html);
        assert_eq!(classify_file_type("x/photo.heic"), FileType::Image);
        assert_eq!(
            classify_file_type("x/main.rs"),
            FileType::Detailed(CodeFileType::Rust)
        );
        assert_eq!(
            classify_file_type("x/index.tsx"),
            FileType::Detailed(CodeFileType::React)
        );
        assert_eq!(
            classify_file_type("x/app.component.ts"),
            FileType::Detailed(CodeFileType::Angular)
        );
        assert_eq!(
            classify_file_type("x/Dockerfile.web"),
            FileType::Detailed(CodeFileType::Docker)
        );
        assert_eq!(
            classify_file_type(".env.production"),
            FileType::Detailed(CodeFileType::Env)
        );
        assert_eq!(
            classify_file_type("x/package.json"),
            FileType::Detailed(CodeFileType::Node)
        );
        assert_eq!(classify_file_type("x/unknown"), FileType::Other);
    }

    #[test]
    fn descriptions_drop_one_trailing_parenthetical() {
        assert_eq!(
            card_description(Some("Report (final)"), "PDF".into()),
            "Report"
        );
        assert_eq!(card_description(Some("（中文）"), "PDF".into()), "PDF");
        assert_eq!(card_description(None, "PDF".into()), "PDF");
        assert_eq!(
            card_description(Some("Report (a) (final)"), "PDF".into()),
            "Report (a)"
        );
        assert_eq!(
            card_description(Some("季度总结（PDF）"), "PDF".into()),
            "季度总结"
        );
    }
}
