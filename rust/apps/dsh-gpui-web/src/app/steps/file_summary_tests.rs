use std::cell::RefCell;
use std::ops::Range;

use dsh_client_ui_tool::units::u127a::ToolRowFileTarget;
use gpui::{AppContext, Bounds, Context, Entity, Render, TestAppContext, TextLayout};
use serde_json::json;

use super::super::tool_call::{Body, Settled, ToolCall};
use super::*;

struct Ink {
    layout: TextLayout,
    source: String,
    ranges: Vec<Range<usize>>,
}

thread_local! {
    static INK: RefCell<Option<Vec<Ink>>> = const { RefCell::new(None) };
}

pub(in crate::app) fn observe(layout: &TextLayout, source: &str, ranges: Vec<Range<usize>>) {
    INK.with_borrow_mut(|ink| {
        if let Some(ink) = ink {
            ink.push(Ink {
                layout: layout.clone(),
                source: source.into(),
                ranges,
            });
        }
    });
}

fn capture(cx: &mut gpui::VisualTestContext) -> Vec<Ink> {
    INK.with_borrow_mut(|ink| *ink = Some(Vec::new()));
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
    INK.with_borrow_mut(|ink| ink.take().unwrap())
}

fn target(index: usize, label: String) -> ToolRowFileTarget {
    ToolRowFileTarget {
        id: index,
        file_path: Some(label.clone()),
        from: None,
        label,
    }
}

struct Fixture {
    hero: Entity<Hero>,
    targets: Vec<ToolRowFileTarget>,
    width: Pixels,
    call: Option<ToolCall>,
    hits: Option<Rc<RefCell<Hits>>>,
    image: bool,
}

impl Render for Fixture {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let single = self.targets.len() == 1;
        let view = self
            .call
            .as_ref()
            .map(|call| call.head(cx))
            .unwrap_or_else(|| {
                Rc::new(View {
                    title: "Edit".into(),
                    strong_title: false,
                    glyph: "edit-outline",
                    state: ToolRowState::Ok,
                    summary: self
                        .targets
                        .iter()
                        .map(|file| match &file.from {
                            Some(from) => format!("{from}{FILE_TARGET_MOVE}{}", file.label),
                            None => file.label.clone(),
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                        .into(),
                    open_summary: None,
                    suffix: Some("5KB".into()),
                    exit: None,
                    link: if single {
                        Link::File {
                            path: self.targets[0].label.clone(),
                            line: None,
                        }
                    } else {
                        Link::Files(self.targets.clone())
                    },
                    totals: (!single).then_some((34, 1)),
                    expandable: true,
                    pictured: false,
                    body: self.image.then(|| Body::Image {
                        model: dsh_client_ui_tool::units::u127a::ImageCardModel {
                            path: self.targets[0].label.clone(),
                            images: vec![],
                            extra_text: None,
                        },
                        pictures: Rc::from([]),
                    }),
                })
            });
        if self.image {
            return div()
                .w(self.width)
                .child(
                    super::super::tool_cards::body(
                        "image",
                        "image".into(),
                        &view,
                        "image",
                        Type {
                            body: 14.0,
                            session: None,
                        },
                        &self.hero.downgrade(),
                        cx,
                    )
                    .unwrap(),
                )
                .into_any_element();
        }
        let color = cx.theme().palette.alias_label_tertiary;
        let running = view.state == ToolRowState::Running;
        let summary = if let (Some(hits), Link::Files(targets)) = (&self.hits, &view.link) {
            let (opens, menus) = (hits.clone(), hits.clone());
            file_summary(
                "file-summary-fixture",
                targets,
                color.into(),
                move |path, _, _| opens.borrow_mut().opened.push(path.to_owned()),
                move |path, _, cx| {
                    menus.borrow_mut().menus.push(path.to_owned());
                    cx.stop_propagation();
                },
            )
        } else {
            tool_summary(
                "file-summary-fixture",
                &view,
                view.summary.clone(),
                running,
                color.into(),
                &self.hero.downgrade(),
                cx,
            )
        };
        div()
            .id("file-summary-fixture-row")
            .flex()
            .items_center()
            .w(self.width)
            .h(px(24.0))
            .overflow_hidden()
            .text_size(px(13.0))
            .line_height(px(24.0))
            .text_color(color)
            .when_some(self.hits.clone(), |row, hits| {
                row.on_click(move |_, _, _| hits.borrow_mut().toggles += 1)
            })
            .child(div().flex_none().child(view.title.clone()))
            .child(separator(cx))
            .child(summary)
            .children(tool_trailing(&view, false, cx))
            .into_any_element()
    }
}

#[derive(Default)]
struct Hits {
    opened: Vec<String>,
    menus: Vec<String>,
    toggles: usize,
}

fn fixture(
    window: &mut Window,
    cx: &mut Context<Fixture>,
    targets: Vec<ToolRowFileTarget>,
    width: f32,
) -> Fixture {
    Fixture {
        hero: cx.new(|cx| Hero::new(window, cx)),
        targets,
        width: px(width),
        call: None,
        hits: None,
        image: false,
    }
}

fn setup(cx: &mut TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
        dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
        dsh_ui_prelude::components::InputModality::init(cx);
    });
}

fn paths(ink: &[Ink]) -> Vec<Bounds<Pixels>> {
    ink.iter()
        .flat_map(|ink| {
            ink.ranges.iter().flat_map(|range| {
                let end = ink
                    .layout
                    .visible_prefix_len(&ink.source, FILE_SUMMARY_ELLIPSIS)
                    .unwrap_or(ink.layout.len());
                ink.layout.range_bounds(range.start..range.end.min(end))
            })
        })
        .collect()
}

#[gpui::test]
fn a_narrow_edit_row_does_not_paint_paths_on_top_of_each_other(cx: &mut TestAppContext) {
    setup(cx);
    let (_, cx) = cx.add_window_view(|window, cx| {
        fixture(
            window,
            cx,
            (0..4)
                .map(|i| target(i, format!("src/folder-with-a-long-name/fixture-{i}.rs")))
                .collect(),
            360.0,
        )
    });
    let ink = capture(cx);
    let positions = paths(&ink);
    assert!(!positions.is_empty(), "paths are painted");
    assert!(
        positions
            .windows(2)
            .all(|pair| pair[0].right() <= pair[1].left()),
        "painted paths must not overlap: {positions:?}"
    );
}

#[gpui::test]
fn file_lists_share_one_line_and_keep_room_for_size_and_counts(cx: &mut TestAppContext) {
    setup(cx);
    let (view, cx) = cx.add_window_view(|window, cx| fixture(window, cx, vec![], 360.0));
    for count in [2, 4, 12] {
        for width in [270.0, 1_010.0] {
            view.update(cx, |fixture, cx| {
                fixture.targets = (0..count)
                    .map(|index| target(index, format!("f{index}.rs")))
                    .collect();
                fixture.width = px(width);
                cx.notify();
            });
            let ink = capture(cx);
            assert_eq!(ink.len(), 1, "shape the list once");
            let layout = &ink[0].layout;
            let size = cx.debug_bounds("tool-summary-size").unwrap();
            let counts = cx.debug_bounds("tool-summary-counts").unwrap();
            assert!(
                counts.right() <= px(width) + px(1.0),
                "{count} paths in {width}px"
            );
            assert!(size.right() <= counts.left());
            let glyphs = layout.range_bounds(0..layout.len());
            assert_eq!(glyphs.len(), 1);
            assert!(glyphs[0].right() <= size.left() + px(1.0));
            let shown = layout.text();
            if count >= 4 && width < 300.0 {
                assert!(
                    shown.ends_with('…') && shown.matches('…').count() == 1,
                    "{shown}"
                );
            } else if width > 1_000.0 {
                assert_eq!(shown, ink[0].source);
            }
            assert!(
                paths(&ink)
                    .windows(2)
                    .all(|pair| pair[0].right() <= pair[1].left())
            );
        }
    }
}

#[gpui::test]
fn visible_file_paths_receive_clicks_but_the_ellipsis_and_punctuation_do_not(
    cx: &mut TestAppContext,
) {
    setup(cx);
    let hits = Rc::new(RefCell::new(Hits::default()));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut moved = target(1, "folder/very-long-move-destination.txt".into());
        moved.from = Some("b.rs".into());
        let mut gone = target(2, "deleted.rs".into());
        gone.file_path = None;
        let mut view = fixture(
            window,
            cx,
            vec![
                target(0, "a.rs".into()),
                moved,
                gone,
                target(3, "last.rs".into()),
            ],
            700.0,
        );
        view.hits = Some(hits.clone());
        view
    });
    let click = |cx: &mut gpui::VisualTestContext, at, right: bool| {
        let keys = gpui::Modifiers::none();
        cx.simulate_mouse_move(at, None, keys);
        if right {
            cx.simulate_mouse_down(at, gpui::MouseButton::Right, keys);
            cx.simulate_mouse_up(at, gpui::MouseButton::Right, keys);
        } else {
            cx.simulate_click(at, keys);
        }
    };
    let point_of = |ink: &Ink, byte| {
        let pos = ink.layout.position_for_index(byte).unwrap();
        pos + point(px(2.0), px(10.0))
    };
    let wide = capture(cx);
    let row = &wide[0];
    let first = point_of(row, 0);
    let last = point_of(row, row.source.find("last.rs").unwrap());
    for at in [first, last] {
        click(cx, at, false);
        click(cx, at, true);
    }
    assert_eq!(hits.borrow().opened, ["a.rs", "last.rs"]);
    assert_eq!(hits.borrow().menus, ["a.rs", "last.rs"]);
    assert_eq!(hits.borrow().toggles, 0);
    for byte in [
        row.source.find(',').unwrap(),
        row.source.find('→').unwrap(),
        row.source.find("b.rs").unwrap(),
        row.source.find("deleted.rs").unwrap(),
    ] {
        let at = point_of(row, byte);
        click(cx, at, false);
        click(cx, at, true);
    }
    click(cx, point(px(695.0), px(12.0)), false);
    assert_eq!(hits.borrow().toggles, 5);
    assert_eq!(hits.borrow().opened.len(), 2);
    assert_eq!(hits.borrow().menus.len(), 2);

    view.update(cx, |view, cx| {
        view.width = px(325.0);
        cx.notify();
    });
    let narrow = capture(cx);
    let row = &narrow[0];
    let prefix = row
        .layout
        .visible_prefix_len(&row.source, FILE_SUMMARY_ELLIPSIS)
        .unwrap();
    let moved = row.source.find("folder/").unwrap();
    assert!(
        moved < prefix && prefix < row.source.find("deleted.rs").unwrap(),
        "{}",
        row.layout.text()
    );
    click(cx, point_of(row, moved), false);
    click(cx, point_of(row, moved), true);
    click(cx, point_of(row, prefix), false);
    click(cx, point_of(row, prefix), true);
    assert_eq!(
        hits.borrow().opened,
        ["a.rs", "last.rs", "folder/very-long-move-destination.txt"]
    );
    assert_eq!(hits.borrow().menus, hits.borrow().opened);
    assert_eq!(hits.borrow().toggles, 6);
}

#[gpui::test]
fn a_real_patch_keeps_the_same_summary_space_when_the_diff_arrives(cx: &mut TestAppContext) {
    setup(cx);
    let patch = "*** Begin Patch\n*** Add File: /workspace/a-very-long-path-for-the-test.txt\n+one\n*** Add File: /workspace/b.txt\n+two\n*** End Patch";
    let started = ToolCall::started(
        "patch",
        "apply_patch",
        &json!({"input":patch}).to_string(),
        None,
        Some("/workspace"),
    );
    let meta = json!({"diffs":[{"path":"/workspace/a-very-long-path-for-the-test.txt","oldText":null,"newText":"one\n"},
        {"path":"/workspace/b.txt","oldText":null,"newText":"two\n"}]});
    let settled = started.settled(Settled {
        content: None,
        is_error: false,
        error: None,
        meta: Some(&meta),
        seq: 3,
        time: 3,
        previous_todos: None,
    });
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = fixture(window, cx, vec![], 315.0);
        view.call = Some(settled.clone());
        view
    });
    let done = capture(cx);
    assert_eq!(done.len(), 1);
    let after = cx.debug_bounds("tool-file-summary").unwrap();
    let after_counts = cx.debug_bounds("tool-summary-counts").unwrap();
    let first = view.read_with(cx, |_, cx| {
        let a = started.head(cx);
        let b = settled.head(cx);
        assert!(matches!(&a.link, Link::Files(_)) && matches!(&b.link, Link::Files(_)));
        assert!(
            a.totals.is_none() && b.totals.is_some(),
            "stats arrive with the real result"
        );
        assert_eq!(a.summary, b.summary);
        a.summary.clone()
    });
    view.update(cx, |view, cx| {
        view.call = Some(started);
        cx.notify();
    });
    capture(cx);
    assert_eq!(
        cx.debug_bounds("tool-file-summary").unwrap(),
        after,
        "same usable width and text start"
    );
    assert_eq!(
        cx.debug_bounds("tool-summary-counts").unwrap().size.width,
        after_counts.size.width
    );
    assert!(first.starts_with(done[0].layout.text().trim_end_matches('…')));
}

#[gpui::test]
fn the_image_card_keeps_a_long_path_inside_its_body(cx: &mut TestAppContext) {
    setup(cx);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let mut view = fixture(
            window,
            cx,
            vec![target(0, format!("src/{}.png", "longpart".repeat(38)))],
            260.0,
        );
        view.image = true;
        view
    });
    let ink = capture(cx);
    assert_eq!(ink.len(), 1);
    assert!(
        paths(&ink).iter().all(|span| span.right() <= px(260.5)),
        "path ink: {:?}",
        paths(&ink)
    );
}

#[gpui::test]
fn one_file_keeps_its_existing_ellipsis(cx: &mut TestAppContext) {
    setup(cx);
    let (_, cx) = cx.add_window_view(|window, cx| {
        fixture(window, cx, vec![target(0, "path/".repeat(80))], 290.0)
    });
    let ink = capture(cx);
    assert_eq!(ink.len(), 1);
    assert!(ink[0].layout.text().ends_with('…'));
    let end = cx.debug_bounds("tool-summary-size").unwrap().left();
    assert!(paths(&ink).iter().all(|span| span.right() <= end + px(1.0)));
}
