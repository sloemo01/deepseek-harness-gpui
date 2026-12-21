//! Composer model seat for the native shell.
//!
//! The interaction and copy decisions come from `dsh-client-ui-model-selection`;
//! this entity owns only GPUI focus, pointer handling, and native painting.

use dsh_client_ui_model_selection::units::u142b::{
    ComposerSelectionDecision, DirectoryStatus, EffortChoice, LlmModelBadgeTone, ModelCatalogModel,
    ModelChoice, ModelDirectoryState, ModelMenuLastAction, ModelMenuPane, ModelMenuState,
    ModelProviderGroup, ModelSelection, composer_effort_decision, composer_model_decision,
    current_model_choice, effective_effort, effort_choices, filter_model_group, menu_surface_view,
    model_choices, model_locale_copy, model_locale_dictionary, order_model_providers,
    show_model_search, trigger_view,
};
use dsh_client_ui_primitives::units::u131b::controls::{
    StateDotAppearance, StateDotState, state_dot,
};
use dsh_ui_prelude::assets::provider_logo;
use dsh_ui_prelude::components::truncated;
use dsh_ui_prelude::gpui::{
    AnyElement, App, Context, ElementId, Entity, EventEmitter, FocusHandle, FontWeight, Hsla,
    IntoElement, KeyDownEvent, Render, SharedString, Stateful, Subscription, Window, div,
    prelude::*, px, svg,
};
use dsh_ui_prelude::{ActiveTheme, FocusRing, Locale, icon, metrics::radius};

/// Host-facing operations requested by the picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelPickerEvent {
    /// The menu opened and needs the current catalog generation.
    Open,
    /// Retry the catalog load after a load failure.
    RetryLoad,
    /// Submit one complete selection.
    Select(ModelSelection),
}

#[derive(Clone, Debug)]
enum ModelPickerAction {
    Toggle,
    Drill(ModelMenuPane),
    BackOrClose,
    PickModel { provider: String, model: String },
    PickEffort(Option<String>),
    Retry,
    ClearSearch,
}

/// Native composer model selector. Catalog/projection state is projected by the
/// shell; this entity retains only menu interaction state.
pub struct ModelPicker {
    state: ModelDirectoryState,
    locked: bool,
    locale: Locale,
    menu: ModelMenuState,
    last_action: ModelMenuLastAction,
    focus: FocusHandle,
}

impl EventEmitter<ModelPickerEvent> for ModelPicker {}

impl ModelPicker {
    pub fn new(locale: Locale, cx: &mut Context<Self>) -> Self {
        Self {
            state: ModelDirectoryState::default(),
            locked: true,
            locale,
            menu: ModelMenuState::default(),
            last_action: ModelMenuLastAction::Load,
            focus: cx.focus_handle(),
        }
    }

    pub fn project(
        &mut self,
        state: ModelDirectoryState,
        locked: bool,
        locale: Locale,
        cx: &mut Context<Self>,
    ) {
        self.state = state;
        self.locked = locked;
        self.locale = locale;
        let choice_count = self
            .state
            .groups
            .iter()
            .map(|group| group.models.len())
            .sum();
        if !show_model_search(choice_count) && !self.menu.query.is_empty() {
            self.menu.search_mode_changed_to_hidden();
        }
        if locked {
            self.menu.close();
        }
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.menu.close();
        cx.notify();
    }

    pub fn settle_selection(&mut self, error: Option<String>, cx: &mut Context<Self>) {
        self.last_action = ModelMenuLastAction::Select;
        self.state.pending = None;
        if let Some(error) = error {
            self.state.status = DirectoryStatus::Error;
            self.state.error = Some(error);
        } else {
            self.state.status = DirectoryStatus::Ready;
            self.state.error = None;
        }
        cx.notify();
    }

    fn dictionary(&self) -> &'static [(&'static str, &'static str)] {
        model_locale_dictionary(self.locale.code())
            .or_else(|| model_locale_dictionary("en"))
            .unwrap_or(&[])
    }

    fn copy(&self, key: &str) -> String {
        model_locale_copy(self.dictionary(), key)
            .unwrap_or(key)
            .to_owned()
    }

    fn interpolate(&self, key: &str, pairs: &[(&str, &str)]) -> String {
        let mut text = self.copy(key);
        for (name, value) in pairs {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }

    fn choices(&self) -> Vec<dsh_client_ui_model_selection::units::u142b::ModelChoice> {
        model_choices(&self.state.groups, &self.copy("provider.account"))
    }

    fn perform(&mut self, action: ModelPickerAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            ModelPickerAction::Toggle => {
                if self.locked {
                    return;
                }
                if self.menu.open {
                    self.menu.close();
                } else {
                    let has_current =
                        current_model_choice(&self.choices(), self.state.current.as_ref())
                            .is_some();
                    self.menu.show(has_current);
                    window.focus(&self.focus);
                    cx.emit(ModelPickerEvent::Open);
                }
            }
            ModelPickerAction::Drill(pane) => {
                self.menu.drill(pane);
                window.focus(&self.focus);
            }
            ModelPickerAction::BackOrClose => {
                let has_current =
                    current_model_choice(&self.choices(), self.state.current.as_ref()).is_some();
                self.menu.back_or_close_exact(has_current);
            }
            ModelPickerAction::PickModel { provider, model } => {
                match composer_model_decision(self.state.current.as_ref(), &provider, &model) {
                    ComposerSelectionDecision::CloseOnly => self.menu.close(),
                    ComposerSelectionDecision::Submit(selection) => {
                        self.menu.close();
                        self.state.pending = Some(selection.clone());
                        self.last_action = ModelMenuLastAction::Select;
                        cx.emit(ModelPickerEvent::Select(selection));
                    }
                    ComposerSelectionDecision::Ignore => {}
                }
            }
            ModelPickerAction::PickEffort(effort) => {
                let choices = self.choices();
                let current_choice = current_model_choice(&choices, self.state.current.as_ref());
                let reasoning = current_choice.and_then(|choice| choice.model.reasoning.as_ref());
                let effective = effective_effort(self.state.current.as_ref(), reasoning);
                match composer_effort_decision(
                    self.state.current.as_ref(),
                    effective,
                    effort.as_deref(),
                ) {
                    ComposerSelectionDecision::CloseOnly => self.menu.close(),
                    ComposerSelectionDecision::Submit(selection) => {
                        self.menu.close();
                        self.state.pending = Some(selection.clone());
                        self.last_action = ModelMenuLastAction::Select;
                        cx.emit(ModelPickerEvent::Select(selection));
                    }
                    ComposerSelectionDecision::Ignore => {}
                }
            }
            ModelPickerAction::Retry => {
                self.last_action = ModelMenuLastAction::Load;
                cx.emit(ModelPickerEvent::RetryLoad);
            }
            ModelPickerAction::ClearSearch => {
                self.menu.change_query("");
                self.menu.highlighted_index = None;
            }
        }
        cx.notify();
    }

    fn control(
        &self,
        body: dsh_ui_prelude::gpui::Div,
        id: impl Into<ElementId>,
        action: ModelPickerAction,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<dsh_ui_prelude::gpui::Div> {
        let p = cx.theme().palette;
        let control = body.id(id);
        if disabled {
            return control.text_color(p.alias_label_dimmed);
        }
        control
            .focusable()
            .tab_index(0)
            .cursor_pointer()
            .focus_ring_inset(cx)
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .active(move |style| style.bg(p.alias_interactive_bg_active))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.perform(action.clone(), window, cx);
            }))
    }

    fn display_groups(&self) -> Vec<(ModelProviderGroup, Vec<ModelCatalogModel>)> {
        let account = self.copy("provider.account");
        let query = self.menu.query.clone();
        let search = show_model_search(
            self.state
                .groups
                .iter()
                .map(|group| group.models.len())
                .sum(),
        );
        order_model_providers(&self.state.groups)
            .into_iter()
            .map(|mut group| {
                if group.id == "deepseek-account" {
                    group.name = account.clone();
                }
                let models = if search {
                    filter_model_group(&group, &query)
                } else {
                    group.models.clone()
                };
                (group, models)
            })
            .filter(|(_, models)| !models.is_empty())
            .collect()
    }

    fn row_check(
        &self,
        pending: bool,
        selected: bool,
        id: impl Into<ElementId> + Clone,
        cx: &App,
    ) -> AnyElement {
        if pending {
            state_dot(
                StateDotState::Ongoing,
                Some(14.0),
                StateDotAppearance::Step,
                false,
                id,
                cx,
            )
        } else if selected {
            icon("check-outline").size(14.0).into_any_element()
        } else {
            div().size(px(14.0)).into_any_element()
        }
    }

    fn badge(&self, text: &str, tone: Option<LlmModelBadgeTone>, cx: &App) -> impl IntoElement {
        let p = cx.theme().palette;
        let (bg, fg) = match tone.unwrap_or(LlmModelBadgeTone::Neutral) {
            LlmModelBadgeTone::Neutral => (p.alias_bg_module_platform, p.alias_label_tertiary),
            LlmModelBadgeTone::Info => (
                p.alias_state_business_tertiary,
                p.alias_state_business_primary,
            ),
            LlmModelBadgeTone::Success => (
                p.alias_state_success_tertiary,
                p.alias_state_success_primary,
            ),
            LlmModelBadgeTone::Warning => (p.alias_state_warn_tertiary, p.alias_state_warn_label),
        };
        div()
            .flex_none()
            .px(px(4.0))
            .py(px(1.0))
            .rounded(px(radius::SM))
            .bg(bg)
            .text_color(fg)
            .text_size(px(10.0))
            .line_height(px(14.0))
            .child(text.to_owned())
    }

    fn render_menu(
        &mut self,
        surface: dsh_client_ui_model_selection::units::u142b::ModelMenuSurfaceView,
        choices: &[dsh_client_ui_model_selection::units::u142b::ModelChoice],
        current_choice: Option<&dsh_client_ui_model_selection::units::u142b::ModelChoice>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = cx.theme().palette;
        let shadow = cx.theme().elevation_prominent(p.alias_border_l1);
        let mut menu = div()
            .id("model-menu")
            .absolute()
            .bottom_full()
            .right_0()
            .mb(px(4.0))
            .min_w(px(240.0))
            .max_w(px(420.0))
            .max_h(px(360.0))
            .overflow_hidden()
            .p(px(4.0))
            .rounded(px(16.0))
            .bg(p.menu_surface_fill)
            .shadow(shadow)
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.menu.close();
                cx.notify();
            }))
            .on_click(|_, _, cx| cx.stop_propagation());

        if self.menu.pane == ModelMenuPane::Root {
            for (cell_index, cell) in surface.root_cells.iter().enumerate() {
                let pane = if cell.key == "model" {
                    ModelMenuPane::Model
                } else {
                    ModelMenuPane::Effort
                };
                let row = div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .w_full()
                    .h(px(34.0))
                    .px(px(8.0))
                    .rounded(px(radius::MD))
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .text_color(p.alias_label_primary)
                    .child(div().flex_none().child(cell.label.clone()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_right()
                            .text_color(p.alias_label_tertiary)
                            .child(truncated(cell.value.clone())),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_color(p.alias_label_tertiary)
                            .child(icon("chevron-right-outline").size(12.0)),
                    );
                menu = menu.child(self.control(
                    row,
                    ("model-root-cell", cell_index),
                    ModelPickerAction::Drill(pane),
                    false,
                    cx,
                ));
            }
        }

        if self.menu.pane == ModelMenuPane::Model {
            if surface.search_visible {
                let query = surface.query.clone();
                menu = menu.child(
                    div()
                        .flex()
                        .items_center()
                        .h(px(30.0))
                        .mb(px(3.0))
                        .px(px(7.0))
                        .rounded(px(radius::MD))
                        .text_size(px(12.0))
                        .text_color(if query.is_empty() {
                            p.alias_label_caption
                        } else {
                            p.alias_label_primary
                        })
                        .child(div().flex_1().min_w_0().child(if query.is_empty() {
                            surface.search_label.clone()
                        } else {
                            query.clone()
                        }))
                        .when(!query.is_empty(), |row| {
                            row.child(
                                self.control(
                                    div()
                                        .size(px(24.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(radius::PILL))
                                        .text_color(p.alias_label_secondary)
                                        .child(icon("close-fill").size(12.0)),
                                    "model-search-clear",
                                    ModelPickerAction::ClearSearch,
                                    surface.busy,
                                    cx,
                                ),
                            )
                        }),
                );
            }
            if let Some(status) = &surface.loading_status {
                menu = menu.child(
                    div()
                        .px(px(8.0))
                        .py(px(4.0))
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_tertiary)
                        .child(status.clone()),
                );
            }
            if let Some(error) = &surface.error {
                menu = menu.child(render_model_alert(
                    error,
                    p.alias_state_error_primary.into(),
                    p.alias_interactive_bg_hover_danger.into(),
                ));
            }
            for warning in &surface.warnings {
                menu = menu.child(render_model_alert(
                    warning,
                    p.alias_state_warn_label.into(),
                    p.alias_bg_module_platform.into(),
                ));
            }
            let mut row_index = 0usize;
            for row in &surface.model_rows {
                let Some((provider, model)) = row.key.split_once('/') else {
                    continue;
                };
                let this_index = row_index;
                row_index += 1;
                let provider_name = self
                    .state
                    .groups
                    .iter()
                    .find(|group| group.id == provider)
                    .map_or("", |group| group.name.as_str());
                let mut label = div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .min_w_0()
                    .child(truncated(row.label.clone()));
                if let Some(badge) = &row.badge {
                    label = label.child(self.badge(badge, row.badge_tone, cx));
                }
                let body = div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .w_full()
                    .min_h(px(34.0))
                    .px(px(7.0))
                    .py(px(5.0))
                    .rounded(px(radius::MD))
                    .text_size(px(13.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_primary)
                    .when(row.highlighted, |row| row.bg(p.alias_interactive_bg_hover))
                    .when_some(provider_logo(provider, provider_name), |row, path| {
                        row.child(
                            svg()
                                .path(path)
                                .flex_none()
                                .size(px(14.0))
                                .text_color(p.alias_label_secondary),
                        )
                    })
                    .child(div().flex_1().min_w_0().child(label))
                    .child(self.row_check(
                        row.pending,
                        row.selected,
                        ("model-check", this_index),
                        cx,
                    ));
                menu = menu.child(self.control(
                    body,
                    ("model-option", this_index),
                    ModelPickerAction::PickModel {
                        provider: provider.to_owned(),
                        model: model.to_owned(),
                    },
                    row.disabled,
                    cx,
                ));
            }
            if let Some(empty) = &surface.empty_message {
                menu = menu.child(
                    div()
                        .px(px(8.0))
                        .py(px(8.0))
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(p.alias_label_tertiary)
                        .child(empty.clone()),
                );
            }
        }

        if self.menu.pane == ModelMenuPane::Effort {
            if let Some(error) = &surface.error {
                menu = menu.child(render_model_alert(
                    error,
                    p.alias_state_error_primary.into(),
                    p.alias_interactive_bg_hover_danger.into(),
                ));
            }
            if surface.effort_rows.is_empty() {
                if let Some(empty) = &surface.empty_message {
                    menu = menu.child(
                        div()
                            .px(px(8.0))
                            .py(px(8.0))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(p.alias_label_tertiary)
                            .child(empty.clone()),
                    );
                }
            }
            for (index, row) in surface.effort_rows.iter().enumerate() {
                let body = div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .w_full()
                    .min_h(px(34.0))
                    .px(px(7.0))
                    .py(px(5.0))
                    .rounded(px(radius::MD))
                    .text_size(px(13.0))
                    .line_height(px(18.0))
                    .text_color(p.alias_label_primary)
                    .child(div().flex_1().min_w_0().child(truncated(row.label.clone())))
                    .child(self.row_check(row.pending, row.selected, ("effort-check", index), cx));
                menu = menu.child(self.control(
                    body,
                    ("effort-option", index),
                    ModelPickerAction::PickEffort(row.effort.clone()),
                    row.disabled,
                    cx,
                ));
            }
        }

        menu.into_any_element()
    }
}

fn render_model_alert(
    alert: &dsh_client_ui_model_selection::units::u142b::ModelMenuAlertView,
    fg: Hsla,
    bg: Hsla,
) -> impl IntoElement {
    div()
        .flex()
        .items_start()
        .justify_between()
        .gap(px(6.0))
        .mb(px(3.0))
        .px(px(7.0))
        .py(px(6.0))
        .rounded(px(radius::MD))
        .bg(bg)
        .text_color(fg)
        .text_size(px(11.0))
        .line_height(px(16.0))
        .child(div().flex_1().min_w_0().child(alert.text.clone()))
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::SEMIBOLD)
                .child(alert.retry_label.clone()),
        )
}

fn composer_display_choice<'a>(
    choices: &'a [ModelChoice],
    selection: Option<&ModelSelection>,
) -> Option<&'a ModelChoice> {
    current_model_choice(choices, selection).or_else(|| {
        let selection = selection.filter(|selected| selected.provider == "nvidia-nim")?;
        choices
            .iter()
            .find(|choice| choice.provider_id == "nvidia" && choice.model.id == selection.model)
    })
}

impl Render for ModelPicker {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let choices = self.choices();
        let current_choice = current_model_choice(&choices, self.state.current.as_ref());
        let dictionary = self.dictionary();
        let trigger = trigger_view(
            &self.state,
            composer_display_choice(&choices, self.state.current.as_ref()),
            self.locked,
            self.menu.open,
            dictionary,
        );
        let locale_chain: Vec<&str> = match self.locale.code() {
            "zh-CN" => vec!["zh-CN", "zh", "en"],
            code if code.starts_with("zh") => vec!["zh", "en"],
            code => vec![code, "en"],
        };
        let filtered_groups = self.display_groups();
        let visible_len: usize = filtered_groups.iter().map(|(_, rows)| rows.len()).sum();
        let current_visible = filtered_groups
            .iter()
            .flat_map(|(group, rows)| {
                rows.iter()
                    .map(move |model| (group.id.as_str(), model.id.as_str()))
            })
            .position(|(provider, model)| {
                self.state
                    .current
                    .as_ref()
                    .is_some_and(|current| current.provider == provider && current.model == model)
            });
        let active_index = if visible_len == 0 {
            None
        } else {
            Some(
                self.menu
                    .highlighted_index
                    .unwrap_or_else(|| current_visible.unwrap_or(0))
                    .min(visible_len - 1),
            )
        };
        let surface = menu_surface_view(
            &self.state,
            &self.menu,
            &choices,
            current_choice,
            &filtered_groups,
            active_index,
            self.last_action,
            &self.copy("action.reload"),
            dictionary,
            &locale_chain,
        );
        let trigger_icon = icon(trigger.icon).size(16.0);
        let mut trigger_body = div()
            .flex()
            .h(px(28.0))
            .max_w(px(360.0))
            .min_w_0()
            .items_center()
            .gap(px(4.0))
            .pl(px(8.0))
            .pr(px(4.0))
            .rounded(px(radius::SM))
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(if trigger.disabled {
                p.alias_label_dimmed
            } else {
                p.alias_label_secondary
            })
            .child(trigger_icon)
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(trigger.model_label.clone()),
            );
        if let Some(effort) = &trigger.effort_label {
            trigger_body = trigger_body.child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_color(p.alias_label_caption)
                    .child(effort.clone()),
            );
        }
        trigger_body = trigger_body.child(if trigger.busy {
            state_dot(
                StateDotState::Ongoing,
                Some(14.0),
                StateDotAppearance::Step,
                false,
                "model-trigger-busy",
                cx,
            )
        } else {
            icon("chevron-down-outline")
                .size(14.0)
                .color(p.alias_label_caption)
                .into_any_element()
        });

        let mut root = div()
            .id("model-picker")
            .relative()
            .min_w_0()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, key: &KeyDownEvent, window, cx| {
                if !this.menu.open {
                    return;
                }
                let key_name = key.keystroke.key.as_str();
                match key_name {
                    "escape" => {
                        cx.stop_propagation();
                        this.perform(ModelPickerAction::BackOrClose, window, cx);
                    }
                    "backspace" if !this.menu.query.is_empty() => {
                        cx.stop_propagation();
                        let mut query = this.menu.query.clone();
                        query.pop();
                        this.menu.change_query(query);
                        cx.notify();
                    }
                    _ => {
                        if let Some(ch) = key.keystroke.key_char.as_ref()
                            && this.menu.pane == ModelMenuPane::Model
                            && !ch.chars().any(char::is_control)
                        {
                            cx.stop_propagation();
                            let mut query = this.menu.query.clone();
                            query.push_str(ch);
                            this.menu.change_query(query);
                            cx.notify();
                        }
                    }
                }
            }))
            .child(self.control(
                trigger_body,
                "model-trigger",
                ModelPickerAction::Toggle,
                trigger.disabled,
                cx,
            ));
        if self.menu.open {
            let menu = self.render_menu(surface, &choices, current_choice, cx);
            root = root.child(menu);
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composer_label_resolves_the_native_nim_route_to_its_catalog_name() {
        let mut choices = vec![ModelChoice {
            provider_id: "nvidia".into(),
            provider_name: "NVIDIA".into(),
            model: ModelCatalogModel {
                id: "nvidia/nemotron".into(),
                name: "Nemotron".into(),
                description: None,
                reasoning: None,
                badge: None,
            },
        }];
        let mut selection = ModelSelection {
            provider: "nvidia-nim".into(),
            model: "nvidia/nemotron".into(),
            reasoning_effort: None,
        };
        assert!(current_model_choice(&choices, Some(&selection)).is_none());
        assert_eq!(
            composer_display_choice(&choices, Some(&selection))
                .map(|choice| choice.model.name.as_str()),
            Some("Nemotron"),
        );
        choices.push(ModelChoice {
            provider_id: selection.provider.clone(),
            model: ModelCatalogModel {
                name: "Dedicated NIM".into(),
                ..choices[0].model.clone()
            },
            ..choices[0].clone()
        });
        assert_eq!(
            composer_display_choice(&choices, Some(&selection))
                .map(|choice| choice.model.name.as_str()),
            Some("Dedicated NIM"),
        );
        selection.provider = "another-provider".into();
        assert!(composer_display_choice(&choices, Some(&selection)).is_none());
    }
}
