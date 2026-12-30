use super::*;
use crate::stack_segment::measurement::{current, measured};
use dsh_experimental_client_ui_forge::units::u044::types::ForgeDiffHunk;
use gpui::{
    AnyElement, ScrollDelta, ScrollWheelEvent, TestAppContext, TouchPhase, VisualTestContext,
    point, size,
};
use std::cell::Cell;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default)]
struct Draws {
    built: usize,
    painted: usize,
    in_clip: usize,
    last_in_clip: Option<usize>,
}

thread_local! {
    static DRAWS: Cell<Option<Draws>> = const { Cell::new(None) };
}

pub(super) fn row_probe(ix: usize, row: AnyElement) -> AnyElement {
    let Some(mut draws) = DRAWS.get() else {
        return row;
    };
    draws.built += 1;
    DRAWS.set(Some(draws));
    div()
        .relative()
        .w_full()
        .child(row)
        .child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    if let Some(mut draws) = DRAWS.get() {
                        draws.painted += 1;
                        if bounds.intersects(&window.content_mask().bounds) {
                            draws.in_clip += 1;
                            draws.last_in_clip = Some(ix);
                        }
                        DRAWS.set(Some(draws));
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .into_any_element()
}

fn picture(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear());
}

fn baseline(cx: &mut TestAppContext, line_count: usize) {
    let (view, cx) = tests::shown(cx, None);
    cx.simulate_resize(size(px(1180.0), px(720.0)));
    let at = gpui::Instant::now();
    let mut retained = [0; 4];
    let mut counters = [Draws::default(); 3];
    let mut initial_items = 0;
    let memory = measured(|| {
        view.update(cx, |view, cx| {
            let mut file = model::tests::file();
            file.path = "src/synthetic.rs".into();
            file.digest = "fixture-large".into();
            file.additions = line_count as u64;
            file.deletions = 0;
            file.hunks = vec![ForgeDiffHunk {
                old_start: 1,
                old_lines: 0,
                new_start: 1,
                new_lines: line_count as u32,
                lines: (0..line_count)
                    .map(|ix| format!("+let value_{ix:04} = {ix};"))
                    .collect(),
            }];
            let data = Data {
                lens_version: String::new(),
                key: view.data_key(),
                commits: ShownCommits::All,
                files: vec![Rc::new(file)],
                ahead: 0,
                head_sha: Some("fixture".into()),
                urls: HashMap::new(),
                base: None,
                worktree: None,
                omitted: 0,
            };
            view.split = false;
            view.wrap = false;
            view.load(data, None);
            initial_items = view.list.item_count();
            if initial_items < line_count {
                view.reveal("src/synthetic.rs", cx);
            }
            cx.notify();
        });
        gpui::at_test_frame(at, || picture(cx));
        cx.run_until_parked();
        let list = view.read_with(cx, |view, _| view.list.clone());
        assert!(list.item_count() >= line_count);
        let box_ = list.viewport_bounds();
        let position = box_.center();
        let wheel = |cx: &mut VisualTestContext, dy: f32, frame: u64| {
            gpui::at_test_frame(at + Duration::from_millis(80 + frame * 8), || {
                cx.simulate_event(ScrollWheelEvent {
                    position,
                    delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
                    touch_phase: if frame == 0 {
                        TouchPhase::Started
                    } else {
                        TouchPhase::Moved
                    },
                    wheel: true,
                    ..Default::default()
                });
                picture(cx);
            })
        };
        retained[0] = current().retained;
        let before = list.logical_scroll_top();
        DRAWS.set(Some(Draws::default()));
        for frame in 0..6 {
            wheel(cx, -42.0, frame);
        }
        counters[0] = DRAWS.take().unwrap();
        assert!(
            list.logical_scroll_top().item_ix > before.item_ix,
            "the real wheel scrolls the diff"
        );
        retained[1] = current().retained;
        let jump = |cx: &mut VisualTestContext, end: usize, frame: u64| {
            gpui::at_test_frame(at + Duration::from_millis(80 + frame * 8), || {
                view.update(cx, |view, cx| {
                    view.list.scroll_to(ListOffset {
                        item_ix: end,
                        offset_in_item: px(0.0),
                    });
                    cx.notify();
                });
                picture(cx);
            });
        };
        DRAWS.set(Some(Draws::default()));
        jump(cx, list.item_count(), 6);
        counters[1] = DRAWS.take().unwrap();
        assert!(
            list.logical_scroll_top().item_ix + 80 >= list.item_count(),
            "reach the end of the diff"
        );
        retained[2] = current().retained;
        DRAWS.set(Some(Draws::default()));
        jump(cx, 0, 7);
        counters[2] = DRAWS.take().unwrap();
        assert_eq!(list.logical_scroll_top().item_ix, 0);
        view.update(cx, |view, cx| {
            let empty = Data {
                lens_version: String::new(),
                key: view.data_key(),
                commits: ShownCommits::All,
                files: Vec::new(),
                ahead: 0,
                head_sha: None,
                urls: HashMap::new(),
                base: None,
                worktree: None,
                omitted: 0,
            };
            view.load(empty, None);
            cx.notify();
        });
        gpui::at_test_frame(at + Duration::from_millis(156), || picture(cx));
        retained[3] = current().retained;
    });
    eprintln!(
        "diff {line_count}, initially {initial_items} items: six wheels/jump end/jump start {counters:?}; retained revealed/scroll/end/cleared={retained:?}, peak={}",
        memory.peak
    );
    assert!(counters[0].built > 0 && counters[0].in_clip > 0);
    if line_count >= 5_000 {
        assert!(
            counters[0].built < line_count / 2,
            "the offscreen diff rows should not be mounted by each wheel"
        );
    }
}

#[gpui::test]
fn changed_file_rebuilds_only_near_the_visible_rows(cx: &mut TestAppContext) {
    baseline(cx, 100);
}

#[gpui::test]
#[ignore = "matched 5,000-line diff measurement; run explicitly"]
fn changed_file_5000_lines_does_not_build_the_whole_diff(cx: &mut TestAppContext) {
    baseline(cx, 5_000);
}
