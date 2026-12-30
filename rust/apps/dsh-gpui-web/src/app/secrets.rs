//! Keys, tokens and passwords in sent messages are shown shortened, with an eye
//! beside each that shows it. Copies and the model get the text as it was written.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use dsh_client_ui_secret_mask::units::u140a::{
    SecretNode, UserTextRule, create_secret_rule, locales,
};
use dsh_ui_prelude::{ActiveTheme, Catalog, icons};
use gpui::{
    AnyElement, AnyView, App, AppContext as _, Bounds, Context, Hsla, InteractiveText, IntoElement,
    ParentElement, Pixels, Render, SharedString, Styled, StyledText, TextLayout, TextRun, Window,
    div, px,
};

/// Messages whose search is kept.
const KEPT: usize = 256;

thread_local! {
    static FOUND: RefCell<HashMap<String, Rc<[SecretNode]>>> = RefCell::default();
    /// Values shown in full: the message they are in, and the value.
    static SHOWN: RefCell<HashSet<(SharedString, SharedString)>> = RefCell::default();
    #[cfg(test)]
    static SEARCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Hide every value again, as for a chat that was left.
pub(super) fn reset() {
    FOUND.with_borrow_mut(HashMap::clear);
    SHOWN.with_borrow_mut(HashSet::clear);
}

/// The values in `text`, searched for once.
fn found(text: &str) -> Rc<[SecretNode]> {
    if let Some(found) = FOUND.with_borrow(|kept| kept.get(text).cloned()) {
        return found;
    }
    #[cfg(test)]
    SEARCHES.set(SEARCHES.get() + 1);
    let rule = create_secret_rule();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(node) = rule.match_at(text, from) {
        from = node.end;
        found.push(node);
    }
    let found: Rc<[SecretNode]> = found.into();
    FOUND.with_borrow_mut(|kept| {
        if kept.len() >= KEPT {
            kept.clear();
        }
        kept.insert(text.to_owned(), found.clone());
    });
    found
}

/// `text` with its values shortened, where there is no eye to show them.
pub(super) fn shortened(text: &str) -> Cow<'_, str> {
    let found = found(text);
    if found.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut out = String::new();
    let mut at = 0;
    for node in found.iter() {
        out.push_str(&text[at..node.start]);
        out.push_str(&node.masked);
        at = node.end;
    }
    out.push_str(&text[at..]);
    Cow::Owned(out)
}

/// One value as it is drawn.
pub(super) struct Value {
    /// Its bytes in [`Masked::text`].
    pub(super) at: Range<usize>,
    /// The room behind it for the eye.
    pub(super) eye: Range<usize>,
    pub(super) key: (SharedString, SharedString),
    pub(super) shown: bool,
}

/// A text as it is drawn: values shortened or shown, each with room for an eye.
pub(super) struct Masked {
    pub(super) text: String,
    pub(super) values: Vec<Value>,
    /// The end of each value in the text as it was, and in [`Masked::text`].
    ends: Vec<(usize, usize, usize)>,
}

impl Masked {
    /// Where byte `at` of the text as it was is now. `at` lies outside the values.
    pub(super) fn moved(&self, at: usize) -> usize {
        match self
            .ends
            .iter()
            .rev()
            .find(|(start, end, _)| at >= *end || at > *start)
        {
            Some(&(_, end, now)) => now + at.saturating_sub(end),
            None => at,
        }
    }

    /// What a selection takes in place of the drawn bytes.
    pub(super) fn stands(&self) -> Vec<(Range<usize>, SharedString)> {
        self.values
            .iter()
            .flat_map(|value| {
                [
                    (value.at.clone(), value.key.1.clone()),
                    (value.eye.clone(), SharedString::default()),
                ]
            })
            .collect()
    }
}

/// `text` of the message `id` as it is drawn, or nothing where it holds no value.
/// A value that reaches into one of `links` stays as it is, so no link is cut.
pub(super) fn mask(id: &str, text: &str, links: &[Range<usize>], eye: &str) -> Option<Masked> {
    let found = found(text);
    let mut masked = Masked {
        text: String::new(),
        values: Vec::new(),
        ends: Vec::new(),
    };
    let mut at = 0;
    for node in found.iter() {
        if links
            .iter()
            .any(|link| link.start < node.end && node.start < link.end)
        {
            continue;
        }
        let raw = SharedString::from(text[node.start..node.end].to_owned());
        let key = (SharedString::from(id.to_owned()), raw);
        let shown = SHOWN.with_borrow(|all| all.contains(&key));
        masked.text.push_str(&text[at..node.start]);
        let start = masked.text.len();
        masked
            .text
            .push_str(if shown { &key.1 } else { &node.masked });
        let end = masked.text.len();
        masked.text.push_str(eye);
        masked.ends.push((node.start, node.end, masked.text.len()));
        masked.values.push(Value {
            at: start..end,
            eye: end..masked.text.len(),
            key,
            shown,
        });
        at = node.end;
    }
    if masked.values.is_empty() {
        return None;
    }
    masked.text.push_str(&text[at..]);
    Some(masked)
}

pub(super) fn toggle(key: &(SharedString, SharedString), window: &mut Window) {
    flip(key);
    window.refresh();
}

fn flip(key: &(SharedString, SharedString)) {
    SHOWN.with_borrow_mut(|all| {
        if !all.remove(key) {
            all.insert(key.clone());
        }
    });
}

/// Draw the eye of a value into the room kept for it.
pub(super) fn paint_eye(
    layout: &TextLayout,
    eye: Range<usize>,
    shown: bool,
    color: Hsla,
    window: &mut Window,
    cx: &App,
) {
    let Some(room) = layout.range_bounds(eye).into_iter().next() else {
        return;
    };
    let font = window.text_style().font_size.to_pixels(window.rem_size());
    let line: Pixels = layout.line_height();
    let origin = gpui::point(room.origin.x + px(2.0), room.origin.y + (line - font) / 2.0);
    let glyph = if shown {
        "eye-off-outline"
    } else {
        "eye-outline"
    };
    let _ = window.paint_svg(
        Bounds {
            origin,
            size: gpui::size(font, font),
        },
        icons::icon_asset_path(glyph, icons::IconWeight::Medium),
        gpui::TransformationMatrix::default(),
        color,
        cx,
    );
}

/// What the eye does, as a tooltip.
pub(super) fn tooltip(shown: bool, cx: &mut App) -> AnyView {
    let locale = cx.global::<Catalog>().locale();
    let key = if shown {
        locales::SECRET_HIDE
    } else {
        locales::SECRET_REVEAL
    };
    cx.new(|_| Label(locales::t(locale, key))).into()
}

struct Label(&'static str);

impl Render for Label {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(p.alias_border_l1)
            .bg(p.alias_hovercard_bg)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_primary)
            .child(self.0)
    }
}

/// A `/goal` input drawn in `runs`, with the values after its command shortened.
pub(super) fn goal_text(
    text: String,
    runs: Vec<TextRun>,
    code: &SharedString,
    cx: &App,
) -> AnyElement {
    let Some(masked) = mask("goal", &text, &[], super::md::REFERENCE_SLOT) else {
        return StyledText::new(text).with_runs(runs).into_any_element();
    };
    let mut split = Vec::new();
    let mut start = 0;
    for run in runs {
        let end = start + run.len;
        let (from, stop) = (masked.moved(start), masked.moved(end));
        let mut at = from;
        for value in masked
            .values
            .iter()
            .filter(|value| value.at.start >= from && value.at.end <= stop)
        {
            let mut mono = run.clone();
            mono.font.family = code.clone();
            mono.len = value.at.len();
            split.push(TextRun {
                len: value.at.start - at,
                ..run.clone()
            });
            split.push(mono);
            at = value.at.end;
        }
        split.push(TextRun {
            len: stop - at,
            ..run
        });
        start = end;
    }
    split.retain(|run| run.len > 0);
    let styled = StyledText::new(masked.text.clone())
        .with_runs(split)
        .stands_for(masked.stands());
    let layout = styled.layout().clone();
    let color: Hsla = cx.theme().palette.alias_label_secondary.into();
    let eyes: Vec<_> = masked
        .values
        .into_iter()
        .map(|value| (value.eye, value.shown, value.key))
        .collect();
    let ranges: Vec<_> = eyes.iter().map(|(eye, ..)| eye.clone()).collect();
    let (clicked, hovered) = (eyes.clone(), eyes.clone());
    let text = InteractiveText::new("goal-secrets", styled)
        .click_slop(super::selection::click_slop())
        .on_click(ranges, move |ix, window, _| {
            if let Some((.., key)) = clicked.get(ix) {
                toggle(key, window);
            }
        })
        .tooltip(move |index, _, cx| {
            let (_, shown, _) = hovered.iter().find(|(eye, ..)| eye.contains(&index))?;
            Some(tooltip(*shown, cx))
        });
    div()
        .relative()
        .child(text)
        .child(
            gpui::canvas(
                |_, _, _| (),
                move |_, (), window, cx| {
                    for (eye, shown, _) in &eyes {
                        paint_eye(&layout, eye.clone(), *shown, color, window, cx);
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "secrets_tests.rs"]
mod tests;
