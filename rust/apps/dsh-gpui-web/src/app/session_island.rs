//! The session panel toggle and its Session island (oracle rc.3
//! `SessionPanelToggle.tsx`, `island.ts`, `glow.ts`).
//!
//! While the panel is hidden and an activity has ongoing work, the toggle's
//! three-line glyph gives way to one part per such activity: its icon, its
//! title when it is the only one, and its count, with a divider between
//! parts. While any work runs, a hairline rings the toggle and a bead with a
//! fading tail laps its border; reduced motion keeps the hairline only.
//!
//! Parts follow rc.3's order: Subagents, Background jobs, then Computer use.
//! rc.3 counts every application a Session holds while it acts; the native
//! driver reports one target per Session, so Computer use counts that one
//! application while the Session's turn runs.

use std::sync::OnceLock;

use dsh_client_ui_jobs::units::u158a::model::is_live;
use dsh_client_ui_session_panel::units::u126b::activities::IslandPart;
use dsh_client_ui_subagent::units::u156a::{FormatStatus, activity::running_count};
use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::locale::Localize;
use gpui::prelude::*;
use gpui::{App, Bounds, Div, FontWeight, Hsla, Instant, Pixels, Point, Stateful, canvas, div, fill, point, px, size};

use super::Hero;
use dsh_ui_prelude::icons::icon;

/// Lap speed of the glow's head along the border (`GLOW_SPEED_PX_PER_SECOND`).
const GLOW_SPEED: f32 = 48.0;
/// Shortest and longest lap (`GLOW_MIN_DURATION_MS`, `GLOW_MAX_DURATION_MS`).
const GLOW_LAP: (f32, f32) = (3.6, 6.75);
/// Share of the perimeter the tail fades across.
const GLOW_TAIL: f32 = 0.3;
/// The bead group's opacity (`.track { opacity: 0.4 }`).
const GLOW_OPACITY: f32 = 0.4;
/// Toggle corner radius and height.
const RADIUS: f32 = 8.0;
const HEIGHT: f32 = 28.0;

impl Hero {
    /// The open Session's island parts in section order: Subagents (order
    /// 200), Background jobs (300), then Computer use (400).
    pub(super) fn session_island(&self, cx: &App) -> Vec<IslandPart> {
        let Some(session) = self.turn.session.as_deref() else {
            return Vec::new();
        };
        let mut parts = vec![IslandPart {
            id: "subagents".into(),
            title: cx.t("subagent", "section.title").to_string(),
            count: Some(running_count(&self.subagents.catalogs, session, |id| {
                self.subagents.summary_of(id).and_then(|row| row.format_status)
                    == Some(FormatStatus::MigrationRequired)
            })),
        }];
        let jobs = self.jobs.as_ref().filter(|jobs| jobs.session() == session).map_or(0, |jobs| {
            jobs.snapshot().borrow().rows.get(session).map_or(0, |rows| rows.iter().filter(|job| is_live(job)).count())
        });
        parts.push(IslandPart {
            id: "background-jobs".into(),
            title: cx.t("job", "list.aria").to_string(),
            count: Some(jobs),
        });
        // rc.3 `computer-use-apps` (order 400): `running` applications.
        // A browser page hears of it from the Mac.
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        let acting = self.turn_running() && crate::platform::live::target(session).is_some();
        #[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
        let acting = false;
        parts.push(IslandPart {
            id: "computer-use-apps".into(),
            title: super::cua_authorize::locales::get(
                cx.global::<dsh_ui_prelude::locale::Catalog>().locale(),
                super::cua_authorize::locales::keys::COMPUTER_USE,
            )
            .to_owned(),
            count: Some(usize::from(acting)),
        });
        parts
    }
}

/// The glyph each part shows (`conversation.session.panel.activity.icon`).
fn part_icon(id: &str) -> &'static str {
    match id {
        "subagents" => "agents-outline",
        "background-jobs" => "terminal-outline",
        // `computer-use-apps` (rc.3 `CuaActivityIcon`), and any other part.
        _ => "cursor-outline",
    }
}

/// The toggle button: the glyph, or while the panel is hidden and work is
/// ongoing, the island's parts. `narrow` is a window under 768px, where a
/// lone part drops its title.
pub(super) fn session_panel_toggle(parts: &[IslandPart], open: bool, narrow: bool, cx: &App) -> Stateful<Div> {
    let p = cx.theme().palette;
    let ongoing: Vec<&IslandPart> = parts.iter().filter(|part| part.ongoing()).collect();
    let summarized = !open && !ongoing.is_empty();
    let alone = ongoing.len() == 1 && !narrow;
    let (hover, active) = (p.alias_interactive_bg_hover, p.alias_interactive_bg_active);
    div()
        .id("session-panel")
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .h(px(HEIGHT))
        .min_w(px(HEIGHT))
        .rounded(px(RADIUS))
        .cursor_pointer()
        .text_color(if open { p.alias_label_primary } else { p.alias_label_secondary })
        // rc.3: the open toggle rests on the hover fill and presses on hover.
        .when(open, |button| button.bg(hover))
        .hover(move |style| style.bg(if open { active } else { hover }))
        .when(!summarized, |button| {
            button.child(div().flex().items_center().px(px(6.0)).child(icon("flat-list-outline").size(16.0)))
        })
        .when(summarized, |button| {
            button.children(ongoing.iter().enumerate().map(|(index, part)| {
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .h_full()
                    .px(px(8.0))
                    .text_size(px(13.0))
                    .when(index > 0, |part| {
                        part.child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px((HEIGHT - 11.0) / 2.0))
                                .w(px(0.5))
                                .h(px(11.0))
                                .bg(p.alias_border_l3),
                        )
                    })
                    .child(icon(part_icon(&part.id)).size(16.0))
                    .when(alone, |row| row.child(div().pl(px(5.0)).whitespace_nowrap().child(part.title.clone())))
                    .when_some(part.count.filter(|count| *count > 0), |row, count| {
                        row.child(
                            div()
                                .ml(px(5.0))
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .child(count.to_string()),
                        )
                    })
            }))
        })
        .when(!ongoing.is_empty(), |button| {
            button.child(glow(p.alias_label_secondary.into(), p.alias_border_l3.into()))
        })
}

/// The ring while work runs: a hairline, and unless motion is reduced, a
/// bead lapping the border with a tail that fades across 30% of it.
fn glow(ink: Hsla, hairline: Hsla) -> impl IntoElement {
    let reduced = super::motion::reduced();
    div().absolute().inset_0().rounded(px(RADIUS)).border(px(0.5)).border_color(hairline).when(!reduced, |ring| {
        ring.child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    paint_beads(bounds, ink, window);
                    window.request_animation_frame();
                },
            )
            .absolute()
            .inset_0(),
        )
    })
}

fn paint_beads(bounds: Bounds<Pixels>, ink: Hsla, window: &mut gpui::Window) {
    static START: OnceLock<Instant> = OnceLock::new();
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let track = RoundedTrack::new(width - 1.0, height - 1.0, RADIUS - 0.5);
    let lap = (track.perimeter / GLOW_SPEED).clamp(GLOW_LAP.0, GLOW_LAP.1);
    let elapsed = START.get_or_init(Instant::now).elapsed().as_secs_f32();
    let head = (elapsed % lap) / lap * track.perimeter;
    let tail = track.perimeter * GLOW_TAIL;
    let mut behind = 0.0;
    while behind <= tail {
        let fade = (1.0 - behind / tail).powf(1.5);
        let at = track.point_at((head - behind).rem_euclid(track.perimeter));
        let origin = bounds.origin + point(px(at.x + 0.5 - 0.75), px(at.y + 0.5 - 0.75));
        window.paint_quad(fill(
            Bounds::new(origin, size(px(1.5), px(1.5))),
            Hsla { a: ink.a * GLOW_OPACITY * fade, ..ink },
        ));
        behind += 0.75;
    }
}

/// The centre line of a 1px ring inside a rounded rectangle, walked
/// clockwise from the top edge's left end.
struct RoundedTrack {
    width: f32,
    height: f32,
    radius: f32,
    perimeter: f32,
}

impl RoundedTrack {
    fn new(width: f32, height: f32, radius: f32) -> Self {
        let radius = radius.min(width / 2.0).min(height / 2.0).max(0.0);
        let straight = 2.0 * (width - 2.0 * radius) + 2.0 * (height - 2.0 * radius);
        Self { width, height, radius, perimeter: straight + std::f32::consts::TAU * radius }
    }

    fn point_at(&self, mut s: f32) -> Point<f32> {
        let (w, h, r) = (self.width, self.height, self.radius);
        let quarter = std::f32::consts::FRAC_PI_2 * r;
        let arc = |cx: f32, cy: f32, from: f32, s: f32| {
            let angle = from + if r > 0.0 { s / r } else { 0.0 };
            Point { x: cx + r * angle.cos(), y: cy + r * angle.sin() }
        };
        use std::f32::consts::PI;
        let segments: [(f32, &dyn Fn(f32) -> Point<f32>); 8] = [
            (w - 2.0 * r, &|s| Point { x: r + s, y: 0.0 }),
            (quarter, &|s| arc(w - r, r, -PI / 2.0, s)),
            (h - 2.0 * r, &|s| Point { x: w, y: r + s }),
            (quarter, &|s| arc(w - r, h - r, 0.0, s)),
            (w - 2.0 * r, &|s| Point { x: w - r - s, y: h }),
            (quarter, &|s| arc(r, h - r, PI / 2.0, s)),
            (h - 2.0 * r, &|s| Point { x: 0.0, y: h - r - s }),
            (quarter, &|s| arc(r, r, PI, s)),
        ];
        for (length, at) in segments {
            if s <= length {
                return at(s);
            }
            s -= length;
        }
        Point { x: r, y: 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_track_closes_on_itself_and_stays_on_the_ring() {
        let track = RoundedTrack::new(79.0, 27.0, 7.5);
        let start = track.point_at(0.0);
        let end = track.point_at(track.perimeter - 0.001);
        assert!((start.x - end.x).abs() < 0.01 && (start.y - end.y).abs() < 0.01);
        for step in 0..400 {
            let at = track.point_at(track.perimeter * step as f32 / 400.0);
            assert!((-0.01..=79.01).contains(&at.x) && (-0.01..=27.01).contains(&at.y), "{at:?}");
        }
        // A compact square laps no faster than the shortest lap allows.
        let square = RoundedTrack::new(27.0, 27.0, 7.5);
        assert_eq!((square.perimeter / GLOW_SPEED).clamp(GLOW_LAP.0, GLOW_LAP.1), GLOW_LAP.0);
    }
}
