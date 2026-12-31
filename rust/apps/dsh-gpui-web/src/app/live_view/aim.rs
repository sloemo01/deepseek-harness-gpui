//! How the agent's pointer travels over the Live View picture. Positions are
//! fractions of the picture, so it keeps its place when the picture is scaled.
use crate::platform::live::Act;
use dsh_ui_prelude::{Catalog, Locale};
use gpui::{
    App, BorderStyle, Bounds, Corners, Hsla, Instant, Pixels, Point, TextRun, Window, linear_color_stop, linear_gradient,
    point, px, quad, rgb, size,
};
use std::time::Duration;

/// How long a move from one aim to the next takes.
const GLIDE: Duration = Duration::from_millis(280);
/// Aims that arrive sooner after each other than this belong to one movement,
/// such as a stroke: the pointer keeps close behind them at an even speed.
const FOLLOWS: Duration = Duration::from_millis(120);
const CLOSE: Duration = Duration::from_millis(60);
/// How long the box names an action.
const NAMED: Duration = Duration::from_millis(1500);
/// How long the box takes to appear and to go.
const FADE: Duration = Duration::from_millis(160);
/// When the box of an aim begins to go.
pub(super) const GOES: Duration = Duration::from_millis(1340);

#[derive(Clone, Copy)]
pub(super) struct Glide {
    seq: u64,
    from: (f64, f64),
    to: (f64, f64),
    started: Instant,
    /// It is one of many aims of a movement.
    follows: bool,
    /// How much of the box showed when this glide began.
    shown_from: f32,
}

impl Glide {
    /// The glide after the aim numbered `seq` at `to`: from where the pointer
    /// is now. The first aim of a window appears in place.
    pub(super) fn follow(old: Option<Glide>, seq: u64, to: (f64, f64), now: Instant) -> Glide {
        match old {
            Some(glide) if glide.seq == seq => glide,
            // A press and its lift are at one place: the way there goes on.
            Some(glide) if glide.to == to && glide.part(now) < 1.0 => Glide { seq, ..glide },
            _ => Glide {
                seq,
                from: old.map_or(to, |glide| glide.at(now)),
                to,
                started: now,
                follows: old.is_some_and(|glide| now.saturating_duration_since(glide.started) < FOLLOWS),
                shown_from: old.map_or(0.0, |glide| glide.named(now)),
            },
        }
    }

    fn part(&self, now: Instant) -> f64 {
        let takes = if self.follows { CLOSE } else { GLIDE };
        (now.saturating_duration_since(self.started).as_secs_f64() / takes.as_secs_f64()).min(1.0)
    }

    pub(super) fn at(&self, now: Instant) -> (f64, f64) {
        let part = self.part(now);
        let eased = if self.follows { part } else { part * part * (3.0 - 2.0 * part) };
        let between = |from: f64, to: f64| from + (to - from) * eased;
        (
            between(self.from.0, self.to.0),
            between(self.from.1, self.to.1),
        )
    }

    /// How much of the box that names the action of this aim shows.
    pub(super) fn named(&self, now: Instant) -> f32 {
        let age = now.saturating_duration_since(self.started);
        let part = |time: Duration| (time.as_secs_f32() / FADE.as_secs_f32()).min(1.0);
        (self.shown_from + part(age)).min(1.0).min(part(NAMED.saturating_sub(age)))
    }

    pub(super) fn moving(&self, now: Instant) -> bool {
        let age = now.saturating_duration_since(self.started);
        (self.from != self.to && self.part(now) < 1.0) || age < FADE || (GOES..NAMED).contains(&age)
    }

    /// Whether `other` follows the same aim.
    pub(super) fn same(&self, other: Option<Glide>) -> bool {
        other.is_some_and(|other| other.seq == self.seq)
    }
}

/// The size of the pointer on a picture shown this wide, so that it grows and
/// shrinks with the picture and stays readable.
pub(super) fn scale(shown_width: f32) -> f32 {
    (shown_width / 576.0).clamp(0.75, 2.5)
}

fn word(act: Act, locale: Locale) -> &'static str {
    let words = match locale {
        Locale::Zh => ["点击", "拖动", "滚动", "输入", "按键", "绘画"],
        Locale::Ja => ["クリック", "ドラッグ", "スクロール", "入力中", "キー操作", "描画中"],
        Locale::Es => ["Clic", "Arrastrando", "Desplazando", "Escribiendo", "Pulsando", "Dibujando"],
        Locale::Fr => ["Clic", "Glissement", "Défilement", "Saisie", "Touche", "Dessin"],
        Locale::De => ["Klickt", "Zieht", "Scrollt", "Tippt", "Drückt", "Zeichnet"],
        Locale::Ru => ["Щелчок", "Перетаскивание", "Прокрутка", "Ввод", "Нажатие", "Рисование"],
        Locale::Pt => ["Clicando", "Arrastando", "Rolando", "Digitando", "Pressionando", "Desenhando"],
        _ => ["Clicking", "Dragging", "Scrolling", "Typing", "Pressing", "Drawing"],
    };
    words[match act {
        Act::Click => 0,
        Act::Drag => 1,
        Act::Scroll => 2,
        Act::Type => 3,
        Act::Key => 4,
        Act::Draw => 5,
    }]
}

/// The box beside a pointer whose tip is at `tip`: at its lower right, or on
/// the other side where that would leave the `picture`.
pub(super) fn paint_name(
    act: Act,
    shown: f32,
    tip: Point<Pixels>,
    scale: f32,
    picture: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let text = word(act, cx.global::<Catalog>().locale());
    let faded = |color: u32| Hsla::from(rgb(color)).alpha(shown);
    let white = faded(0xffffff);
    let run = TextRun {
        len: text.len(),
        font: window.text_style().font(),
        color: white,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(text.into(), px(11.0 * scale), &[run], None);
    let (width, height) = (line.width + px(16.0 * scale), px(19.0 * scale));
    let (right, below) = (tip.x + px(14.0 * scale), tip.y + px(14.5 * scale));
    let x = if right + width > picture.right() { tip.x - width - px(5.0 * scale) } else { right };
    let y = if below + height > picture.bottom() { tip.y - height - px(5.0 * scale) } else { below };
    // The corner next to the pointer is the sharp one.
    let (round, near) = (height / 2.0, px(4.0 * scale));
    let mut corners = Corners::all(round);
    match (x < tip.x, y < tip.y) {
        (false, false) => corners.top_left = near,
        (true, false) => corners.top_right = near,
        (false, true) => corners.bottom_left = near,
        (true, true) => corners.bottom_right = near,
    }
    let shade = linear_gradient(180.0, linear_color_stop(faded(0x4d6bfe), 0.0), linear_color_stop(faded(0x1935ba), 1.0));
    window.paint_quad(quad(
        Bounds::new(point(x, y), size(width, height)),
        corners,
        shade,
        px(1.25 * scale),
        white,
        BorderStyle::Solid,
    ));
    if let Err(error) = line.paint(point(x + px(8.0 * scale), y), height, window, cx) {
        log::warn!("live view: {error:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_appears_in_place_then_travels_to_the_next_aim() {
        let start = Instant::now();
        let first = Glide::follow(None, 1, (0.2, 0.4), start);
        assert_eq!(first.at(start), (0.2, 0.4));
        assert!(!first.moving(start + GLIDE));

        let later = start + GLIDE;
        let next = Glide::follow(Some(first), 2, (0.6, 0.8), later);
        assert!(next.moving(later));
        assert_eq!(next.at(later), (0.2, 0.4));
        let halfway = later + GLIDE / 2;
        let (x, y) = next.at(halfway);
        assert!((x - 0.4).abs() < 1e-9 && (y - 0.6).abs() < 1e-9);
        // A lift where it was pressed does not hurry the pointer.
        let lift = Glide::follow(Some(next), 3, (0.6, 0.8), halfway);
        assert_eq!(lift.at(halfway + GLIDE / 4), next.at(halfway + GLIDE / 4));
        assert_eq!(next.at(later + GLIDE), (0.6, 0.8));
        assert!(!next.moving(later + GLIDE));
        // The same aim seen again does not start over.
        let again = Glide::follow(Some(next), 2, (0.6, 0.8), later + GLIDE);
        assert!(!again.moving(later + GLIDE));
    }

    #[test]
    fn an_aim_that_arrives_on_the_way_starts_from_where_the_pointer_is() {
        let start = Instant::now();
        let first = Glide::follow(None, 1, (0.0, 0.0), start);
        let second = Glide::follow(Some(first), 2, (1.0, 1.0), start);
        let halfway = start + GLIDE / 2;
        let third = Glide::follow(Some(second), 3, (0.0, 1.0), halfway);
        assert_eq!(third.at(halfway), second.at(halfway));
    }

    #[test]
    fn the_pointer_keeps_close_behind_a_stroke() {
        let start = Instant::now();
        let every = Duration::from_millis(40);
        let mut glide = Glide::follow(None, 0, (0.0, 0.0), start);
        for step in 1..=20 {
            let now = start + every * step;
            glide = Glide::follow(Some(glide), u64::from(step), (f64::from(step) * 0.01, 0.0), now);
        }
        let now = start + every * 20;
        assert!(glide.at(now).0 > 0.18, "two aims behind at most: {:?}", glide.at(now));
        assert_eq!(glide.at(now + CLOSE), (0.2, 0.0));
        // After a rest it travels as before.
        let next = Glide::follow(Some(glide), 21, (0.4, 0.0), now + FOLLOWS);
        assert_eq!(next.at(now + FOLLOWS + GLIDE).0, 0.4);
        assert!(next.at(now + FOLLOWS + CLOSE).0 < 0.3);
    }

    #[test]
    fn the_box_names_an_action_for_a_moment() {
        let start = Instant::now();
        let glide = Glide::follow(None, 1, (0.5, 0.5), start);
        assert_eq!(glide.named(start), 0.0);
        assert_eq!(glide.named(start + FADE), 1.0);
        assert_eq!(glide.named(start + GOES), 1.0);
        assert!(glide.moving(start + GOES), "it fades");
        assert!(!glide.moving(start + NAMED / 2), "it rests");
        assert_eq!(glide.named(start + NAMED), 0.0);
        assert!(!glide.moving(start + NAMED));
        // The next action keeps the box where it shows already.
        let next = Glide::follow(Some(glide), 2, (0.5, 0.5), start + FADE);
        assert_eq!(next.named(start + FADE), 1.0);
        assert_eq!(word(Act::Key, Locale::En), "Pressing");
    }

    #[test]
    fn the_pointer_follows_the_size_of_the_picture_within_limits() {
        assert_eq!(scale(720.0), 1.25);
        assert_eq!(scale(100.0), 0.75);
        assert_eq!(scale(4000.0), 2.5);
    }
}
