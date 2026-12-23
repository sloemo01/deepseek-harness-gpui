//! Native GPUI presentation for the General settings import dialog.

use std::path::PathBuf;


use dsh_ui_prelude::{
    ActiveTheme, FluentBuilder, FocusRing, Palette, div,
    gpui::{
        self, AnyElement, App, AppContext, Context, EventEmitter, FocusHandle, InteractiveElement,
        IntoElement, KeyDownEvent, ParentElement, Render, SharedString,
        StatefulInteractiveElement, Styled, Window, relative,
    },
    icon,
    metrics::radius,
    px,
};

use super::locales::{ImportCopy, file_size_text};
use super::model::{
    DialogState, ImportDialogModel, ImportFile, ImportWorkspace, ProgressValue,
    progress_value, running_text, summary_lines,
};

/// User-visible command emitted by the native importer surface. Integration
/// owns the asynchronous import operation; the view retains exact local UI state.
#[derive(Clone, Debug, PartialEq)]
pub enum ImportUiAction {
    SignIn,
    Drop(PathBuf),
    CloseDialog,
    ChooseFile,
    Submit {
        file: Option<ImportFile>,
        workspace: ImportWorkspace,
    },
    PickWorkspace {
        workspace_id: String,
    },
    PickerOpen(bool),
}

impl EventEmitter<ImportUiAction> for ImportDialogView {}

struct ImportTooltip(SharedString);

impl Render for ImportTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.theme().palette;
        div()
            .rounded(px(radius::SM))
            .max_w(px(360.0))
            .px(px(7.0))
            .py(px(3.0))
            .text_size(px(13.0))
            .line_height(px(20.0))
            .bg(palette.alias_tooltip_bg)
            .text_color(palette.alias_tooltip_label)
            .child(self.0.clone())
    }
}

/// Native dialog state and renderer. The struct is deliberately platform-neutral
/// in its public mutations so tests and future browser/WASM adapters can drive
/// the same state machine without GPUI.
pub struct ImportDialogView {
    pub model: ImportDialogModel,
    pub max_sessions: Option<u64>,
    pub account_offered: bool,
    pub account_selected: bool,
    pub signed_in: bool,
    pub account_name: Option<String>,
    pub contact: Option<String>,
    pub workspaces: Vec<ImportWorkspace>,
    pub copy: ImportCopy,
    dialog_focus: FocusHandle,
    close_focus: FocusHandle,
    file_focus: FocusHandle,
    workspace_focus: FocusHandle,
    initial_focus_done: bool,
}

impl ImportDialogView {
    pub fn new(
        workspaces: Vec<ImportWorkspace>,
        current_session_id: Option<&str>,
        language: &str,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = ImportDialogModel::new(&workspaces, current_session_id);
        Self {
            model,
            max_sessions: None, account_offered: false, account_selected: false,
            signed_in: false, account_name: None, contact: None,
            workspaces,
            copy: ImportCopy::new(language),
            dialog_focus: cx.focus_handle(),
            close_focus: cx.focus_handle().tab_stop(true),
            file_focus: cx.focus_handle().tab_stop(true),
            workspace_focus: cx.focus_handle().tab_stop(true),
            initial_focus_done: false,
        }
    }

    pub fn set_file(&mut self, file: ImportFile, cx: &mut Context<Self>) {
        self.model.choose_file(file);
        cx.notify();
    }

    pub fn set_progress(
        &mut self,
        progress: super::upload::UploadProgress,
        cx: &mut Context<Self>,
    ) {
        self.model.update_progress(progress);
        cx.notify();
    }

    pub fn selected_workspace(&self) -> Option<&ImportWorkspace> {
        self.workspaces
            .iter()
            .find(|workspace| Some(&workspace.workspace_id) == self.model.workspace_id.as_ref())
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.model.close();
        cx.emit(ImportUiAction::CloseDialog);
        cx.notify();
    }

    fn submit_target(&self) -> Option<(Option<ImportFile>, ImportWorkspace)> {
        if self.model.running() {
            return None;
        }
        let file = if self.account_selected && self.account_offered {
            if !self.signed_in { return None; }
            None
        } else { Some(self.model.file.clone()?) };
        let workspace = self.selected_workspace()?.clone();
        Some((file, workspace))
    }

    fn render_close_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.theme().palette;
        div()
            .id("deepseek-chat-import-close")
            .flex_none()
            .size(px(28.0))
            .rounded(px(radius::SM))
            .flex()
            .items_center()
            .justify_center()
            .text_color(palette.alias_label_secondary)
            .cursor_pointer()
            .hover(move |style| style.bg(palette.alias_interactive_bg_hover))
            .track_focus(&self.close_focus)
            .focus_ring_inset(cx)
            .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
            .child(icon("close-outline").size(14.0))
    }

    fn render_outline_button(
        &self,
        id: &'static str,
        label: String,
        enabled: bool,
        small: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        let palette = cx.theme().palette;
        let button = div()
            .id(id)
            .h(px(if small { 28.0 } else { 36.0 }))
            .px(px(if small { 10.0 } else { 14.0 }))
            .rounded(px(if small { radius::SM } else { radius::MD }))
            .border(px(0.5))
            .border_color(palette.alias_border_l3)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .text_size(px(if small { 12.0 } else { 14.0 }))
            .line_height(px(if small { 18.0 } else { 22.0 }))
            .text_color(palette.alias_label_primary);
        let button = if enabled {
            button
                .cursor_pointer()
                .hover(move |style| style.bg(palette.alias_interactive_bg_hover))
                .on_click(cx.listener(move |this, _, _, cx| action(this, cx)))
        } else {
            button.opacity(0.4).cursor_not_allowed()
        };
        button.child(label)
    }

    fn render_primary_button(
        &self,
        id: &'static str,
        label: String,
        enabled: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        let palette = cx.theme().palette;
        let button = div()
            .id(id)
            .h(px(36.0))
            .px(px(14.0))
            .rounded(px(radius::MD))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .text_size(px(14.0))
            .line_height(px(22.0))
            .bg(if enabled {
                palette.alias_button_primary_fill
            } else {
                palette.alias_button_primary_dimmed
            })
            .text_color(palette.alias_label_primary_foreground);
        let button = if enabled {
            button
                .cursor_pointer()
                .hover(move |style| style.bg(palette.alias_button_primary_hover))
                .on_click(cx.listener(move |this, _, _, cx| action(this, cx)))
        } else {
            button.opacity(0.4).cursor_not_allowed()
        };
        button.child(label)
    }

    fn render_source(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let running = self.model.running();
        let card = div().id("deepseek-chat-import-source").w_full().min_h(px(108.0)).px(px(16.0)).py(px(18.0))
            .flex().flex_col().items_center().justify_center().gap(px(2.0)).rounded(px(radius::LG))
            .border(px(0.5)).border_color(p.alias_border_l3).text_size(px(14.0)).line_height(px(20.0));
        let hint = |text: String| div().text_size(px(12.0)).line_height(px(18.0)).text_color(p.alias_label_secondary).child(text);
        if self.account_selected {
            if self.signed_in {
                return card.child(self.account_name.clone().unwrap_or_else(|| self.copy.t("dialog.accountFallback")))
                    .children(self.contact.clone().map(hint)).into_any_element();
            }
            return card.child(self.render_outline_button("chat-import-sign-in", self.copy.t("dialog.signIn"), true, true, cx,
                |_, cx| cx.emit(ImportUiAction::SignIn))).child(hint(self.copy.t("dialog.accountSignedOut"))).into_any_element();
        }
        let dragging = !running && cx.is_dragging::<gpui::ExternalPaths>();
        let card = card.when(!running, |card| card.track_focus(&self.file_focus).focus_ring_inset(cx)
            .on_drop::<gpui::ExternalPaths>(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                cx.stop_propagation();
                if !this.model.running() && !this.account_selected {
                    if let Some(path) = paths.paths().first() { cx.emit(ImportUiAction::Drop(path.clone())); }
                }
            })));
        if !dragging && let Some(file) = &self.model.file {
            return card.child(div().max_w_full().overflow_hidden().whitespace_nowrap().text_ellipsis().child(file.name.clone()))
                .child(hint(file_size_text(file.size))).when(!running, |card| card.child(self.render_outline_button(
                    "deepseek-chat-import-choose-file", self.copy.t("dialog.changeFile"), true, true, cx,
                    |_,cx| cx.emit(ImportUiAction::ChooseFile)))).into_any_element();
        }
        card.cursor_pointer().hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .when(dragging, |card| card.border_color(p.alias_state_business_primary).bg(p.alias_interactive_bg_hover))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ImportUiAction::ChooseFile)))
            .child(icon("upload-outline").medium().size(16.0))
            .child(self.copy.t(if dragging { "dialog.dropActive" } else { "dialog.drop" }))
            .child(hint(self.copy.t("dialog.dropHint"))).into_any_element()
    }

    fn render_workspace_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.model.picker_open {
            return None;
        }
        let palette = cx.theme().palette;
        let rows = self.workspaces.clone();
        let selected = self.model.workspace_id.clone();
        let menu = div()
            .id("deepseek-chat-import-workspace-menu")
            .mt(px(4.0))
            .w_full()
            .max_h(px(244.0))
            .overflow_y_scroll()
            .rounded(px(radius::MD))
            .border(px(0.5))
            .border_color(palette.alias_border_l2)
            .bg(palette.alias_bg_layer_3)
            .shadow(cx.theme().elevation_panel(palette.alias_border_l1))
            .py(px(4.0))
            .children(rows.into_iter().enumerate().map(|(index, workspace)| {
                let id = workspace.workspace_id.clone();
                let is_selected = selected.as_ref() == Some(&workspace.workspace_id);
                div()
                    .id(("deepseek-chat-import-workspace", index))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .cursor_pointer()
                    .bg(if is_selected {
                        palette.alias_interactive_bg_hover
                    } else {
                        gpui::rgba(0)
                    })
                    .hover(move |style| style.bg(palette.alias_interactive_bg_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.pick_workspace(id.clone());
                        cx.emit(ImportUiAction::PickWorkspace {
                            workspace_id: id.clone(),
                        });
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(palette.alias_label_primary)
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(workspace.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(palette.alias_label_secondary)
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(workspace.path.clone()),
                    )
            }))
            .into_any_element();
        Some(menu)
    }

    fn render_workspace_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.theme().palette;
        let running = self.model.running();
        let workspace = self.selected_workspace().cloned();
        let title = workspace
            .as_ref()
            .map(|workspace| workspace.title.clone())
            .unwrap_or_else(|| self.copy.t("dialog.chooseWorkspace").to_owned());
        let path = workspace.as_ref().map(|workspace| workspace.path.clone());
        let button = div()
            .id("deepseek-chat-import-workspace-button")
            .h(px(32.0))
            .px(px(10.0))
            .min_w_0()
            .max_w_full()
            .rounded(px(radius::MD))
            .border(px(0.5))
            .border_color(palette.alias_border_l3)
            .bg(palette.alias_button_elevated_fill)
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_size(px(14.0))
            .line_height(px(22.0))
            .text_color(palette.alias_label_primary)
            .track_focus(&self.workspace_focus)
            .focus_ring_inset(cx);
        let button = if running {
            button.opacity(0.6).cursor_default()
        } else {
            button
                .cursor_pointer()
                .hover(move |style| style.bg(palette.alias_button_floating_hover))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.toggle_picker();
                    cx.emit(ImportUiAction::PickerOpen(this.model.picker_open));
                    cx.notify();
                }))
        };
        let button = button
            .child(icon("folder-close").size(16.0))
            .child(
                div()
                    .id("deepseek-chat-import-workspace-title")
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .when_some(path, |element, path| {
                        element.tooltip(move |_, cx| {
                            cx.new(|_| ImportTooltip(path.clone().into())).into()
                        })
                    })
                    .child(title),
            )
            .child(icon("chevron-down-outline").size(14.0));
        div()
            .relative()
            .min_w_0()
            .child(button)
            .when_some(self.render_workspace_menu(cx), |row, menu| row.child(menu))
    }

    fn render_progress(
        &self,
        progress: super::upload::UploadProgress,
        label: String,
        palette: Palette,
    ) -> AnyElement {
        match progress_value(progress) {
            ProgressValue::Determinate { value, max } => {
                let fraction = if max > 0.0 {
                    (value / max).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                self.render_progress_bar(Some(fraction as f32), label, palette)
            }
            ProgressValue::Indeterminate => self.render_progress_bar(None, label, palette),
        }
    }

    fn render_progress_bar(
        &self,
        fraction: Option<f32>,
        label: String,
        palette: Palette,
    ) -> AnyElement {
        let width = fraction.unwrap_or(0.4).clamp(0.0, 1.0);
        div()
            .id("deepseek-chat-import-progress")
            .h(px(6.0))
            .mt(px(16.0))
            .w_full()
            .rounded(px(3.0))
            .overflow_hidden()
            .bg(palette.alias_bg_layer_3)
            .tooltip(move |_, cx| cx.new(|_| ImportTooltip(label.clone().into())).into())
            .child(
                div()
                    .h_full()
                    .w(relative(width))
                    .rounded(px(3.0))
                    .bg(palette.alias_state_business_primary),
            )
            .into_any_element()
    }

    fn render_modal_chrome(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        body: AnyElement,
        footer: AnyElement,
    ) -> impl IntoElement {
        let palette = cx.theme().palette;
        let card_shadow = cx.theme().elevation_prominent(palette.alias_border_l1);
        let viewport = window.viewport_size();
        let title = self.copy.t("dialog.title").to_owned();
        let close = self.render_close_button(cx).into_any_element();
        let card = div()
            .id("deepseek-chat-import-dialog-card")
            .track_focus(&self.dialog_focus)
            .key_context("DeepseekChatImportDialog")
            .w(px(420.0))
            .max_w((viewport.width - px(48.0)).max(px(0.0)))
            .max_h((viewport.height - px(48.0)).max(px(0.0)))
            .overflow_hidden()
            .rounded(px(radius::PANEL))
            .bg(palette.alias_bg_layer_2)
            .shadow(card_shadow)
            .text_color(palette.alias_label_primary)
            .flex()
            .flex_col()
            .gap(px(20.0))
            .pb(px(24.0))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .id("chat-import-content").min_h_0().overflow_y_scroll()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .px(px(24.0))
                            .pt(px(22.0))
                            .pb(px(12.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .line_height(px(24.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(palette.alias_label_primary)
                                    .child(title),
                            )
                            .child(close),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .mt(px(20.0))
                            .px(px(24.0))
                            .child(body),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .px(px(24.0))
                    .child(footer),
            )
            .into_any_element();

        dsh_ui_prelude::surface::surface("chat-import-mask", dsh_ui_prelude::surface::From::Fade, div()
            .id("deepseek-chat-import-modal-root").occlude()
            .on_drop::<gpui::ExternalPaths>(|_, _, cx| cx.stop_propagation())
            .w(viewport.width)
            .h(viewport.height)
            .bg(palette.alias_bg_mask_1)
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    if this.model.picker_open {
                        this.model.close_picker();
                        cx.emit(ImportUiAction::PickerOpen(false));
                    } else {
                        this.close(cx);
                    }
                    cx.notify();
                }
            }))
            .child(dsh_ui_prelude::surface::surface("chat-import", dsh_ui_prelude::surface::From::Center, card)))
    }

    fn render_done(
        &mut self,
        result: super::wire::DeepseekChatImportResult,
        workspace: String,
        reused_export_at: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let palette = cx.theme().palette;
        let mut lines = summary_lines(&result, &workspace, self.copy);
        if let Some(time) = reused_export_at.and_then(chrono::DateTime::from_timestamp_millis) {
            let time = time.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string();
            lines.push(self.copy.t_with("result.reusedExport", &[("time", &time)]));
        }
        let body = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .text_size(px(14.0))
            .line_height(px(22.0))
            .text_color(palette.alias_label_primary)
            .children(lines.into_iter().map(|line| div().child(line)))
            .into_any_element();
        let footer = self
            .render_primary_button(
                "deepseek-chat-import-done",
                self.copy.t("dialog.done").to_owned(),
                true,
                cx,
                |this, cx| this.close(cx),
            )
            .into_any_element();
        self.render_modal_chrome(window, cx, body, footer)
    }

    fn render_editing_or_running(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if !self.initial_focus_done {
            self.dialog_focus.focus(window);
            self.initial_focus_done = true;
        }
        let palette = cx.theme().palette;
        let running = self.model.running();
        let mut body = div().flex().flex_col().gap(px(16.0));
        if self.account_offered && !running {
            let mut tabs = div().flex().gap(px(6.0)).flex_wrap();
            for (account, id, label) in [(true,"import-account","dialog.sourceAccount"),(false,"import-file","dialog.sourceFile")] {
                let selected = self.account_selected == account;
                tabs = tabs.child(div().id(id).rounded(px(radius::MD)).px(px(10.0)).py(px(6.0)).text_size(px(13.0)).cursor_pointer()
                    .when(selected, |tab| tab.bg(palette.alias_interactive_bg_hover).font_weight(gpui::FontWeight::MEDIUM))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.model.running() {
                            this.account_selected = account;
                            this.model.close_picker();
                            this.model.state = DialogState::default();
                            cx.notify();
                        }
                    })).child(self.copy.t(label)));
            }
            body = body.child(tabs);
        }
        body = body.child(self.render_source(cx));
        match &self.model.state {
            DialogState::Running { progress } => {
                let label = running_text(*progress, self.copy);
                body = body.child(div().text_size(px(13.0)).child(label.clone())
                    .child(self.render_progress(*progress, label, palette)));
                if matches!(progress, super::upload::UploadProgress::Waiting) {
                    body = body.child(div().text_size(px(12.0)).text_color(palette.alias_label_secondary).child(self.copy.t("dialog.waitingExportHint")));
                }
            }
            DialogState::Editing { error } => {
                body = body.child(div().flex().items_center().gap(px(12.0))
                    .child(div().flex_none().text_size(px(13.0)).child(self.copy.t("dialog.workspace")))
                    .child(div().flex_1().min_w_0().child(self.render_workspace_row(cx))))
                    .child(div().flex().flex_col().text_size(px(12.0)).line_height(px(18.0)).text_color(palette.alias_label_secondary)
                        .child(self.copy.t("dialog.oneTimeNote"))
                        .when_some(self.max_sessions, |notes, count| notes.child(self.copy.t_with("dialog.limitNote", &[("count", &count.to_string())]))))
                    .when_some(error.clone(), |body, message| body.child(div().text_size(px(12.0)).text_color(palette.alias_state_error_primary).child(message)));
            }
            DialogState::Done { .. } => unreachable!(),
        }
        let body = body.into_any_element();
        let cancel = self
            .render_outline_button(
                "deepseek-chat-import-cancel",
                self.copy.t("dialog.cancel").to_owned(),
                true,
                false,
                cx,
                |this, cx| this.close(cx),
            )
            .into_any_element();
        let submit_enabled = self.submit_target().is_some();
        let submit = self
            .render_primary_button(
                "deepseek-chat-import-submit",
                self.copy.t("dialog.import"),
                submit_enabled,
                cx,
                |this, cx| {
                    if let Some((file, workspace)) = this.submit_target() {
                        this.model.begin_submit();
                        cx.emit(ImportUiAction::Submit { file, workspace });
                        cx.notify();
                    }
                },
            )
            .into_any_element();
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(cancel)
            .when(!running, |footer| footer.child(submit))
            .into_any_element();
        self.render_modal_chrome(window, cx, body, footer)
    }
}

impl Render for ImportDialogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.model.state.clone() {
            DialogState::Done { result, workspace, reused_export_at } => self
                .render_done(result, workspace, reused_export_at, window, cx)
                .into_any_element(),
            _ => self
                .render_editing_or_running(window, cx)
                .into_any_element(),
        }
    }
}
