//! DSH's pointer and the box that names the action, as the overlay paints them.
use cursor_overlay::{
    CursorAction, OverlayCommand, ReducedMotion, RenderStateCore, render_frame,
    track_pointer_command,
};

const FRAME: f64 = 1.0 / 60.0;
const SCREEN: (f32, f32) = (400.0, 300.0);

fn core(reduced_motion: ReducedMotion) -> RenderStateCore {
    let mut core = RenderStateCore::new(cursor_overlay::CursorConfig {
        reduced_motion,
        ..super::cursor_config()
    });
    core.session_label = Some("a chat".into());
    point(&mut core, 40.0, 30.0);
    core
}

fn point(core: &mut RenderStateCore, x: f64, y: f64) {
    core.apply_command_base(track_pointer_command(x, y), true, true);
}

fn begin(core: &mut RenderStateCore, action: CursorAction) {
    core.apply_command_base(
        OverlayCommand::BeginAction {
            action,
            delivery: None,
            target: None,
        },
        true,
        true,
    );
}

fn end(core: &mut RenderStateCore, action: CursorAction) {
    core.apply_command_base(OverlayCommand::EndAction(action), true, true);
}

fn run(core: &mut RenderStateCore, secs: f64) {
    for _ in 0..(secs / FRAME).round() as usize {
        core.tick_motion(FRAME);
    }
}

fn text(core: &RenderStateCore) -> Option<&'static str> {
    core.action_label_layout((0.0, 0.0), 1.0, SCREEN)
        .map(|label| label.text())
}

/// Red, green, blue and alpha at a point of a picture of `scale`.
fn pixel(picture: &impl std::ops::Deref<Target = [u8]>, width: u32, at: (f32, f32)) -> [u8; 4] {
    let start = (at.1 as usize * width as usize + at.0 as usize) * 4;
    picture[start..start + 4].try_into().unwrap()
}

#[test]
fn the_tip_of_the_blue_body_is_where_the_pointer_points() {
    for scale in [1.0_f32, 2.0, 3.0] {
        let core = core(ReducedMotion::Off);
        let picture = render_frame(
            &core,
            (120.0 * scale) as u32,
            (100.0 * scale) as u32,
            0.0,
            0.0,
            None,
            scale,
        );
        let at = |points: f32| {
            pixel(
                &picture.data(),
                picture.width(),
                ((40.0 + points) * scale, (30.0 + points) * scale),
            )
        };
        let [r, g, b, a] = at(2.5);
        assert!(
            a == 255 && b > 200 && b > r && b > g,
            "inside at {scale}x: {:?}",
            [r, g, b, a]
        );
        let [r, g, b, a] = at(-4.0);
        assert!(
            a > 20 && a < 200 && b > r && b > g,
            "glow at {scale}x: {:?}",
            [r, g, b, a]
        );
        assert_eq!(at(-12.0)[3], 0, "outside at {scale}x");
    }
}

#[test]
fn every_chat_gets_the_same_pointer_and_no_name_below_it() {
    let draw = |id: &str, name: Option<&str>| {
        let mut core = core(ReducedMotion::Off);
        core.cfg.cursor_id = id.into();
        core.session_label = name.map(Into::into);
        core.peer_cursors_visible = true;
        run(&mut core, 0.5);
        render_frame(&core, 120, 100, 0.0, 0.0, None, 1.0)
    };
    assert!(draw("default", None).data() == draw("session-b", Some("a chat")).data());
}

#[test]
fn the_box_names_the_action_and_stays_long_enough_to_read() {
    let mut core = core(ReducedMotion::Off);
    assert_eq!(text(&core), None);
    begin(&mut core, CursorAction::App);
    core.tick_motion(FRAME);
    assert_eq!(
        text(&core),
        None,
        "starting an app does not happen at the pointer"
    );
    begin(&mut core, CursorAction::Click);
    end(&mut core, CursorAction::Click);
    core.tick_motion(FRAME);
    assert_eq!(text(&core), Some("Clicking"));
    // The look after a click waits, and is not shown when it is over by then.
    begin(&mut core, CursorAction::Observe);
    end(&mut core, CursorAction::Observe);
    run(&mut core, 1.0);
    assert_eq!(text(&core), Some("Clicking"));
    run(&mut core, 0.6);
    assert_eq!(text(&core), None);

    begin(&mut core, CursorAction::Click);
    end(&mut core, CursorAction::Click);
    begin(&mut core, CursorAction::Observe);
    run(&mut core, 1.3);
    assert_eq!(text(&core), Some("Looking"), "a look that goes on follows");
    begin(&mut core, CursorAction::Text);
    core.tick_motion(FRAME);
    assert_eq!(
        text(&core),
        Some("Typing"),
        "any other action replaces it at once"
    );
    end(&mut core, CursorAction::Observe);
    run(&mut core, 5.0);
    assert_eq!(
        text(&core),
        Some("Typing"),
        "an older action does not end it"
    );
    run(&mut core, 6.0);
    assert_eq!(
        text(&core),
        None,
        "an action that never ends does not keep it"
    );
}

#[test]
fn the_overlay_rests_once_the_box_is_gone() {
    let mut core = core(ReducedMotion::Off);
    begin(&mut core, CursorAction::Click);
    end(&mut core, CursorAction::Click);
    core.tick_motion(FRAME);
    assert!(core.needs_frame_tick());
    run(&mut core, 1.6);
    assert!(core.is_revealed() && !core.needs_frame_tick());
}

#[test]
fn letters_roll_and_the_width_follows_unless_motion_is_reduced() {
    let change = |reduced| {
        let mut core = core(reduced);
        begin(&mut core, CursorAction::Text);
        run(&mut core, 1.0);
        let picture = |core: &RenderStateCore| {
            let width = core
                .action_label_layout((0.0, 0.0), 2.0, SCREEN)
                .unwrap()
                .area()
                .width();
            (width, render_frame(core, 400, 300, 0.0, 0.0, None, 2.0))
        };
        let before = picture(&core).0;
        begin(&mut core, CursorAction::Scroll);
        core.tick_motion(FRAME * 2.0);
        let moving = picture(&core);
        run(&mut core, 0.8);
        let after = picture(&core);
        (before, moving, after)
    };
    let (before, moving, after) = change(ReducedMotion::Off);
    assert!(
        before < moving.0 && moving.0 < after.0,
        "{before} {} {}",
        moving.0,
        after.0
    );
    assert!(moving.1.data() != after.1.data());
    let (_, moving, after) = change(ReducedMotion::On);
    assert!(moving.0 == after.0 && moving.1.data() == after.1.data());
}

#[test]
fn the_box_stays_on_the_screen_and_off_the_tip() {
    for action in [
        CursorAction::Click,
        CursorAction::Scroll,
        CursorAction::Text,
    ] {
        for (x, y) in [
            (2.0, 2.0),
            (398.0, 2.0),
            (2.0, 298.0),
            (398.0, 298.0),
            (200.0, 150.0),
            (330.0, 270.0),
        ] {
            let mut core = core(ReducedMotion::Off);
            point(&mut core, x, y);
            begin(&mut core, action);
            for _ in 0..40 {
                core.tick_motion(FRAME);
                let area = core
                    .action_label_layout((0.0, 0.0), 1.0, SCREEN)
                    .unwrap()
                    .area();
                assert!(
                    area.left() >= -0.01 && area.top() >= -0.01,
                    "{x} {y} {area:?}"
                );
                assert!(
                    area.right() <= SCREEN.0 + 0.01 && area.bottom() <= SCREEN.1 + 0.01,
                    "{x} {y} {area:?}"
                );
                let (x, y) = (x as f32, y as f32);
                let covers = (area.left()..=area.right()).contains(&x)
                    && (area.top()..=area.bottom()).contains(&y);
                assert!(!covers, "{x} {y} {area:?}");
            }
        }
    }
}

/// The macOS overlay paints a tile around the pointer and the box, not the screen.
#[test]
fn a_tile_of_the_reported_size_shows_the_same_picture_as_the_screen() {
    for (x, y) in [
        (40.0, 30.0),
        (390.0, 30.0),
        (40.0, 290.0),
        (385.0, 285.0),
        (322.0, 262.0),
    ] {
        for scale in [1.0_f32, 2.0] {
            let mut core = core(ReducedMotion::Off);
            point(&mut core, x, y);
            begin(&mut core, CursorAction::Text);
            for step in 0..30 {
                if step == 12 {
                    begin(&mut core, CursorAction::Scroll);
                }
                core.tick_motion(FRAME);
                // Every fourth frame, the change of the text among them.
                if step % 4 != 0 {
                    continue;
                }
                let size = (SCREEN.0 * scale, SCREEN.1 * scale);
                let screen =
                    render_frame(&core, size.0 as u32, size.1 as u32, 0.0, 0.0, None, scale);
                let bounds = core
                    .action_label_layout((0.0, 0.0), f64::from(scale), size)
                    .unwrap()
                    .bounds();
                // As `cursor_paint_bounds`: whole points, with the pointer's own margin.
                let left = (bounds.left() / scale - 1.0)
                    .min(x as f32 - 48.0)
                    .floor()
                    .max(0.0);
                let top = (bounds.top() / scale - 1.0)
                    .min(y as f32 - 48.0)
                    .floor()
                    .max(0.0);
                let right = (bounds.right() / scale + 1.0)
                    .max(x as f32 + 48.0)
                    .ceil()
                    .min(SCREEN.0);
                let bottom = (bounds.bottom() / scale + 1.0)
                    .max(y as f32 + 48.0)
                    .ceil()
                    .min(SCREEN.1);
                let tile_size = (
                    ((right - left) * scale) as u32,
                    ((bottom - top) * scale) as u32,
                );
                let tile = render_frame(
                    &core,
                    tile_size.0,
                    tile_size.1,
                    left.into(),
                    top.into(),
                    None,
                    scale,
                );
                let mut elsewhere = 0;
                for (at, on_screen) in screen.data().chunks_exact(4).enumerate() {
                    let (px, py) = (at as u32 % screen.width(), at as u32 / screen.width());
                    let (tx, ty) = (px as f32 - left * scale, py as f32 - top * scale);
                    if tx < 0.0 || ty < 0.0 || tx >= tile_size.0 as f32 || ty >= tile_size.1 as f32
                    {
                        elsewhere += u32::from(on_screen[3]);
                    } else {
                        let on_tile = pixel(&tile.data(), tile.width(), (tx, ty));
                        // Rounding may move the edge of a glow layer by a quarter of a pixel.
                        let same = on_tile
                            .iter()
                            .zip(on_screen)
                            .all(|(a, b)| a.abs_diff(*b) <= 20);
                        assert!(
                            same,
                            "{x} {y} {scale}x step {step} at {px} {py}: {on_tile:?} {on_screen:?}"
                        );
                    }
                }
                assert_eq!(elsewhere, 0, "{x} {y} {scale}x step {step}");
            }
        }
    }
}
