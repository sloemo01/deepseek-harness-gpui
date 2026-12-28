//! Pick an element of the native client's own UI and describe it for the agent.
//!
//! Adapted from gpui-agentation (MIT): the picked element's call site, bounds
//! and written style become Markdown the user sends from the composer. gpui's
//! inspector does the picking; this crate captures what it selects.
#![cfg(target_os = "macos")]

mod style;

use gpui::{App, Bounds, DivInspectorState, Empty, Global, Pixels, Window, WindowId};
use std::collections::{BTreeMap, HashMap};
use style::{ColorTarget, describe_color, layers, length_pixels, number};

/// The element the inspector selected in a window.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    /// The path of element ids down to the nearest element with an id.
    pub element: String,
    /// `file:line:column` of the call that built the element, from the
    /// workspace root of the Rust sources.
    pub source: String,
    /// Logical bounds in the window.
    pub bounds: Bounds<Pixels>,
    /// Written style, by property name.
    pub properties: BTreeMap<&'static str, String>,
}

#[derive(Default)]
struct Picks(HashMap<WindowId, Pick>);
impl Global for Picks {}

/// Record every selected `div`'s description; call once at startup.
pub fn install(cx: &mut App) {
    if cx.has_global::<Picks>() {
        return;
    }
    cx.set_global(Picks::default());
    cx.register_inspector_element(|id, state: &DivInspectorState, window, cx| {
        let pick = describe(&id, state, window);
        let picks = &mut cx.global_mut::<Picks>().0;
        let key = window.window_handle().window_id();
        if picks.get(&key) != Some(&pick) {
            picks.insert(key, pick);
        }
        Empty
    });
}

/// The window's last selection, if any.
pub fn pick(window: &Window, cx: &App) -> Option<Pick> {
    cx.try_global::<Picks>()?
        .0
        .get(&window.window_handle().window_id())
        .cloned()
}

/// Forget the window's selection.
pub fn clear(window: &Window, cx: &mut App) {
    if cx.has_global::<Picks>() {
        cx.global_mut::<Picks>()
            .0
            .remove(&window.window_handle().window_id());
    }
}

fn describe(id: &gpui::InspectorElementId, state: &DivInspectorState, window: &Window) -> Pick {
    let location = id.path.source_location;
    let rem = window.rem_size();
    let style = &state.base_style;
    let written = layers(style, rem);
    let sides = |values: [style::Side; 4]| values.map(|value| value.to_string()).join(" / ");
    let size = |value, fallback| format!("{} px", number(length_pixels(value, fallback, rem)));
    Pick {
        element: id.path.global_id.to_string(),
        source: format!(
            "{}:{}:{}",
            location.file(),
            location.line(),
            location.column()
        ),
        bounds: state.bounds,
        properties: BTreeMap::from([
            ("Width", size(style.size.width, state.bounds.size.width)),
            ("Height", size(style.size.height, state.bounds.size.height)),
            ("Padding", sides(written.padding)),
            ("Margin", sides(written.margin)),
            ("Border", sides(written.border)),
            ("Opacity", number(style.opacity.unwrap_or(1.))),
            ("Background", describe_color(ColorTarget::Background.read(style))),
            ("Text color", describe_color(ColorTarget::Text.read(style))),
        ]),
    }
}

/// Markdown for the composer: each note, then where its element is built.
pub fn markdown(notes: &[(Pick, String)]) -> String {
    let mut out = String::new();
    for (index, (pick, note)) in notes.iter().enumerate() {
        let bounds = pick.bounds;
        if index > 0 {
            out.push('\n');
        }
        out.push_str(&format!(
            "**UI feedback {}** on `{}`\n\n{}\n\n- Source: `rust/{}`\n- Element: `{}`\n- Bounds: {}×{} at ({}, {})\n",
            index + 1,
            short(&pick.element),
            note.trim(),
            pick.source,
            pick.element,
            number(bounds.size.width.into()),
            number(bounds.size.height.into()),
            number(bounds.origin.x.into()),
            number(bounds.origin.y.into()),
        ));
        for (name, value) in &pick.properties {
            out.push_str(&format!("- {name}: {value}\n"));
        }
    }
    out
}

fn short(element: &str) -> &str {
    element.rsplit('.').next().unwrap_or(element)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    #[test]
    fn markdown_puts_the_note_before_the_source() {
        let pick = Pick {
            element: "root.chat.send".into(),
            source: "apps/dsh-gpui-web/src/app/chat.rs:10:5".into(),
            bounds: Bounds::new(point(px(1.), px(2.)), size(px(30.), px(40.))),
            properties: BTreeMap::from([("Opacity", "1".to_string())]),
        };
        assert_eq!(
            markdown(&[(pick, " Make it larger \n".into())]),
            "**UI feedback 1** on `send`\n\nMake it larger\n\n- Source: `rust/apps/dsh-gpui-web/src/app/chat.rs:10:5`\n- Element: `root.chat.send`\n- Bounds: 30×40 at (1, 2)\n- Opacity: 1\n"
        );
    }
}
