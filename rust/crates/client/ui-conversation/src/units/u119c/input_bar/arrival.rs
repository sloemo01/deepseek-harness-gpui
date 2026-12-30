//! When and how a suggestion shows: the times, the colours and the word on its key.

use std::cell::Cell;
use std::rc::Rc;

use dsh_client_ui_core::layout::metrics::motion::cubic_bezier;
use dsh_ui_prelude::Palette;
use dsh_ui_prelude::gpui::{Instant, Rgba, SharedString};

/// Set once a suggestion has been shown. The owner keeps it with the text.
pub type SuggestionMark = Rc<Cell<bool>>;

/// The end of the arrival; nothing moves after it.
const END: f32 = 1300.0;
/// A suggestion that was hidden for a moment fades in within this.
const RETURN: f32 = 120.0;
/// Accepting: the text turns into the draft's colour, and the height settles.
const ACCEPT: f32 = 260.0;
/// An old suggestion leaves before a new one comes.
const REPLACED: f32 = 100.0;
/// The other conversation has finished moving in by then.
const SWITCH: f32 = 260.0;

/// What a suggestion looks like at one moment. Opacities are from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Look {
    pub text: f32,
    pub rise: f32,
    /// Where the light is, from -1 to 1 text widths.
    pub light: Option<f32>,
    pub glow: f32,
    pub halo: f32,
    pub key: f32,
    pub key_size: f32,
    /// How far the height is from where it was to where it goes.
    pub grow: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Arrive,
    Return,
    Rest,
}

fn part(ms: f32, from: f32, length: f32) -> f32 {
    ((ms - from) / length).clamp(0.0, 1.0)
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn settle(t: f32) -> f32 {
    cubic_bezier((0.2, 0.8, 0.2, 1.0), t)
}

fn look(kind: Kind, ms: f32) -> Look {
    let rest = Look {
        text: 1.0,
        rise: 0.0,
        light: None,
        glow: 0.6,
        halo: 0.0,
        key: 1.0,
        key_size: 1.0,
        grow: 1.0,
    };
    match kind {
        Kind::Rest => rest,
        Kind::Return => {
            let shown = part(ms, 0.0, RETURN);
            Look {
                text: shown,
                glow: 0.6 * shown,
                key: shown,
                ..rest
            }
        }
        Kind::Arrive if ms >= END => rest,
        Kind::Arrive => {
            let text = cubic_bezier((0.0, 0.0, 0.58, 1.0), part(ms, 60.0, 300.0));
            let light = part(ms, 60.0, 1100.0);
            let glow = if ms < 460.0 {
                smooth(part(ms, 60.0, 400.0))
            } else {
                1.0 - 0.4 * smooth(part(ms, 740.0, END - 740.0))
            };
            let halo = if ms < 360.0 {
                smooth(part(ms, 0.0, 360.0))
            } else {
                1.0 - smooth(part(ms, 360.0, END - 360.0))
            };
            let key = settle(part(ms, 260.0, 300.0));
            Look {
                text,
                rise: 4.0 * (1.0 - text),
                light: (light > 0.0 && light < 1.0)
                    .then(|| -1.0 + 2.0 * cubic_bezier((0.35, 0.0, 0.35, 1.0), light)),
                glow,
                halo,
                key,
                key_size: 0.9 + 0.1 * key,
                grow: settle(part(ms, 0.0, 260.0)),
            }
        }
    }
}

/// What the composer says about the suggestion in one frame.
pub(super) struct Facts<'a> {
    pub now: Instant,
    pub chat: &'a str,
    pub suggestion: Option<&'a SharedString>,
    pub draft: &'a str,
    pub mark: Option<&'a SuggestionMark>,
    pub reduced: bool,
    /// The conversation is still moving in.
    pub wait: bool,
}

pub(super) struct Frame {
    pub text: SharedString,
    pub look: Look,
    /// The height it grows from; `None` is the empty box.
    pub from: Option<f32>,
    /// A suggestion that this one replaces, and its opacity.
    pub outgoing: Option<(SharedString, f32)>,
    /// The text is the draft by now.
    pub accepted: bool,
    pub moving: bool,
}

struct Showing {
    text: SharedString,
    mark: SuggestionMark,
    kind: Kind,
    since: Instant,
    delay: f32,
    from: Option<f32>,
    outgoing: Option<SharedString>,
}

impl Showing {
    /// Since its own start; negative while it waits.
    fn ms(&self, now: Instant) -> f32 {
        now.saturating_duration_since(self.since).as_secs_f32() * 1000.0 - self.delay
    }
}

struct Accepted {
    text: SharedString,
    look: Look,
    since: Instant,
    from: f32,
}

/// The suggestion of one composer, from frame to frame.
#[derive(Default)]
pub(super) struct Arrivals {
    chat: String,
    showing: Option<Showing>,
    accepted: Option<Accepted>,
    /// The suggestion of this chat that was shown last.
    seen: Option<SuggestionMark>,
    /// The height that was last laid out.
    pub height: Rc<Cell<f32>>,
    /// How often the light has started.
    pub light_runs: u32,
}

impl Arrivals {
    pub(super) fn step(&mut self, facts: Facts<'_>) -> Option<Frame> {
        if facts.chat != self.chat {
            self.chat = facts.chat.to_owned();
            self.showing = None;
            self.accepted = None;
            self.seen = None;
        }
        let now = facts.now;
        let Some(text) = facts.suggestion else {
            if let Some(showing) = self.showing.take()
                && !facts.reduced
                && facts.draft == showing.text.as_ref()
            {
                self.accepted = Some(Accepted {
                    look: look(showing.kind, showing.ms(now)),
                    text: showing.text,
                    since: now,
                    from: self.height.get(),
                });
            }
            let accepted = self.accepted.as_ref()?;
            let ms = now.saturating_duration_since(accepted.since).as_secs_f32() * 1000.0;
            if ms >= ACCEPT || facts.draft != accepted.text.as_ref() {
                self.accepted = None;
                return None;
            }
            let fade = 1.0 - part(ms, 0.0, 160.0);
            let key_gone = part(ms, 0.0, 120.0);
            let look = Look {
                text: accepted.look.text * fade,
                rise: 0.0,
                light: None,
                glow: accepted.look.glow * fade,
                halo: accepted.look.halo * fade,
                key: accepted.look.key * (1.0 - key_gone),
                key_size: accepted.look.key_size - 0.06 * key_gone,
                grow: settle(part(ms, 0.0, ACCEPT)),
            };
            return Some(Frame {
                text: accepted.text.clone(),
                look,
                from: Some(accepted.from),
                outgoing: None,
                accepted: true,
                moving: true,
            });
        };
        self.accepted = None;
        let same = self.showing.as_ref().is_some_and(|showing| {
            showing.text == *text
                && facts
                    .mark
                    .is_none_or(|mark| Rc::ptr_eq(mark, &showing.mark))
        });
        if !same {
            let old = self.showing.take().map(|showing| showing.text);
            let mark = facts.mark.cloned().unwrap_or_default();
            let came_back = old.is_none()
                && self
                    .seen
                    .as_ref()
                    .is_some_and(|seen| Rc::ptr_eq(seen, &mark));
            let (kind, delay) = if facts.reduced {
                (Kind::Rest, 0.0)
            } else if !mark.get() {
                self.light_runs += 1;
                let replaced = if old.is_some() { REPLACED } else { 0.0 };
                (
                    Kind::Arrive,
                    replaced.max(if facts.wait { SWITCH } else { 0.0 }),
                )
            } else if came_back {
                (Kind::Return, 0.0)
            } else {
                (Kind::Rest, 0.0)
            };
            mark.set(true);
            self.seen = Some(mark.clone());
            self.showing = Some(Showing {
                text: text.clone(),
                mark,
                kind,
                since: now,
                delay,
                from: old.is_some().then(|| self.height.get()),
                outgoing: old.filter(|_| kind == Kind::Arrive),
            });
        }
        let showing = self.showing.as_ref()?;
        let ms = showing.ms(now);
        let waited = now.saturating_duration_since(showing.since).as_secs_f32() * 1000.0;
        let outgoing = showing
            .outgoing
            .clone()
            .filter(|_| waited < REPLACED)
            .map(|old| (old, 1.0 - waited / REPLACED));
        let end = match showing.kind {
            Kind::Arrive => END,
            Kind::Return => RETURN,
            Kind::Rest => 0.0,
        };
        Some(Frame {
            text: showing.text.clone(),
            look: look(showing.kind, ms),
            from: showing.from,
            outgoing,
            accepted: false,
            moving: !facts.reduced && ms < end,
        })
    }
}

pub(super) struct Colors {
    /// The text at rest.
    pub rest: Rgba,
    pub light: Rgba,
    /// The glow of the text, of the box and of the key, at full alpha.
    pub blue: Rgba,
    /// Alpha of the bar behind each line, and of the copies at 1.5 and 3 px.
    pub band: f32,
    pub near: f32,
    pub far: f32,
    pub key_fill: Rgba,
    pub key_hover: Rgba,
    pub key_border: Rgba,
}

fn towards_white(color: Rgba, part: f32) -> Rgba {
    let mix = |channel: f32| channel + (1.0 - channel) * part;
    Rgba {
        r: mix(color.r),
        g: mix(color.g),
        b: mix(color.b),
        a: 1.0,
    }
}

pub(super) fn alpha(color: Rgba, a: f32) -> Rgba {
    Rgba { a, ..color }
}

pub(super) fn colors(palette: &Palette, dark: bool) -> Colors {
    let blue = alpha(palette.alias_state_business_primary, 1.0);
    Colors {
        rest: if dark {
            towards_white(blue, 0.25)
        } else {
            alpha(palette.alias_label_deep_diving, 1.0)
        },
        light: towards_white(blue, if dark { 1.0 } else { 0.4 }),
        blue,
        band: if dark { 0.18 } else { 0.10 },
        near: if dark { 0.035 } else { 0.02 },
        far: if dark { 0.04 } else { 0.025 },
        key_fill: alpha(blue, 0.16),
        key_hover: alpha(blue, 0.26),
        key_border: alpha(blue, 0.6),
    }
}

/// The name of the space key.
pub(super) fn space_word(language: &str) -> &'static str {
    match language.get(..2).unwrap_or(language) {
        "zh" => "空格",
        "ja" => "スペース",
        "es" => "Espacio",
        "fr" => "Espace",
        "de" => "Leertaste",
        "ru" => "Пробел",
        "pt" => "Espaço",
        _ => "Space",
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use dsh_ui_prelude::{Appearance, Platform, Theme};

    use super::*;

    fn facts<'a>(
        now: Instant,
        suggestion: Option<&'a SharedString>,
        draft: &'a str,
        mark: &'a SuggestionMark,
    ) -> Facts<'a> {
        Facts {
            now,
            chat: "a",
            suggestion,
            draft,
            mark: Some(mark),
            reduced: false,
            wait: false,
        }
    }

    #[test]
    fn the_light_passes_once_and_then_everything_is_still() {
        let (mut arrivals, start) = (Arrivals::default(), Instant::now());
        let (text, mark) = (
            SharedString::from("Run the tests"),
            SuggestionMark::default(),
        );
        let at = |ms| start + Duration::from_millis(ms);
        let first = arrivals.step(facts(at(0), Some(&text), "", &mark)).unwrap();
        assert!(first.moving && first.look.text == 0.0);
        for turn in 0..5 {
            assert!(
                arrivals
                    .step(facts(at(100 + turn * 20), None, "x", &mark))
                    .is_none()
            );
            let back = arrivals
                .step(facts(at(110 + turn * 20), Some(&text), "", &mark))
                .unwrap();
            assert!(back.look.light.is_none() && back.look.halo == 0.0);
        }
        assert_eq!(arrivals.light_runs, 1);
        let later = arrivals
            .step(facts(at(2000), Some(&text), "", &mark))
            .unwrap();
        assert!(!later.moving);
        assert_eq!(later.look, look(Kind::Rest, 0.0));
    }

    #[test]
    fn a_new_text_waits_for_the_old_one_to_leave() {
        let (mut arrivals, start) = (Arrivals::default(), Instant::now());
        let (one, two) = (SharedString::from("one"), SharedString::from("two"));
        let (first, second) = (SuggestionMark::default(), SuggestionMark::default());
        arrivals.step(facts(start, Some(&one), "", &first));
        let next = arrivals
            .step(facts(
                start + Duration::from_millis(1500),
                Some(&two),
                "",
                &second,
            ))
            .unwrap();
        assert_eq!(next.outgoing.map(|(text, _)| text), Some(one));
        assert_eq!(next.look.text, 0.0);
    }

    #[test]
    fn reduced_motion_shows_the_end_at_once() {
        let (text, mark) = (
            SharedString::from("Run the tests"),
            SuggestionMark::default(),
        );
        let now = Instant::now();
        let shown = Arrivals::default()
            .step(Facts {
                reduced: true,
                ..facts(now, Some(&text), "", &mark)
            })
            .unwrap();
        assert!(!shown.moving && shown.look == look(Kind::Rest, 0.0));
    }

    #[test]
    fn accepting_fades_and_ends() {
        let (mut arrivals, start) = (Arrivals::default(), Instant::now());
        let (text, mark) = (
            SharedString::from("Run the tests"),
            SuggestionMark::default(),
        );
        let at = |ms| start + Duration::from_millis(ms);
        arrivals.step(facts(at(0), Some(&text), "", &mark));
        arrivals.step(facts(at(2000), Some(&text), "", &mark));
        let taken = arrivals.step(facts(at(2001), None, &text, &mark)).unwrap();
        assert!(taken.accepted && taken.look.text == 1.0);
        assert!(arrivals.step(facts(at(2300), None, &text, &mark)).is_none());
    }

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let light = |color: Rgba| {
            let linear = |c: f32| {
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn the_key_shows_on_the_message_box_in_every_palette() {
        for platform in [Platform::MacOs, Platform::Linux] {
            for (appearance, dark) in [(Appearance::Light, false), (Appearance::Dark, true)] {
                let palette = Theme::palette_for(appearance, platform);
                let card = palette.specific_input_major;
                let colors = colors(&palette, dark);
                for fill in [colors.key_fill, colors.key_hover] {
                    let over = |under: f32, top: f32| under + (top - under) * fill.a;
                    let shown = Rgba {
                        r: over(card.r, fill.r),
                        g: over(card.g, fill.g),
                        b: over(card.b, fill.b),
                        a: 1.0,
                    };
                    assert!(
                        contrast(shown, card) > 1.1,
                        "{appearance:?} {platform:?}: {shown:?} on {card:?}"
                    );
                    let ratio = contrast(shown, palette.alias_label_primary);
                    assert!(ratio >= 4.5, "{appearance:?} {platform:?}: {ratio}");
                }
            }
        }
    }
}
