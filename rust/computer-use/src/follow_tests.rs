use super::*;
use platform_macos::input::interactive::{Pen, PointerButton};

/// Where the pictures of a window come from in tests.
pub mod by_hand {
    use super::*;

    /// A simulated paint program, or the pictures that the file
    /// `DSH_FOLLOW_CAMERA` holds (see [`from_file`]).
    pub fn source() -> Open {
        |_, window, look| {
            let app = APPS.lock().unwrap().get(&window).cloned();
            let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let ended = stop.clone();
            let thread = match (app, std::env::var_os("DSH_FOLLOW_CAMERA")) {
                (Some(app), _) => std::thread::spawn(move || {
                    while !ended.load(std::sync::atomic::Ordering::Relaxed) {
                        look(Seen::Picture(app.picture()));
                        std::thread::sleep(Duration::from_millis(16));
                    }
                }),
                (None, Some(path)) => std::thread::spawn(move || from_file(&path, &ended, &look)),
                (None, None) => {
                    // Real pictures would need the person's permission.
                    let _: Open = frames;
                    return None;
                }
            };
            Some(Box::new(Running(stop, Some(thread))))
        }
    }

    struct Running(Arc<std::sync::atomic::AtomicBool>, Option<std::thread::JoinHandle<()>>);

    impl Drop for Running {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::Relaxed);
            _ = self.1.take().map(std::thread::JoinHandle::join);
        }
    }

    /// Eight pictures of a window's content, 1100 by 760 pixels in BGRX, used
    /// in turn: the number of the newest is at byte 0, the times of all in
    /// seconds of the system's clock at byte 64, and the pictures begin at
    /// byte 4096. A title bar of 32 points is above the content.
    fn from_file(path: &std::ffi::OsStr, ended: &std::sync::atomic::AtomicBool, look: &Look) {
        use std::os::unix::fs::FileExt as _;
        const SIZE: (usize, usize) = (1100, 760);
        const FRAME: usize = SIZE.0 * SIZE.1 * 4;
        const TITLE: usize = 32;
        let file = std::fs::File::open(path).unwrap();
        let number = |at: u64| {
            let mut bytes = [0; 8];
            file.read_exact_at(&mut bytes, at).unwrap();
            bytes
        };
        let clock = || {
            let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
            // SAFETY: only reads the clock into `time`.
            unsafe { libc::clock_gettime(libc::CLOCK_UPTIME_RAW, &mut time) };
            time.tv_sec as f64 + time.tv_nsec as f64 / 1e9
        };
        let mut last = -1;
        while !ended.load(std::sync::atomic::Ordering::Relaxed) {
            let newest = i64::from_le_bytes(number(0));
            if newest == last {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
            last = newest;
            let slot = newest as u64 % 8;
            let mut pixels = vec![0; FRAME];
            file.read_exact_at(&mut pixels, 4096 + slot * FRAME as u64).unwrap();
            let age = clock() - f64::from_le_bytes(number(64 + slot * 8));
            let shown = Instant::now() - Duration::from_secs_f64(age.clamp(0.0, 1.0)) + SHOWS;
            let title = std::iter::repeat_n(82, SIZE.0 * TITLE);
            let data = title.chain(pixels.chunks_exact(4).map(|pixel| pixel[1])).collect();
            look(Seen::Picture(Picture { width: SIZE.0, height: SIZE.1 + TITLE, data, shown }));
        }
    }
}

const SIZE: (usize, usize) = (640, 420);
const CANVAS: (usize, usize) = (480, 320);
const CORNER: Point = (80.0, 50.0);

static APPS: LazyLock<Mutex<HashMap<u32, Arc<App>>>> = LazyLock::new(Mutex::default);

/// A paint program with a white canvas on grey.
struct App {
    began: Instant,
    /// The share of the way that its brush goes at each point.
    share: f64,
    /// How far its canvas has moved after so many seconds.
    moves: fn(f64) -> Point,
    paint: Mutex<Paint>,
}

struct Paint {
    canvas: Vec<u8>,
    brush: Option<Point>,
    /// The path of each stroke's brush on the canvas.
    paths: Vec<Vec<Point>>,
}

impl App {
    fn open(window: u32, share: f64, moves: fn(f64) -> Point) -> Arc<Self> {
        let paint = Paint { canvas: vec![255; CANVAS.0 * CANVAS.1], brush: None, paths: Vec::new() };
        let app = Arc::new(Self { began: Instant::now(), share, moves, paint: Mutex::new(paint) });
        APPS.lock().unwrap().insert(window, app.clone());
        app
    }

    /// Where the corner of its canvas is, in whole pixels.
    fn corner(&self) -> (usize, usize) {
        let (x, y) = (self.moves)(self.began.elapsed().as_secs_f64());
        ((CORNER.0 + x).round() as usize, (CORNER.1 + y).round() as usize)
    }

    fn picture(&self) -> Picture {
        let (left, top) = self.corner();
        let mut data = vec![82; SIZE.0 * SIZE.1];
        let paint = self.paint.lock().unwrap();
        for (row, line) in paint.canvas.chunks_exact(CANVAS.0).enumerate().take(SIZE.1 - top) {
            data[(top + row) * SIZE.0 + left..][..CANVAS.0].copy_from_slice(line);
        }
        Picture { width: SIZE.0, height: SIZE.1, data, shown: Instant::now() }
    }

    fn receive(&self, event: &InteractiveInputEvent) {
        let InteractiveInputEvent::Pointer { phase, x_normalized, y_normalized, .. } = event else { return };
        let (left, top) = self.corner();
        let at = (x_normalized * SIZE.0 as f64 - left as f64, y_normalized * SIZE.1 as f64 - top as f64);
        let mut paint = self.paint.lock().unwrap();
        match (phase, paint.brush) {
            (PointerPhase::Down, _) => {
                paint.brush = Some(at);
                paint.paths.push(vec![at]);
            }
            (PointerPhase::Move | PointerPhase::Up, Some(brush)) => {
                let to = (brush.0 + (at.0 - brush.0) * self.share, brush.1 + (at.1 - brush.1) * self.share);
                paint.stroke(brush, to);
                paint.paths.last_mut().unwrap().push(to);
                paint.brush = (*phase == PointerPhase::Move).then_some(to);
            }
            _ => {}
        }
    }

    /// How far the brush of each stroke went from its `line`, on average, and
    /// how far from its end it stopped.
    fn off(&self, lines: &[Line]) -> Vec<(f64, f64)> {
        let paint = self.paint.lock().unwrap();
        assert_eq!(paint.paths.len(), lines.len());
        let near = |at: &Point, path: &[Point]| {
            path.iter().map(|other| (at.0 - other.0).hypot(at.1 - other.1)).fold(f64::INFINITY, f64::min)
        };
        paint
            .paths
            .iter()
            .zip(lines)
            .map(|(path, line)| {
                let fine: Vec<Point> = (0..=line.long() as usize * 5).map(|along| line.at(along as f64 / 5.0)).collect();
                let mean = path.iter().map(|at| near(at, &fine)).sum::<f64>() / path.len() as f64;
                (mean, near(&line.at(line.long()), &path[path.len() - 1..]))
            })
            .collect()
    }
}

impl Paint {
    fn stroke(&mut self, from: Point, to: Point) {
        const WIDE: f64 = 2.5;
        let steps = ((to.0 - from.0).hypot(to.1 - from.1) * 2.0).ceil().max(1.0);
        for step in 0..=steps as usize {
            let share = step as f64 / steps;
            let at = (from.0 + (to.0 - from.0) * share, from.1 + (to.1 - from.1) * share);
            for y in (at.1 - 4.0).max(0.0) as usize..=((at.1 + 4.0).max(0.0) as usize).min(CANVAS.1 - 1) {
                for x in (at.0 - 4.0).max(0.0) as usize..=((at.0 + 4.0).max(0.0) as usize).min(CANVAS.0 - 1) {
                    let away = (x as f64 + 0.5 - at.0).hypot(y as f64 + 0.5 - at.1);
                    let light = 255.0 - 230.0 * (WIDE + 0.5 - away).clamp(0.0, 1.0);
                    let pixel = &mut self.canvas[y * CANVAS.0 + x];
                    *pixel = (*pixel).min(light as u8);
                }
            }
        }
    }
}

/// Arcs over the canvas, in its pixels, a point for each step of the hand.
fn arcs(count: usize) -> Vec<Line> {
    (0..count)
        .map(|index| {
            let (x, y) = (90.0 + 150.0 * (index % 3) as f64, 100.0 + 60.0 * (index / 3) as f64);
            let turn = |step: usize| 0.4 + step as f64 / 44.0 * 2.3;
            Line::new((0..45).map(|step| (x - 62.0 * turn(step).cos(), y - 62.0 * turn(step).sin())).collect())
        })
        .collect()
}

/// The events of `lines` as DSH sends them.
fn events(lines: &[Line]) -> Vec<Value> {
    let place = |at: &Point| ((at.0 + CORNER.0) / SIZE.0 as f64, (at.1 + CORNER.1) / SIZE.1 as f64);
    let event = |kind: &str, at: &Point, item: usize| {
        let (x, y) = place(at);
        json!({ "t": kind, "x": x, "y": y, "m": [], "p": 0.6, "n": item, "line": true })
    };
    let mut events = Vec::new();
    for (item, line) in lines.iter().enumerate() {
        let (first, last) = (&line.points[0], &line.points[line.points.len() - 1]);
        events.extend([event("move", first, item), event("down", first, item)]);
        events.extend(line.points[1..].iter().map(|at| event("move", at, item)));
        events.push(event("up", last, item));
    }
    events
}

fn canvas() -> Value {
    json!([
        CORNER.0 / SIZE.0 as f64,
        CORNER.1 / SIZE.1 as f64,
        CANVAS.0 as f64 / SIZE.0 as f64,
        CANVAS.1 as f64 / SIZE.1 as f64,
    ])
}

/// Draw `lines` in the simulated program of `window`, a point every 8 ms.
/// Returns whether the hand lost the canvas before one of them.
fn draw(window: u32, app: &App, lines: &[Line], follow: Value) -> bool {
    let events = events(lines);
    let mut hand = Hand::new(7, window, &follow, &events);
    let mut due = Instant::now();
    for event in &events {
        let mut wait = || {
            due += Duration::from_millis(8);
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
        };
        let kind = event["t"].as_str().unwrap();
        let phase = match kind {
            "down" => PointerPhase::Down,
            "up" => PointerPhase::Up,
            _ => PointerPhase::Move,
        };
        let mut sent = InteractiveInputEvent::Pointer {
            phase,
            button: (kind != "move").then_some(PointerButton::Left),
            x_normalized: event["x"].as_f64().unwrap(),
            y_normalized: event["y"].as_f64().unwrap(),
            modifiers: Vec::new(),
            pen: Some(Pen::pressing(0.6)),
        };
        if let Some(hand) = &mut hand {
            if app.paint.lock().unwrap().brush.is_none() && hand.lost() {
                return true;
            }
            for rest in hand.guide(&mut sent) {
                app.receive(&rest);
                wait();
            }
        }
        app.receive(&sent);
        wait();
    }
    false
}

fn mean(off: &[(f64, f64)]) -> (f64, f64) {
    let count = off.len() as f64;
    (off.iter().map(|off| off.0).sum::<f64>() / count, off.iter().map(|off| off.1).sum::<f64>() / count)
}

fn still(_: f64) -> Point {
    (0.0, 0.0)
}

#[test]
fn strokes_stay_on_a_canvas_that_moves() {
    let moves: fn(f64) -> Point = |at| (18.0 * (at * 1.6).sin(), 12.0 * (at * 1.1).sin());
    let lines = arcs(9);
    let app = App::open(501, 1.0, moves);
    assert!(!draw(501, &app, &lines, json!({ "call": 1, "area": canvas() })));
    let corrected = mean(&app.off(&lines));
    let app = App::open(502, 1.0, moves);
    draw(502, &app, &lines, Value::Null);
    let planned = mean(&app.off(&lines));
    assert!(corrected.0 < planned.0 / 2.5 && corrected.1 < planned.1 / 2.5, "{corrected:?} instead of {planned:?}");
}

#[test]
fn the_pen_leads_a_brush_that_trails() {
    let lines = arcs(9);
    let app = App::open(503, 0.3, still);
    draw(503, &app, &lines, json!({ "call": 1, "area": canvas() }));
    let off = app.off(&lines);
    let (first, rest) = (off[0], mean(&off[4..]));
    assert!(rest.0 < first.0 / 1.5 && rest.1 < first.1 / 4.0, "{off:?}");
}

#[test]
fn strokes_that_need_no_correction_go_exactly_where_they_were_planned() {
    let lines = arcs(6);
    let app = App::open(504, 1.0, still);
    draw(504, &app, &lines, json!({ "call": 1, "area": canvas() }));
    let off = mean(&app.off(&lines));
    assert!(off.0 < 0.1 && off.1 < 1e-6, "{off:?}");
}

#[test]
fn a_canvas_that_moves_on_is_followed_until_a_stroke_leaves_the_window() {
    let moves: fn(f64) -> Point = |at| (0.0, (at * 30.0).min(75.0));
    let lines = arcs(9);
    let app = App::open(505, 1.0, moves);
    assert!(!draw(505, &app, &lines, json!({ "call": 1, "area": canvas() })));
    let off = app.off(&lines);
    assert!(off[8].0 < 1.5 && off[8].1 < 2.5, "{off:?}");
    let app = App::open(508, 1.0, |at| if at < 0.6 { (0.0, 0.0) } else { (0.0, -48.0) });
    let high = [[(60.0, 6.0), (300.0, 6.0)], [(60.0, 200.0), (300.0, 200.0)], [(60.0, 3.0), (300.0, 3.0)]];
    let line = |ends: [Point; 2]| {
        let long = ends[1].0 - ends[0].0;
        Line::new((0..45).map(|step| (ends[0].0 + long * step as f64 / 44.0, ends[0].1)).collect())
    };
    let lines: Vec<Line> = high.into_iter().map(line).collect();
    assert!(draw(508, &app, &lines, json!({ "call": 1, "area": canvas() })));
    assert_eq!(app.paint.lock().unwrap().paths.len(), 2);
}

#[test]
fn a_canvas_that_shows_something_else_is_handed_back_with_the_last_certain_picture() {
    let app = App::open(509, 1.0, still);
    let lines = arcs(6);
    let events = events(&lines);
    let mut hand = Hand::new(7, 509, &json!({ "call": 1, "area": canvas() }), &events).unwrap();
    draw(509, &app, &lines[..3], json!({ "call": 1, "area": canvas() }));
    std::thread::sleep(Duration::from_millis(60));
    assert!(!hand.lost());
    assert_eq!(hand.moved(false), json!({ "moved": [0.0, 0.0], "sure": true }));
    // Another drawing of the same size, with a dark sheet.
    for (index, pixel) in app.paint.lock().unwrap().canvas.iter_mut().enumerate() {
        *pixel = if (index / CANVAS.0 / 30 + index % CANVAS.0 / 40) % 2 == 0 { 82 } else { 30 };
    }
    let until = Instant::now() + Duration::from_secs(2);
    while !hand.lost() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(10));
    }
    let answer = hand.moved(true);
    assert_eq!((&answer["moved"], &answer["sure"]), (&json!([0.0, 0.0]), &json!(false)));
    let seen = base64::engine::general_purpose::STANDARD.decode(answer["seen"].as_str().unwrap()).unwrap();
    let seen = image::load_from_memory(&seen).unwrap().to_luma8();
    assert_eq!((seen.width() as usize, seen.height() as usize), SIZE);
    assert!(seen.get_pixel(300, 60).0[0] > 245 && seen.get_pixel(20, 20).0[0].abs_diff(82) < 4);
    hand.changed_tool();
}

#[test]
fn a_window_without_pictures_is_drawn_in_as_planned() {
    assert!(Hand::new(7, 506, &json!({ "call": 1, "area": canvas() }), &events(&arcs(1))).is_none());
    assert!(prepare(&json!({ "pid": 7 })).is_err());
}

#[test]
fn the_pictures_of_a_window_end_when_no_stroke_needs_them() {
    let app = App::open(507, 1.0, still);
    draw(507, &app, &arcs(1), json!({ "call": 1, "area": canvas() }));
    assert!(EYES.lock().unwrap().contains_key(&507));
    let until = Instant::now() + UNUSED * 2;
    while EYES.lock().unwrap().contains_key(&507) {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The helper with pictures from a file, for a paint program on this Mac.
#[test]
#[ignore = "reads requests from standard input"]
fn serve_with_a_camera_file() {
    let (ready, _started) = std::sync::mpsc::sync_channel(1);
    assert_eq!(crate::macos::answer(&ready), 0);
}
