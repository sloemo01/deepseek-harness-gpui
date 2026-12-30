//! client-images.jsx:143–167: the chat row of one image call. The finished
//! image itself is drawn below the turn by [`super::original::preview`].
use super::{
    super::{
        Hero,
        steps::Type,
        tool_call::ToolCall,
        tool_cards,
    },
    t,
};
use dsh_ui_prelude::{ActiveTheme, icons::icon};
use gpui::{AnyElement, App, FontWeight, Hsla, SharedString, WeakEntity, div, prelude::*, px};
use serde_json::Value;

const TOOL: &str = "codex_image_generate";

fn cut(value: &Value, max: usize) -> Option<String> {
    value.as_str().map(|text| text.chars().take(max).collect())
}

/// "Image details": which model was asked for, which one answered, and the sizes.
fn details(meta: &Value, text: impl Fn(&'static str) -> &'static str) -> Option<Vec<String>> {
    let requested = cut(&meta["requestedModel"], 100)?;
    let side = |key: &str| {
        meta["original"][key]
            .as_u64()
            .map_or_else(|| "–".to_owned(), |side| side.to_string())
    };
    Some(vec![
        format!("{}: {requested}", text("imageRequestedModel")),
        format!(
            "{}: {}",
            text("imageReportedModel"),
            cut(&meta["reportedModel"], 100)
                .unwrap_or_else(|| text("imageModelUnreported").to_owned())
        ),
        format!(
            "{}: {} · {}: {} × {}",
            text("imageRequestedSize"),
            cut(&meta["requestedSize"], 40).unwrap_or_else(|| "auto".to_owned()),
            text("imageActualSize"),
            side("width"),
            side("height")
        ),
    ])
}

/// The row of an image call, or `None` for any other tool.
pub(crate) fn row(
    key: &str,
    call: &ToolCall,
    expanded: bool,
    typ: Type,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    if call.name() != TOOL {
        return None;
    }
    let p = cx.theme().palette;
    let block = call.block();
    let result = block.result();
    let failed = result.is_some_and(|result| result.is_error);
    let secondary = Hsla::from(p.alias_label_secondary);
    let (leading, state) = match result {
        None => (
            tool_cards::spinner(format!("{key}:running"), 16.0, secondary),
            "imageGenerating",
        ),
        Some(_) if failed => (
            icon("warning-outline")
                .size(16.0)
                .color(Hsla::from(p.alias_state_error_primary))
                .into_any_element(),
            "imageFailed",
        ),
        Some(_) => (
            icon("link-image").size(16.0).color(secondary).into_any_element(),
            "imageGenerated",
        ),
    };
    let size = typ.secondary();
    let error = result.filter(|_| failed).and_then(|result| {
        result
            .content
            .iter()
            .filter(|block| block.kind == "text")
            .find_map(|block| block.text.clone())
    });
    let facts = result
        .filter(|_| !failed)
        .and_then(|result| details(result.meta.as_ref()?, |key| t(cx, key)));
    let toggle = {
        let (key, hero) = (key.to_owned(), hero.clone());
        move |event: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut App| {
            if super::super::selection::dragged(event) {
                return;
            }
            let key = key.clone();
            let _ = hero.update(cx, |hero, cx| hero.toggle_turn(key, cx));
        }
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .my(px(4.0))
            .text_size(px(size))
            .line_height(px(size + 7.0))
            .child(gpui::unselectable(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .min_h(px(24.0))
                    .child(div().flex_none().child(leading))
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_primary)
                            .child(t(cx, "imageGenerate")),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(p.alias_label_tertiary)
                            .child(t(cx, state)),
                    ),
            ))
            .when_some(facts, |row, facts| {
                row.child(
                    div()
                        .ml(px(24.0))
                        .flex()
                        .flex_col()
                        .text_size(px(12.0))
                        .text_color(p.alias_label_secondary)
                        .child(
                            div()
                                .id(SharedString::from(format!("{key}:details")))
                                .flex()
                                .items_center()
                                .justify_between()
                                .min_h(px(32.0))
                                .mx(px(-10.0))
                                .px(px(10.0))
                                .rounded(px(8.0))
                                .cursor_pointer()
                                .text_color(p.alias_label_primary)
                                .hover(|style| style.bg(p.alias_interactive_bg_hover))
                                .on_click(toggle)
                                .child(gpui::unselectable(t(cx, "imageDetails")))
                                .child(
                                    dsh_ui_prelude::icons::disclosure("image-details-chevron", expanded, 12.0)
                                        .color(Hsla::from(p.alias_label_tertiary)),
                                ),
                        )
                        .when(expanded, |details| {
                            details.child(
                                div()
                                    .my(px(6.0))
                                    .children(facts.into_iter().map(|line| div().child(line))),
                            )
                        }),
                )
            })
            .when_some(error, |row, error| {
                row.child(
                    div()
                        .ml(px(24.0))
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .whitespace_normal()
                        .text_color(p.alias_state_error_primary)
                        .child(error),
                )
            })
            .into_any_element(),
    )
}

#[test]
fn details_name_both_models_and_sizes() {
    let meta = serde_json::json!({"requestedModel":"gpt-image-2","original":{"width":1024,"height":1536}});
    let lines = details(&meta, |key| key).unwrap_or_default();
    assert_eq!(
        lines,
        [
            "imageRequestedModel: gpt-image-2",
            "imageReportedModel: imageModelUnreported",
            "imageRequestedSize: auto · imageActualSize: 1024 × 1536",
        ]
    );
    assert!(details(&Value::Null, |key| key).is_none());
}
