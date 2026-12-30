//! The line beside an expanded work row or a segment of a program branch.

use std::cell::RefCell;
use std::rc::Rc;

use dsh_ui_prelude::{ActiveTheme, components::hairline};
use gpui::{
    AnyElement, App, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, prelude::FluentBuilder, px,
};

use super::{Hero, motion, steps::Type};

pub(super) fn width(typ: Type) -> Pixels {
    px(22.0 + typ.delta())
}

type Click = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Default)]
struct Hovered {
    hot: Option<SharedString>,
    leaving: Option<SharedString>,
}

thread_local! {
    static HOVER: RefCell<Hovered> = RefCell::default();
}

pub(super) fn reset() {
    HOVER.with_borrow_mut(|hover| {
        for id in hover.hot.take().into_iter().chain(hover.leaving.take()) {
            motion::forget(&id);
        }
    });
}

fn set_hover(key: &SharedString, hovering: bool) -> bool {
    HOVER.with_borrow_mut(|hover| {
        let was_hot = hover.hot.as_ref() == Some(key);
        if was_hot == hovering {
            return false;
        }
        let leaving = std::mem::replace(&mut hover.hot, hovering.then(|| key.clone()));
        let gone = std::mem::replace(&mut hover.leaving, leaving);
        if let Some(gone) = gone.filter(|gone| hover.hot.as_ref() != Some(gone)) {
            motion::forget(&gone);
        }
        if hovering {
            motion::begin(key.clone(), 0.0, 0.12);
        }
        true
    })
}

fn stripe(delta: f32, rest: Hsla, highlight: Hsla, t: f32) -> AnyElement {
    let thin = hairline();
    let thick = thin + (px(2.0) - thin) * t;
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(8.0 + delta / 2.0) - thick / 2.0)
        .w(thick)
        .bg(rest)
        .when(t > 0.0, |line| {
            line.child(div().absolute().inset_0().bg(highlight).opacity(t))
        })
        .into_any_element()
}

fn rail(
    id: SharedString,
    target: SharedString,
    left: Pixels,
    typ: Type,
    click: Option<Click>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let rest = p.alias_border_l2.into();
    let highlight = p.alias_label_secondary.into();
    let delta = typ.delta();
    let (hot, leaving) = HOVER.with_borrow(|hover| {
        (
            hover.hot.as_ref() == Some(&target),
            hover.leaving.as_ref() == Some(&target),
        )
    });
    let moving_line = if click.is_some() && (hot || leaving) {
        let target = target.clone();
        motion::sprung(
            target.clone(),
            if hot { 1.0 } else { 0.0 },
            0.12,
            move |progress| {
                if leaving && progress <= 0.0 {
                    motion::forget(&target);
                    HOVER.with_borrow_mut(|hover| {
                        if hover.leaving.as_ref() == Some(&target) {
                            hover.leaving = None;
                        }
                    });
                }
                stripe(delta, rest, highlight, progress.clamp(0.0, 1.0))
            },
        )
    } else {
        stripe(delta, rest, highlight, 0.0)
    };
    let gutter = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(left)
        .w(width(typ))
        .child(moving_line);
    #[cfg(test)]
    let gutter = gutter.debug_selector(|| "work-collapse-gutter".into());
    let Some(click) = click else {
        return gutter.into_any_element();
    };
    let hover_key = target.clone();
    gutter
        .id(id)
        .cursor_pointer()
        .on_hover(move |over, window, _| {
            if set_hover(&hover_key, *over) {
                window.refresh();
            }
        })
        .on_click(move |event, window, cx| {
            cx.stop_propagation();
            if super::selection::dragged(event) {
                return;
            }
            set_hover(&target, false);
            click(window, cx);
        })
        .into_any_element()
}

/// One segment. Siblings of a program share its hover state, but each owns its
/// own hit target and the narrower nested rails never overlap.
pub(super) fn segment(
    key: &str,
    member: &str,
    left: Pixels,
    typ: Type,
    owner: Option<&WeakEntity<Hero>>,
    cx: &App,
) -> AnyElement {
    let target = format!("{key}:gutter").into();
    let click = owner.map(|hero| {
        let (hero, key) = (hero.clone(), key.to_owned());
        Rc::new(move |_: &mut Window, cx: &mut App| {
            let _ = hero.update(cx, |hero, cx| hero.close_from_gutter(&key, cx));
        }) as Click
    });
    rail(
        format!("{member}:{key}:gutter-seat").into(),
        target,
        left,
        typ,
        click,
        cx,
    )
}

/// A body with its gutter outside the content's own scrolling area. Use the
/// existing inset for bodies that already start at the text column.
pub(super) fn body(
    body: impl IntoElement,
    key: &str,
    typ: Type,
    indent: bool,
    owner: Option<&WeakEntity<Hero>>,
    cx: &App,
) -> AnyElement {
    div()
        .relative()
        .flex()
        .flex_col()
        .min_w_0()
        .when(indent, |body| body.pl(width(typ)))
        .child(body)
        .child(segment(key, key, px(0.0), typ, owner, cx))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, Modifiers, MouseButton, Render, TestAppContext, point};
    use std::cell::Cell;

    struct Branch {
        inner: Rc<Cell<usize>>,
        outer: Rc<Cell<usize>>,
        verbose: bool,
    }

    impl Render for Branch {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let typ = Type {
                body: 14.0,
                session: None,
            };
            let (inner, outer) = (self.inner.clone(), self.outer.clone());
            let inner: Click = Rc::new(move |_, _| inner.set(inner.get() + 1));
            let outer: Click = Rc::new(move |_, _| outer.set(outer.get() + 1));
            div()
                .relative()
                .w(px(300.0))
                .h(px(100.0))
                .child(div().pl(px(44.0)).child("Text beside both gutters"))
                .child(rail(
                    "outer".into(),
                    "outer".into(),
                    px(0.0),
                    typ,
                    (!self.verbose).then_some(outer),
                    cx,
                ))
                .child(rail(
                    "inner".into(),
                    "inner".into(),
                    px(22.0),
                    typ,
                    (!self.verbose).then_some(inner),
                    cx,
                ))
        }
    }

    #[gpui::test]
    fn nested_gutter_clicks_are_local_and_text_drags_do_not_close(cx: &mut TestAppContext) {
        cx.update(|cx| dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark));
        let (inner, outer) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (view, cx) = cx.add_window_view(|_, _| Branch {
            inner: inner.clone(),
            outer: outer.clone(),
            verbose: false,
        });
        let modifiers = Modifiers::default();
        let spot = point(px(41.0), px(20.0));
        let text = point(px(70.0), px(20.0));
        cx.simulate_mouse_down(text, MouseButton::Left, modifiers);
        cx.simulate_mouse_move(spot, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(spot, MouseButton::Left, modifiers);
        assert_eq!((inner.get(), outer.get()), (0, 0));
        cx.simulate_click(spot, modifiers);
        assert_eq!((inner.get(), outer.get()), (1, 0));
        cx.simulate_click(point(px(20.0), px(60.0)), modifiers);
        assert_eq!((inner.get(), outer.get()), (1, 1));
        view.update(cx, |page, cx| {
            page.verbose = true;
            cx.notify();
        });
        cx.simulate_click(spot, modifiers);
        cx.simulate_click(point(px(20.0), px(60.0)), modifiers);
        assert_eq!((inner.get(), outer.get()), (1, 1));
        reset();
    }
}
