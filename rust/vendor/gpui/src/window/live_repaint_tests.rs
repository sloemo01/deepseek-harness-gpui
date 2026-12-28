use super::*;
use crate::{ParentElement, Styled, TestAppContext, canvas, div, hsla, live};

struct Root(Box<dyn Fn() -> AnyElement>);

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        (self.0)()
    }
}

fn fresh(w: &mut Window, cx: &mut App) {
    w.refresh();
    w.draw(cx).clear();
}

// Only choose which entries are due. No mocks of layout, scene, clipping, or replay.
fn tick(w: &mut Window, cx: &mut App, due: &[usize]) {
    let now = Instant::now();
    for (i, entry) in w.rendered_frame.live_paints.iter_mut().enumerate() {
        entry.due = if due.contains(&i) {
            now
        } else {
            now + Duration::from_secs(3600)
        };
    }
    assert!(w.live_paint_is_due());
    w.draw_live_paints(cx).clear();
}

fn snapshot(w: &Window) -> Vec<(u32, Bounds<ScaledPixels>, ContentMask<ScaledPixels>, Hsla)> {
    w.rendered_frame
        .scene
        .quads
        .iter()
        .map(|q| {
            (
                q.order,
                q.bounds,
                q.content_mask.clone(),
                q.background.solid,
            )
        })
        .collect()
}

#[crate::test]
fn blank_before_sibling_can_light_up(cx: &mut TestAppContext) {
    let lit = Rc::new(Cell::new(false));
    let state = lit.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        Root(Box::new(move || {
            let state = state.clone();
            div()
                .child(live("blink", Duration::from_secs(1), move |_| {
                    let visible = state.get();
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), w, _| {
                            if visible {
                                w.paint_quad(fill(bounds, crate::red()));
                            }
                        },
                    )
                    .size(px(10.))
                }))
                .child(live("second", Duration::from_secs(1), |_| {
                    live("nested", Duration::from_secs(1), |_| {
                        div().size(px(10.)).bg(hsla(0.6, 1., 0.5, 1.))
                    })
                }))
                .into_any_element()
        }))
    });
    cx.update(|w, cx| {
        fresh(w, cx);
        assert_eq!(snapshot(w).len(), 1);
        assert_eq!(w.rendered_frame.live_paints.len(), 2);
        lit.set(true);
        tick(w, cx, &[0, 1]);
        let partial = snapshot(w);
        fresh(w, cx);
        let full = snapshot(w);
        assert_eq!(full.len(), 2);
        assert_eq!(partial, full, "a zero-op sibling is not a nested callback");
    });
}

#[crate::test]
fn selected_text_retains_its_highlight_between_draws(cx: &mut TestAppContext) {
    use crate::{StyledText, TextSelection, selectable_row};
    let selection = TextSelection::default();
    let row = selection.clone();
    let renders = Rc::new(Cell::new(0));
    let count = renders.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        Root(Box::new(move || {
            count.set(count.get() + 1);
            row.begin_frame(hsla(0.25, 1., 0.5, 0.5));
            div()
                .child(selectable_row(
                    &row,
                    0,
                    live("status", Duration::from_secs(1), |_| {
                        StyledText::new("waiting")
                    }),
                ))
                .child(live("other", Duration::from_secs(1), |_| {
                    div().size(px(8.))
                }))
                .into_any_element()
        }))
    });
    cx.update(|w, cx| {
        fresh(w, cx);
        selection.press(point(px(1.), px(1.)), 3, false);
        selection.release();
        fresh(w, cx);
        assert_eq!(selection.text().as_deref(), Some("waiting"));
        let selected = snapshot(w);
        assert!(!selected.is_empty(), "fixture must draw selection geometry");
        let cursors = w.rendered_frame.cursor_styles.len();
        assert!(cursors > 0);
        let before = renders.get();
        tick(w, cx, &[1]);
        assert_eq!(renders.get(), before);
        assert_eq!(selected, snapshot(w));
        tick(w, cx, &[0]);
        assert_eq!(renders.get(), before + 1);
        let partial = snapshot(w);
        assert_eq!(w.rendered_frame.cursor_styles.len(), cursors);
        assert_eq!(selection.text().as_deref(), Some("waiting"));
        fresh(w, cx);
        assert_eq!(selected, snapshot(w));
        assert_eq!(
            partial, selected,
            "unchanged selected text lost its painted selection"
        );
        assert!(selection.clear());
        fresh(w, cx);
        let before = renders.get();
        tick(w, cx, &[0, 1]);
        assert_eq!(renders.get(), before);
        assert!(snapshot(w).is_empty());
    });
}
