//! The `draw` and `closeup` tools: many strokes on a canvas in one call, and
//! a sharp picture of a part of a window. DSH remembers where the canvas of a
//! window is and finds it again after a zoom or scroll. While strokes are
//! drawn, the helper looks at the window all the time: it corrects each point
//! when the canvas moves or the brush trails, and hands the rest back when it
//! cannot tell where the canvas is.

use std::sync::atomic::AtomicU64;

use image::RgbImage;
use image::imageops::FilterType;

use super::*;
use crate::drawing::canvas::{Canvas, Found, Place};
use crate::drawing::{self, Mark, Plan, closeup};

/// How long the first stroke may take to show, and how often DSH looks.
const SHOWS_WITHIN: Duration = Duration::from_millis(2500);
const SHOWS_LOOK: Duration = Duration::from_millis(90);
/// How long the window may go on drawing what was sent.
const SETTLES_WITHIN: Duration = Duration::from_millis(1500);
/// Canvases DSH remembers.
const MOST_EASELS: usize = 8;
/// Strokes without a mark that a result names.
const MOST_NAMED: usize = 12;
/// Numbers the drawings of this process for the helper.
static DRAWINGS: AtomicU64 = AtomicU64::new(1);
/// How often one call finds a changed view of the canvas again.
const MOST_FOUND: usize = 5;
/// What the helper may add to a stroke for a brush that trails.
const ARRIVES: Duration = Duration::from_millis(12);

/// A canvas in a window and the picture it was last seen in.
pub(super) struct Easel {
    session: String,
    window: i64,
    /// As the agent gave it.
    given: Canvas,
    place: Place,
    picture: Arc<RgbImage>,
    /// How many pictures of the window the agent had been shown by then.
    reads: u64,
    /// The canvas has not moved since the last of them.
    still: bool,
}

/// Where a canvas is now.
struct Sight {
    given: Canvas,
    place: Place,
    /// It is not where the agent last knew it to be.
    moved: bool,
    /// It has not moved since the last picture the agent was shown.
    still: bool,
}

/// How many strokes earlier plans of a call drew, and how many it has.
#[derive(Clone, Copy)]
struct Done {
    drawn: usize,
    all: usize,
}

/// How the strokes of a request followed the canvas.
pub(super) struct Followed {
    /// How far the canvas moved, in parts of the window.
    by: (f64, f64),
    /// The helper could tell where it was until the end.
    sure: bool,
    /// The rest was not sent: the canvas is not where it can be drawn on.
    lost: bool,
    /// The window when the helper could tell last, if it cannot now.
    seen: Option<Vec<u8>>,
}

impl Followed {
    /// From the helper's answer; `None` when it did not look.
    pub(super) fn read(answer: &Value) -> Option<Self> {
        Some(Self {
            by: drawing::pair(&answer["followed"]["moved"])?,
            sure: answer["followed"]["sure"] == true,
            lost: answer["lost"] == true,
            seen: answer["followed"]["seen"]
                .as_str()
                .and_then(|data| base64::engine::general_purpose::STANDARD.decode(data).ok()),
        })
    }
}

/// Where `marks` are drawn, or all of `canvas`, as the helper follows it: the
/// left, top, width and height in parts of the window.
fn followed_area(marks: &[Mark], canvas: Option<&Canvas>, size: (f64, f64)) -> Option<Value> {
    const BESIDE: f64 = 24.0;
    let [left, top, right, bottom] = match canvas {
        Some(canvas) => [canvas.x, canvas.y, canvas.x + canvas.w, canvas.y + canvas.h],
        None => {
            let mut points = marks.iter().flat_map(|mark| &mark.points);
            let (x, y) = *points.next()?;
            let [left, top, right, bottom] = points.fold([x, y, x, y], |area, (x, y)| {
                [area[0].min(*x), area[1].min(*y), area[2].max(*x), area[3].max(*y)]
            });
            [left - BESIDE, top - BESIDE, right + BESIDE, bottom + BESIDE]
        }
    };
    let (left, top) = (left.max(0.0) / size.0, top.max(0.0) / size.1);
    Some(json!([left, top, right.min(size.0) / size.0 - left, bottom.min(size.1) / size.1 - top]))
}

fn args_error(violation: String) -> HarnessError {
    dsh_core_tools::units::u022b::tool_args_error(&[violation])
}

fn decode(picture: &[u8]) -> Option<RgbImage> {
    Some(image::load_from_memory(picture).ok()?.to_rgb8())
}

fn size(picture: &RgbImage) -> (f64, f64) {
    (f64::from(picture.width()), f64::from(picture.height()))
}

/// Run work on pictures away from the threads that answer.
async fn apart<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, HarnessError> {
    tokio::task::spawn_blocking(work).await.map_err(|error| failed(error.to_string()))
}

/// Where the canvas at `place` in the picture `seen` is in `now`; `None` when
/// that is not certain.
async fn found_in(
    given: Canvas,
    place: Place,
    seen: Arc<RgbImage>,
    now: &Arc<RgbImage>,
) -> Result<Option<Sight>, HarnessError> {
    let now = now.clone();
    Ok(match apart(move || place.follow(&seen, &now)).await? {
        Found::Still => Some(Sight { given, place, moved: false, still: true }),
        Found::Moved(place) => Some(Sight { given, place, moved: true, still: false }),
        Found::Lost => None,
    })
}

impl ComputerUse {
    /// The window as it looks now.
    async fn look(&self, session: &str, pid: i64, window: i64) -> Result<Arc<RgbImage>, HarnessError> {
        let unseen = || {
            failed(if self.blind.load(Ordering::Relaxed) {
                "Drawing needs pictures of the window: allow Screen Recording in Plugins > Computer use.".into()
            } else {
                format!("DSH could not take a picture of window {window}. List the windows again.")
            })
        };
        let picture = self.window_picture(session, pid, window).await.ok_or_else(unseen)?;
        apart(move || decode(&picture)).await?.map(Arc::new).ok_or_else(unseen)
    }

    /// Where the canvas is in `now`: the one the agent gives for the last
    /// picture it saw, or the one it gave before. `None` without either. A
    /// known canvas that is lost is taken from the last picture when the agent
    /// gives it again after it was shown a newer one.
    async fn sight(
        &self,
        session: &str,
        window: i64,
        given: &Value,
        now: &Arc<RgbImage>,
    ) -> Result<Option<Sight>, HarnessError> {
        let given = if given.is_null() { None } else { Some(Canvas::read(given).map_err(args_error)?) };
        let reads_now = self.shown.lock().unwrap().reads(session, window);
        let (known, unmoved) = {
            let easels = self.easels.lock().unwrap();
            let easel = easels.iter().find(|easel| easel.session == session && easel.window == window);
            let known = easel
                .filter(|easel| given.is_none_or(|given| given == easel.given))
                .map(|easel| (easel.given, easel.place, easel.picture.clone(), easel.reads, easel.still));
            // The window after the last drawing, while the canvas is still
            // where the agent's last picture shows it.
            let unmoved = easel.filter(|easel| easel.still && easel.reads == reads_now);
            (known, unmoved.map(|easel| easel.picture.clone()))
        };
        let lost = || {
            failed(
                "The view of the canvas changed, and DSH cannot tell where it is now. Nothing was sent. Read the window with picture: true and give canvas again.".into(),
            )
        };
        let mut again = given;
        if let Some((given, place, seen, reads, still)) = known {
            if let Some(mut sight) = found_in(given, place, seen, now).await? {
                sight.still &= still || reads_now > reads;
                return Ok(Some(sight));
            }
            again = again.filter(|_| reads_now > reads);
            if again.is_none() {
                return Err(lost());
            }
        }
        let Some(given) = again else { return Ok(None) };
        let seen = self.shown.lock().unwrap().last(session, window);
        let seen = match seen {
            Some(seen) => apart(move || decode(&seen)).await?,
            None => None,
        };
        let seen = Arc::new(seen.ok_or_else(|| {
            failed(format!("Read window {window} with get_window_state and picture: true first: canvas is a place in its latest picture."))
        })?);
        let picture = seen.clone();
        let place = apart(move || Place::new(given.snapped(&picture), &picture)).await?;
        if let Some(sight) = found_in(given, place, seen, now).await? {
            return Ok(Some(sight));
        }
        // What was drawn since that picture can hide that the view is the same.
        let Some(unmoved) = unmoved else { return Err(lost()) };
        found_in(given, place, unmoved, now).await?.ok_or_else(lost).map(Some)
    }

    /// Remember where the canvas of `window` is in `picture`.
    fn remember(&self, session: &str, window: i64, sight: &Sight, picture: Arc<RgbImage>) {
        let mut easels = self.easels.lock().unwrap();
        easels.retain(|easel| easel.session != session || easel.window != window);
        if easels.len() == MOST_EASELS {
            easels.remove(0);
        }
        let reads = self.shown.lock().unwrap().reads(session, window);
        let Sight { given, place, still, .. } = *sight;
        easels.push(Easel { session: session.to_owned(), window, given, place, picture, reads, still });
    }

    /// Draw the agent's strokes, then show what the canvas looks like. The
    /// first stroke goes alone: when it leaves no mark, nothing else is sent.
    pub(super) async fn draw(
        &self,
        session: &str,
        pid: i64,
        window: i64,
        arguments: &Value,
        shows: bool,
        check: Option<&InputCheck<'_>>,
    ) -> Result<Vec<Value>, HarnessError> {
        let foreground = arguments["delivery_mode"] == "foreground";
        // The part of the window the answer shows instead of all of the canvas.
        let part = &arguments["closeup"];
        let shows = shows || part.is_object();
        let area = match &part["area"] {
            Value::Null => None,
            area => Some(closeup::area(area).map_err(args_error)?),
        };
        let frame = self.frames.lock().unwrap().get(&window).copied();
        let frame = frame.ok_or_else(|| {
            failed(format!("Read window {window} with get_window_state first: draw needs its latest picture."))
        })?;
        // The helper's own pictures of the window take a moment to start.
        let watch = json!({ "method": "watch", "pid": pid, "window_id": window });
        let (before, _) = tokio::join!(self.look(session, pid, window), self.helper.request(watch));
        let before = before?;
        let size = size(&before);
        let sight = self.sight(session, window, &arguments["canvas"], &before).await?;
        let strokes = &arguments["strokes"];
        let clicks = strokes.as_array().is_some_and(|items| items.iter().any(|item| !item["click"].is_null()));
        let resized = (size.0 - frame.picture.0).abs() > 1.0 || (size.1 - frame.picture.1).abs() > 1.0;
        if resized && (clicks || sight.is_none()) {
            return Err(failed(format!(
                "Window {window} has another size than in its latest picture. Nothing was sent. Read it again."
            )));
        }
        let mut place = sight.as_ref().map(|sight| sight.place);
        let canvas = |place: Option<Place>| place.map(|place| place.canvas);
        let mut plan = drawing::plan(strokes, 0, size, canvas(place).as_ref()).map_err(args_error)?;
        let on_edge = |plan: &Plan| {
            let frame = Frame { picture: size, ..frame };
            let mut starts = plan.marks.iter().filter(|_| !foreground);
            let (item, x, y, edge) = starts.find_map(|mark| {
                let (x, y) = *mark.points.first()?;
                Some((mark.item, x, y, frame.resizes(x, y)?))
            })?;
            Some(format!(
                "stroke {item} starts at ({x:.0}, {y:.0}) in the window's picture and would take the edge of window {window} and resize it. Start at least {edge:.0} pixels from every edge."
            ))
        };
        if let Some(why) = on_edge(&plan) {
            return Err(failed(format!("Nothing was sent: {why}")));
        }
        if let Some(sight) = &sight {
            self.remember(session, window, sight, before.clone());
        }
        let marks = Arc::new(std::mem::take(&mut plan.marks));
        let count = strokes.as_array().map_or(0, Vec::len);
        let takes = plan.takes;
        // Without the items that only click or press keys.
        let mut drawn: Vec<usize> = marks.iter().map(|mark| mark.item).collect();
        drawn.dedup();
        let drawn = drawn.len();
        let longest = takes + ARRIVES * marks.len() as u32;
        let running = check.map(|check| check.while_it_runs(&self.access, longest)).transpose()?;
        let check = running.as_ref();
        let mut stream = json!({
            "method": "stream", "agent": true, "foreground": foreground, "pid": pid, "window_id": window,
            "session": session, "act": "draw",
        });
        let mut around = followed_area(&marks, canvas(place).as_ref(), size);
        let mut done = Done { drawn: 0, all: marks.len() };
        // The picture `place` was seen in, and how often it was found again.
        let (mut seen, mut found) = (before.clone(), 0);
        // Whether every stroke followed the canvas, and how far it is from
        // `place` now.
        let (mut along, mut by) = (true, None);
        loop {
            if let Some(area) = around.filter(|_| found < MOST_FOUND) {
                let call = DRAWINGS.fetch_add(1, Ordering::Relaxed);
                stream["follow"] = json!({ "call": call, "area": area });
            } else {
                stream.as_object_mut().expect("a stream").remove("follow");
            }
            let mut sent = 0;
            let mut lost = None;
            let requests = std::mem::take(&mut plan.requests);
            // Whether the first stroke is looked at before the rest is sent.
            let looked = requests.len() > 1 && found == 0 && arguments["check"] != false;
            if !looked {
                ahead::began(drawn, takes);
            }
            for (index, request) in requests.into_iter().enumerate() {
                let followed = self.send_strokes(&stream, request, window, &mut sent, &plan.ends, done, check).await?;
                along &= followed.as_ref().is_some_and(|followed| followed.sure || followed.lost);
                by = followed.as_ref().filter(|followed| followed.sure).map(|followed| followed.by);
                lost = followed.filter(|followed| followed.lost);
                if lost.is_some() {
                    break;
                }
                if index == 0 && looked {
                    let item = marks[0].item;
                    if !self.shows(session, pid, window, &before, &marks, item).await? {
                        return Err(failed(format!(
                            "Stroke {item} left no visible mark, so the rest was not sent. Check the tool, the layer, the colour and that nothing covers the canvas. If it has the colour that is already there, draw with check: false."
                        )));
                    }
                    ahead::began(drawn, takes);
                }
            }
            let Some(lost) = lost else { break };
            done.drawn += plan.ends.iter().filter(|end| **end <= sent).count();
            let stopped = |why: &str| {
                failed(format!("Drawing stopped after {} of {} strokes: {why}", done.drawn, done.all))
            };
            let next = plan.starts.iter().find(|(_, start)| *start == sent).map_or(count, |(item, _)| *item);
            if lost.sure {
                return Err(stopped(&format!(
                    "the view moved, and stroke {} is not in view any more. Look at the canvas before going on.",
                    next + 1
                )));
            }
            // A zoom can be animated.
            let now = self.settled(session, pid, window).await?;
            if now.dimensions() != before.dimensions() {
                return Err(stopped("the window has another size now. Read it again before going on."));
            }
            if let Some(old) = place {
                let (last, new) = (seen, now.clone());
                let found = apart(move || match lost.seen.and_then(|seen| decode(&seen)) {
                    Some(seen) => {
                        let seen = image::imageops::resize(&seen, new.width(), new.height(), FilterType::Triangle);
                        let to = (lost.by.0 * size.0, lost.by.1 * size.1);
                        let place = Place::new(old.canvas.moved(to).snapped(&seen), &seen);
                        match place.follow(&seen, &new) {
                            Found::Still if to.0.hypot(to.1) >= 1.0 => Found::Moved(place),
                            found => found,
                        }
                    }
                    None => old.follow(&last, &new),
                });
                match found.await? {
                    Found::Still => {}
                    Found::Moved(new) => place = Some(new),
                    Found::Lost => {
                        return Err(stopped(
                            "the view of the canvas changed, and DSH cannot tell where it is now. Read the window with picture: true and give canvas again.",
                        ));
                    }
                }
            }
            seen = now;
            found += 1;
            plan = drawing::plan(strokes, next, size, canvas(place).as_ref()).map_err(|why| stopped(&why))?;
            if let Some(why) = on_edge(&plan) {
                return Err(stopped(&why));
            }
            around = followed_area(&plan.marks, canvas(place).as_ref(), size);
        }
        let after = self.settled(session, pid, window).await?;
        // Where the helper saw the canvas last, when that is not `place`.
        let by = by.map(|(x, y)| (x * size.0, y * size.1)).filter(|(x, y)| x.hypot(*y) >= 1.0);
        let mut still = false;
        if let Some(old) = place {
            let (last, new) = (seen, after.clone());
            let found = apart(move || old.follow(&last, &new)).await?;
            still = found == Found::Still && by.is_none();
            place = Some(match (found, by) {
                (Found::Moved(place), _) => place,
                (Found::Lost, Some((x, y))) => {
                    let new = after.clone();
                    apart(move || Place::new(old.canvas.moved((x, y)), &new)).await?
                }
                (Found::Still | Found::Lost, _) => old,
            });
        }
        let away = place != sight.as_ref().map(|sight| sight.place) || (place.is_none() && by.is_some());
        let mut said = match marks.len() {
            0 => "Sent.".to_owned(),
            _ => format!("Drew {drawn} stroke{} in {:.1} s.", if drawn == 1 { "" } else { "s" }, takes.as_secs_f64()),
        };
        // The marks are not where they were drawn when the view moved.
        let (old, new, all) = (before, after.clone(), marks.clone());
        let marked = if away { None } else { apart(move || visible(&old, &new, &all)).await? };
        if let Some(marked) = marked {
            let without = unmarked(&marks, &marked);
            if !without.is_empty() {
                let named: Vec<String> = without.iter().take(MOST_NAMED).map(usize::to_string).collect();
                let more = without.len().saturating_sub(MOST_NAMED);
                let more = if more > 0 { format!(" and {more} more") } else { String::new() };
                said.push_str(&format!(" No visible mark from: {}{more}.", named.join(", ")));
            }
        }
        if away {
            said.push_str(if along {
                " The view moved while drawing, and the strokes followed it."
            } else {
                " The view moved while drawing: strokes sent after that are off."
            });
        }
        let was = self.reframed(window, frame.bounds).await;
        let mut observed = Observed { reframed: was, ..Observed::default() };
        let mut content = Vec::new();
        match sight {
            Some(sight) => {
                let place = place.unwrap_or(sight.place);
                let still = still && sight.still && place == sight.place;
                self.remember(session, window, &Sight { place, still, ..sight }, after.clone());
                if sight.moved || place != sight.place {
                    said.push_str(&format!(" Now {}.", place.canvas.describe()));
                }
                if let Some(reframed) = observed.reframed.take() {
                    said.push_str(&format!(" {reframed}"));
                }
                if shows {
                    let canvas = Some(place.canvas).filter(|_| part["units"] != "window");
                    content = self.part_after(pid, window, &after, canvas, area, part).await;
                }
            }
            None if part.is_object() => content = self.part_after(pid, window, &after, None, area, part).await,
            None if shows => content = self.show(session, pid, window, &mut observed).await?,
            None => {}
        }
        content.insert(0, text(&said));
        if let Some(reframed) = observed.reframed {
            content.insert(1, text(&reframed));
        }
        Ok(content)
    }

    /// The part of the window that a drawing shows when it is done. Its
    /// strokes were sent, so a part that cannot be shown is no failure.
    async fn part_after(
        &self,
        pid: i64,
        window: i64,
        now: &Arc<RgbImage>,
        canvas: Option<Canvas>,
        area: Option<closeup::Area>,
        asked: &Value,
    ) -> Vec<Value> {
        let part = self.part(pid, window, now, canvas, area, &asked["colors_at"]).await;
        part.unwrap_or_else(|error| vec![text(&error.message)])
    }

    /// Send one request of strokes. `sent` counts all parts of the plan so
    /// far, without the waits, and `ends` says at which of them each stroke
    /// has ended. `done` are the strokes of plans before.
    async fn send_strokes(
        &self,
        stream: &Value,
        events: Vec<Value>,
        window: i64,
        sent: &mut usize,
        ends: &[usize],
        done: Done,
        check: Option<&InputCheck<'_>>,
    ) -> Result<Option<Followed>, HarnessError> {
        let parts = events.iter().filter(|event| event["t"] != "wait").count();
        let played = self.play(stream.clone(), events, check).await?;
        if played.error.is_none() {
            let part = played.stopped || played.followed.as_ref().is_some_and(|followed| followed.lost);
            *sent += if part { played.sent } else { parts };
        }
        let (drawn, all) = (done.drawn + ends.iter().filter(|end| **end <= *sent).count(), done.all);
        if played.stopped {
            return Err(failed(format!("Drawing ended after {drawn} of {all} strokes.")));
        }
        let Some(error) = played.error else { return Ok(played.followed) };
        let place = self.prompt_place(window, &error).await;
        Err(failed(if error == "buttons_unavailable" {
            "This application takes no background strokes. Use delivery_mode foreground.".into()
        } else {
            format!(
                "Drawing stopped after at least {drawn} of {all} strokes: {error}. Look at the canvas before going on.{place}"
            )
        }))
    }

    /// Whether the strokes of `item` show within [`SHOWS_WITHIN`]. True when
    /// the pictures cannot tell.
    async fn shows(
        &self,
        session: &str,
        pid: i64,
        window: i64,
        before: &Arc<RgbImage>,
        marks: &Arc<Vec<Mark>>,
        item: usize,
    ) -> Result<bool, HarnessError> {
        let until = Instant::now() + SHOWS_WITHIN;
        loop {
            interrupt::sleep(SHOWS_LOOK).await;
            if interrupt::now() {
                return Err(failed(format!("Drawing ended after stroke {item}.")));
            }
            let now = self.look(session, pid, window).await?;
            let (before, marks) = (before.clone(), marks.clone());
            let marked = apart(move || {
                let first: Vec<&Mark> = marks.iter().take_while(|mark| mark.item == item).collect();
                let points: Vec<&[drawing::Point]> = first.iter().map(|mark| mark.points.as_slice()).collect();
                closeup::marked(&before, &now, &points)
            });
            if marked.await?.is_none_or(|marked| marked.contains(&true)) {
                return Ok(true);
            }
            if Instant::now() >= until {
                return Ok(false);
            }
        }
    }

    /// The window once two pictures in a row are the same, or after
    /// [`SETTLES_WITHIN`]: an application can draw behind its input.
    async fn settled(&self, session: &str, pid: i64, window: i64) -> Result<Arc<RgbImage>, HarnessError> {
        let until = Instant::now() + SETTLES_WITHIN;
        interrupt::sleep(SHOWS_LOOK).await;
        let mut last = self.look(session, pid, window).await?;
        loop {
            interrupt::sleep(SHOWS_LOOK).await;
            let now = self.look(session, pid, window).await?;
            if now.as_raw() == last.as_raw() || Instant::now() >= until || interrupt::now() {
                return Ok(now);
            }
            last = now;
        }
    }

    /// A sharp picture of a part of a window, with the colours the agent
    /// asked for.
    pub(super) async fn closeup(
        &self,
        session: &str,
        pid: i64,
        window: i64,
        arguments: &Value,
    ) -> Result<Vec<Value>, HarnessError> {
        let now = self.look(session, pid, window).await?;
        let sight = if arguments["units"] == "window" {
            None
        } else {
            self.sight(session, window, &arguments["canvas"], &now).await?
        };
        let area = match &arguments["area"] {
            Value::Null => None,
            area => Some(closeup::area(area).map_err(args_error)?),
        };
        let mut content = Vec::new();
        if let Some(sight) = &sight {
            self.remember(session, window, sight, now.clone());
            if sight.moved {
                content.push(text(&format!("Now {}.", sight.place.canvas.describe())));
            }
        }
        let canvas = sight.map(|sight| sight.place.canvas);
        content.extend(self.part(pid, window, &now, canvas, area, &arguments["colors_at"]).await?);
        Ok(content)
    }

    /// `area` of the window at the screen's own size with rulers, in units of
    /// `canvas` or else in pixels of the window's picture. Without `area`,
    /// all of the canvas that is in view, or the whole window.
    async fn part(
        &self,
        pid: i64,
        window: i64,
        now: &Arc<RgbImage>,
        canvas: Option<Canvas>,
        area: Option<closeup::Area>,
        colors: &Value,
    ) -> Result<Vec<Value>, HarnessError> {
        let (width, height) = size(now);
        let whole = canvas.map_or([0.0, 0.0, width, height], |canvas| [0.0, 0.0, canvas.width, canvas.height]);
        let area = area.unwrap_or(whole);
        let to_picture = |at| canvas.map_or(at, |canvas| canvas.in_picture(at));
        let to_units = |at| canvas.map_or(at, |canvas| canvas.from_picture(at));
        let (left, top) = to_picture((area[0], area[1]));
        let (right, bottom) = to_picture((area[0] + area[2], area[1] + area[3]));
        // Whole pixels of the picture, in the window.
        let (left, top) = (left.max(0.0).floor(), top.max(0.0).floor());
        let (right, bottom) = (right.min(width).ceil(), bottom.min(height).ceil());
        if right - left < 1.0 || bottom - top < 1.0 {
            return Err(failed("This area is not in view. Scroll or zoom out first.".into()));
        }
        let (start, end) = (to_units((left, top)), to_units((right, bottom)));
        let shown = [start.0, start.1, end.0 - start.0, end.1 - start.1];
        let request = json!({
            "method": "closeup", "pid": pid, "window_id": window,
            "area": [left / width, top / height, (right - left) / width, (bottom - top) / height],
        });
        let sharp = self.helper.request(request).await.ok().and_then(|answer| {
            base64::engine::general_purpose::STANDARD.decode(answer["data"].as_str()?).ok()
        });
        let points: Vec<drawing::Point> = colors.as_array().into_iter().flatten().filter_map(drawing::pair).collect();
        let now = now.clone();
        let (picture, colors) = apart(move || {
            let part = sharp.and_then(|data| decode(&data)).unwrap_or_else(|| {
                let side = |side: f64| side as u32;
                let part = image::imageops::crop_imm(&*now, side(left), side(top), side(right - left), side(bottom - top));
                part.to_image()
            });
            let colors: Vec<String> = points
                .iter()
                .map(|at| match closeup::color(&part, shown, *at) {
                    Some([r, g, b]) => format!("({}, {}) #{r:02x}{g:02x}{b:02x}", at.0, at.1),
                    None => format!("({}, {}) not in this picture", at.0, at.1),
                })
                .collect();
            (crate::marks::encode(&closeup::ruled(&part, shown)), colors)
        })
        .await?;
        let picture = picture.ok_or_else(|| failed("The picture could not be written.".into()))?;
        let units = if canvas.is_some() { "units of the canvas" } else { "pixels of the window's picture" };
        let mut content = vec![
            text(&format!(
                "x {} to {}, y {} to {}. The rulers are in {units}.",
                shown[0].round() as i64,
                (shown[0] + shown[2]).round() as i64,
                shown[1].round() as i64,
                (shown[1] + shown[3]).round() as i64
            )),
            self.save_jpeg(picture).await?,
        ];
        if !colors.is_empty() {
            content.push(text(&format!("Colours: {}", colors.join(", "))));
        }
        Ok(content)
    }
}

/// The items of which most strokes left no mark. An item can hold many tiny
/// strokes, such as stubble, and some of them fall on their own colour.
fn unmarked(marks: &[Mark], marked: &[bool]) -> Vec<usize> {
    let strokes: Vec<(usize, bool)> = marks.iter().map(|mark| mark.item).zip(marked.iter().copied()).collect();
    let items = strokes.chunk_by(|a, b| a.0 == b.0);
    items
        .filter(|item| item.iter().filter(|(_, marked)| *marked).count() * 2 < item.len())
        .map(|item| item[0].0)
        .collect()
}

/// Which strokes changed the window's picture; `None` when it has another
/// size now.
fn visible(before: &RgbImage, after: &RgbImage, marks: &[Mark]) -> Option<Vec<bool>> {
    let points: Vec<&[drawing::Point]> = marks.iter().map(|mark| mark.points.as_slice()).collect();
    closeup::marked(before, after, &points)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_is_named_when_most_of_its_strokes_left_no_mark() {
        let marks: Vec<Mark> = [1, 1, 1, 2, 3, 3].map(|item| Mark { item, points: Vec::new() }).into();
        assert_eq!(unmarked(&marks, &[true, false, true, false, false, true]), [2]);
        assert_eq!(unmarked(&marks, &[false, false, true, true, false, false]), [1, 3]);
    }
}
