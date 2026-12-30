use gpui::{
    Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window, div, point, px,
};

use super::*;

/// Made up, in the form of a provider key.
fn key() -> String {
    format!("sk-{}", "0123456789abcdef".repeat(2))
}

#[test]
fn a_value_is_shortened_and_the_search_runs_once() {
    reset();
    let text = format!("use {} please", key());
    let hidden = format!("sk-01234{}", "*".repeat(27));
    let before = SEARCHES.get();
    for _ in 0..3 {
        assert_eq!(shortened(&text), format!("use {hidden} please"));
    }
    assert_eq!(SEARCHES.get(), before + 1);
    assert_eq!(shortened("no key here"), "no key here");
}

#[test]
fn the_eye_shows_one_value_until_the_chat_is_left() {
    reset();
    let text = format!("{} end", key());
    let drawn = || mask("message", &text, &[], "[]").expect("a value");
    let masked = drawn();
    assert!(!masked.text.contains(&key()));
    assert_eq!(&masked.text[masked.values[0].eye.clone()], "[]");
    assert_eq!(&masked.text[masked.moved(key().len())..], " end");
    assert_eq!(masked.stands()[0].1, SharedString::from(key()));
    flip(&masked.values[0].key);
    assert!(drawn().text.starts_with(&key()));
    assert!(mask("other", &text, &[], "[]").is_some_and(|other| !other.values[0].shown));
    flip(&masked.values[0].key);
    assert!(!drawn().values[0].shown);
    flip(&masked.values[0].key);
    reset();
    assert!(!drawn().values[0].shown, "hidden again");
    assert!(
        mask("message", &text, &[0..4], "[]").is_none(),
        "a link is not cut"
    );
}

struct Message(gpui::TextSelection, String);

impl Render for Message {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.0.begin_frame(gpui::rgb(0xaaccff).into());
        let open: super::super::md::OpenPath = Rc::new(|_, _, _| {});
        let message = super::super::md::render_user(&self.1, None, "message", open, cx);
        div()
            .w(px(900.0))
            .child(gpui::selectable_row(&self.0, 0, message))
    }
}

#[gpui::test]
fn copies_and_quotes_of_a_selection_hold_the_value_as_written(cx: &mut TestAppContext) {
    reset();
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Light,
            dsh_ui_prelude::Locale::En,
        )
    });
    let selection = gpui::TextSelection::default();
    let text = format!("use {} please", key());
    let (_, cx) = cx.add_window_view(|_, _| Message(selection.clone(), text.clone()));
    cx.update(|window, cx| window.draw(cx).clear());
    selection.press(point(px(0.0), px(8.0)), 1, false);
    selection.drag(point(px(899.0), px(8.0)));
    selection.release();
    // A frame collects the text of what is selected.
    cx.update(|window, cx| window.draw(cx).clear());
    let plain = |copied: String| super::super::md::without_padding(&copied);
    assert_eq!(selection.text().map(plain), Some(text.clone()), "cmd-c");
    let quoted: Vec<_> = selection
        .selected_rows()
        .into_iter()
        .map(|row| plain(row.text))
        .collect();
    assert_eq!(quoted, [text.clone()], "a quote");
    // A part of the shortened value takes all of it.
    selection.press(point(px(100.0), px(8.0)), 1, false);
    selection.drag(point(px(200.0), px(8.0)));
    selection.release();
    cx.update(|window, cx| window.draw(cx).clear());
    assert_eq!(selection.text().map(plain), Some(key()));
}
