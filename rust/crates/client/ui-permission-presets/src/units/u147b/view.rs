use dsh_ui_prelude::{
    ActiveTheme, FocusRing, Locale,
    components::truncated,
    gpui::{
        AnyView, App, Context, Div, ElementId, EventEmitter, FocusHandle, FontWeight, Hsla,
        IntoElement, KeyDownEvent, Render, SharedString, Stateful, Transformation, Window,
        anchored, deferred, div, point, prelude::*, px, radians, svg,
    },
    icon,
    icons::{IconWeight, icon_asset_path},
};

use super::{
    AUTO_REVIEW, Catalog, Choice, Choices, Gate, Mutation, Preset, copy,
    vector::{PermissionGlyphSurface, permission_glyph},
};

#[derive(Clone, Debug)]
pub enum Surface {
    Session {
        current: String,
        locked: bool,
        compact: bool,
    },
    Settings {
        configured: Option<String>,
        revision: u64,
        writable: bool,
    },
}

#[derive(Clone)]
enum Action {
    Toggle,
    Pick(String),
    Acknowledge,
    Confirm,
    Dismiss,
}

#[derive(Clone)]
struct TextTooltip(SharedString);

impl Render for TextTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .max_w(px(360.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(8.))
            .bg(p.alias_tooltip_bg)
            .text_color(p.alias_tooltip_label)
            .text_size(px(12.))
            .line_height(px(18.))
            .child(self.0.clone())
    }
}

fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| TextTooltip(text.clone())).into()
}

pub struct Picker {
    catalog: Option<Catalog>,
    surface: Surface,
    locale: Locale,
    open: bool,
    highlighted: Option<usize>,
    confirmation: Option<(String, Gate, bool)>,
    pending: Option<Mutation>,
    focus: FocusHandle,
}

fn session_catalog_contains(catalog: Option<&Catalog>, value: &str) -> bool {
    catalog.is_some_and(|catalog| {
        catalog
            .session_options
            .iter()
            .any(|preset| preset.value == value)
    })
}

impl EventEmitter<Mutation> for Picker {}

impl Picker {
    pub fn new(surface: Surface, locale: Locale, cx: &mut Context<Self>) -> Self {
        Self {
            catalog: None,
            surface,
            locale,
            open: false,
            highlighted: None,
            confirmation: None,
            pending: None,
            focus: cx.focus_handle(),
        }
    }

    pub fn project(
        &mut self,
        catalog: Option<Catalog>,
        surface: Surface,
        locale: Locale,
        cx: &mut Context<Self>,
    ) {
        self.catalog = catalog;
        self.surface = surface;
        self.locale = locale;
        if self.choices().is_none_or(|choices| !choices.writable) {
            self.open = false;
            self.confirmation = None;
        }
        if let Some((id, gate, _)) = &self.confirmation
            && self
                .choices()
                .is_none_or(|choices| choices.choose(id) != Choice::Confirm(*gate))
        {
            self.confirmation = None;
        }
        cx.notify();
    }

    pub fn settle(&mut self, mutation: &Mutation, cx: &mut Context<Self>) {
        if self.pending.as_ref() == Some(mutation) {
            self.pending = None;
            cx.notify();
        }
    }

    fn choices(&self) -> Option<Choices<'_>> {
        let catalog = self.catalog.as_ref()?;
        match &self.surface {
            Surface::Session {
                current, locked, ..
            } => Some(catalog.session(current, *locked)),
            Surface::Settings {
                configured,
                revision,
                writable,
            } => catalog
                .default_choices(configured.as_deref(), *revision, *writable)
                .ok(),
        }
    }

    fn t(&self, key: &str) -> &'static str {
        match self.surface {
            Surface::Session { .. } => copy::access(self.locale, key),
            Surface::Settings { .. } => copy::settings(self.locale, key),
        }
    }

    fn label(&self, preset: &Preset) -> String {
        // Only the session surface owns the Auto review product label; the
        // settings row labels every advertised default through the shared
        // preset display rule.
        if preset.value == AUTO_REVIEW && matches!(self.surface, Surface::Session { .. }) {
            return self.t("auto.label").into();
        }
        preset.label(|key| Some(self.t(key).into()))
    }

    fn perform(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return;
        }
        let mutation = match action {
            Action::Toggle => {
                if !self.choices().is_some_and(|choices| choices.writable) {
                    return;
                }
                if self.confirmation.is_some() {
                    return;
                }
                self.highlighted = None;
                self.open = !self.open;
                if self.open {
                    window.focus(&self.focus);
                }
                None
            }
            Action::Pick(id) => {
                if self.confirmation.is_some() {
                    return;
                }
                self.open = false;
                let Some(choices) = self.choices() else {
                    return;
                };
                match choices.choose(&id) {
                    Choice::Confirm(gate) => {
                        self.confirmation = Some((id, gate, false));
                        window.focus(&self.focus);
                        None
                    }
                    _ => choices.mutation(&id, None),
                }
            }
            Action::Acknowledge => {
                if let Some((_, _, checked)) = &mut self.confirmation {
                    *checked = !*checked;
                }
                None
            }
            Action::Confirm => {
                let Some((id, gate, true)) = &self.confirmation else {
                    return;
                };
                let mutation = self
                    .choices()
                    .and_then(|choices| choices.mutation(id, Some(*gate)));
                self.confirmation = None;
                mutation
            }
            Action::Dismiss => {
                self.open = false;
                self.confirmation = None;
                window.focus(&self.focus);
                None
            }
        };
        if let Some(mutation) = mutation {
            self.pending = Some(mutation.clone());
            cx.emit(mutation);
        }
        cx.notify();
    }

    fn control(
        &self,
        body: Div,
        id: impl Into<ElementId>,
        action: Action,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = cx.theme().palette;
        let control = body.id(id);
        if disabled {
            return control.text_color(p.alias_label_dimmed);
        }
        let click = action.clone();
        control
            .focusable()
            .tab_index(0)
            .cursor_pointer()
            .focus_ring_inset(cx)
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .active(move |style| style.bg(p.alias_interactive_bg_active))
            .on_click(
                cx.listener(move |this, _, window, cx| this.perform(click.clone(), window, cx)),
            )
            .on_key_down(cx.listener(move |this, key: &KeyDownEvent, window, cx| {
                if !key.is_held && matches!(key.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    this.perform(action.clone(), window, cx);
                }
            }))
    }
    fn modal_action(
        &self,
        body: Div,
        id: impl Into<ElementId>,
        action: Action,
        disabled: bool,
        hover: Hsla,
        active: Hsla,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let control = body.id(id);
        if disabled {
            return control.opacity(0.4);
        }
        let click = action.clone();
        control
            .focusable()
            .tab_index(0)
            .cursor_pointer()
            .focus_ring_inset(cx)
            .hover(move |style| style.bg(hover))
            .active(move |style| style.bg(active))
            .on_click(
                cx.listener(move |this, _, window, cx| this.perform(click.clone(), window, cx)),
            )
            .on_key_down(cx.listener(move |this, key: &KeyDownEvent, window, cx| {
                if !key.is_held && matches!(key.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    this.perform(action.clone(), window, cx);
                }
            }))
    }
}

impl Render for Picker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let menu_shadow = theme.elevation_prominent(p.alias_border_l1);
        let modal_shadow = theme.elevation_prominent(p.alias_border_l4);
        let Some(choices) = self.choices() else {
            if !matches!(self.surface, Surface::Settings { .. }) {
                return div();
            }
            // The settings row keeps its title and description chrome while the
            // catalog is loading or the default is not advertised; only the
            // control fallback carries the state copy.
            let fallback = self.t(if self.catalog.is_none() {
                "loading"
            } else {
                "unavailable"
            });
            return div()
                .flex()
                .justify_between()
                .items_center()
                .gap(px(8.))
                .py(px(16.))
                .border_b(px(0.5))
                .border_color(p.alias_border_l2)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .pr(px(48.))
                        .child(
                            truncated(self.t("title"))
                                .text_size(px(14.))
                                .line_height(px(22.))
                                .text_color(p.alias_label_primary),
                        )
                        .child(
                            truncated(self.t("description"))
                                .text_color(p.alias_label_tertiary)
                                .text_size(px(12.))
                                .line_height(px(18.)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .h(px(36.))
                        .items_center()
                        .gap(px(12.))
                        .px(px(14.))
                        .rounded(px(12.))
                        .bg(p.alias_bg_module_platform)
                        .text_size(px(14.))
                        .line_height(px(22.))
                        .text_color(p.alias_label_dimmed)
                        .child(fallback)
                        .child(icon("chevron-down-outline").size(14.)),
                );
        };
        // A pending session submission supplies only the trigger label while
        // the picked value remains advertised; settings use authoritative
        // revisioned state and never optimistically relabel.
        let selected = if matches!(self.surface, Surface::Session { .. }) {
            self.pending
                .as_ref()
                .filter(|pending| session_catalog_contains(self.catalog.as_ref(), &pending.preset))
                .map_or(choices.current(), |pending| pending.preset.as_str())
        } else {
            choices.current()
        };
        let options = choices.options();
        let initial = Preset {
            value: selected.into(),
            name: selected.into(),
            description: None,
        };
        let current = options
            .iter()
            .find(|preset| preset.value == selected)
            .unwrap_or(&initial);
        let trigger_description = if matches!(self.surface, Surface::Session { .. }) {
            if current.value == AUTO_REVIEW {
                Some(self.t("auto.description").to_owned())
            } else {
                current.description.clone()
            }
        } else {
            None
        };
        let trigger_glyph = permission_glyph(
            &current.value,
            PermissionGlyphSurface::Trigger,
            16.,
            p.alias_label_secondary.into(),
        );
        let has_trigger_glyph = trigger_glyph.is_some();
        let compact = matches!(self.surface, Surface::Session { compact: true, .. });
        let trigger = if matches!(self.surface, Surface::Settings { .. }) {
            // Settings `.selector` pill: taller module-platform control with
            // symmetric padding and no permission glyph.
            div()
                .flex()
                .h(px(36.))
                .min_w_0()
                .items_center()
                .gap(px(12.))
                .px(px(14.))
                .rounded(px(12.))
                .bg(p.alias_bg_module_platform)
                .text_size(px(14.))
                .line_height(px(22.))
                .text_color(p.alias_label_primary)
                .child(truncated(self.label(current)))
                .child(icon("chevron-down-outline").size(14.))
        } else {
            div()
                .flex()
                .h(px(28.))
                .max_w(px(220.))
                .min_w_0()
                .items_center()
                .gap(px(4.))
                .pl(px(12.))
                .pr(px(4.))
                .rounded(px(8.))
                .text_size(px(13.))
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_secondary)
                .children(trigger_glyph)
                .when(!has_trigger_glyph || !compact, |row| {
                    row.child(truncated(self.label(current)))
                })
                .child(div().text_color(p.alias_label_caption).child({
                    let chevron = svg()
                        .path(icon_asset_path("chevron-down-outline", IconWeight::Regular))
                        .size(px(14.))
                        .text_color(p.alias_label_caption);
                    if self.open {
                        chevron.with_transformation(Transformation::rotate(radians(
                            180f32.to_radians(),
                        )))
                    } else {
                        chevron
                    }
                }))
        };
        let mut shell = div()
            .id("permission-picker")
            .relative()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, key: &KeyDownEvent, window, cx| {
                if !this.open && this.confirmation.is_none() {
                    return;
                }
                let count = this.choices().map_or(0, |choices| choices.options().len());
                match key.keystroke.key.as_str() {
                    "escape" => this.perform(Action::Dismiss, window, cx),
                    "up" if this.open && count > 0 => {
                        this.highlighted = Some(match this.highlighted {
                            Some(index) => (index + count - 1) % count,
                            None => count - 1,
                        });
                    }
                    "down" if this.open && count > 0 => {
                        this.highlighted = Some(match this.highlighted {
                            Some(index) => (index + 1) % count,
                            None => 0,
                        });
                    }
                    "home" if this.open && count > 0 => this.highlighted = Some(0),
                    "end" if this.open && count > 0 => this.highlighted = Some(count - 1),
                    "enter" if this.open && !key.is_held => {
                        if let Some(id) = this.highlighted.and_then(|index| {
                            this.choices()
                                .and_then(|choices| choices.options().get(index))
                        }) {
                            this.perform(Action::Pick(id.value.clone()), window, cx);
                        }
                    }
                    "tab" if this.open && !key.keystroke.modifiers.shift => {
                        if let Some(id) = this.highlighted.and_then(|index| {
                            this.choices()
                                .and_then(|choices| choices.options().get(index))
                        }) {
                            this.perform(Action::Pick(id.value.clone()), window, cx);
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child({
                let control = self.control(
                    trigger,
                    "permission-trigger",
                    Action::Toggle,
                    !choices.writable
                        || self.pending.is_some()
                        || self.confirmation.is_some()
                        || (matches!(self.surface, Surface::Settings { .. }) && options.is_empty()),
                    cx,
                );
                if let Some(description) = trigger_description {
                    control.tooltip(tooltip(description))
                } else {
                    control
                }
            });
        if self.open {
            let settings_surface = matches!(self.surface, Surface::Settings { .. });
            let session_surface = !settings_surface;
            let panel = div()
                .id("permission-menu")
                .absolute()
                .when(!settings_surface, |panel| {
                    panel.bottom_full().left_0().mb(px(4.))
                })
                .when(settings_surface, |panel| {
                    panel.top_full().right_0().mt(px(4.))
                })
                .min_w(px(144.))
                .max_w(px(360.))
                .p(px(4.))
                .rounded(px(16.))
                .backdrop_filter(px(40.0), 1.5)
                .bg(p.menu_surface_fill)
                .shadow(menu_shadow.clone())
                .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                    this.perform(Action::Dismiss, window, cx);
                }))
                .children(options.iter().enumerate().map(|(index, preset)| {
                    let row = div()
                        .flex()
                        .min_h(px(34.))
                        .items_center()
                        .gap(px(6.))
                        .rounded(px(12.))
                        .px(px(8.))
                        .py(px(6.))
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .text_color(p.alias_label_primary)
                        .when(Some(index) == self.highlighted, |row| {
                            row.bg(p.alias_interactive_bg_hover)
                        })
                        .when(session_surface, |row| {
                            row.children(permission_glyph(
                                &preset.value,
                                PermissionGlyphSurface::Menu,
                                14.,
                                p.alias_menu_icon.into(),
                            ))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .overflow_hidden()
                                .child(truncated(self.label(preset)))
                                .when(preset.value == AUTO_REVIEW && session_surface, |row| {
                                    row.child(
                                        div()
                                            .flex_none()
                                            .text_size(px(8.))
                                            .line_height(px(10.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.alias_label_tertiary)
                                            .child(self.t("auto.badge")),
                                    )
                                }),
                        )
                        .when(preset.value == selected, |row| {
                            row.child(
                                div()
                                    .flex_none()
                                    .text_color(p.alias_label_primary)
                                    .child(icon("check-outline").size(14.)),
                            )
                        });
                    self.control(
                        row,
                        ("permission-option", index),
                        Action::Pick(preset.value.clone()),
                        false,
                        cx,
                    )
                }));
            shell = shell.child(panel);
        }
        if let Some((_, gate, checked)) = self.confirmation {
            let prefix = gate.translation_prefix();
            let viewport = window.viewport_size();
            let overlay_width = f32::from(viewport.width);
            let overlay_height = f32::from(viewport.height);
            let card_max_width = (overlay_width - 48.).max(0.);
            let card_max_height = (overlay_height - 48.).max(0.);
            let transparent = dsh_ui_prelude::gpui::transparent_black();
            let checkbox = self.modal_action(
                div()
                    .flex()
                    .items_start()
                    .gap(px(6.))
                    .mt(px(16.))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .text_color(p.alias_label_secondary)
                    .child(
                        div()
                            .size(px(14.))
                            .mt(px(3.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .border(px(0.5))
                            .border_color(if checked {
                                p.alias_button_primary_fill
                            } else {
                                p.alias_border_l4
                            })
                            .rounded(px(4.))
                            .bg(if checked {
                                p.alias_button_primary_fill
                            } else {
                                p.alias_bg_layer_1
                            })
                            .when(checked, |box_| {
                                box_.child(
                                    div()
                                        .text_color(p.alias_label_primary_foreground)
                                        .child(icon("check-outline").size(12.)),
                                )
                            }),
                    )
                    .child(self.t(&format!("{prefix}.acknowledge"))),
                "permission-acknowledge",
                Action::Acknowledge,
                !choices.writable,
                transparent,
                transparent,
                cx,
            );
            let cancel = self.modal_action(
                div()
                    .flex()
                    .h(px(36.))
                    .min_w(px(72.))
                    .items_center()
                    .justify_center()
                    .gap(px(4.))
                    .px(px(14.))
                    .rounded(px(12.))
                    .border(px(0.5))
                    .border_color(p.alias_border_l3)
                    .text_size(px(14.))
                    .line_height(px(22.))
                    .text_color(p.alias_label_primary)
                    .child(self.t("confirm.cancel")),
                "permission-cancel",
                Action::Dismiss,
                false,
                p.alias_interactive_bg_hover.into(),
                p.alias_interactive_bg_active.into(),
                cx,
            );
            let enable = self.modal_action(
                div()
                    .flex()
                    .h(px(36.))
                    .min_w(px(136.))
                    .items_center()
                    .justify_center()
                    .gap(px(4.))
                    .px(px(14.))
                    .rounded(px(12.))
                    .bg(p.alias_button_primary_fill)
                    .text_size(px(14.))
                    .line_height(px(22.))
                    .text_color(p.alias_label_primary_foreground)
                    .child(self.t(&format!("{prefix}.enable"))),
                "permission-enable",
                Action::Confirm,
                !checked || !choices.writable,
                p.alias_button_primary_hover.into(),
                p.alias_button_primary_hover.into(),
                cx,
            );
            let card = div()
                .id("permission-risk-dialog")
                .w(px(440.))
                .max_w(px(card_max_width))
                .max_h(px(card_max_height))
                .overflow_hidden()
                .rounded(px(28.))
                .bg(p.alias_bg_layer_2)
                .shadow(modal_shadow)
                .flex()
                .flex_col()
                .gap(px(20.))
                .pb(px(24.))
                .occlude()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.))
                                .pt(px(22.))
                                .px(px(24.))
                                .pb(px(12.))
                                .child(
                                    div()
                                        .flex()
                                        .items_start()
                                        .gap(px(8.))
                                        .text_size(px(16.))
                                        .line_height(px(24.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.alias_label_primary)
                                        .child(
                                            div()
                                                .flex_none()
                                                .pt(px(3.))
                                                .text_color(p.alias_state_warn_primary)
                                                .child(icon("warning-outline").size(18.)),
                                        )
                                        .child(self.t(&format!("{prefix}.title"))),
                                )
                                .child(
                                    self.control(
                                        div()
                                            .size(px(28.))
                                            .flex_none()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded(px(8.))
                                            .text_color(p.alias_label_secondary)
                                            .child(icon("close-outline").size(14.)),
                                        "permission-close",
                                        Action::Dismiss,
                                        false,
                                        cx,
                                    ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .px(px(24.))
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .line_height(px(22.))
                                        .text_color(p.alias_label_secondary)
                                        .child(self.t(&format!("{prefix}.description"))),
                                )
                                .child(checkbox),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(8.))
                        .px(px(24.))
                        .child(cancel)
                        .child(enable),
                );
            let overlay = div()
                .id("permission-risk-overlay")
                .relative()
                .w(px(overlay_width))
                .h(px(overlay_height))
                .flex()
                .items_center()
                .justify_center()
                .p(px(24.))
                .bg(p.alias_bg_mask_1)
                .occlude()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.perform(Action::Dismiss, window, cx);
                }))
                .child(card);
            shell = shell.child(
                deferred(anchored().position(point(px(0.), px(0.))).child(overlay))
                    .with_priority(1000),
            );
        }
        let row = div().child(shell);
        if matches!(self.surface, Surface::Settings { .. }) {
            div()
                .flex()
                .justify_between()
                .items_center()
                .gap(px(8.))
                .py(px(16.))
                .border_b(px(0.5))
                .border_color(p.alias_border_l2)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .pr(px(48.))
                        .child(
                            truncated(self.t("title"))
                                .text_size(px(14.))
                                .line_height(px(22.))
                                .text_color(p.alias_label_primary),
                        )
                        .child(
                            truncated(self.t("description"))
                                .text_color(p.alias_label_tertiary)
                                .text_size(px(12.))
                                .line_height(px(18.)),
                        ),
                )
                .child(row)
        } else {
            row
        }
    }
}
