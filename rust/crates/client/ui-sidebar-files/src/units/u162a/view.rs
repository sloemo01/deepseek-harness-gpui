//! GPUI file navigator body and search input chrome.

use dsh_client_ui_primitives::units::u129a::FileTypeIcon;
use dsh_ui_prelude::gpui::{
    Context, EventEmitter, FocusHandle, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent,
    Render, SharedString, Window, div, prelude::*, px,
};
use dsh_ui_prelude::locale::Catalog;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Locale, icon};

use super::controller::FilesController;
use super::locales;
use super::model::{EntryKind, match_ranges};
use crate::units::u162c::{
    ExclusionRule, RuleInvalidReason, add_rule, default_rules, default_search_preferences,
    enabled_paths, is_default_rules, remove_rule, set_rule_enabled,
};

fn locale(cx: &dsh_ui_prelude::gpui::App) -> Locale {
    cx.try_global::<Catalog>()
        .map_or(Locale::En, |catalog| catalog.locale())
}

pub fn files_copy(
    cx: &dsh_ui_prelude::gpui::App,
    key: &str,
    args: &[(&str, &str)],
) -> SharedString {
    locales::copy(locale(cx), key, args).into()
}

/// Gesture facts the navigator cannot settle locally. Filesystem mutation and
/// open-in-app behavior belong to the host shell, as they do in the oracle's
/// context-menu service seam.
#[derive(Clone, Debug, PartialEq)]
pub enum FilesNavigatorEvent {
    ContextMenu {
        path: String,
        kind: EntryKind,
        x: f32,
        y: f32,
    },
    /// The failed search's retry control was pressed; the host runs it again.
    RetrySearch,
}

struct Tooltip(SharedString);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .rounded(px(8.))
            .px(px(8.))
            .py(px(4.))
            .text_size(px(12.))
            .bg(p.alias_tooltip_bg)
            .text_color(p.alias_tooltip_label)
            .child(self.0.clone())
    }
}

/// Native file navigator. The controller supplies host-normalized rows; this
/// view owns click selection, disclosure expansion, search editing, keyboard
/// behavior, hover and exact theme layering.
pub struct FilesNavigatorView {
    pub controller: FilesController,
    focus: FocusHandle,
    settings_focus: FocusHandle,
    editing_search: bool,
    editing_rule: bool,
    fill_width: bool,
    settings_open: bool,
    rules: Vec<ExclusionRule>,
    settings_rules: Vec<ExclusionRule>,
    settings_draft: String,
    settings_invalid: Option<RuleInvalidReason>,
    respect_gitignore: bool,
}

impl FilesNavigatorView {
    pub fn new(controller: FilesController, cx: &mut Context<Self>) -> Self {
        let preferences = default_search_preferences();
        Self {
            controller,
            focus: cx.focus_handle(),
            settings_focus: cx.focus_handle(),
            editing_search: false,
            editing_rule: false,
            fill_width: false,
            settings_open: false,
            settings_rules: preferences.rules.clone(),
            rules: preferences.rules,
            settings_draft: String::new(),
            settings_invalid: None,
            respect_gitignore: preferences.respect_gitignore,
        }
    }

    /// Enabled exclusion paths in the oracle's list order. The Host search
    /// capability reads these only when a query is issued; the file tree itself
    /// is deliberately unaffected, matching `settings.description`.
    pub fn search_excluded_paths(&self) -> Vec<String> {
        enabled_paths(&self.rules)
    }

    pub fn respect_gitignore(&self) -> bool {
        self.respect_gitignore
    }

    fn close_settings(&mut self, commit: bool) {
        if commit {
            self.rules = self.settings_rules.clone();
        } else {
            self.settings_rules = self.rules.clone();
        }
        self.settings_open = false;
        self.editing_rule = false;
        self.settings_draft.clear();
        self.settings_invalid = None;
    }

    fn toggle_settings(&mut self) {
        if self.settings_open {
            self.close_settings(true);
        } else {
            self.settings_rules = self.rules.clone();
            self.settings_open = true;
            self.editing_rule = true;
            self.settings_invalid = None;
        }
    }

    pub fn set_fill_width(&mut self, fill_width: bool) {
        self.fill_width = fill_width;
    }

    pub fn toggle_search(&mut self) {
        let next = !self.controller.state().search_visible;
        self.controller.set_search_visible(next);
    }

    fn search_row(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let query = self.controller.state().query.clone();
        let show_hidden = self.controller.state().show_hidden;
        let settings_open = self.settings_open;
        let settings_tip = files_copy(cx, "search.settings", &[]);
        let settings_button = div()
            .id("files-search-settings-toggle")
            .flex_none()
            .size(px(24.0))
            .p(px(4.0))
            .items_center()
            .justify_center()
            .rounded(px(radius::SM))
            .cursor_pointer()
            .text_color(if settings_open {
                p.alias_label_primary
            } else {
                p.alias_label_secondary
            })
            .when(settings_open, |this| this.bg(p.alias_interactive_bg_active))
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .tooltip(move |_, cx| cx.new(|_| Tooltip(settings_tip.clone())).into())
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.toggle_settings();
                if this.settings_open {
                    window.focus(&this.settings_focus);
                } else {
                    window.focus(&this.focus);
                }
                cx.notify();
            }))
            .child(icon("search-outline").size(14.0));
        let hidden_tip = files_copy(cx, "search.showHidden", &[]);
        let hidden_button = div()
            .id("files-show-hidden")
            .flex_none()
            .size(px(24.0))
            .p(px(4.0))
            .items_center()
            .justify_center()
            .rounded(px(radius::SM))
            .cursor_pointer()
            .text_color(p.alias_label_secondary)
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .tooltip(move |_, cx| cx.new(|_| Tooltip(hidden_tip.clone())).into())
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.controller.toggle_show_hidden();
                cx.notify();
            }))
            .child(
                icon(if show_hidden {
                    "eye-outline"
                } else {
                    "eye-off-outline"
                })
                .size(14.0),
            );
        let input = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h_full()
            .px(px(4.0))
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _cx| {
                    this.editing_search = true;
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                match key {
                    "escape" => {
                        if this.controller.state().query.is_empty() {
                            this.editing_search = false;
                        } else {
                            this.controller.set_query("");
                        }
                    }
                    "backspace" => {
                        let mut value = this.controller.state().query.clone();
                        value.pop();
                        this.controller.set_query(&value);
                    }
                    _ if event.keystroke.modifiers.control
                        || event.keystroke.modifiers.platform =>
                    {
                        if key.eq_ignore_ascii_case("v") {
                            if let Some(item) =
                                cx.read_from_clipboard().and_then(|item| item.text())
                            {
                                let mut value = this.controller.state().query.clone();
                                value.push_str(&item);
                                this.controller.set_query(&value);
                            }
                        }
                    }
                    _ if key.len() == 1 && !key.chars().next().is_some_and(|c| c.is_control()) => {
                        let mut value = this.controller.state().query.clone();
                        value.push_str(key);
                        this.controller.set_query(&value);
                    }
                    _ => {}
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .text_color(if query.is_empty() {
                p.alias_label_dimmed
            } else {
                p.alias_label_primary
            })
            .overflow_hidden()
            .whitespace_nowrap()
            .child(if query.is_empty() {
                SharedString::from(files_copy(cx, "search.placeholder", &[]))
            } else {
                SharedString::from(query.clone())
            });
        let mut field = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .h_full()
            .px(px(2.0))
            .rounded(px(radius::MD))
            .bg(p.alias_bg_layer_1)
            .border(px(0.5))
            .border_color(p.alias_border_l4)
            .child(settings_button)
            .child(input)
            .child(hidden_button);
        if !query.is_empty() {
            let clear_tip = files_copy(cx, "search.clear", &[]);
            field = field.child(
                div()
                    .id("files-search-clear")
                    .flex_none()
                    .size(px(24.0))
                    .p(px(4.0))
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .text_color(p.alias_label_secondary)
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .tooltip(move |_, cx| cx.new(|_| Tooltip(clear_tip.clone())).into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.controller.set_query("");
                        cx.notify();
                    }))
                    .child(icon("close-outline").size(14.0)),
            );
        }
        div()
            .flex_none()
            .h(px(42.0))
            .px(px(8.0))
            .pt(px(8.0))
            .pb(px(4.0))
            .child(field)
    }

    fn checkbox(&mut self, id: String, checked: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .id(SharedString::from(id))
            .flex_none()
            .size(px(14.0))
            .m(px(1.0))
            .rounded(px(3.0))
            .border(px(1.0))
            .border_color(if checked {
                p.alias_state_business_primary
            } else {
                p.alias_border_l2
            })
            .bg(if checked {
                p.alias_state_business_primary
            } else {
                p.alias_bg_base
            })
            .flex()
            .items_center()
            .justify_center()
            .text_color(p.alias_label_on_color)
            .when(checked, |this| this.child(icon("check-outline").size(11.0)))
    }

    fn settings_panel(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let restore_visible = !is_default_rules(&self.settings_rules);
        let respect_gitignore = self.respect_gitignore;
        let draft = self.settings_draft.clone();
        let invalid_key = self.settings_invalid.map(|reason| match reason {
            RuleInvalidReason::Empty => "settings.invalid.empty",
            RuleInvalidReason::Nul => "settings.invalid.nul",
            RuleInvalidReason::Absolute => "settings.invalid.absolute",
            RuleInvalidReason::Parent => "settings.invalid.parent",
            RuleInvalidReason::Glob => "settings.invalid.glob",
        });
        let mut header = div().flex().flex_none().items_center().gap(px(2.0)).child(
            div()
                .flex_1()
                .min_w_0()
                .font_weight(FontWeight::MEDIUM)
                .child(files_copy(cx, "settings.title", &[])),
        );
        if restore_visible {
            let restore_tip = files_copy(cx, "settings.restore", &[]);
            header = header.child(
                div()
                    .id("files-settings-restore")
                    .size(px(24.0))
                    .p(px(4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .text_color(p.alias_label_secondary)
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .tooltip(move |_, cx| cx.new(|_| Tooltip(restore_tip.clone())).into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.settings_rules = default_rules();
                        cx.notify();
                    }))
                    .child(icon("refresh-outline").size(14.0)),
            );
        }
        let close_tip = files_copy(cx, "settings.close", &[]);
        header = header.child(
            div()
                .id("files-settings-close")
                .size(px(24.0))
                .p(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::SM))
                .cursor_pointer()
                .text_color(p.alias_label_secondary)
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .tooltip(move |_, cx| cx.new(|_| Tooltip(close_tip.clone())).into())
                .on_click(cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_settings(true);
                    window.focus(&this.focus);
                    cx.notify();
                }))
                .child(icon("close-outline").size(14.0)),
        );

        let gitignore_row = div()
            .id("files-respect-gitignore")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .min_h(px(32.0))
            .pl(px(2.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.respect_gitignore = !respect_gitignore;
                cx.notify();
            }))
            .child(self.checkbox(
                "files-respect-gitignore-check".into(),
                respect_gitignore,
                cx,
            ))
            .child(div().flex_1().min_w_0().py(px(6.0)).child(files_copy(
                cx,
                "settings.respectGitignore",
                &[],
            )));

        let add_input = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h_full()
            .track_focus(&self.settings_focus)
            .text_color(if draft.is_empty() {
                p.alias_label_dimmed
            } else {
                p.alias_label_primary
            })
            .overflow_hidden()
            .whitespace_nowrap()
            .child(if draft.is_empty() {
                SharedString::from(files_copy(cx, "settings.add", &[]))
            } else {
                SharedString::from(draft.clone())
            });
        let add_row = div()
            .id("files-settings-add-row")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .min_h(px(32.0))
            .pl(px(2.0))
            .pr(px(6.0))
            .border_t(px(0.5))
            .border_color(if self.editing_rule {
                p.alias_state_business_primary
            } else {
                p.alias_border_l3
            })
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.editing_rule = true;
                    window.focus(&this.settings_focus);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                icon("plus-outline")
                    .size(14.0)
                    .color(p.alias_label_tertiary),
            )
            .child(add_input);

        let mut rows = div()
            .id("files-settings-rules")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        for rule in self.settings_rules.clone() {
            let path = rule.path.clone();
            let toggle_path = rule.path.clone();
            let remove_path = rule.path.clone();
            let enabled = rule.enabled;
            let mut row = div()
                .id(SharedString::from(format!("files-rule-{path}")))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .min_h(px(32.0))
                .pl(px(2.0))
                .border_t(px(0.5))
                .border_color(p.alias_border_l3);
            row = row.child(
                div()
                    .id(SharedString::from(format!("files-rule-toggle-{path}")))
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.settings_rules =
                            set_rule_enabled(&this.settings_rules, &toggle_path, !enabled);
                        cx.notify();
                    }))
                    .child(self.checkbox(format!("files-rule-check-{path}"), enabled, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .py(px(6.0))
                            .text_color(if enabled {
                                p.alias_label_primary
                            } else {
                                p.alias_label_tertiary
                            })
                            .child(path.clone()),
                    ),
            );
            let remove_tip = files_copy(cx, "settings.remove", &[("path", &path)]);
            row = row.child(
                div()
                    .id(SharedString::from(format!("files-rule-remove-{path}")))
                    .flex_none()
                    .size(px(24.0))
                    .p(px(4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .text_color(p.alias_label_secondary)
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .tooltip(move |_, cx| cx.new(|_| Tooltip(remove_tip.clone())).into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.settings_rules = remove_rule(&this.settings_rules, &remove_path);
                        cx.notify();
                    }))
                    .child(icon("trash-outline").size(14.0)),
            );
            rows = rows.child(row);
        }

        let mut panel = div()
            .id("files-search-settings")
            .absolute()
            .top(px(42.0))
            .right(px(8.0))
            .bottom(px(8.0))
            .left(px(8.0))
            .flex()
            .flex_col()
            .min_h_0()
            .py(px(6.0))
            .pr(px(4.0))
            .pl(px(10.0))
            .rounded(px(radius::LG))
            .bg(p.alias_bg_base)
            .shadow_lg()
            .text_size(px(13.0))
            .line_height(px(19.5))
            .text_color(p.alias_label_primary)
            .track_focus(&self.settings_focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                match key {
                    "escape" => {
                        this.close_settings(true);
                    }
                    "enter" => match add_rule(&this.settings_rules, &this.settings_draft) {
                        crate::units::u162c::AddRuleResult::Ok { rules } => {
                            this.settings_rules = rules;
                            this.settings_draft.clear();
                            this.settings_invalid = None;
                        }
                        crate::units::u162c::AddRuleResult::Invalid { reason } => {
                            this.settings_invalid = Some(reason);
                        }
                    },
                    "backspace" => {
                        this.settings_draft.pop();
                        this.settings_invalid = None;
                    }
                    _ if event.keystroke.modifiers.control
                        || event.keystroke.modifiers.platform =>
                    {
                        if key.eq_ignore_ascii_case("v")
                            && let Some(item) =
                                cx.read_from_clipboard().and_then(|item| item.text())
                        {
                            this.settings_draft.push_str(&item);
                            this.settings_invalid = None;
                        }
                    }
                    _ => {
                        if let Some(text) = &event.keystroke.key_char {
                            this.settings_draft.push_str(text);
                            this.settings_invalid = None;
                        } else if key.len() == 1
                            && !key.chars().next().is_some_and(|ch| ch.is_control())
                        {
                            this.settings_draft.push_str(key);
                            this.settings_invalid = None;
                        }
                    }
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.close_settings(true);
                cx.notify();
            }))
            .child(header)
            .child(
                div()
                    .flex_none()
                    .mb(px(4.0))
                    .pr(px(6.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_tertiary)
                    .child(files_copy(cx, "settings.description", &[])),
            )
            .child(gitignore_row)
            .child(add_row);
        if let Some(key) = invalid_key {
            panel = panel.child(
                div()
                    .flex_none()
                    .mb(px(4.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_state_error_primary)
                    .child(files_copy(cx, key, &[])),
            );
        }
        panel.child(rows)
    }
}

impl EventEmitter<FilesNavigatorEvent> for FilesNavigatorView {}

impl Render for FilesNavigatorView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let state_open = self.controller.state().open;
        let width = self.controller.state().width;
        let mut root = div()
            .relative()
            .h_full()
            .when(self.fill_width, |this| this.w_full())
            .when(!self.fill_width, |this| {
                this.w(px(if state_open { width } else { 0.0 }))
            })
            .when(!state_open, |this| this.overflow_hidden())
            .flex()
            .flex_col()
            .bg(p.alias_bg_base)
            .when(!self.fill_width, |this| {
                this.border_l(px(0.5)).border_color(p.alias_border_l3)
            })
            .text_color(p.alias_label_primary)
            .text_size(px(13.0));
        if !state_open {
            return root;
        }
        let searching = !self.controller.state().query.is_empty();
        if self.controller.state().search_visible || searching {
            root = root.child(self.search_row(cx));
        }
        let rows = self.controller.rows();
        if searching {
            // The oracle's status line: the settled count, and the spinner
            // while a search is under way; both share one 18px row.
            let count = rows
                .iter()
                .filter(|row| row.kind == EntryKind::File)
                .count()
                .to_string();
            let pending = self.controller.state().search_pending;
            let mut status = div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(6.0))
                .min_h(px(18.0))
                .px(px(18.0))
                .pt(px(2.0))
                .text_size(px(12.0))
                .text_color(p.alias_label_tertiary);
            if !pending || !rows.is_empty() {
                status = status.child(files_copy(cx, "search.results", &[("count", &count)]));
            }
            if pending {
                status = status.child(
                    div()
                        .flex_none()
                        .size(px(6.0))
                        .rounded_full()
                        .bg(p.alias_state_business_primary),
                );
            }
            root = root.child(status);
        }
        let mut list = div()
            .id("files-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(8.0))
            .pb(px(8.0))
            .pl(px(8.0))
            .pr(px(2.0));
        let note = |text: SharedString, depth: usize| {
            div()
                .pl(px(10.0 + depth as f32 * 22.0))
                .pr(px(10.0))
                .py(px(3.0))
                .text_size(px(12.0))
                .text_color(p.alias_label_tertiary)
                .child(text)
        };
        let search_failure = if searching {
            self.controller.state().search_failure.clone()
        } else {
            None
        };
        if self.controller.state().root_loading {
            list = list.child(note(files_copy(cx, "loading", &[]), 0));
        } else if let Some(message) = search_failure {
            // A search the host could not run: why, and a control that runs it again.
            let failure_line = files_copy(cx, "search.failed", &[("message", &message)]);
            list = list.child(note(failure_line, 0));
            list = list.child(
                div().pl(px(10.0)).pt(px(6.0)).child(
                    div()
                        .id("files-search-retry")
                        .flex_none()
                        .h(px(24.0))
                        .px(px(10.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(radius::MD))
                        .border(px(0.5))
                        .border_color(p.alias_border_l2)
                        .cursor_pointer()
                        .text_size(px(12.0))
                        .text_color(p.alias_label_primary)
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .on_click(cx.listener(|_this, _, _, cx| {
                            cx.emit(FilesNavigatorEvent::RetrySearch);
                            cx.notify();
                        }))
                        .child(files_copy(cx, "search.retry", &[])),
                ),
            );
        } else if rows.is_empty() {
            if searching {
                // "No matches" with the information button whose tooltip names
                // the filters that left entries out.
                let hint = self.controller.state().search_omissions.hint_key();
                let mut empty_row = div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .pl(px(10.0))
                    .py(px(3.0))
                    .text_size(px(12.0))
                    .text_color(p.alias_label_tertiary)
                    .child(files_copy(cx, "search.empty", &[]));
                if let Some(hint_key) = hint {
                    let hint_text = files_copy(cx, hint_key, &[]);
                    empty_row = empty_row.child(
                        div()
                            .id("files-search-hint")
                            .flex_none()
                            .size(px(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::SM))
                            .cursor_pointer()
                            .text_color(p.alias_label_caption)
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                            .tooltip(move |_, cx| cx.new(|_| Tooltip(hint_text.clone())).into())
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.stop_propagation();
                            }))
                            .child(icon("info-outline").size(11.0)),
                    );
                }
                list = list.child(empty_row);
            } else {
                list = list.child(note(
                    files_copy(
                        cx,
                        if self.controller.hidden_only() {
                            "emptyHidden"
                        } else {
                            "empty"
                        },
                        &[],
                    ),
                    0,
                ));
            }
        } else {
            // Expanded directories whose listing notes close a level: each is
            // flushed where its level ends, as the oracle lists them.
            let mut pending_truncated: Vec<(usize, String)> = Vec::new();
            for (index, row) in rows.iter().enumerate() {
                while let Some((depth, path)) = pending_truncated.last().cloned() {
                    if row.depth > depth {
                        break;
                    }
                    pending_truncated.pop();
                    let _ = path;
                    list = list.child(note(files_copy(cx, "truncated", &[]), depth + 1));
                }
                let path = row.path.clone();
                let menu_path = row.path.clone();
                let menu_kind = row.kind;
                let row_kind = row.kind;
                let row_depth = row.depth;
                let row_expanded = row.expanded;
                let row_name = row.name.clone();
                let selected = row.selected;
                let mut item = div()
                    .id(SharedString::from(format!("file-row-{path}")))
                    .flex()
                    .items_center()
                    .py(px(5.0))
                    .pr(px(10.0))
                    .gap(px(6.0))
                    .pl(px(10.0 + row.depth as f32 * 22.0))
                    .cursor_pointer()
                    .rounded(px(radius::MD))
                    .text_color(p.alias_label_primary)
                    // Oracle rows are transparent; only the current file fills.
                    .when(selected, |this| this.bg(p.alias_interactive_bg_active))
                    .hover(move |style| {
                        if selected {
                            style.bg(p.alias_interactive_bg_active)
                        } else {
                            style.bg(p.alias_interactive_bg_hover)
                        }
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            match row_kind {
                                EntryKind::Directory => this.controller.toggle(&path),
                                EntryKind::File => this.controller.select(&path),
                            }
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.emit(FilesNavigatorEvent::ContextMenu {
                                path: menu_path.clone(),
                                kind: menu_kind,
                                x: f32::from(event.position.x),
                                y: f32::from(event.position.y),
                            });
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    );
                item = match row_kind {
                    EntryKind::Directory => item.child(
                        icon(if row_expanded {
                            "folder-open"
                        } else {
                            "folder-close"
                        })
                        .size(16.0)
                        .color(p.alias_label_tertiary),
                    ),
                    EntryKind::File => {
                        item.child(FileTypeIcon::path(row_name.clone()).size(16.0).render(cx))
                    }
                };
                let query = self.controller.state().query.clone();
                let ranges = if searching {
                    match_ranges(&row_name, &query)
                } else {
                    Vec::new()
                };
                let mut name = div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap();
                if ranges.is_empty() {
                    name = name.child(row_name.clone());
                } else {
                    let mut at = 0usize;
                    for range in ranges {
                        if range.start > at {
                            name = name.child(row_name[at..range.start].to_string());
                        }
                        let end = range.start + range.length;
                        name = name.child(
                            div()
                                .text_color(p.alias_state_business_primary)
                                .child(row_name[range.start..end].to_string()),
                        );
                        at = end;
                    }
                    if at < row_name.len() {
                        name = name.child(row_name[at..].to_string());
                    }
                }
                list = list.child(item.child(name));
                // One expanded directory's listing notes: a loading line until
                // its first listing settles, then its latest failure before
                // the entries; a truncated listing says so where its level
                // ends. An expanded directory without visible children says
                // why, unless a search left it nameless matches only.
                if row_kind == EntryKind::Directory && row_expanded {
                    let state = self
                        .controller
                        .state()
                        .directory_states
                        .get(&row.path)
                        .cloned();
                    let mut loading = false;
                    let mut has_entries = false;
                    if let Some(state) = &state {
                        if state.loading {
                            loading = true;
                            list = list.child(note(files_copy(cx, "loading", &[]), row_depth + 1));
                        }
                        if let Some(failure) = &state.failure {
                            has_entries = true;
                            list = list
                                .child(note(SharedString::from(failure.clone()), row_depth + 1));
                        }
                        if state.truncated && !state.loading {
                            pending_truncated.push((row_depth, row.path.clone()));
                        }
                    }
                    if !loading && !searching && !has_entries {
                        let child_prefix = format!("{}/", row.path);
                        let has_visible_child = rows
                            .get(index + 1)
                            .is_some_and(|next| next.depth > row_depth);
                        if !has_visible_child {
                            let has_any_child = self
                                .controller
                                .entries()
                                .iter()
                                .any(|entry| entry.path.starts_with(&child_prefix));
                            list = list.child(note(
                                files_copy(
                                    cx,
                                    if has_any_child {
                                        "emptyHidden"
                                    } else {
                                        "empty"
                                    },
                                    &[],
                                ),
                                row_depth + 1,
                            ));
                        }
                    }
                }
            }
            while let Some((depth, _)) = pending_truncated.pop() {
                list = list.child(note(files_copy(cx, "truncated", &[]), depth + 1));
            }
            if self.controller.state().truncated {
                // The root listing's own truncation note sits at the top level.
                let count = rows
                    .iter()
                    .filter(|row| row.kind == EntryKind::File)
                    .count()
                    .to_string();
                list = list.child(note(
                    if searching {
                        files_copy(cx, "search.truncated", &[("count", &count)])
                    } else {
                        files_copy(cx, "truncated", &[])
                    },
                    0,
                ));
            }
            if searching && self.controller.state().search_incomplete {
                list = list.child(note(files_copy(cx, "search.incomplete", &[]), 0));
            }
        }
        root = root.child(list);
        if self.settings_open && (self.controller.state().search_visible || searching) {
            root = root.child(self.settings_panel(cx));
        }
        root
    }
}

/// Search-file occurrence rows preserve ordering and expose range metadata for
/// renderers; highlighting itself happens at paint time to avoid rebuilding paths.
pub fn occurrence_label(path: &str, name: &str) -> String {
    if path.ends_with(name) {
        path.into()
    } else {
        format!("{path}/{name}")
    }
}
