//! What is drawn over a picture: numbered marks, each with a note, and lines.
//! The screen and the finished picture use the same sizes and outlines.

use std::{fmt::Write as _, sync::LazyLock};

use dsh_ui_prelude::{
    Localize,
    composer::{ComposerInput, Draft},
};
use gpui::{
    App, Bounds, Context, Entity, FillOptions, FillRule, PathBuilder, PathStyle, Pixels, Point,
    SvgRenderer, Window, point, prelude::*, px,
};
use image::RgbaImage;

use super::{
    Hero,
    image_edits::{Edits, Wish},
    image_tools::{self, Stroke},
};

/// Colors of the pen.
pub(super) const COLORS: [u32; 5] = [0xff3b30, 0xffcc00, 0x34c759, 0x4d6bfe, 0xffffff];
/// Widths of the pen, as parts of [`unit`].
pub(super) const WIDTHS: [f32; 3] = [0.004, 0.008, 0.016];
/// Fill of a mark.
pub(super) const MARK: u32 = 0x4d6bfe;
/// Radius of a mark, as a part of [`unit`].
const RADIUS: f32 = 0.022;
/// The white rim of a mark, as a part of its radius.
const RIM: f32 = 0.16;
/// Steps of the pen that are too short to keep, as a part of [`unit`].
const STEP: f32 = 0.0015;

/// The length that sizes on a picture are parts of. Between both sides, so that
/// a mark suits a long screenshot as well as a square photo.
fn unit(width: f32, height: f32) -> f32 {
    (width * height).sqrt()
}

/// One line of the pen. Places are fractions of the picture's width and height.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub(super) color: u32,
    pub(super) width: f32,
    pub(super) points: Vec<(f32, f32)>,
}

/// What was drawn, as data. The erased area is shown only; the composer gets
/// it as a mask.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Drawn {
    pub(super) marks: Vec<(f32, f32)>,
    pub(super) lines: Vec<Line>,
    pub(super) erased: Vec<Stroke>,
}

pub(super) struct Mark {
    id: usize,
    pub(super) at: (f32, f32),
    pub(super) note: Entity<ComposerInput>,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Made {
    /// The mark with this id.
    Mark(usize),
    Line,
    Erased,
}

/// The tool whose last step is taken back.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tool {
    Pen,
    Eraser,
    Any,
}

/// Marks and lines that can still be changed.
#[derive(Default)]
pub(super) struct Ink {
    pub(super) marks: Vec<Mark>,
    pub(super) lines: Vec<Line>,
    /// The area to remove.
    pub(super) erased: Vec<Stroke>,
    /// The order they were made in, for undo.
    pub(super) made: Vec<Made>,
    next: usize,
}

impl Ink {
    /// Whether the steps of `tool` left nothing.
    pub(super) fn is_empty(&self, tool: Tool) -> bool {
        (tool == Tool::Eraser || self.marks.is_empty() && self.lines.is_empty())
            && (tool == Tool::Pen || self.erased.is_empty())
    }

    pub(super) fn drawn(&self) -> Drawn {
        Drawn {
            marks: self.marks.iter().map(|mark| mark.at).collect(),
            lines: self.lines.clone(),
            erased: self.erased.clone(),
        }
    }

    /// Everything that was done, with what is wished for besides.
    pub(super) fn edits(&self, wish: Wish, cx: &App) -> Edits {
        Edits {
            notes: self.notes(cx),
            lines: self.lines.clone(),
            erased: self.erased.clone(),
            made: self.made.clone(),
            wish,
        }
    }

    /// Each mark's place and note.
    pub(super) fn notes(&self, cx: &App) -> Vec<((f32, f32), String)> {
        self.marks
            .iter()
            .map(|mark| (mark.at, mark.note.read(cx).draft().text().trim().to_owned()))
            .collect()
    }

    /// Ink that was drawn before in the order `made`, to go on with.
    pub(super) fn restore(
        Edits { notes, lines, erased, made, .. }: &Edits,
        cx: &mut Context<Hero>,
    ) -> Self {
        let mut ink = Self { lines: lines.clone(), erased: erased.clone(), ..Self::default() };
        // Marks are in the order they were made in.
        let mut notes = notes.iter();
        for made in made {
            match made {
                Made::Line | Made::Erased => ink.made.push(*made),
                Made::Mark(_) => {
                    if let Some((at, text)) = notes.next() {
                        ink.mark(*at, text, cx);
                    }
                }
            }
        }
        ink
    }

    pub(super) fn mark(
        &mut self,
        at: (f32, f32),
        text: &str,
        cx: &mut Context<Hero>,
    ) -> Entity<ComposerInput> {
        let placeholder = cx.t("conversation", "native.imageViewer.notePlaceholder");
        let note = cx.new(|cx| ComposerInput::new(Draft::new(text), placeholder, cx));
        self.next += 1;
        self.made.push(Made::Mark(self.next));
        self.marks.push(Mark { id: self.next, at, note: note.clone() });
        note
    }

    pub(super) fn remove(&mut self, index: usize) {
        if index < self.marks.len() {
            let id = self.marks.remove(index).id;
            self.made.retain(|made| !matches!(made, Made::Mark(mark) if *mark == id));
        }
    }

    pub(super) fn begin(&mut self, color: u32, width: f32, at: (f32, f32)) {
        self.made.push(Made::Line);
        self.lines.push(Line { color, width, points: vec![at] });
    }

    /// Carry the last line on to `at` on a picture of the given size.
    pub(super) fn draw(&mut self, at: (f32, f32), (width, height): (f32, f32)) {
        let Some(line) = self.lines.last_mut() else { return };
        let far = line.points.last().is_none_or(|last| {
            ((at.0 - last.0) * width).hypot((at.1 - last.1) * height) >= STEP * unit(width, height)
        });
        if far {
            line.points.push(at);
        }
    }

    /// Begin a stroke of the eraser, `size` of the short edge wide.
    pub(super) fn erase(&mut self, size: f32, at: (f32, f32)) {
        self.made.push(Made::Erased);
        self.erased.push(Stroke { size, points: vec![at] });
    }

    /// Carry the last stroke of the eraser on to `at`.
    pub(super) fn erase_to(&mut self, at: (f32, f32)) {
        if let Some(stroke) = self.erased.last_mut()
            && stroke.points.last() != Some(&at)
        {
            stroke.points.push(at);
        }
    }

    /// Forget the area to remove.
    pub(super) fn keep_all(&mut self) {
        self.erased.clear();
        self.made.retain(|made| !matches!(made, Made::Erased));
    }

    /// Take back the last step of `tool`.
    pub(super) fn undo(&mut self, tool: Tool) {
        let last = self.made.iter().rposition(|made| match tool {
            Tool::Any => true,
            tool => matches!(made, Made::Erased) == (tool == Tool::Eraser),
        });
        match last.map(|last| self.made.remove(last)) {
            Some(Made::Erased) => drop(self.erased.pop()),
            Some(Made::Line) => drop(self.lines.pop()),
            Some(Made::Mark(id)) => self.marks.retain(|mark| mark.id != id),
            None => {}
        }
    }

    /// The mark under `at` on a picture of the given size on screen.
    pub(super) fn under(&self, at: (f32, f32), (width, height): (f32, f32)) -> Option<usize> {
        let reach = (RADIUS * unit(width, height)).max(12.0);
        self.marks
            .iter()
            .rposition(|mark| ((at.0 - mark.at.0) * width).hypot((at.1 - mark.at.1) * height) <= reach)
    }
}

/// Advance width and outline of each digit of Inter SemiBold, 1000 to the em,
/// on the baseline.
const DIGITS: [(f32, &str); 10] = [
    (660.0, "M 330 10 Q 242 10 179 -34 Q 117 -79 83 -162 Q 50 -245 50 -363 Q 50 -481 84 -565 Q 117 -648 179 -693 Q 242 -737 330 -737 Q 418 -737 480 -693 Q 543 -648 576 -565 Q 609 -481 609 -363 Q 609 -245 576 -162 Q 543 -79 481 -34 Q 418 10 330 10 Z M 330 -100 Q 377 -100 410 -131 Q 443 -162 461 -220 Q 478 -279 478 -363 Q 478 -448 461 -507 Q 443 -566 410 -597 Q 377 -628 330 -628 Q 282 -628 249 -597 Q 216 -566 199 -507 Q 182 -448 182 -363 Q 182 -279 199 -220 Q 216 -162 249 -131 Q 282 -100 330 -100 Z"),
    (423.0, "M 350 -728 L 350 0 L 221 0 L 221 -611 L 216 -611 L 46 -489 L 46 -613 L 206 -728 Z"),
    (623.0, "M 65 0 L 65 -94 L 318 -342 Q 354 -379 378 -407 Q 402 -436 414 -462 Q 427 -489 427 -520 Q 427 -554 411 -579 Q 395 -604 368 -617 Q 341 -631 306 -631 Q 270 -631 242 -616 Q 215 -602 201 -574 Q 186 -547 186 -510 L 62 -510 Q 62 -579 93 -630 Q 125 -681 180 -709 Q 235 -737 308 -737 Q 380 -737 436 -710 Q 491 -683 521 -635 Q 552 -587 552 -526 Q 552 -486 537 -447 Q 522 -409 483 -360 Q 444 -312 373 -243 L 246 -114 L 246 -109 L 563 -109 L 563 0 Z"),
    (636.0, "M 318 10 Q 241 10 182 -17 Q 123 -43 88 -90 Q 54 -136 52 -197 L 184 -197 Q 186 -167 203 -146 Q 221 -124 251 -112 Q 281 -100 318 -100 Q 357 -100 387 -113 Q 417 -127 434 -152 Q 452 -176 452 -208 Q 452 -242 434 -267 Q 417 -292 384 -307 Q 351 -321 305 -321 L 240 -321 L 240 -422 L 305 -422 Q 343 -422 372 -435 Q 400 -449 417 -473 Q 433 -497 433 -528 Q 433 -559 419 -582 Q 405 -605 379 -618 Q 354 -631 319 -631 Q 286 -631 257 -619 Q 229 -607 211 -585 Q 194 -563 193 -532 L 67 -532 Q 68 -593 102 -639 Q 136 -685 193 -711 Q 250 -737 320 -737 Q 393 -737 447 -710 Q 500 -683 530 -637 Q 560 -591 560 -536 Q 560 -475 523 -433 Q 487 -392 428 -378 L 428 -373 Q 479 -366 514 -343 Q 549 -319 568 -283 Q 586 -247 586 -202 Q 586 -141 551 -93 Q 517 -45 456 -18 Q 396 10 318 10 Z"),
    (666.0, "M 52 -135 L 52 -239 L 361 -728 L 447 -728 L 447 -579 L 395 -579 L 186 -249 L 186 -243 L 617 -243 L 617 -135 Z M 398 0 L 398 -167 L 401 -214 L 401 -728 L 523 -728 L 523 0 Z"),
    (612.0, "M 302 10 Q 230 10 175 -17 Q 119 -43 86 -90 Q 53 -137 51 -197 L 178 -197 Q 180 -167 197 -145 Q 214 -122 241 -109 Q 269 -96 302 -96 Q 341 -96 371 -114 Q 401 -132 418 -163 Q 436 -195 436 -236 Q 436 -277 418 -310 Q 400 -342 369 -360 Q 338 -378 298 -378 Q 265 -378 233 -366 Q 202 -354 183 -333 L 65 -353 L 103 -728 L 524 -728 L 524 -618 L 211 -618 L 190 -425 L 194 -425 Q 215 -449 252 -464 Q 289 -479 333 -479 Q 382 -479 424 -462 Q 466 -444 497 -411 Q 528 -379 545 -335 Q 562 -291 562 -239 Q 562 -167 529 -111 Q 496 -55 437 -22 Q 378 10 302 10 Z"),
    (640.0, "M 328 10 Q 276 10 226 -8 Q 177 -26 137 -67 Q 97 -107 74 -175 Q 50 -243 50 -343 Q 50 -437 70 -510 Q 90 -583 127 -633 Q 165 -684 217 -711 Q 270 -737 335 -737 Q 403 -737 456 -710 Q 509 -684 542 -637 Q 575 -591 583 -532 L 455 -532 Q 444 -574 414 -599 Q 383 -625 335 -625 Q 285 -625 249 -595 Q 214 -565 196 -510 Q 177 -454 177 -377 L 183 -377 Q 200 -409 228 -431 Q 255 -454 290 -466 Q 325 -478 364 -478 Q 428 -478 479 -447 Q 530 -417 560 -363 Q 589 -310 589 -240 Q 589 -169 557 -112 Q 524 -56 465 -23 Q 406 10 328 10 Z M 327 -96 Q 366 -96 396 -115 Q 427 -134 445 -166 Q 463 -198 463 -238 Q 463 -277 446 -309 Q 428 -340 398 -359 Q 368 -377 329 -377 Q 300 -377 275 -366 Q 250 -355 231 -336 Q 212 -316 202 -291 Q 192 -266 192 -237 Q 192 -199 209 -167 Q 227 -135 258 -115 Q 289 -96 327 -96 Z"),
    (576.0, "M 90 0 L 400 -613 L 400 -618 L 41 -618 L 41 -728 L 536 -728 L 536 -615 L 226 0 Z"),
    (640.0, "M 320 10 Q 241 10 180 -17 Q 119 -43 85 -90 Q 50 -136 50 -195 Q 50 -240 70 -279 Q 90 -317 125 -343 Q 159 -369 202 -376 L 202 -381 Q 146 -394 111 -439 Q 77 -484 77 -542 Q 77 -599 108 -643 Q 140 -687 195 -712 Q 250 -737 320 -737 Q 390 -737 445 -712 Q 500 -687 531 -643 Q 563 -599 563 -542 Q 563 -484 528 -439 Q 493 -394 438 -381 L 438 -376 Q 480 -369 515 -343 Q 549 -317 570 -279 Q 590 -240 590 -195 Q 590 -136 555 -90 Q 521 -43 459 -17 Q 398 10 320 10 Z M 320 -91 Q 361 -91 391 -105 Q 421 -119 438 -145 Q 455 -170 455 -204 Q 455 -239 438 -266 Q 420 -292 389 -308 Q 359 -324 320 -324 Q 281 -324 250 -308 Q 219 -293 202 -266 Q 184 -239 184 -204 Q 184 -170 201 -145 Q 217 -120 248 -105 Q 279 -91 320 -91 Z M 320 -422 Q 354 -422 379 -436 Q 405 -450 420 -474 Q 436 -498 436 -530 Q 436 -562 421 -585 Q 406 -608 380 -622 Q 354 -635 320 -635 Q 285 -635 259 -622 Q 233 -608 219 -585 Q 204 -562 204 -530 Q 204 -498 219 -474 Q 233 -450 260 -436 Q 286 -422 320 -422 Z"),
    (640.0, "M 305 10 Q 237 10 184 -17 Q 131 -43 98 -90 Q 65 -137 57 -197 L 186 -197 Q 196 -155 226 -129 Q 257 -103 305 -103 Q 356 -103 391 -132 Q 426 -162 445 -218 Q 463 -273 463 -351 L 458 -351 Q 440 -320 413 -297 Q 385 -275 351 -263 Q 316 -250 276 -250 Q 213 -250 161 -281 Q 110 -312 80 -365 Q 50 -419 50 -487 Q 50 -559 83 -616 Q 117 -673 176 -706 Q 235 -739 313 -738 Q 365 -738 414 -720 Q 463 -702 503 -661 Q 542 -621 566 -553 Q 589 -485 589 -385 Q 589 -292 570 -218 Q 550 -145 512 -94 Q 475 -43 423 -16 Q 370 10 305 10 Z M 311 -351 Q 340 -351 365 -362 Q 391 -373 409 -393 Q 428 -412 438 -438 Q 449 -463 449 -492 Q 449 -529 431 -561 Q 414 -593 383 -612 Q 353 -631 313 -631 Q 274 -631 244 -613 Q 213 -594 195 -562 Q 177 -530 177 -490 Q 177 -451 195 -419 Q 212 -388 242 -369 Q 272 -351 311 -351 Z"),
];
/// Height of the digits, 1000 to the em.
const CAP: f32 = 728.0;

enum Step {
    Move((f32, f32)),
    Line((f32, f32)),
    Curve((f32, f32), (f32, f32)),
    Close,
}

static OUTLINES: LazyLock<Vec<Vec<Step>>> = LazyLock::new(|| {
    DIGITS.iter().map(|(_, outline)| steps(outline)).collect()
});

/// The steps of an outline of `M`, `L`, `Q` and `Z` commands.
fn steps(outline: &str) -> Vec<Step> {
    let mut words = outline.split(' ');
    let mut steps = Vec::new();
    while let Some(command) = words.next() {
        let mut place = || {
            let mut number = || words.next().and_then(|word| word.parse().ok()).unwrap_or(0.0);
            (number(), number())
        };
        steps.push(match command {
            "M" => Step::Move(place()),
            "L" => Step::Line(place()),
            "Q" => Step::Curve(place(), place()),
            _ => Step::Close,
        });
    }
    steps
}

/// The digits of the mark `number` with their left ends, and the size of the
/// em, for a mark of `radius` whose middle is at zero.
fn label(number: usize, radius: f32) -> (f32, Vec<(usize, f32)>) {
    let digits: Vec<usize> =
        number.to_string().bytes().map(|digit| usize::from(digit - b'0')).collect();
    let em = radius * if digits.len() > 1 { 1.1 } else { 1.3 };
    let width: f32 = digits.iter().map(|digit| DIGITS[*digit].0).sum::<f32>() * em / 1000.0;
    let mut left = -width / 2.0;
    let placed = digits
        .into_iter()
        .map(|digit| {
            let at = left;
            left += DIGITS[digit].0 * em / 1000.0;
            (digit, at)
        })
        .collect();
    (em, placed)
}

/// Where a smooth line through `points` bends, and where each bend ends.
fn bends(points: &[(f32, f32)]) -> impl Iterator<Item = ((f32, f32), (f32, f32))> + '_ {
    points.windows(2).skip(1).map(|pair| {
        (pair[0], ((pair[0].0 + pair[1].0) / 2.0, (pair[0].1 + pair[1].1) / 2.0))
    })
}

impl Drawn {
    /// Whether nothing belongs on the finished picture.
    pub(super) fn is_empty(&self) -> bool {
        self.marks.is_empty() && self.lines.is_empty()
    }

    /// Tint the erased area of a picture whose whole area is `picture`.
    pub(super) fn paint_erased(&self, picture: Bounds<Pixels>, opacity: f32, window: &mut Window) {
        let color = gpui::Hsla::from(gpui::rgba(0xff3b3080)).opacity(opacity);
        let (width, height) = (f32::from(picture.size.width), f32::from(picture.size.height));
        let at = |(x, y): (f32, f32)| picture.origin + point(px(x * width), px(y * height));
        for stroke in &self.erased {
            let size = px(stroke.size * width.min(height));
            if let [only] = stroke.points.as_slice() {
                let dot = Bounds::centered_at(at(*only), gpui::size(size, size));
                window.paint_quad(gpui::fill(dot, color).corner_radii(size / 2.0));
                continue;
            }
            let mut path = PathBuilder::round_stroke(size);
            for (index, place) in stroke.points.iter().enumerate() {
                if index == 0 {
                    path.move_to(at(*place));
                } else {
                    path.line_to(at(*place));
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
    }

    /// Paint the marks and lines over a picture whose whole area is `picture`.
    pub(super) fn paint(&self, picture: Bounds<Pixels>, opacity: f32, window: &mut Window) {
        let (width, height) = (f32::from(picture.size.width), f32::from(picture.size.height));
        let unit = unit(width, height);
        let at = |(x, y): (f32, f32)| picture.origin + point(px(x * width), px(y * height));
        for line in &self.lines {
            let color = gpui::Hsla::from(gpui::rgb(line.color)).opacity(opacity);
            let size = px(line.width * unit);
            if let [only] = line.points.as_slice() {
                let dot = Bounds::centered_at(at(*only), gpui::size(size, size));
                window.paint_quad(gpui::fill(dot, color).corner_radii(size / 2.0));
                continue;
            }
            let mut path = PathBuilder::round_stroke(size);
            path.move_to(at(line.points[0]));
            for (bend, end) in bends(&line.points) {
                path.curve_to(at(end), at(bend));
            }
            path.line_to(at(line.points[line.points.len() - 1]));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
        for (index, mark) in self.marks.iter().enumerate() {
            paint_mark(at(*mark), index + 1, RADIUS * unit, opacity, window);
        }
    }

    /// The same as an SVG picture of `width` by `height` pixels.
    fn svg(&self, width: u32, height: u32) -> String {
        let (w, h) = (width as f32, height as f32);
        let unit = unit(w, h);
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"#
        );
        for line in &self.lines {
            let (color, size) = (line.color, line.width * unit);
            let at = |(x, y): (f32, f32)| format!("{:.2} {:.2}", x * w, y * h);
            let (first, last) = (line.points[0], line.points[line.points.len() - 1]);
            let mut path = format!("M{}", at(first));
            for (bend, end) in bends(&line.points) {
                let _ = write!(path, "Q{} {}", at(bend), at(end));
            }
            // A dot is a line that goes nowhere; its round ends are drawn.
            let end = if line.points.len() == 1 { (last.0 + 0.01 / w, last.1) } else { last };
            let _ = write!(
                svg,
                r##"<path d="{path}L{}" fill="none" stroke="#{color:06x}" stroke-width="{size:.2}" stroke-linecap="round" stroke-linejoin="round"/>"##,
                at(end)
            );
        }
        let radius = RADIUS * unit;
        for (index, (x, y)) in self.marks.iter().enumerate() {
            let (x, y) = (x * w, y * h);
            let _ = write!(
                svg,
                r##"<circle cx="{x:.2}" cy="{y:.2}" r="{radius:.2}" fill="#fff"/><circle cx="{x:.2}" cy="{y:.2}" r="{:.2}" fill="#{MARK:06x}"/>"##,
                radius * (1.0 - RIM)
            );
            let (em, digits) = label(index + 1, radius);
            for (digit, left) in digits {
                let _ = write!(
                    svg,
                    r##"<path transform="translate({:.2} {:.2}) scale({:.5})" d="{}" fill="#fff"/>"##,
                    x + left,
                    y + CAP / 2.0 * em / 1000.0,
                    em / 1000.0,
                    DIGITS[digit].1
                );
            }
        }
        svg.push_str("</svg>");
        svg
    }
}

/// The mark `number` with its middle at `at`.
pub(super) fn paint_mark(
    at: Point<Pixels>,
    number: usize,
    radius: f32,
    opacity: f32,
    window: &mut Window,
) {
    let white = gpui::white().opacity(opacity);
    let circle = |radius: f32| Bounds::centered_at(at, gpui::size(px(radius * 2.0), px(radius * 2.0)));
    window.paint_quad(gpui::fill(circle(radius), white).corner_radii(px(radius)));
    let inner = radius * (1.0 - RIM);
    let fill = gpui::Hsla::from(gpui::rgb(MARK)).opacity(opacity);
    window.paint_quad(gpui::fill(circle(inner), fill).corner_radii(px(inner)));
    let (em, digits) = label(number, radius);
    let scale = em / 1000.0;
    for (digit, left) in digits {
        let rule = FillOptions::default().with_fill_rule(FillRule::NonZero);
        let mut path = PathBuilder::fill().with_style(PathStyle::Fill(rule));
        let place = |(x, y): (f32, f32)| {
            at + point(px(left + x * scale), px((y + CAP / 2.0) * scale))
        };
        for step in &OUTLINES[digit] {
            match step {
                Step::Move(to) => path.move_to(place(*to)),
                Step::Line(to) => path.line_to(place(*to)),
                Step::Curve(bend, to) => path.curve_to(place(*to), place(*bend)),
                Step::Close => path.close(),
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, white);
        }
    }
}

/// Width and height [`finished`] gives a picture of this size.
pub(super) fn finished_size((width, height): (u32, u32), edge: u32) -> (u32, u32) {
    let long = width.max(height);
    if long <= edge {
        return (width, height);
    }
    let side = |length: u32| (u64::from(length) * u64::from(edge) / u64::from(long)).max(1) as u32;
    (side(width), side(height))
}

/// The picture in `bytes` with `drawn` on it, in a file of `media` type or of
/// PNG type, with that type. A picture longer than `edge` is made smaller.
pub(super) fn finished(
    bytes: &[u8],
    media: &str,
    drawn: &Drawn,
    edge: u32,
    svg: &SvgRenderer,
) -> Option<(Vec<u8>, &'static str)> {
    let mut picture = image_tools::upright(bytes)?;
    let (width, height) = finished_size(picture.dimensions(), edge);
    if (width, height) != picture.dimensions() {
        picture = image::imageops::resize(&picture, width, height, image::imageops::FilterType::Triangle);
    }
    let source = drawn.svg(picture.width(), picture.height());
    let ink = gpui::Image::from_bytes(gpui::ImageFormat::Svg, source.into_bytes())
        .to_image_data(svg.clone())
        .ok()?;
    lay_over(&mut picture, ink.as_bytes(0)?);
    if media == "image/jpeg" {
        return Some((image_tools::jpeg(&picture)?, "image/jpeg"));
    }
    Some((image_tools::png(picture)?, "image/png"))
}

/// Put `ink`, BGRA pixels of the same size, over `picture`.
fn lay_over(picture: &mut RgbaImage, ink: &[u8]) {
    for (under, over) in picture.pixels_mut().zip(ink.chunks_exact(4)) {
        let cover = f32::from(over[3]) / 255.0;
        if cover <= 0.0 {
            continue;
        }
        let below = f32::from(under.0[3]) / 255.0 * (1.0 - cover);
        let alpha = cover + below;
        for (channel, value) in under.0.iter_mut().zip([over[2], over[1], over[0]]) {
            let mixed = (f32::from(value) * cover + f32::from(*channel) * below) / alpha;
            *channel = mixed.round() as u8;
        }
        under.0[3] = (alpha * 255.0).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ink_lies_over_the_picture_and_keeps_its_size() {
        let blank = RgbaImage::from_pixel(400, 200, image::Rgba([9, 9, 9, 255]));
        let bytes = image_tools::png(blank).unwrap();
        let drawn = Drawn {
            marks: vec![(0.5, 0.5)],
            lines: vec![
                Line { color: 0xff0000, width: 0.04, points: vec![(0.1, 0.1), (0.2, 0.1), (0.3, 0.1)] },
                Line { color: 0x00ff00, width: 0.04, points: vec![(0.9, 0.9)] },
            ],
            erased: Vec::new(),
        };
        let svg = gpui::SvgRenderer::new(std::sync::Arc::new(()));
        let (bytes, media) = finished(&bytes, "image/png", &drawn, 4096, &svg).unwrap();
        assert_eq!(media, "image/png");
        let out = image_tools::upright(&bytes).unwrap();
        assert_eq!(out.dimensions(), (400, 200));
        assert_eq!(out.get_pixel(80, 20).0, [255, 0, 0, 255]);
        assert_eq!(out.get_pixel(360, 180).0, [0, 255, 0, 255]);
        assert_eq!(out.get_pixel(200, 20).0, [9, 9, 9, 255]);
        // The mark: blue, with a white digit in the middle and a white rim.
        let radius = RADIUS * unit(400.0, 200.0);
        assert_eq!(out.get_pixel(200 - (radius * 0.6) as u32, 100).0, [0x4d, 0x6b, 0xfe, 255]);
        let (jpeg, media) = finished(&bytes, "image/jpeg", &drawn, 100, &svg).unwrap();
        assert_eq!(media, "image/jpeg");
        assert_eq!(image_tools::upright(&jpeg).unwrap().dimensions(), (100, 50));
    }

    #[test]
    fn each_tool_takes_back_its_own_steps() {
        let mut ink = Ink::default();
        ink.erase(0.1, (0.1, 0.1));
        ink.begin(0, 0.1, (0.2, 0.2));
        ink.erase(0.1, (0.3, 0.3));
        ink.undo(Tool::Pen);
        assert!(ink.is_empty(Tool::Pen) && ink.erased.len() == 2);
        ink.begin(0, 0.1, (0.4, 0.4));
        ink.undo(Tool::Eraser);
        assert_eq!((ink.erased.len(), ink.lines.len()), (1, 1));
        ink.undo(Tool::Any);
        ink.undo(Tool::Any);
        assert!(ink.is_empty(Tool::Any) && ink.made.is_empty());
    }

    #[test]
    fn a_label_stands_in_the_middle_of_its_mark() {
        let (em, digits) = label(12, 10.0);
        let width = (DIGITS[1].0 + DIGITS[2].0) * em / 1000.0;
        assert_eq!(digits[0], (1, -width / 2.0));
        assert!((digits[1].1 + DIGITS[2].0 * em / 1000.0 - width / 2.0).abs() < 1e-4);
        assert_eq!(steps("M 1 2 L 3 4 Z").len(), 3);
    }
}
