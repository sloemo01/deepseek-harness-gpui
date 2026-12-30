//! The slideshow of the live preview: the open slide over the whole window. The
//! engine runs the show and is asked for one picture at a time, small while an
//! effect runs and sharp once the picture rests.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use dsh_ui_prelude::{ActiveTheme, Catalog, Locale};
use gpui::{
    AnyElement, AnyWindowHandle, App, Context, FocusHandle, Instant, KeyDownEvent, RenderImage,
    SharedString, Window, anchored, deferred, div, point, prelude::*, px,
};
use serde_json::{Value, json};

use super::super::file_view;
use super::{Engine, Hero, Kind, photo, picture, with_doc};

/// A picture that stayed the same this long is at rest.
const REST: Duration = Duration::from_secs(3);
/// How often a resting show tells the Host that it is in use.
const IN_USE: Duration = Duration::from_secs(30);
const MAX_SIDE: f32 = 4096.0;
/// The Host's limit of 32 MiB for one picture.
const MAX_PIXELS: f32 = (32 << 20) as f32 / 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// Small pictures, one after another, until one lasts.
    Moving {
        changed: Instant,
    },
    /// The size is to be set to the full one.
    Sharpen,
    /// The sharp picture is to be asked for.
    Sharp,
    Rest,
}

impl Phase {
    /// Where a picture leads; `new` when it differs from the one before.
    fn saw(self, new: bool, now: Instant) -> Self {
        match self {
            Self::Moving { .. } if new => Self::Moving { changed: now },
            Self::Moving { changed } if now.duration_since(changed) >= REST => Self::Sharpen,
            Self::Sharp => Self::Rest,
            phase => phase,
        }
    }
}

pub(super) struct Show {
    focus: FocusHandle,
    window: AnyWindowHandle,
    /// The window was not full screen before.
    entered_fullscreen: bool,
    slide: usize,
    /// The size of a sharp picture and the size the engine draws now.
    full: (u32, u32),
    drawn: (u32, u32),
    picture: Option<Arc<RenderImage>>,
    seen: u64,
    phase: Phase,
    paused: bool,
    used: Instant,
}

/// A picture of the show and what tells it from another.
pub(super) type Frame = (u64, Arc<RenderImage>);

pub(super) fn frame(head: &Value, pixels: Vec<u8>) -> Option<Frame> {
    let side = |name: &str| {
        head.get(name)?
            .as_u64()
            .and_then(|side| u32::try_from(side).ok())
    };
    let mut hasher = DefaultHasher::new();
    pixels.hash(&mut hasher);
    let seen = hasher.finish();
    Some((
        seen,
        picture(side("pixelWidth")?, side("pixelHeight")?, pixels)?,
    ))
}

/// The pixels of a slide of shape `slide` that fills `room` pixels.
fn fitted(room: (f32, f32), slide: (f32, f32)) -> (u32, u32) {
    let scale = (room.0 / slide.0)
        .min(room.1 / slide.1)
        .min(MAX_SIDE / slide.0.max(slide.1))
        .min((MAX_PIXELS / (slide.0 * slide.1)).sqrt());
    let side = |length: f32| (length * scale).floor().max(1.0) as u32;
    (side(slide.0), side(slide.1))
}

fn half(size: (u32, u32)) -> (u32, u32) {
    ((size.0 / 2).max(1), (size.1 / 2).max(1))
}

fn presentation(action: &str) -> Value {
    json!({ "op": "presentation", "action": action })
}

fn sized(action: &str, size: (u32, u32)) -> Value {
    json!({ "op": "presentation", "action": action, "pixelWidth": size.0, "pixelHeight": size.1 })
}

impl Show {
    /// What to ask next, when nothing else waits.
    pub(super) fn request(&mut self) -> Option<Value> {
        if self.paused {
            return None;
        }
        match self.phase {
            Phase::Moving { .. } => Some(presentation("frame")),
            Phase::Rest if self.drawn == self.full => None,
            Phase::Sharpen | Phase::Rest => {
                (self.phase, self.drawn) = (Phase::Sharp, self.full);
                Some(sized("resize", self.full))
            }
            Phase::Sharp => Some(presentation("frame")),
        }
    }

    /// A frame came: whether its picture is a new one.
    fn saw(&mut self, seen: u64, now: Instant) -> bool {
        let new = seen != self.seen;
        self.seen = seen;
        self.phase = self.phase.saw(new, now);
        new
    }

    /// The requests of a step, forwards or back.
    fn step(&mut self, action: &str) -> Vec<Value> {
        let mut asked = Vec::new();
        if self.drawn != half(self.full) {
            self.drawn = half(self.full);
            asked.push(sized("resize", self.drawn));
        }
        self.phase = Phase::Moving {
            changed: Instant::now(),
        };
        self.paused = false;
        asked.push(presentation(action));
        asked
    }
}

/// Give the window back as it was.
pub(super) fn leave(show: Show, cx: &mut App) {
    photo::release(&mut { show.picture }, cx);
    if show.entered_fullscreen {
        let window = show.window;
        // The show may end while this window is at work.
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, _| {
                if window.is_fullscreen() {
                    window.toggle_fullscreen();
                }
            });
        });
    }
}

struct Texts {
    play: &'static str,
    exit: &'static str,
    back: &'static str,
    forward: &'static str,
    pause: &'static str,
    resume: &'static str,
}

fn texts(locale: Locale) -> Texts {
    let [play, exit, back, forward, pause, resume] = match locale {
        Locale::En => [
            "Play",
            "Exit slideshow",
            "Back",
            "Forward",
            "Pause",
            "Resume",
        ],
        Locale::Zh => ["播放", "退出播放", "后退", "前进", "暂停", "继续"],
        Locale::Ja => [
            "再生",
            "スライドショーを終了",
            "戻る",
            "進む",
            "一時停止",
            "再開",
        ],
        Locale::Es => [
            "Reproducir",
            "Salir de la presentación",
            "Atrás",
            "Adelante",
            "Pausar",
            "Reanudar",
        ],
        Locale::Fr => [
            "Lancer",
            "Quitter le diaporama",
            "Précédent",
            "Suivant",
            "Pause",
            "Reprendre",
        ],
        Locale::De => [
            "Abspielen",
            "Bildschirmpräsentation beenden",
            "Zurück",
            "Weiter",
            "Pausieren",
            "Fortsetzen",
        ],
        Locale::Ru => [
            "Воспроизвести",
            "Завершить показ",
            "Назад",
            "Вперёд",
            "Пауза",
            "Продолжить",
        ],
        Locale::Pt => [
            "Reproduzir",
            "Sair da apresentação",
            "Voltar",
            "Avançar",
            "Pausar",
            "Retomar",
        ],
    };
    Texts {
        play,
        exit,
        back,
        forward,
        pause,
        resume,
    }
}

impl Hero {
    /// The button of a presentation's header.
    pub(in super::super) fn office_play(
        &self,
        path: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let owner = super::LIVE.with_borrow(|live| {
            let doc = live.doc.as_ref()?;
            let ready = doc.path == path && doc.kind == Kind::Slides && !doc.pages.is_empty();
            (ready && matches!(doc.engine, Engine::Awake(_))).then(|| doc.owner.clone())
        })?;
        let tip = SharedString::from(texts(cx.global::<Catalog>().locale()).play);
        let button = file_view::tool("office-play", "play-outline", tip, cx).on_click(
            cx.listener(move |hero, _, window, cx| hero.office_start_show(&owner, window, cx)),
        );
        Some(button.into_any_element())
    }

    fn office_start_show(&mut self, owner: &Rc<()>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = with_doc(owner, |doc| doc.path.clone()) else {
            return;
        };
        // The slide in the middle of the pane is the one to start with.
        let middle = self.shown_image(&path).map(|file| {
            f32::from(file.scroll.bounds().size.height) / 2.0 - f32::from(file.scroll.offset().y)
        });
        let entered_fullscreen = !window.is_fullscreen();
        let focus = cx.focus_handle();
        let started = with_doc(owner, |doc| {
            if doc.show.is_some() {
                return false;
            }
            let slide = middle
                .and_then(|y| doc.input.page_at(y))
                .unwrap_or(doc.part);
            let page = doc.pages.get(slide).copied().unwrap_or(doc.pages[0]);
            // The window is not full screen yet; the next layout sets the right size.
            let device = window.scale_factor();
            let room = window.viewport_size();
            let room = (
                f32::from(room.width) * device,
                f32::from(room.height) * device,
            );
            let full = fitted(room, (page.width, page.height));
            doc.queue.clear();
            let mut start = sized("start", half(full));
            start["part"] = slide.into();
            doc.queue.push_back(start);
            doc.show = Some(Show {
                focus: focus.clone(),
                window: window.window_handle(),
                entered_fullscreen,
                slide,
                full,
                drawn: half(full),
                picture: None,
                seen: 0,
                phase: Phase::Moving {
                    changed: Instant::now(),
                },
                paused: false,
                used: Instant::now(),
            });
            true
        });
        if started != Some(true) {
            return;
        }
        if entered_fullscreen {
            window.toggle_fullscreen();
        }
        window.focus(&focus);
        self.office_pump(owner.clone(), cx);
        cx.notify();
    }

    /// The show over the whole window.
    pub(super) fn office_stage(
        &self,
        owner: &Rc<()>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport = window.viewport_size();
        let device = window.scale_factor();
        let room = (
            f32::from(viewport.width) * device,
            f32::from(viewport.height) * device,
        );
        let shown = with_doc(owner, |doc| {
            let show = doc.show.as_mut()?;
            let page = doc.pages.get(show.slide).copied()?;
            show.full = fitted(room, (page.width, page.height));
            let resize = show.phase == Phase::Rest && show.drawn != show.full;
            Some((
                show.focus.clone(),
                show.picture.clone(),
                show.full,
                show.paused,
                resize,
            ))
        })
        .flatten();
        let Some((focus, frame, full, paused, resize)) = shown else {
            return div().into_any_element();
        };
        if resize {
            let (hero, owner) = (cx.weak_entity(), owner.clone());
            cx.defer(move |cx| {
                let _ = hero.update(cx, |hero, cx| hero.office_pump(owner, cx));
            });
        }
        if !focus.is_focused(window) {
            let focus = focus.clone();
            window.on_next_frame(move |window, _| window.focus(&focus));
        }
        let p = cx.theme().palette;
        let texts = texts(cx.global::<Catalog>().locale());
        let button =
            |id: &'static str, glyph: &'static str, tip: &'static str, action: &'static str| {
                let owner = owner.clone();
                file_view::tool(id, glyph, SharedString::from(tip), cx).on_click(cx.listener(
                    move |hero, _, _, cx| {
                        cx.stop_propagation();
                        hero.office_show_act(&owner, action, cx);
                    },
                ))
            };
        let held = match paused {
            true => button("office-resume", "play-outline", texts.resume, "resume"),
            false => button("office-pause", "pause-outline", texts.pause, "pause"),
        };
        let controls = div()
            .flex()
            .gap(px(4.0))
            .p(px(4.0))
            .rounded(px(8.0))
            .bg(p.alias_bg_layer_2)
            .child(button(
                "office-back",
                "chevron-left-outline",
                texts.back,
                "previous",
            ))
            .child(button(
                "office-forward",
                "chevron-right-outline",
                texts.forward,
                "next",
            ))
            .child(held)
            .child(button("office-exit", "close-outline", texts.exit, "exit"));
        let (keyed, clicked) = (owner.clone(), owner.clone());
        let stage = div()
            .id("office-show")
            .relative()
            .w(viewport.width)
            .h(viewport.height)
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::black())
            .track_focus(&focus)
            .on_key_down(cx.listener(move |hero, event: &KeyDownEvent, _, cx| {
                cx.stop_propagation();
                if let Some(action) = key_action(&event.keystroke.key) {
                    hero.office_show_act(&keyed, action, cx);
                }
            }))
            .on_click(cx.listener(move |hero, _, _, cx| hero.office_show_act(&clicked, "next", cx)))
            .children(frame.map(|frame| {
                div()
                    .w(px(full.0 as f32 / device))
                    .h(px(full.1 as f32 / device))
                    .child(photo::photo(&frame, 0.0))
            }))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(16.0))
                    .flex()
                    .justify_center()
                    .child(controls),
            );
        div()
            .flex_1()
            .min_h_0()
            .child(
                deferred(anchored().position(point(px(0.0), px(0.0))).child(stage))
                    .with_priority(4),
            )
            .into_any_element()
    }

    fn office_show_act(&mut self, owner: &Rc<()>, action: &str, cx: &mut Context<Self>) {
        if action == "exit" {
            return self.office_end_show(owner, cx);
        }
        with_doc(owner, |doc| {
            let Some(show) = doc.show.as_mut() else {
                return;
            };
            show.used = Instant::now();
            match action {
                "pause" => {
                    show.paused = true;
                    let mut asked = presentation("pause");
                    asked["paused"] = true.into();
                    doc.queue.push_back(asked);
                }
                "resume" => {
                    show.paused = false;
                    show.phase = Phase::Moving {
                        changed: Instant::now(),
                    };
                    let mut asked = presentation("pause");
                    asked["paused"] = false.into();
                    doc.queue.push_back(asked);
                }
                // Steps do not pile up while the engine is busy.
                _ if doc.queue.iter().any(|asked| asked["action"] == action) => {}
                _ => doc.queue.extend(show.step(action)),
            }
        });
        self.office_pump(owner.clone(), cx);
        cx.notify();
    }

    /// Back to the pages, at the slide that was shown last.
    pub(super) fn office_end_show(&mut self, owner: &Rc<()>, cx: &mut Context<Self>) {
        let ended = with_doc(owner, |doc| {
            let show = doc.show.take()?;
            doc.queue.clear();
            if matches!(doc.engine, Engine::Awake(_)) {
                doc.queue.push_back(presentation("stop"));
                doc.queue
                    .push_back(json!({ "op": "part", "part": show.slide }));
            }
            doc.part = show.slide;
            doc.input.clear_selection();
            let top = doc.input.page_top(show.slide);
            Some((show, doc.path.clone(), top))
        })
        .flatten();
        let Some((show, path, top)) = ended else {
            return;
        };
        leave(show, cx);
        if let Some((file, top)) = self.image_file(&path).zip(top) {
            let x = file.scroll.offset().x;
            file.scroll.set_offset(point(x, px(super::INSET - top)));
        }
        self.office_pump(owner.clone(), cx);
        cx.notify();
    }

    /// A show that is on screen keeps its engine.
    pub(super) fn office_show_in_use(&mut self, owner: &Rc<()>, cx: &mut Context<Self>) {
        if cx.active_window().is_none() {
            return;
        }
        let due = with_doc(owner, |doc| {
            let Some(show) = doc.show.as_mut() else {
                return false;
            };
            let due = Instant::now().duration_since(show.used) >= IN_USE;
            if due {
                show.used = Instant::now();
                doc.queue.push_back(json!({ "op": "info" }));
            }
            due
        });
        if due == Some(true) {
            self.office_pump(owner.clone(), cx);
        }
    }

    pub(super) fn office_show_answered(
        &mut self,
        owner: &Rc<()>,
        head: &Value,
        asked: &Value,
        frame: Option<Frame>,
        cx: &mut Context<Self>,
    ) {
        let ok = head.get("ok").and_then(Value::as_bool) == Some(true);
        let action = asked["action"].as_str().unwrap_or_default();
        let ended = head.get("ended").and_then(Value::as_bool) == Some(true);
        // A show that is over, or one the engine refuses, goes back to the pages.
        if ended || !ok && matches!(action, "start" | "frame" | "resize") {
            frame.map(|(_, frame)| photo::release(&mut Some(frame), cx));
            return self.office_end_show(owner, cx);
        }
        let Some((seen, frame)) = frame else {
            return;
        };
        if action != "frame" {
            return photo::release(&mut Some(frame), cx);
        }
        let slide = head.get("part").and_then(Value::as_u64);
        let old = with_doc(owner, |doc| {
            let Some(show) = doc.show.as_mut() else {
                return Some(frame.clone());
            };
            if let Some(slide) = slide
                .map(|slide| slide as usize)
                .filter(|slide| *slide < doc.pages.len())
            {
                show.slide = slide;
            }
            match show.saw(seen, Instant::now()) {
                true => show.picture.replace(frame.clone()),
                false => Some(frame.clone()),
            }
        })
        .flatten();
        photo::release(&mut { old }, cx);
    }
}

fn key_action(key: &str) -> Option<&'static str> {
    match key {
        "space" | "right" | "down" | "enter" | "pagedown" => Some("next"),
        "left" | "up" | "pageup" => Some("previous"),
        "escape" => Some("exit"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slide_keeps_its_shape_and_the_picture_its_limit() {
        assert_eq!(fitted((1920.0, 1200.0), (16.0, 9.0)), (1920, 1080));
        assert_eq!(fitted((1920.0, 1080.0), (4.0, 3.0)), (1440, 1080));
        let (width, height) = fitted((6000.0, 4000.0), (16.0, 9.0));
        assert!(width <= 4096 && (width * height) as f32 <= MAX_PIXELS);
    }

    #[test]
    fn a_picture_that_lasts_is_drawn_sharp() {
        let start = Instant::now();
        let moving = Phase::Moving { changed: start };
        assert_eq!(
            moving.saw(true, start + REST),
            Phase::Moving {
                changed: start + REST
            }
        );
        assert_eq!(moving.saw(false, start + REST / 2), moving);
        assert_eq!(moving.saw(false, start + REST), Phase::Sharpen);
        assert_eq!(Phase::Sharp.saw(true, start), Phase::Rest);
    }

    #[test]
    fn keys_step_through_the_show() {
        assert_eq!(key_action("space"), Some("next"));
        assert_eq!(key_action("pageup"), Some("previous"));
        assert_eq!(key_action("escape"), Some("exit"));
        assert_eq!(key_action("a"), None);
    }
}
