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
use crate::units::u138b::input::{FamilyFieldEvent, FamilyFieldInput};

fn with_opacity(mut color: gpui::Rgba, opacity: f32) -> gpui::Rgba {
    color.a *= opacity;
    color
}

fn key(role: FontRole, suffix: &str) -> String {
    format!("fontSize.{}.{}", role.as_str(), suffix)
}

/// Appearance preference row: title plus Light/Dark/System cubes. Selection
/// follows the persisted preference, never the resolved active theme.
pub struct AppearanceRow {
    runtime: Arc<ThemeRuntime>,
    locale: String,
    writable: bool,
    focus: FocusHandle,
}

impl AppearanceRow {
    pub fn new(
        runtime: Arc<ThemeRuntime>,
        locale: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            runtime,
            locale: locale.into(),
            writable: false,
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
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .py(px(16.0))
            .border_b(px(0.5))
            .border_color(palette.alias_border_l2)
            .child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(22.0))
                    .text_color(palette.alias_label_primary)
                    .child(locales::t(&locale, "appearance.title")),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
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
                                .id(gpui::SharedString::from(format!(
                                    "appearance-{}",
                                    preference.as_str()
                                )))
                                .track_focus(&self.focus)
                                .focus_ring(cx)
                                .flex_1()
                                .flex_basis(px(180.0))
                                .px(px(32.0))
                                .py(px(20.0))
                                .rounded(px(20.0))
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
                                .cursor_pointer()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(px(4.0))
                                .text_size(px(14.0))
                                .line_height(px(22.0))
                                .text_color(palette.alias_label_primary)
                                .on_click(cx.listener(move |this, _, _, cx| {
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

        Self {
            runtime,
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
        let palette = &cx.theme().palette;
        let snapshot = self.runtime.snapshot();
        let value = snapshot.font_sizes.get(role);
        let spec = role.spec();
        let locale = self.locale.clone();
        let title = locales::t(&locale, &key(role, "title"));
        let description = locales::t(&locale, &key(role, "description"));
        let up_id = format!("font-{}-increase", role.as_str());
        let down_id = format!("font-{}-decrease", role.as_str());
        let stepper_group = match role {
            FontRole::Text => "font-stepper-text",
            FontRole::Code => "font-stepper-code",
            FontRole::Terminal => "font-stepper-terminal",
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
                            .child(title),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(palette.alias_label_tertiary)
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
                            .group(stepper_group)
                            .relative()
                            .h(px(36.0))
                            .min_w(px(72.0))
                            .rounded(px(12.0))
                            .bg(palette.alias_bg_module_platform)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .min_w(px(18.0))
                                    .text_center()
                                    .text_size(px(14.0))
                                    .line_height(px(22.0))
                                    .text_color(palette.alias_label_primary)
                                    .child(value.to_string()),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .right(px(8.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .opacity(0.0)
                                    .group_hover(stepper_group, |style| style.opacity(1.0))
                                    .child(
                                        div()
                                            .id(gpui::SharedString::from(up_id))
                                            .w(px(17.0))
                                            .h(px(12.0))
                                            .rounded(px(4.0))
                                            .bg(with_opacity(palette.alias_bg_layer_1, 0.75))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(value >= spec.max, |style| {
                                                style.text_color(palette.alias_label_caption)
                                            })
                                            .when(value < spec.max, |style| {
                                                style
                                                    .text_color(palette.alias_label_primary)
                                                    .cursor_pointer()
                                                    .hover(|hover| {
                                                        hover.bg(palette.alias_bg_layer_1)
                                                    })
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if this.runtime.snapshot().font_sizes.get(role)
                                                    < spec.max
                                                {
                                                    this.adjust(role, 1, cx);
                                                }
                                            }))
                                            .child(icon("chevron-up-outline").size(9.0)),
                                    )
                                    .child(
                                        div()
                                            .id(gpui::SharedString::from(down_id))
                                            .w(px(17.0))
                                            .h(px(12.0))
                                            .rounded(px(4.0))
                                            .bg(with_opacity(palette.alias_bg_layer_1, 0.75))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(value <= spec.min, |style| {
                                                style.text_color(palette.alias_label_caption)
                                            })
                                            .when(value > spec.min, |style| {
                                                style
                                                    .text_color(palette.alias_label_primary)
                                                    .cursor_pointer()
                                                    .hover(|hover| {
                                                        hover.bg(palette.alias_bg_layer_1)
                                                    })
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if this.runtime.snapshot().font_sizes.get(role)
                                                    > spec.min
                                                {
                                                    this.adjust(role, -1, cx);
                                                }
                                            }))
                                            .child(icon("chevron-down-outline").size(9.0)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(palette.alias_label_secondary)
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
                                .rounded(px(4.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|style| style.bg(palette.alias_interactive_bg_hover))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open = !this.open;
                                    cx.notify();
                                }))
                                .child(
                                    icon(if self.open {
                                        "chevron-up-outline"
                                    } else {
                                        "chevron-down-outline"
                                    })
                                    .size(12.0)
                                    .color(palette.alias_label_tertiary),
                                ),
                        )
                    }),
            )
    }

    fn family_row(
        &self,
        role: FontRole,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl gpui::IntoElement {
        let palette = &cx.theme().palette;
        let locale = self.locale.clone();
        let input = self.input(role).clone();
        let narrow = f32::from(window.viewport_size().width) <= 767.0;
        let text = div()
            .min_w_0()
            .when(!narrow, |text| text.flex_1().pr(px(48.0)))
            .flex()
            .flex_col()
            .gap(px(4.0))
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
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .text_color(palette.alias_label_tertiary)
                    .child(locales::t(
                        &locale,
                        &format!("fontFamily.{}.description", role.as_str()),
                    )),
            );
        let row = div()
            .flex()
            .gap(px(8.0))
            .py(px(16.0))
            .border_b(px(0.5))
            .border_color(palette.alias_border_l2)
            .when(narrow, |row| row.flex_col())
            .when(!narrow, |row| row.items_center());
        if narrow {
            row.child(text).child(input)
        } else {
            row.child(text)
                .child(div().flex_basis(px(240.0)).min_w_0().child(input))
        }
    }
}

impl Render for FontSettingsGroup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        self.sync_inputs(cx);
        let mut group = div()
            .flex()
            .flex_col()
            .child(self.size_row(FontRole::Text, cx, true));
        if self.open {
            group = group.child(
                div()
                    .id("font-settings-region")
                    .child(self.family_row(FontRole::Text, window, cx))
                    .child(self.family_row(FontRole::Code, window, cx))
                    .child(self.size_row(FontRole::Code, cx, false))
                    .child(self.family_row(FontRole::Terminal, window, cx))
                    .child(self.size_row(FontRole::Terminal, cx, false)),
            );
        }
        group
    }
}
