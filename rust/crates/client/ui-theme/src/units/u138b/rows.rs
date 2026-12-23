//! GPUI Appearance and font settings rows ported from the oracle client controls.

use std::sync::Arc;

use dsh_ui_prelude::{
    ActiveTheme, FocusRing,
    gpui::{
        self, Context, Entity, FocusHandle, Focusable, Render, Subscription, Window, div,
        prelude::*, px,
    },
    icon,
};

use crate::units::u138a::{
    locales,
    runtime::ThemeRuntime,
    settings::{FontFamilies, FontRole, ThemePreference, normalize_font_family},
};
use crate::units::u138b::gpui_bind::{ThemeRuntimeObservation, observe_theme_runtime};
use crate::units::u138b::input::{FamilyFieldEvent, FamilyFieldInput};

fn key(role: FontRole, suffix: &str) -> String {
    format!("fontSize.{}.{}", role.as_str(), suffix)
}

/// Appearance preference row: title plus Light/Dark/System cubes. Selection
/// follows the persisted preference, never the resolved active theme.
pub struct AppearanceRow {
    runtime: Arc<ThemeRuntime>,
    _runtime_observation: ThemeRuntimeObservation,
    locale: String,
    writable: bool,
    single_column: bool,
    focus: FocusHandle,
}

impl AppearanceRow {
    pub fn new(
        runtime: Arc<ThemeRuntime>,
        locale: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let runtime_observation = observe_theme_runtime(&runtime, cx);
        Self {
            runtime,
            _runtime_observation: runtime_observation,
            locale: locale.into(),
            writable: false,
            single_column: false,
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    pub fn set_writable(&mut self, writable: bool, cx: &mut Context<Self>) {
        if self.writable != writable {
            self.writable = writable;
            cx.notify();
        }
    }

    pub fn set_locale(&mut self, locale: impl Into<String>, cx: &mut Context<Self>) {
        let locale = locale.into();
        if self.locale != locale {
            self.locale = locale;
            cx.notify();
        }
    }

    pub fn sync(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }
}

impl Render for AppearanceRow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let palette = &cx.theme().palette;
        let snapshot = self.runtime.snapshot();
        let locale = self.locale.clone();
        let writable = self.writable;
        let weak = cx.weak_entity();
        div()
            .relative()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .py(px(16.0))
            .border_b(px(0.5))
            .border_color(palette.alias_border_l2)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .h(px(1.0))
                    .opacity(0.0)
                    .on_children_prepainted(move |bounds, window, cx| {
                        let Some(bounds) = bounds.first() else {
                            return;
                        };
                        let single_column = bounds.size.width <= px(359.0);
                        let weak = weak.clone();
                        window.defer(cx, move |_, cx| {
                            let _ = weak.update(cx, |row, cx| {
                                if row.single_column != single_column {
                                    row.single_column = single_column;
                                    cx.notify();
                                }
                            });
                        });
                    })
                    .child(div().size_full()),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .text_color(palette.alias_label_primary)
                    .child(locales::t(&locale, "appearance.title")),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(if self.single_column { 1 } else { 3 })
                    .gap(px(8.0))
                    .children(
                        [
                            (ThemePreference::Light, "appearance.light", "light-outline"),
                            (ThemePreference::Dark, "appearance.dark", "dark-outline"),
                            (
                                ThemePreference::System,
                                "appearance.system",
                                "followsystem-outline",
                            ),
                        ]
                        .into_iter()
                        .map(|(preference, label_key, glyph)| {
                            let selected = snapshot.preference == preference;
                            div()
                                .debug_selector(|| {
                                    format!("appearance-{}", preference.as_str()).into()
                                })
                                .id(gpui::SharedString::from(format!(
                                    "appearance-{}",
                                    preference.as_str()
                                )))
                                .track_focus(&self.focus)
                                .focus_ring(cx)
                                .min_w_0()
                                .px(px(12.0))
                                .py(px(20.0))
                                .rounded(px(dsh_ui_prelude::metrics::radius::XL))
                                .border(px(0.5))
                                .border_color(if selected {
                                    palette.alias_border_selected
                                } else {
                                    palette.alias_border_l4
                                })
                                .when(selected, |style| {
                                    style.bg(palette.alias_bg_module_platform)
                                })
                                .when(!selected, |style| {
                                    style.hover(|hover| {
                                        hover.bg(palette.alias_interactive_bg_hover)
                                    })
                                })
                                .when(writable, |style| style.cursor_pointer())
                                .when(!writable, |style| style.opacity(0.55))
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(px(4.0))
                                .text_size(px(14.0))
                                .line_height(px(22.0))
                                .text_color(palette.alias_label_primary)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.writable {
                                        return;
                                    }
                                    if let Err(error) = this.runtime.set_theme(preference.as_str()) {
                                        dsh_ui_prelude::tracing::error!(%error, "theme preference write failed");
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    icon(glyph)
                                        .medium()
                                        .size(16.0)
                                        .color(palette.alias_label_primary),
                                )
                                .child(locales::t(&locale, label_key))
                        }),
                    ),
            )
    }
}

/// Font settings group: text size row, disclosure, family rows and code/terminal steppers.
pub struct FontSettingsGroup {
    runtime: Arc<ThemeRuntime>,
    _runtime_observation: ThemeRuntimeObservation,
    locale: String,
    open: bool,
    writable: bool,
    focus: FocusHandle,
    inputs: Vec<(FontRole, Entity<FamilyFieldInput>)>,
    synced_families: FontFamilies,
    synced_revision: u64,
    _subscriptions: Vec<Subscription>,
}

impl FontSettingsGroup {
    pub fn new(
        runtime: Arc<ThemeRuntime>,
        locale: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let locale = locale.into();
        let snapshot = runtime.snapshot();
        let mut inputs = Vec::new();
        for role in FontRole::ALL {
            let value = snapshot.font_families.get(role).to_owned();
            let placeholder = locales::t(&locale, "fontFamily.placeholder");
            let input = cx.new(|cx| {
                let mut input = FamilyFieldInput::new(&value, window, cx);
                input.set_placeholder(placeholder, cx);
                input
            });
            inputs.push((role, input));
        }

        let mut subscriptions = Vec::new();
        for (role, input) in &inputs {
            let role = *role;
            subscriptions.push(cx.subscribe(input, move |this, _, event, cx| {
                if matches!(event, FamilyFieldEvent::Enter | FamilyFieldEvent::Blur) {
                    this.commit_family(role, cx);
                }
            }));
        }

        let runtime_observation = observe_theme_runtime(&runtime, cx);
        Self {
            runtime,
            _runtime_observation: runtime_observation,
            locale,
            open: false,
            writable: false,
            focus: cx.focus_handle().tab_stop(true),
            inputs,
            synced_families: snapshot.font_families.clone(),
            synced_revision: snapshot.revision,
            _subscriptions: subscriptions,
        }
    }

    pub fn set_writable(&mut self, writable: bool, cx: &mut Context<Self>) {
        if self.writable != writable {
            self.writable = writable;
            cx.notify();
        }
    }

    pub fn set_locale(&mut self, locale: impl Into<String>, cx: &mut Context<Self>) {
        let locale = locale.into();
        if self.locale != locale {
            let placeholder = locales::t(&locale, "fontFamily.placeholder");
            for (_, input) in &self.inputs {
                input.update(cx, |input, cx| {
                    input.set_placeholder(placeholder.clone(), cx);
                });
            }
            self.locale = locale;
            cx.notify();
        }
    }

    pub fn sync(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    pub fn contains_focus(&self, window: &Window, cx: &gpui::App) -> bool {
        self.inputs
            .iter()
            .any(|(_, input)| input.read(cx).focus_handle(cx).is_focused(window))
    }

    fn input(&self, role: FontRole) -> &Entity<FamilyFieldInput> {
        &self
            .inputs
            .iter()
            .find(|(candidate, _)| *candidate == role)
            .expect("every font role has an input")
            .1
    }

    fn commit_family(&mut self, role: FontRole, cx: &mut Context<Self>) {
        if !self.writable {
            self.sync_inputs(cx);
            return;
        }
        let input = self.input(role).clone();
        let mut value = input.read(cx).value().to_owned();
        if value.chars().count() > 200 {
            value = value.chars().take(200).collect();
        }
        let normalized = normalize_font_family(&value);
        if normalized != value {
            input.update(cx, |input, cx| {
                input.set_value(&normalized, cx);
            });
        }
        self.runtime.set_font_family(role, &normalized);
        cx.notify();
    }

    fn sync_inputs(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.runtime.snapshot();
        if snapshot.revision == self.synced_revision {
            return;
        }
        self.synced_revision = snapshot.revision;
        for role in FontRole::ALL {
            let value = snapshot.font_families.get(role).to_owned();
            if self.synced_families.get(role) == value {
                continue;
            }
            self.synced_families = self.synced_families.with(role, value.clone());
            let input = self.input(role).clone();
            input.update(cx, |input, cx| {
                input.set_value(&value, cx);
            });
        }
    }

    fn adjust(&mut self, role: FontRole, delta: i32, cx: &mut Context<Self>) {
        if !self.writable {
            return;
        }
        let snapshot = self.runtime.snapshot();
        let spec = role.spec();
        let next = (snapshot.font_sizes.get(role) as i32 + delta)
            .clamp(spec.min as i32, spec.max as i32) as u32;
        if let Err(error) = self.runtime.set_font_size(role, next) {
            dsh_ui_prelude::tracing::error!(%error, "font size write failed");
        }
        cx.notify();
    }

    fn size_row(
        &self,
        role: FontRole,
        cx: &mut Context<Self>,
        expander: bool,
    ) -> impl gpui::IntoElement {
        // Copy the palette colors the builder closure needs so `cx` stays
        // freely borrowable for listener registration.
        let (border_l2, label_primary, label_tertiary, label_caption, label_secondary) = {
            let palette = &cx.theme().palette;
            (
                palette.alias_border_l2,
                palette.alias_label_primary,
                palette.alias_label_tertiary,
                palette.alias_label_caption,
                palette.alias_label_secondary,
            )
        };
        let (module_platform, layer_1, interactive_hover) = {
            let palette = &cx.theme().palette;
            (
                palette.alias_bg_module_platform,
                palette.alias_bg_layer_1,
                palette.alias_interactive_bg_hover,
            )
        };
        let snapshot = self.runtime.snapshot();
        let value = snapshot.font_sizes.get(role);
        let spec = role.spec();
        let writable = self.writable;
        let locale = self.locale.clone();
        let title = locales::t(&locale, &key(role, "title"));
        let description = locales::t(&locale, &key(role, "description"));
        let up_id = format!("font-{}-increase", role.as_str());
        let down_id = format!("font-{}-decrease", role.as_str());
        // Oracle stepper value uses tabular figures (`font-variant-numeric:
        // tabular-nums`) so the centered value never shifts width.
        let mut value_font = dsh_ui_prelude::gpui::font(cx.theme().typography.text_family.clone());
        value_font.features = gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]));
        let stepper_group = format!("font-stepper-{}", role.as_str());
        let mut chip_bg = layer_1;
        chip_bg.a *= 0.75;
        let arrow =
            |id: String, glyph: &'static str, enabled: bool, delta: i32, cx: &mut Context<Self>| {
                div()
                    .id(gpui::SharedString::from(id))
                    .w(px(17.0))
                    .h(px(12.0))
                    .rounded(px(dsh_ui_prelude::metrics::radius::XS))
                    .bg(chip_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(enabled, |style| {
                        style
                            .cursor_pointer()
                            .hover(|hover| hover.bg(layer_1))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.adjust(role, delta, cx);
                            }))
                    })
                    .child(icon(glyph).size(9.0).color(if enabled {
                        label_primary
                    } else {
                        label_caption
                    }))
            };
        let increase_enabled = writable && value < spec.max;
        let decrease_enabled = writable && value > spec.min;
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .py(px(16.0))
            .border_b(px(0.5))
            .border_color(border_l2)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pr(px(48.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(label_primary)
                            .child(title),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(label_tertiary)
                            .child(description),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .group(stepper_group.clone())
                            .relative()
                            .h(px(36.0))
                            .min_w(px(72.0))
                            .rounded(px(dsh_ui_prelude::metrics::radius::MD))
                            .bg(module_platform)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .min_w(px(18.0))
                                    .text_center()
                                    .font(value_font)
                                    .text_size(px(14.0))
                                    .line_height(px(22.0))
                                    .text_color(label_primary)
                                    .child(value.to_string()),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .right(px(8.0))
                                    .top(px(5.0))
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(2.0))
                                    .opacity(0.0)
                                    .group_hover(stepper_group.clone(), |style| style.opacity(1.0))
                                    .child(arrow(
                                        up_id,
                                        "chevron-up-outline",
                                        increase_enabled,
                                        1,
                                        cx,
                                    ))
                                    .child(arrow(
                                        down_id,
                                        "chevron-down-outline",
                                        decrease_enabled,
                                        -1,
                                        cx,
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(label_secondary)
                            .child(locales::t(&locale, "fontSize.unit")),
                    )
                    .when(expander, |control| {
                        control.child(
                            div()
                                .id("font-settings-expander")
                                .track_focus(&self.focus)
                                .focus_ring(cx)
                                .cursor_pointer()
                                .size(px(24.0))
                                .rounded(px(dsh_ui_prelude::metrics::radius::XS))
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|style| style.bg(interactive_hover))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open = !this.open;
                                    cx.notify();
                                }))
                                .child(
                                    // The oracle keeps one chevron-down glyph and rotates it
                                    // 180° while the region is expanded.
                                    gpui::svg()
                                        .path(dsh_ui_prelude::icons::icon_asset_path(
                                            "chevron-down-outline",
                                            dsh_ui_prelude::icons::IconWeight::Regular,
                                        ))
                                        .size(px(12.0))
                                        .text_color(label_tertiary)
                                        .with_transformation(gpui::Transformation::rotate(
                                            gpui::radians(if self.open {
                                                std::f32::consts::PI
                                            } else {
                                                0.0
                                            }),
                                        )),
                                ),
                        )
                    }),
            )
    }

    fn family_row(&self, role: FontRole, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let palette = &cx.theme().palette;
        let locale = self.locale.clone();
        let writable = self.writable;
        let input = self.input(role).clone();
        let control: gpui::AnyElement = if writable {
            input.into_any_element()
        } else {
            let value = self.runtime.snapshot().font_families.get(role).to_owned();
            // Read-only mirror of the Input primitive chrome (`h32`, `px8`,
            // l4 hairline, layer-1 fill) so disconnected rows keep the same
            // geometry the writable field paints.
            div()
                .flex()
                .items_center()
                .w_full()
                .h(px(32.0))
                .px(px(8.0))
                .border(px(0.5))
                .rounded(px(dsh_ui_prelude::metrics::radius::MD))
                .border_color(palette.alias_border_l4)
                .bg(palette.alias_bg_layer_1)
                .text_size(px(14.0))
                .line_height(px(22.0))
                .text_color(if value.is_empty() {
                    palette.alias_label_tertiary
                } else {
                    palette.alias_label_dimmed
                })
                .child(if value.is_empty() {
                    locales::t(&locale, "fontFamily.placeholder")
                } else {
                    value
                })
                .into_any_element()
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .py(px(16.0))
            .border_b(px(0.5))
            .border_color(palette.alias_border_l2)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pr(px(48.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(palette.alias_label_primary)
                            .child(locales::t(
                                &locale,
                                &format!("fontFamily.{}.title", role.as_str()),
                            )),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(palette.alias_label_tertiary)
                            .child(locales::t(
                                &locale,
                                &format!("fontFamily.{}.description", role.as_str()),
                            )),
                    ),
            )
            .child(
                // Oracle `flex: 0 1 240px; min-width: 0` — the field shrinks
                // below its 240px basis before the row text does.
                div()
                    .flex_basis(px(240.0))
                    .min_w_0()
                    .flex()
                    .items_center()
                    .child(control),
            )
    }
}

impl Render for FontSettingsGroup {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        self.sync_inputs(cx);
        let mut group = div()
            .flex()
            .flex_col()
            .child(self.size_row(FontRole::Text, cx, true));
        if self.open {
            group = group.child(
                div()
                    .id("font-settings-region")
                    .child(self.family_row(FontRole::Text, cx))
                    .child(self.family_row(FontRole::Code, cx))
                    .child(self.size_row(FontRole::Code, cx, false))
                    .child(self.family_row(FontRole::Terminal, cx))
                    .child(self.size_row(FontRole::Terminal, cx, false)),
            );
        }
        group
    }
}
