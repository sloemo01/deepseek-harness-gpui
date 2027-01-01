//! `draw` and `closeup` on a made-up painting program.
use super::*;
use image::{Rgb, RgbImage};

const WINDOW: (u32, u32) = (640, 400);
const UNITS: (f64, f64) = (800.0, 600.0);

/// A window with a canvas of 800 by 600 units, a panel on the left and a
/// brush that follows pressure.
struct Paint {
    art: RgbImage,
    /// Where the canvas lies in the window, and its pixels per unit.
    view: (f64, f64, f64),
    /// The brush leaves marks.
    marks: bool,
}

impl Paint {
    fn picture(&self, times: u32) -> RgbImage {
        let (left, top, scale) = self.view;
        RgbImage::from_fn(WINDOW.0 * times, WINDOW.1 * times, |x, y| {
            let at = |side: u32| (f64::from(side) + 0.5) / f64::from(times);
            if at(x) < 40.0 {
                return Rgb([50, 50, 54]);
            }
            let (x, y) = ((at(x) - left) / scale, (at(y) - top) / scale);
            let inside = (0.0..UNITS.0).contains(&x) && (0.0..UNITS.1).contains(&y);
            if inside { *self.art.get_pixel(x as u32, y as u32) } else { Rgb([90; 3]) }
        })
    }

    fn dab(&mut self, event: &Value) {
        let (left, top, scale) = self.view;
        let at = |key: &str, long: u32| event[key].as_f64().unwrap() * f64::from(long);
        let (x, y) = ((at("x", WINDOW.0) - left) / scale, (at("y", WINDOW.1) - top) / scale);
        let wide = 2.0 + event["p"].as_f64().unwrap_or(0.5) * 8.0;
        for (px, py, pixel) in self.art.enumerate_pixels_mut() {
            if (f64::from(px) - x).hypot(f64::from(py) - y) < wide {
                *pixel = Rgb([200, 30, 40]);
            }
        }
    }
}

struct Studio {
    provider: ComputerUse,
    paint: Arc<Mutex<Paint>>,
    calls: Arc<Mutex<Vec<Value>>>,
    kept: Arc<Kept>,
}

impl Studio {
    async fn new() -> Self {
        let paint = Arc::new(Mutex::new(Paint {
            art: RgbImage::from_pixel(UNITS.0 as u32, UNITS.1 as u32, Rgb([250; 3])),
            view: (120.0, 50.0, 0.5),
            marks: true,
        }));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut helper = Helper::new(PathBuf::new(), PathBuf::new());
        let (seen, window_of) = (calls.clone(), paint.clone());
        helper.respond = Some(Box::new(move |call| {
            seen.lock().unwrap().push(call.clone());
            let mut paint = window_of.lock().unwrap();
            Ok(match call["method"].as_str().unwrap() {
                "stream" => {
                    let mut down = false;
                    for event in call["events"].as_array().into_iter().flatten() {
                        down = match event["t"].as_str() {
                            Some("down") => true,
                            Some("up") => false,
                            _ => down,
                        };
                        if down && paint.marks && event["x"].is_f64() {
                            paint.dab(event);
                        }
                    }
                    json!({ "buttons": true })
                }
                "closeup" => {
                    let sharp = paint.picture(2);
                    let side = |index: usize, long: u32| (call["area"][index].as_f64().unwrap() * f64::from(long)).round() as u32;
                    let (w, h) = sharp.dimensions();
                    let part = image::imageops::crop_imm(&sharp, side(0, w), side(1, h), side(2, w), side(3, h)).to_image();
                    json!({ "data": png(&part) })
                }
                "window_info" => json!({ "windows": {} }),
                "application" => json!({ "name": "Test", "pid": 7 }),
                _ if call["tool"] == "get_window_state" => json!({
                    "content": [text("rows"), { "type": "image", "mimeType": "image/png", "data": png(&paint.picture(1)) }],
                    "structuredContent": { "pid": 7, "window_id": 70, "snapshot_id": "s1", "element_count": 0,
                        "screenshot_width": WINDOW.0, "screenshot_height": WINDOW.1,
                        "window_bounds": { "x": 0, "y": 0, "width": WINDOW.0, "height": WINDOW.1 } },
                }),
                _ => json!({ "content": [text("windows")], "structuredContent": { "windows": [window(70)] } }),
            })
        }));
        let access = ApplicationAccess::new(CuaPermissionStore::memory(&[]).unwrap());
        let kept = Arc::new(Kept::default());
        let provider = ComputerUse::new(helper, access, Arc::new(Keeping(kept.clone())));
        on_test(&provider, "get_window_state", json!({ "picture": true })).await.unwrap();
        calls.lock().unwrap().clear();
        Self { provider, paint, calls, kept }
    }

    /// Let the helper end the first request with more than one stroke before
    /// `item`, after `change` in the window. It says whether it is `sure` how
    /// far the canvas moved.
    fn loses(&mut self, item: u64, sure: bool, change: fn(&mut Paint)) {
        let respond = self.provider.helper.respond.take().unwrap();
        let (paint, lost) = (self.paint.clone(), Mutex::new(false));
        self.provider.helper.respond = Some(Box::new(move |call| {
            let events = call["events"].as_array().cloned().unwrap_or_default();
            if call["method"] != "stream" || call["follow"].is_null() || events.is_empty() {
                return respond(call);
            }
            let mut answer = json!({ "buttons": true, "followed": { "moved": [0.0, 0.0], "sure": true }, "lost": false });
            let first: Vec<Value> = events.iter().take_while(|event| event["n"].as_u64().is_none_or(|n| n < item)).cloned().collect();
            if *lost.lock().unwrap() || first.len() == events.len() {
                respond(call)?;
                return Ok(answer);
            }
            *lost.lock().unwrap() = true;
            let mut part = call.clone();
            part["events"] = json!(first);
            respond(part)?;
            let mut paint = paint.lock().unwrap();
            answer["followed"]["seen"] = json!(png(&paint.picture(1)));
            change(&mut paint);
            answer["sent"] = json!(first.iter().filter(|event| event["t"] != "wait").count());
            answer["followed"]["sure"] = json!(sure);
            answer["lost"] = json!(true);
            Ok(answer)
        }));
    }

    async fn draw(&self, args: Value) -> Result<String, HarnessError> {
        on_test(&self.provider, DRAW, args).await.map(|content| joined(&content))
    }

    /// The colour of the painting at a place in its units.
    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        self.paint.lock().unwrap().art.get_pixel(x, y).0
    }

    fn sent(&self) -> Vec<Value> {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|call| call["method"] == "stream" && call["close"] != true).cloned().collect()
    }

    fn last_picture(&self) -> RgbImage {
        image::load_from_memory(&self.kept.0.lock().unwrap().last().unwrap().data).unwrap().to_rgb8()
    }
}

fn png(picture: &RgbImage) -> String {
    let mut data = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut data, image::ImageFormat::Png).unwrap();
    base64::engine::general_purpose::STANDARD.encode(data.into_inner())
}

const RED: [u8; 3] = [200, 30, 40];

fn canvas() -> Value {
    json!({ "x": 120, "y": 50, "w": 400, "h": 300, "width": 800, "height": 600 })
}

#[tokio::test]
async fn strokes_land_on_the_canvas_in_its_units() {
    let studio = Studio::new().await;
    let strokes = json!([
        { "path": "M100 100 C200 100 300 100 400 100", "pressure": [0.2, 1.0] },
        { "points": [[600, 200], [650, 300], [600, 400]], "pressure": 0.8, "tilt": [0.3, 0] },
        { "points": [[200, 500]] },
    ]);
    let said = studio.draw(json!({ "canvas": canvas(), "strokes": strokes })).await.unwrap();
    assert!(said.starts_with("Drew 3 strokes in "), "{said}");
    assert!(!said.contains("No visible mark"), "{said}");
    assert!(said.contains("x 0 to 800, y 0 to 600. The rulers are in units of the canvas."), "{said}");
    for (x, y) in [(100, 100), (250, 100), (399, 100), (650, 300), (200, 500)] {
        assert_eq!(studio.at(x, y), RED, "({x}, {y})");
    }
    // Pressure makes the end of the first stroke wider than its start.
    assert_ne!(studio.at(110, 107), RED);
    assert_eq!(studio.at(390, 107), RED);
    // The first stroke goes alone, in the background.
    let sent = studio.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!((&sent[0]["foreground"], &sent[0]["agent"]), (&json!(false), &json!(true)));
    // The canvas at twice the pixels of the window's picture, with rulers.
    let picture = studio.last_picture();
    assert_eq!(picture.dimensions(), (800 + 34, 600 + 34));
}

#[tokio::test]
async fn a_first_stroke_without_a_mark_ends_the_call() {
    let studio = Studio::new().await;
    studio.paint.lock().unwrap().marks = false;
    let strokes = json!([{ "points": [[100, 100], [300, 100]] }, { "points": [[100, 200], [300, 200]] }]);
    let error = studio.draw(json!({ "canvas": canvas(), "strokes": strokes })).await.unwrap_err();
    assert!(error.message.starts_with("Stroke 1 left no visible mark, so the rest was not sent."), "{error:?}");
    assert_eq!(studio.sent().len(), 1);
    let said = studio.draw(json!({ "strokes": strokes, "check": false })).await.unwrap();
    assert!(said.contains("No visible mark from: 1, 2."), "{said}");
    assert_eq!(studio.sent().len(), 3);
}

#[tokio::test]
async fn a_failure_says_how_many_strokes_are_done_without_the_clicks() {
    let mut studio = Studio::new().await;
    let respond = studio.provider.helper.respond.take().unwrap();
    let requests = Arc::new(Mutex::new(0));
    studio.provider.helper.respond = Some(Box::new(move |call| {
        if call["method"] == "stream" && call["close"] != true {
            *requests.lock().unwrap() += 1;
            if *requests.lock().unwrap() == 2 {
                return Err("the window closed".into());
            }
        }
        respond(call)
    }));
    let strokes = json!([
        { "click": [300, 20], "keys": ["b"], "points": [[100, 100], [300, 100]] },
        { "points": [[100, 200], [300, 200]] },
        { "points": [[100, 300], [300, 300]] },
    ]);
    let error = studio.draw(json!({ "canvas": canvas(), "strokes": strokes })).await.unwrap_err();
    assert!(error.message.contains("after at least 1 of 3 strokes: the window closed"), "{error:?}");
}

#[tokio::test]
async fn a_canvas_is_followed_when_the_view_changes() {
    let studio = Studio::new().await;
    let first = json!([
        { "path": "M80 80 L300 160 L220 420 Z M500 90 C700 90 700 300 520 380" },
        { "path": "M380 200 L420 560 M100 520 L330 480 M600 450 L760 560 M640 60 L770 180" },
    ]);
    studio.draw(json!({ "canvas": canvas(), "strokes": first })).await.unwrap();
    studio.paint.lock().unwrap().view = (60.0, -40.0, 0.8);
    let said = studio.draw(json!({ "strokes": [{ "points": [[300, 300], [360, 330]] }] })).await.unwrap();
    // Within a pixel of x 60, y -40.
    let place = said.split("Now the canvas, 800 by 600 units, lies at x ").nth(1).expect(&said);
    let near: Vec<f64> = place.split([',', ' ', 'y']).filter_map(|word| word.parse().ok()).take(2).collect();
    assert!((near[0] - 60.0).abs() <= 1.0 && (near[1] + 40.0).abs() <= 1.0, "{said}");
    assert_eq!((studio.at(300, 300), studio.at(358, 329)), (RED, RED));
    // Another painting in the same window is not the canvas.
    studio.paint.lock().unwrap().art = RgbImage::from_fn(800, 600, |x, y| Rgb([if (x / 90 + y / 70) % 2 == 0 { 20 } else { 240 }; 3]));
    let sent = studio.sent().len();
    let error = studio.draw(json!({ "strokes": [{ "points": [[300, 300]] }] })).await.unwrap_err();
    assert!(error.message.contains("DSH cannot tell where it is now. Nothing was sent."), "{error:?}");
    assert_eq!(studio.sent().len(), sent);
}

#[tokio::test]
async fn a_canvas_given_again_after_much_was_drawn_is_where_it_was() {
    let studio = Studio::new().await;
    let filled = |x: u32, y: u32, tone: u8| Rgb([if (x / 23 * 7 + y / 19 * 5) % 3 == 0 { tone } else { 240 - tone / 2 }; 3]);
    studio.paint.lock().unwrap().art = RgbImage::from_fn(800, 600, |x, y| filled(x, y, 20));
    on_test(&studio.provider, "get_window_state", json!({ "window_id": 70, "picture": true })).await.unwrap();
    let stroke = json!([{ "points": [[300, 300], [360, 330]] }]);
    studio.draw(json!({ "canvas": canvas(), "strokes": stroke, "picture": false })).await.unwrap();
    // A quarter of it is painted over at a time, and the agent sees none of it.
    for part in 0..4 {
        for (x, y, pixel) in studio.paint.lock().unwrap().art.enumerate_pixels_mut() {
            if x / 200 == part {
                *pixel = filled(x + 11, y + 9, 90);
            }
        }
        studio.draw(json!({ "strokes": stroke, "check": false, "picture": false })).await.unwrap();
    }
    let given = json!({ "x": 120, "y": 50, "w": 400, "h": 300 });
    let last = json!([{ "points": [[100, 200], [140, 200]] }]);
    let said = studio.draw(json!({ "canvas": given, "strokes": last, "check": false, "picture": false })).await.unwrap();
    assert!(said.starts_with("Drew 1 stroke in ") && !said.contains("Now the canvas"), "{said}");
    assert_eq!(studio.at(240, 400), RED);
}

/// Strokes that show enough of the canvas to find it again.
fn many() -> Value {
    json!([
        { "path": "M80 80 L300 160 L220 420 Z M500 90 C700 90 700 300 520 380" },
        { "path": "M380 200 L420 560 M100 520 L330 480 M600 450 L760 560 M640 60 L770 180" },
        { "click": [20, 20], "keys": ["b"], "points": [[300, 300], [360, 330]] },
        { "points": [[200, 250], [260, 220]] },
    ])
}

#[tokio::test]
async fn the_rest_of_the_strokes_goes_where_the_canvas_is_found_again() {
    let mut studio = Studio::new().await;
    studio.loses(3, false, |paint| paint.view = (60.0, -40.0, 0.8));
    let said = studio.draw(json!({ "canvas": canvas(), "strokes": many() })).await.unwrap();
    assert!(said.starts_with("Drew 4 strokes in "), "{said}");
    assert!(said.contains("The view moved while drawing, and the strokes followed it. Now the canvas, 800 by 600 units"), "{said}");
    assert!(!said.contains("No visible mark"), "{said}");
    for (x, y) in [(300, 300), (358, 329), (200, 250), (258, 221)] {
        assert_eq!(studio.at(x, y), RED, "({x}, {y})");
    }
    let sent = studio.sent();
    let follow: Vec<&Value> = sent.iter().map(|call| &call["follow"]).collect();
    // The first stroke alone, then the others until the view changed.
    assert_eq!(sent.len(), 3);
    assert_eq!(follow[0], follow[1]);
    assert_ne!(follow[1]["call"], follow[2]["call"]);
    let area: Vec<f64> = follow[0]["area"].as_array().unwrap().iter().map(|side| side.as_f64().unwrap()).collect();
    let is = [120.0 / 640.0, 50.0 / 400.0, 400.0 / 640.0, 300.0 / 400.0];
    assert!(area.iter().zip(is).all(|(side, is)| (side - is).abs() < 0.002), "{area:?}");
    // The click comes with its stroke, once.
    let clicks = |call: &Value| call["events"].as_array().unwrap().iter().filter(|event| event["t"] == "key").count();
    assert_eq!(sent.iter().map(clicks).collect::<Vec<_>>(), [0, 0, 2]);
}

#[tokio::test]
async fn a_view_that_moved_unseen_is_reported() {
    let mut studio = Studio::new().await;
    let respond = studio.provider.helper.respond.take().unwrap();
    let paint = studio.paint.clone();
    // No picture reaches the helper.
    studio.provider.helper.respond = Some(Box::new(move |call| {
        let last = call["events"].as_array().is_some_and(|events| events.iter().any(|event| event["n"] == 4));
        let answer = respond(call);
        if last {
            paint.lock().unwrap().view = (100.0, 20.0, 0.5);
        }
        answer
    }));
    let said = studio.draw(json!({ "canvas": canvas(), "strokes": many() })).await.unwrap();
    assert!(said.contains("The view moved while drawing: strokes sent after that are off. Now the canvas"), "{said}");
    // A canvas that only shows something else is where it was.
    let mut studio = Studio::new().await;
    studio.loses(3, false, |_| {});
    let said = studio.draw(json!({ "canvas": canvas(), "strokes": many() })).await.unwrap();
    assert!(said.starts_with("Drew 4 strokes in ") && !said.contains("view moved") && !said.contains("Now the canvas"), "{said}");
}

#[tokio::test]
async fn drawing_ends_when_the_canvas_is_out_of_view_or_cannot_be_found() {
    let mut studio = Studio::new().await;
    studio.loses(4, true, |paint| paint.view.1 -= 200.0);
    let error = studio.draw(json!({ "canvas": canvas(), "strokes": many() })).await.unwrap_err();
    // The first two items have six strokes.
    assert!(error.message.starts_with("Drawing stopped after 7 of 8 strokes: the view moved, and stroke 4 is not in view any more."), "{error:?}");
    assert_eq!(studio.sent().len(), 2);
    let mut studio = Studio::new().await;
    studio.loses(3, false, |paint| {
        paint.art = RgbImage::from_fn(800, 600, |x, y| Rgb([if (x + y) / 60 % 2 == 0 { 20 } else { 240 }; 3]));
        paint.view = (60.0, -40.0, 0.8);
    });
    let error = studio.draw(json!({ "canvas": canvas(), "strokes": many() })).await.unwrap_err();
    assert!(error.message.starts_with("Drawing stopped after 6 of 8 strokes: ") && error.message.contains("DSH cannot tell where it is now"), "{error:?}");
    assert_eq!(studio.sent().len(), 2);
}

#[tokio::test]
async fn without_a_canvas_positions_are_pixels_of_the_picture() {
    let studio = Studio::new().await;
    let strokes = json!([{ "points": [[200, 100], [300, 100]] }]);
    let said = studio.draw(json!({ "strokes": strokes })).await.unwrap();
    assert!(said.starts_with("Drew 1 stroke in "), "{said}");
    assert_eq!((studio.at(162, 100), studio.at(358, 100)), (RED, RED));
    assert_eq!(studio.last_picture().dimensions(), WINDOW);
    let error = studio.draw(json!({ "strokes": [{ "points": [[2, 100], [300, 100]] }] })).await.unwrap_err();
    assert!(error.message.contains("would take the edge of window 70"), "{error:?}");
}

#[tokio::test]
async fn a_shape_is_one_item_and_a_drawing_shows_the_part_that_was_asked_for() {
    let studio = Studio::new().await;
    let strokes = json!([
        { "keys": ["l"], "corners": [[100, 100], [300, 100], [200, 260]] },
        { "click": [20, 20] },
        { "keys": ["r"], "box": [400, 300, 200, 100] },
    ]);
    let closeup = json!({ "area": [80, 80, 240, 200], "colors_at": [[200, 260], [200, 180]] });
    let args = json!({ "canvas": canvas(), "strokes": strokes, "picture": false, "closeup": closeup });
    let said = studio.draw(args).await.unwrap();
    // The click on the panel is no stroke.
    assert!(said.starts_with("Drew 2 strokes in "), "{said}");
    assert!(said.contains("x 80 to 320, y 80 to 280. The rulers are in units of the canvas."), "{said}");
    assert!(said.contains("Colours: (200, 260) #c81e28, (200, 180) #fafafa"), "{said}");
    for (x, y) in [(100, 100), (300, 100), (200, 260), (400, 300), (599, 399)] {
        assert_eq!(studio.at(x, y), RED, "({x}, {y})");
    }
    // Everything is drawn when the part cannot be shown, and nothing when it cannot be read.
    let args = |area: Value| json!({ "strokes": [{ "points": [[700, 500]] }], "closeup": { "area": area } });
    let said = studio.draw(args(json!([1500, 10, 40, 40]))).await.unwrap();
    assert!(said.starts_with("Drew 1 stroke in ") && said.contains("not in view"), "{said}");
    let sent = studio.sent().len();
    let error = studio.draw(args(json!([1, 2]))).await.unwrap_err();
    assert!(error.message.contains("area is [x, y, width, height]"), "{error:?}");
    assert_eq!(studio.sent().len(), sent);
}

/// A chat that draws ahead. The helper's second request of strokes waits for
/// a message, and then does what the message says.
async fn ahead(session: &str) -> (Arc<ComputerUse>, Arc<Agent>, Studio, std::sync::mpsc::Sender<Result<(), String>>) {
    let mut studio = Studio::new().await;
    let respond = studio.provider.helper.respond.take().unwrap();
    let (gate, wait) = std::sync::mpsc::channel();
    let (wait, requests) = (Mutex::new(wait), Mutex::new(0));
    studio.provider.helper.respond = Some(Box::new(move |call| {
        if call["method"] == "stream" && call["close"] != true {
            let mut requests = requests.lock().unwrap();
            *requests += 1;
            if *requests == 2 {
                wait.lock().unwrap().recv().unwrap()?;
            }
        }
        respond(call)
    }));
    studio.provider.permitted.store(true, Ordering::Relaxed);
    let empty = Studio::new().await;
    let provider = Arc::new(std::mem::replace(&mut studio.provider, empty.provider));
    let agent = working(&provider, session).await;
    // The studio's own read was for another chat.
    let (failed, read) = said(&provider, &agent, "get_window_state", json!({ "picture": true })).await;
    assert!(!failed, "{read}");
    (provider, agent, studio, gate)
}

async fn said(provider: &Arc<ComputerUse>, agent: &Arc<Agent>, tool: &str, args: Value) -> (bool, String) {
    let mut args = args;
    args["pid"] = json!(7);
    args["window_id"] = json!(70);
    let result = session_apps::act(provider, agent, tool, args).await;
    (result.is_error, joined(json!(result.content).as_array().unwrap()))
}

fn three() -> Value {
    json!([{ "points": [[100, 100], [300, 100]] }, { "points": [[100, 200], [300, 200]] }, { "points": [[100, 300], [300, 300]] }])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn the_agent_plans_the_next_strokes_while_a_drawing_goes_on() {
    let _live = LIVE.lock().await;
    let (provider, agent, studio, gate) = ahead("test-ahead").await;
    let args = json!({ "canvas": canvas(), "strokes": three(), "ahead": true });
    let (failed, answer) = said(&provider, &agent, DRAW, args).await;
    assert!(!failed && answer.starts_with("Drawing 3 strokes, about 1 s."), "{answer}");
    // The first stroke shows, and the others are still to come.
    assert_eq!((studio.at(200, 100), studio.at(200, 300)), (RED, [250; 3]));
    let next = json!({ "strokes": [{ "points": [[100, 400], [300, 400]] }], "picture": false });
    let (next, _) = tokio::join!(said(&provider, &agent, DRAW, next), async {
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(studio.sent().len(), 1);
        gate.send(Ok(())).unwrap();
    });
    assert!(!next.0 && next.1.starts_with("The drawing before: Drew 3 strokes in "), "{}", next.1);
    assert!(next.1.contains("\nDrew 1 stroke in "), "{}", next.1);
    assert_eq!((studio.at(200, 300), studio.at(200, 400)), (RED, RED));
    // It is told once.
    let (failed, answer) = said(&provider, &agent, CLOSEUP, json!({})).await;
    assert!(!failed && answer.starts_with("x 0 to 800"), "{answer}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn strokes_planned_for_after_a_drawing_that_failed_are_not_sent() {
    let _live = LIVE.lock().await;
    let (provider, agent, studio, gate) = ahead("test-ahead-failed").await;
    // One that fails before it is under way answers itself.
    studio.paint.lock().unwrap().marks = false;
    let args = || json!({ "canvas": canvas(), "strokes": three(), "ahead": true });
    let (failed, answer) = said(&provider, &agent, DRAW, args()).await;
    assert!(failed && answer.contains("Stroke 1 left no visible mark"), "{answer}");
    studio.paint.lock().unwrap().marks = true;
    let foreground = json!({ "strokes": three(), "ahead": true, "delivery_mode": "foreground" });
    let (failed, answer) = said(&provider, &agent, DRAW, foreground).await;
    assert!(failed && answer.contains("ahead draws in the background only"), "{answer}");
    gate.send(Err("the window closed".into())).unwrap();
    let next = || json!({ "strokes": [{ "points": [[100, 400], [300, 400]] }] });
    let (failed, answer) = said(&provider, &agent, DRAW, args()).await;
    let answer = if failed { answer } else { said(&provider, &agent, DRAW, next()).await.1 };
    assert!(answer.contains("the window closed"), "{answer}");
    assert_eq!(studio.at(200, 400), [250; 3]);
    let (failed, answer) = said(&provider, &agent, DRAW, next()).await;
    assert!(!failed && answer.starts_with("Drew 1 stroke in "), "{answer}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn a_drawing_that_goes_on_ends_with_the_turn() {
    let _live = LIVE.lock().await;
    let (provider, agent, studio, gate) = ahead("test-ahead-turn").await;
    let line = json!({ "path": "M10 100 L790 100", "speed": "slow" });
    let args = json!({ "canvas": canvas(), "strokes": vec![line; 100], "ahead": true });
    let (failed, answer) = said(&provider, &agent, DRAW, args).await;
    assert!(!failed && answer.starts_with("Drawing 100 strokes"), "{answer}");
    agent.end_driver_turn(1);
    tokio::time::sleep(Duration::from_millis(200)).await;
    gate.send(Ok(())).unwrap();
    std::mem::forget(agent.begin_driver_turn(2).unwrap());
    let (_, answer) = said(&provider, &agent, "list_windows", json!({})).await;
    assert!(answer.starts_with("The drawing before did not finish: Drawing ended after "), "{answer}");
    assert_eq!(studio.sent().len(), 2);
}

#[tokio::test]
async fn a_close_up_has_rulers_and_exact_colours() {
    let studio = Studio::new().await;
    studio.draw(json!({ "canvas": canvas(), "strokes": [{ "points": [[400, 300]] }] })).await.unwrap();
    let args = json!({ "area": [380, 280, 40, 40], "colors_at": [[400, 300], [418, 282], [10, 10]] });
    let said = joined(&on_test(&studio.provider, CLOSEUP, args).await.unwrap());
    assert!(said.contains("x 380 to 420, y 280 to 320. The rulers are in units of the canvas."), "{said}");
    assert!(said.contains("Colours: (400, 300) #c81e28, (418, 282) #fafafa, (10, 10) not in this picture"), "{said}");
    let args = json!({ "units": "window", "area": [0, 0, 60, 60], "colors_at": [[10, 10]] });
    let said = joined(&on_test(&studio.provider, CLOSEUP, args).await.unwrap());
    assert!(said.contains("in pixels of the window's picture") && said.contains("(10, 10) #323236"), "{said}");
    let away = json!({ "area": [1500, 10, 40, 40] });
    let error = on_test(&studio.provider, CLOSEUP, away).await.unwrap_err();
    assert!(error.message.contains("not in view"), "{error:?}");
}
