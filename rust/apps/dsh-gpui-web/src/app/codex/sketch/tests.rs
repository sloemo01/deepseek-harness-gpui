//! The board's window, worked with a pointer and keys in a headless window.
use super::studio::{Manner, Panel, Studio};
use dsh_experimental_codex_sketch::{Board, Boards, Point, RunState, Shape};
use dsh_ui_prelude::{Appearance, Locale};
use gpui::{Entity, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext, WeakEntity, point, px, size};
use serde_json::json;
use std::sync::Arc;

struct Desk<'a> {
    _folder: tempfile::TempDir,
    boards: Boards,
    board: Arc<Board>,
    studio: Entity<Studio>,
    cx: &'a mut VisualTestContext,
}
fn desk(cx: &mut TestAppContext) -> Desk<'_> {
    let folder = tempfile::tempdir().unwrap();
    let boards = Boards::new(folder.path().into());
    let board = boards.get("chat");
    cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Light, Locale::En));
    let shown = board.clone();
    let (studio, cx) =
        cx.add_window_view(|window, cx| Studio::new(WeakEntity::new_invalid(), shown, Manner::default(), window, cx));
    cx.simulate_resize(size(px(1200.), px(900.)));
    cx.run_until_parked();
    Desk { _folder: folder, boards, board, studio, cx }
}
impl Desk<'_> {
    /// Where a point of the canvas is in the window.
    fn at(&mut self, x: f32, y: f32) -> gpui::Point<Pixels> {
        let canvas = self.studio.read_with(self.cx, |studio, _| studio.canvas());
        canvas.origin + point(canvas.size.width * x, canvas.size.height * y)
    }
    fn drag(&mut self, points: &[(f32, f32)]) {
        self.drag_with(points, Modifiers::default());
    }
    fn drag_with(&mut self, points: &[(f32, f32)], keys: Modifiers) {
        let points: Vec<_> = points.iter().map(|(x, y)| self.at(*x, *y)).collect();
        self.cx.simulate_mouse_move(points[0], None, keys);
        self.cx.simulate_mouse_down(points[0], MouseButton::Left, keys);
        for point in &points[1..] {
            self.cx.simulate_mouse_move(*point, MouseButton::Left, keys);
        }
        self.cx.simulate_mouse_up(*points.last().unwrap(), MouseButton::Left, keys);
    }
    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
    }
    fn doc(&self) -> dsh_experimental_codex_sketch::Document {
        self.board.watch().borrow().doc.clone()
    }
    fn strokes(&self) -> usize {
        self.doc().stroke_count()
    }
    /// The colour the window shows at a point of the canvas.
    fn shown(&mut self, x: f32, y: f32) -> [u8; 3] {
        self.cx.run_until_parked();
        self.studio.read_with(self.cx, |studio, _| {
            let picture = studio.picture.as_ref().expect("a picture");
            let (width, height) = (picture.size(0).width.0 as usize, picture.size(0).height.0 as usize);
            let at = ((y * height as f32) as usize * width + (x * width as f32) as usize) * 4;
            let pixel = &picture.as_bytes(0).unwrap()[at..at + 3];
            [pixel[2], pixel[1], pixel[0]]
        })
    }
}
impl Desk<'_> {
    /// Clicks a button by its id, where it is drawn.
    fn click(&mut self, id: &'static str) {
        self.cx.run_until_parked();
        let at = self.cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is not drawn")).center();
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx.simulate_click(at, Modifiers::default());
        self.cx.run_until_parked();
    }
}
fn near(point: Point, x: f64, y: f64) -> bool {
    (point.x - x).abs() < 0.01 && (point.y - y).abs() < 0.01
}

#[gpui::test]
async fn a_stroke_is_drawn_undone_and_kept(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    assert_eq!(desk.shown(0.3, 0.3), [255, 255, 255]);
    desk.drag(&[(0.2, 0.3), (0.3, 0.3), (0.5, 0.3)]);
    let doc = desk.doc();
    let stroke = &doc.layers[0].strokes[0];
    assert_eq!((stroke.shape, stroke.width, stroke.color.as_str(), stroke.brush_version), (Shape::Pen, 12., "#0088ff", Some(2)));
    assert!(near(stroke.points[0], 0.2, 0.3) && near(*stroke.points.last().unwrap(), 0.5, 0.3));
    assert_eq!(desk.shown(0.3, 0.3), [0, 0x88, 0xff]);

    desk.keys("cmd-z");
    assert_eq!((desk.strokes(), desk.shown(0.3, 0.3)), (0, [255, 255, 255]));
    desk.keys("cmd-shift-z");
    assert_eq!(desk.strokes(), 1);

    // The board is written once the user pauses, and found again.
    desk.cx.executor().advance_clock(dsh_experimental_codex_sketch::CHECKPOINT * 2);
    desk.cx.run_until_parked();
    let again = Boards::new(desk._folder.path().into()).get("chat");
    let view = again.watch().borrow().clone();
    assert_eq!((view.doc.stroke_count(), view.recovered), (1, true));
}

#[gpui::test]
async fn keys_choose_tools_and_sizes(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.keys("] ] e");
    let read = |desk: &mut Desk| desk.studio.read_with(desk.cx, |studio, _| (studio.tool.name, studio.width));
    assert_eq!(read(&mut desk), ("eraser", 24.));
    desk.keys("b");
    assert_eq!(read(&mut desk), ("pen", 16.), "each tool keeps its own width");
    desk.keys("= = 0");
    desk.studio.read_with(desk.cx, |studio, _| assert_eq!(studio.zoom, 1.));
    // Space and a drag move the canvas and draw nothing.
    let before = desk.at(0., 0.);
    let (from, to) = (desk.at(0.4, 0.4), desk.at(0.5, 0.4));
    desk.cx.simulate_event(gpui::KeyDownEvent { keystroke: gpui::Keystroke::parse("space").unwrap(), is_held: false });
    desk.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    desk.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    desk.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    desk.cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() });
    assert_eq!(desk.at(0., 0.).x, before.x + (to.x - from.x));
    assert_eq!(desk.strokes(), 0);
    desk.studio.read_with(desk.cx, |studio, _| assert!(!studio.space));
}

#[gpui::test]
async fn a_shape_is_selected_moved_coloured_and_deleted(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.keys("r");
    desk.drag(&[(0.2, 0.2), (0.4, 0.4)]);
    desk.studio.read_with(desk.cx, |studio, _| {
        assert_eq!(studio.tool.name, "select");
        assert!(studio.selected().is_some());
    });
    // By its edge to another place, then by its handle to another size.
    desk.drag(&[(0.2, 0.3), (0.3, 0.3), (0.4, 0.3)]);
    let doc = desk.doc();
    assert!(near(doc.layers[0].strokes[0].points[0], 0.4, 0.2), "{:?}", doc.layers[0].strokes[0].points);
    desk.drag(&[(0.6, 0.4), (0.7, 0.5), (0.8, 0.6)]);
    let doc = desk.doc();
    assert!(near(*doc.layers[0].strokes[0].points.last().unwrap(), 0.8, 0.6), "{:?}", doc.layers[0].strokes[0].points);
    desk.studio.update(desk.cx, |studio, cx| studio.pick_color("#ff3936", cx));
    assert_eq!(desk.doc().layers[0].strokes[0].color, "#ff3936");
    desk.keys("backspace");
    assert_eq!(desk.strokes(), 0);
    // Each of these was one step back.
    desk.keys("cmd-z cmd-z cmd-z cmd-z");
    assert!(near(desk.doc().layers[0].strokes[0].points[0], 0.2, 0.2));
    // A click with a shape draws nothing and leaves no step.
    desk.keys("o");
    desk.drag(&[(0.1, 0.1), (0.1, 0.1)]);
    assert_eq!(desk.strokes(), 1);
}

#[gpui::test]
async fn escape_takes_back_one_thing_at_a_time(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let (from, to) = (desk.at(0.2, 0.2), desk.at(0.5, 0.5));
    desk.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    desk.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    desk.keys("escape");
    desk.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    assert_eq!(desk.strokes(), 0);
    desk.studio.read_with(desk.cx, |studio, _| assert_eq!(studio.doc.stroke_count(), 0));
    // The board is free for an agent again.
    assert!(desk.board.execute(&json!({"action":"inspect"}), "Untitled").is_ok());
}

#[gpui::test]
async fn text_is_typed_on_the_board(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.keys("t");
    desk.drag(&[(0.3, 0.3)]);
    desk.cx.simulate_input("belt");
    assert!(desk.board.execute(&json!({"action":"inspect"}), "Untitled").is_err(), "busy while the user types");
    desk.keys("cmd-enter");
    let doc = desk.doc();
    let stroke = &doc.layers[0].strokes[0];
    assert_eq!((stroke.shape, stroke.text.as_deref(), stroke.width), (Shape::Text, Some("belt"), 32.));
    desk.keys("b");
    desk.studio.read_with(desk.cx, |studio, _| assert_eq!(studio.tool.name, "pen", "the keys are the board's again"));
    // Escape and an empty text change nothing.
    desk.keys("t");
    desk.drag(&[(0.6, 0.6)]);
    desk.cx.simulate_input("x");
    desk.keys("escape");
    assert_eq!(desk.strokes(), 1);
}

#[gpui::test]
async fn an_agent_holds_the_board_while_it_draws(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let first = desk.board.execute(&json!({"action":"inspect"}), "Untitled").unwrap().value;
    let stroke = json!({"op":"stroke","id":"a","shape":"rectangle","color":"#34c759","fill":true,
        "points":[{"x":0.1,"y":0.1},{"x":0.5,"y":0.5}]});
    desk.board
        .execute(
            &json!({"action":"apply","runId":first["runId"],"documentId":first["documentId"],"revision":0,
                "requestId":"1","commands":[stroke]}),
            "Untitled",
        )
        .unwrap();
    assert_eq!(desk.shown(0.3, 0.3), [0x34, 0xc7, 0x59], "what it draws is shown at once");
    desk.drag(&[(0.6, 0.6), (0.9, 0.9)]);
    assert_eq!(desk.strokes(), 1);
    desk.board.stop();
    desk.cx.run_until_parked();
    desk.studio.read_with(desk.cx, |studio, _| assert_eq!(studio.view.run, RunState::Stopped));
    desk.drag(&[(0.6, 0.6), (0.9, 0.9)]);
    assert_eq!(desk.strokes(), 2);
}

#[gpui::test]
async fn a_panel_closes_on_a_press_outside_it(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    for panel in [Panel::Files, Panel::Pictures, Panel::Layers, Panel::Shapes, Panel::Keys, Panel::Ratio, Panel::Smooth, Panel::Color] {
        desk.studio.update_in(desk.cx, |studio, window, cx| studio.toggle(panel, point(px(1.), px(1.)), window, cx));
        desk.cx.run_until_parked();
        desk.studio.read_with(desk.cx, |studio, _| assert_eq!(studio.panel, Some(panel)));
        desk.drag(&[(0.5, 0.5)]);
        desk.studio.read_with(desk.cx, |studio, _| assert_eq!(studio.panel, None));
    }
    assert_eq!(desk.strokes(), 0, "the press that closes a panel draws nothing");
}

#[gpui::test]
async fn the_board_fits_small_and_large_windows(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.drag(&[(0.2, 0.2), (0.4, 0.4)]);
    for (width, height) in [(1600., 1000.), (800., 600.), (480., 640.)] {
        desk.cx.simulate_resize(size(px(width), px(height)));
        desk.cx.run_until_parked();
        desk.studio.read_with(desk.cx, |studio, _| {
            let (stage, canvas) = (studio.stage.get(), studio.canvas());
            assert!(stage.size.width > px(100.) && stage.size.height > px(100.), "{width}: {stage:?}");
            assert!(canvas.size.width <= stage.size.width + px(1.) && canvas.size.height <= stage.size.height + px(1.));
        });
    }
}

#[gpui::test]
async fn files_are_saved_opened_and_deleted(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.drag(&[(0.2, 0.2), (0.4, 0.4)]);
    desk.studio.update_in(desk.cx, |studio, window, cx| studio.toggle(Panel::Files, point(px(1.), px(1.)), window, cx));
    desk.cx.run_until_parked();
    desk.cx.simulate_input("Bridge");
    desk.keys("enter");
    desk.cx.run_until_parked();
    let drafts = desk.boards.store().list();
    assert_eq!((drafts.len(), drafts[0].name.as_str()), (1, "Bridge"));
    desk.studio.update_in(desk.cx, |studio, window, cx| studio.fresh(window, cx));
    desk.cx.run_until_parked();
    assert_eq!(desk.strokes(), 0);
    let id = drafts[0].id.clone();
    desk.studio.update_in(desk.cx, |studio, window, cx| studio.load(id.clone(), window, cx));
    desk.cx.run_until_parked();
    assert_eq!(desk.strokes(), 1);
    desk.studio.update_in(desk.cx, |studio, window, cx| studio.delete(id.clone(), window, cx));
    desk.cx.run_until_parked();
    assert_eq!(desk.boards.store().list().len(), 1, "the first press only asks");
    desk.studio.update_in(desk.cx, |studio, window, cx| studio.delete(id, window, cx));
    desk.cx.run_until_parked();
    assert_eq!(desk.boards.store().list().len(), 0);
}

#[gpui::test]
async fn layers_are_added_named_hidden_and_refuse_drawing_while_hidden(cx: &mut TestAppContext) {
    use dsh_experimental_codex_sketch::LayerAction::{Add, Visible};
    let mut desk = desk(cx);
    desk.studio.update(desk.cx, |studio, cx| studio.change_layer(Add, 1, cx));
    desk.studio.update_in(desk.cx, |studio, window, cx| studio.toggle(Panel::Layers, point(px(1.), px(1.)), window, cx));
    desk.cx.run_until_parked();
    let field = desk.studio.read_with(desk.cx, |studio, _| studio.layer_name.clone());
    desk.cx.update(|window, cx| window.focus(&gpui::Focusable::focus_handle(field.read(cx), cx)));
    desk.cx.simulate_input("Sky");
    desk.keys("enter");
    let doc = desk.doc();
    assert_eq!((doc.layers.len(), doc.layer(doc.active).unwrap().name.as_str()), (2, "Sky"));
    desk.studio.update(desk.cx, |studio, cx| studio.change_layer(Visible, doc.active, cx));
    desk.drag(&[(0.5, 0.5)]);
    desk.drag(&[(0.2, 0.2), (0.4, 0.4)]);
    assert_eq!(desk.strokes(), 0);
    desk.studio.read_with(desk.cx, |studio, _| assert!(studio.problem.is_some()));
}

#[gpui::test]
async fn a_replay_plays_to_its_end(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.drag(&[(0.2, 0.5), (0.4, 0.5), (0.8, 0.5)]);
    desk.studio.update_in(desk.cx, |studio, window, cx| studio.open_replay(window, cx));
    assert_eq!(desk.shown(0.7, 0.5), [255, 255, 255]);
    let track = desk.studio.read_with(desk.cx, |studio, _| studio.replay_track.get());
    assert!(track.size.width > px(0.));
    let end = point(track.right() - px(1.), track.center().y);
    desk.cx.simulate_mouse_down(end, MouseButton::Left, Modifiers::default());
    desk.cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    desk.keys("escape");
    assert_eq!(desk.shown(0.7, 0.5), [0, 0x88, 0xff]);
    desk.studio.read_with(desk.cx, |studio, _| assert!(studio.replay.is_none()));
}

#[gpui::test]
async fn lists_open_whole_and_take_a_click(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.click("sketch-shapes");
    desk.click("sketch-shape-circle");
    desk.studio.read_with(desk.cx, |studio, _| assert_eq!((studio.tool.name, studio.panel), ("circle", None)));
    desk.click("sketch-ratio");
    desk.click("9:16");
    assert_eq!((desk.doc().width, desk.doc().height), (576, 1024));
    desk.click("sketch-tool-pen");
    desk.click("sketch-smooth");
    desk.click("sketchStability75");
    desk.studio.read_with(desk.cx, |studio, _| assert_eq!(studio.smoothing, 75.));
    desk.click("sketch-color-own");
    let field = desk.studio.read_with(desk.cx, |studio, _| studio.hex.clone());
    desk.cx.update(|window, cx| {
        field.update(cx, |input, cx| input.set_draft(dsh_ui_prelude::composer::Draft::new(""), cx));
        window.focus(&gpui::Focusable::focus_handle(field.read(cx), cx));
    });
    desk.cx.simulate_input("#AB12cd");
    desk.studio.read_with(desk.cx, |studio, _| assert_eq!(studio.color, "#ab12cd"));
    // Pressing the button of an open list closes it.
    desk.keys("escape");
    desk.click("sketch-shapes");
    desk.click("sketch-shapes");
    desk.studio.read_with(desk.cx, |studio, _| assert_eq!(studio.panel, None));
}

#[gpui::test]
async fn the_size_slider_is_a_step_back_only_for_an_object(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    let slide = |desk: &mut Desk| {
        desk.cx.run_until_parked();
        let track = desk.studio.read_with(desk.cx, |studio, _| studio.size_track.get());
        let at = |part: f32| point(track.origin.x + track.size.width * part, track.center().y);
        desk.cx.simulate_mouse_down(at(0.1), MouseButton::Left, Modifiers::default());
        desk.cx.simulate_mouse_move(at(0.3), MouseButton::Left, Modifiers::default());
        desk.cx.simulate_mouse_move(at(0.5), MouseButton::Left, Modifiers::default());
        desk.cx.simulate_mouse_up(at(0.5), MouseButton::Left, Modifiers::default());
    };
    slide(&mut desk);
    desk.studio.read_with(desk.cx, |studio, _| {
        assert!((studio.width - 128.).abs() < 3., "{}", studio.width);
        assert_eq!((studio.view.undo, studio.view.dirty), (false, false));
    });
    desk.keys("l");
    desk.drag(&[(0.2, 0.2), (0.4, 0.4)]);
    slide(&mut desk);
    assert!((desk.doc().layers[0].strokes[0].width - 128.).abs() < 3.);
    desk.keys("cmd-z");
    assert_eq!(desk.doc().layers[0].strokes[0].width, 12., "the whole drag is one step");
}
