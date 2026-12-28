//! Native `present` tool row: status, streamed argument fallback, expandable
//! durable output, and inspect action.

use std::rc::Rc;
use dsh_ui_prelude::gpui::Instant;

use crate::units::u167a::foundation::{
    ActiveTheme, Locale,
    gpui::{
        App, ClickEvent, Context, FocusHandle, KeyDownEvent, Render, Rgba, Window, div, prelude::*,
        px,
    },
    icon,
};
use dsh_prelude::serde_json;

use super::locales;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentState {
    Preparing,
    Running,
    Ok,
    Error,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresentToolError {
    pub name: String,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresentResultBlock {
    Text(String),
    /// A non-text content block exactly as it crossed the tool-result wire;
    /// display uses JavaScript `JSON.stringify(item)` field order and spacing.
    Structured(serde_json::Value),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresentCall {
    Preparing,
    Started {
        args_raw: Option<String>,
    },
    Settled {
        args_raw: Option<String>,
        is_error: bool,
        error: Option<PresentToolError>,
        content: Vec<PresentResultBlock>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresentModel {
    pub state: PresentState,
    pub paths: String,
    pub details: String,
}

/// Partial streaming JSON remains visible verbatim until it parses.
pub fn file_names(raw: &str) -> String {
    let Ok(args) = serde_json::from_str::<serde_json::Value>(raw) else {
        return raw.to_owned();
    };
    let Some(files) = args.get("files").and_then(|v| v.as_array()) else {
        return raw.to_owned();
    };
    files
        .iter()
        .filter_map(|file| file.get("path").and_then(|v| v.as_str()))
        .collect::<Vec<_>>()
        .join(", ")
}

impl PresentCall {
    pub fn model(&self) -> PresentModel {
        match self {
            Self::Preparing => PresentModel {
                state: PresentState::Preparing,
                paths: String::new(),
                details: String::new(),
            },
            Self::Started { args_raw } => PresentModel {
                state: PresentState::Running,
                paths: file_names(args_raw.as_deref().unwrap_or("")),
                details: String::new(),
            },
            Self::Settled {
                args_raw,
                is_error,
                error,
                content,
            } => {
                let output = content
                    .iter()
                    .map(|part| match part {
                        PresentResultBlock::Text(text) => text.clone(),
                        PresentResultBlock::Structured(value) => serde_json::to_string(value)
                            .unwrap_or_else(|error| {
                                unreachable!("structured tool-result JSON must serialize: {error}")
                            }),
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let details = if !output.is_empty() {
                    output
                } else if let Some(error) = error {
                    format!("{}: {}", error.name, error.code)
                } else {
                    String::new()
                };
                PresentModel {
                    state: if error.as_ref().is_some_and(|e| e.code == "interrupted") {
                        PresentState::Stopped
                    } else if *is_error {
                        PresentState::Error
                    } else {
                        PresentState::Ok
                    },
                    paths: file_names(args_raw.as_deref().unwrap_or("")),
                    details,
                }
            }
        }
    }
}

pub type Inspect = Rc<dyn Fn(&mut Window, &mut App)>;

pub struct PresentRowView {
    model: PresentModel,
    inspect: Option<Inspect>,
    expanded: bool,
    hovered: bool,
    disclosure: FocusHandle,
    shimmer_since: Option<Instant>,
    locale: Locale,
}

fn mix(from: Rgba, to: Rgba, t: f32) -> Rgba {
    let channel = |a: f32, b: f32| a + (b - a) * t;
    Rgba {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: channel(from.a, to.a),
    }
}

fn shimmering(state: PresentState) -> bool {
    matches!(state, PresentState::Preparing | PresentState::Running)
}

impl PresentRowView {
    pub fn new(
        call: &PresentCall,
        inspect: Option<Inspect>,
        locale: Locale,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = call.model();
        Self {
            shimmer_since: shimmering(model.state).then_some(Instant::now()),
            model,
            inspect,
            expanded: false,
            hovered: false,
            disclosure: cx.focus_handle(),
            locale,
        }
    }

    pub fn update(&mut self, call: &PresentCall, inspect: Option<Inspect>, cx: &mut Context<Self>) {
        let next = call.model();
        if next.state != self.model.state {
            self.shimmer_since = shimmering(next.state).then(Instant::now);
        }
        self.model = next;
        self.inspect = inspect;
        cx.notify();
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        if !self.model.details.is_empty() {
            self.expanded = !self.expanded;
            cx.notify();
        }
    }
}

impl Render for PresentRowView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = theme.palette;
        let ty = theme.typography.clone();
        let locale = self.locale;
        let t = |key| locales::message(locale, key);
        let preparing = self.model.state == PresentState::Preparing;
        let expandable = !preparing && !self.model.details.is_empty();
        let open = self.expanded && expandable;
        let running = shimmering(self.model.state);
        let status_key = match self.model.state {
            PresentState::Preparing => "row.preparing",
            PresentState::Running => "row.running",
            PresentState::Ok => "row.ok",
            PresentState::Error => "row.error",
            PresentState::Stopped => "row.stopped",
        };
        let ink = if self.model.state == PresentState::Error {
            p.alias_state_error_primary
        } else {
            p.alias_label_tertiary
        };
        let now = Instant::now();
        let sweep = if running {
            self.shimmer_since.get_or_insert(now);
            window.request_animation_frame();
            let elapsed = now
                .duration_since(self.shimmer_since.unwrap())
                .as_secs_f32();
            let step = ((elapsed % 1.5) * 32.).floor();
            Some(step / 16. - 1.)
        } else {
            None
        };
        let shimmer = |color: Rgba, position: f32| {
            let strength = sweep.map_or(0., |x| {
                ((0.5 - (x + 0.5 - position).abs()) / 0.4).clamp(0., 1.)
            });
            mix(color, p.alias_label_shimmer, strength)
        };
        let glyph_color = p.alias_label_tertiary;
        let chevron_up = open;
        let chevron_visible = expandable && (open || self.hovered);
        let mut row = div()
            .id("present-summary")
            .flex()
            .items_center()
            .min_w_0()
            .h(px(24.0 + ty.delta()))
            .overflow_hidden()
            .font_family(ty.text_family.clone())
            .text_size(px(ty.secondary_size()))
            .line_height(px(24.0 + ty.delta()))
            .text_color(shimmer(ink, 0.35))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if this.hovered != *over {
                    this.hovered = *over;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(16.0 + ty.delta()))
                    .mr(px(6.0))
                    .text_color(glyph_color)
                    .child(
                        icon(if chevron_visible {
                            if chevron_up {
                                "chevron-up-outline"
                            } else {
                                "chevron-down-outline"
                            }
                        } else {
                            "deliver-doc"
                        })
                        .size(14.0 + ty.delta()),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(shimmer(ink, 0.2))
                    .child(t("row.title")),
            );
        if !preparing {
            row = row.child(
                div()
                    .ml(px(8.0))
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap(px(8.0))
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(px(12.0))
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_color(shimmer(ink, 0.5))
                            .child(t(status_key)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(shimmer(ink, 0.72))
                            .child(self.model.paths.clone()),
                    ),
            );
        }
        if expandable {
            row = row
                .track_focus(&self.disclosure)
                .tab_index(0)
                .cursor_pointer()
                .hover(move |s| s.text_color(p.alias_label_secondary))
                .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                    if !event.is_keyboard() {
                        this.toggle(cx);
                    }
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        window.prevent_default();
                        cx.stop_propagation();
                        this.toggle(cx);
                    }
                }));
        }
        let mut card = div().flex().flex_col().child(row);
        if open {
            let body = div()
                .my(px(8.0))
                .p(px(12.0))
                .rounded(px(16.0))
                .bg(p.alias_bg_layer_1)
                .font_family(ty.text_family.clone())
                .text_size(px(12.0))
                .text_color(p.alias_label_secondary)
                .whitespace_normal()
                .child(self.model.details.clone());
            card = card.child(body);
            if let Some(inspect) = self.inspect.clone() {
                card = card.child(
                    div()
                        .id("present-inspect")
                        .flex_none()
                        .py(px(4.0))
                        .text_size(px(12.0))
                        .text_color(p.alias_link)
                        .cursor_pointer()
                        .child(t("row.inspect"))
                        .on_click(move |_, window, cx| inspect(window, cx)),
                );
            }
        }
        card
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_keep_partial_json_verbatim() {
        assert_eq!(
            file_names(r#"{"files":[{"path":"a"},{"path":"b"}]}"#),
            "a, b"
        );
        assert_eq!(
            file_names(r#"{"files":[{"path":"a""#),
            r#"{"files":[{"path":"a""#
        );
        assert_eq!(file_names("plain"), "plain");
    }

    #[test]
    fn structured_result_blocks_serialize_like_json_stringify() {
        let call = PresentCall::Settled {
            args_raw: None,
            is_error: false,
            error: None,
            content: vec![
                PresentResultBlock::Text("first".into()),
                PresentResultBlock::Structured(dsh_prelude::serde_json::json!({
                    "type": "image",
                    "source": { "media_type": "image/png", "data": "AA==" }
                })),
            ],
        };
        assert_eq!(
            call.model().details,
            "first\n{\"type\":\"image\",\"source\":{\"media_type\":\"image/png\",\"data\":\"AA==\"}}"
        );
    }
}
