//! The glyphs of steps that run: each one's own artwork, moving piece by piece.
//!
//! A cycle starts and ends as the still glyph. A row that is done lets its cycle
//! end first, so a step that takes a moment is seen to run and none stops midway.
//! What never runs, such as an injected context, moves when it comes.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::Duration;

use dsh_ui_prelude::icon;
use dsh_ui_prelude::icons::{IconWeight, artwork};
use gpui::{
    App, Bounds, Hsla, Instant, IntoElement, PathBuilder, Pixels, RenderOnce, SharedString, Styled,
    Window, canvas, point, px,
};

type Point = (f32, f32);

/// How a piece is drawn: turned and scaled `about` a point, then moved `by`, all
/// in view box units; of a line only what lies between the shares `from` and `to`.
#[derive(Clone, Copy)]
struct Pose {
    by: Point,
    turn: f32,
    scale: Point,
    about: Point,
    from: f32,
    to: f32,
}

const STILL: Pose = Pose {
    by: (0.0, 0.0),
    turn: 0.0,
    scale: (1.0, 1.0),
    about: (0.0, 0.0),
    from: 0.0,
    to: 1.0,
};

/// Draws a piece, counted as [`Drawing::pieces`] has them.
type Put<'a> = &'a mut dyn FnMut(usize, Pose);
type Motion = fn(f32, Put);

fn share(t: f32, start: f32, end: f32) -> f32 {
    ((t - start) / (end - start)).clamp(0.0, 1.0)
}

/// From 0 to 1 between `start` and `end`, easing in and out.
fn span(t: f32, start: f32, end: f32) -> f32 {
    let x = share(t, start, end);
    x * x * (3.0 - 2.0 * x)
}

/// From 0 to 1 and back between `start` and `end`.
fn bump(t: f32, start: f32, end: f32) -> f32 {
    (1.0 - (TAU * share(t, start, end)).cos()) / 2.0
}

/// A line that leaves by its start and is then drawn anew.
fn redrawn(t: f32, start: f32, end: f32) -> Pose {
    let gone = start + (end - start) * 0.4;
    let (from, to) = if t < gone {
        (span(t, start, gone), 1.0)
    } else {
        (0.0, span(t, gone, end))
    };
    Pose { from, to, ..STILL }
}

/// A line along which a gap runs from its start to its end.
fn put_with_gap(put: Put, piece: usize, t: f32, start: f32, end: f32) {
    const GAP: f32 = 0.45;
    let front = (1.0 + GAP) * share(t, start, end);
    put(
        piece,
        Pose {
            to: (front - GAP).max(0.0),
            ..STILL
        },
    );
    put(
        piece,
        Pose {
            from: front,
            ..STILL
        },
    );
}

fn moved(x: f32, y: f32) -> Pose {
    Pose {
        by: (x, y),
        ..STILL
    }
}

fn sized(size: f32, about: Point) -> Pose {
    Pose {
        scale: (size, size),
        about,
        ..STILL
    }
}

fn turned(turn: f32, about: Point) -> Pose {
    Pose {
        turn,
        about,
        ..STILL
    }
}

fn put_all(put: Put, pieces: std::ops::Range<usize>, pose: Pose) {
    for piece in pieces {
        put(piece, pose);
    }
}

/// The length of a cycle in milliseconds, and the glyph's pieces at a point of it.
fn motion(glyph: &str) -> Option<(u64, Motion)> {
    const CENTER: Point = (8.0, 8.0);
    Some(match glyph {
        // Reads down the page.
        "browse-outline" => (1700, |t, put| {
            put(0, redrawn(t, 0.02, 0.62));
            put(1, redrawn(t, 0.3, 0.9));
            put(2, STILL);
        }),
        // Looks around in a figure eight.
        "search-outline" => (1700, |t, put| {
            let at = moved(1.25 * (TAU * t).sin(), 0.8 * (2.0 * TAU * t).sin());
            put_all(put, 0..2, at);
        }),
        // The pen scribbles.
        "edit-outline" => (1500, |t, put| {
            let (away, shake) = (bump(t, 0.0, 1.0), (5.0 * TAU * t).sin());
            put(0, STILL);
            put(
                1,
                Pose {
                    by: (away * (0.75 * shake - 1.6), away * (0.2 * shake + 1.9)),
                    turn: (5.0 * away * shake).to_radians(),
                    about: (7.785, 8.239),
                    ..STILL
                },
            );
        }),
        // The prompt nudges and the cursor types.
        "api-outline" => (1300, |t, put| {
            put(0, moved(1.3 * bump(t, 0.0, 0.34), 0.0));
            put(1, redrawn(t, 0.2, 0.86));
        }),
        // The strokes are written one by one.
        "code-outline" => (1900, |t, put| {
            for piece in 0..4 {
                let after = 0.15 * piece as f32;
                put(piece, redrawn(t, 0.02 + after, 0.5 + after));
            }
        }),
        // The globe spins: three meridians, one of them on the rim at the start.
        "globe-outline" => (1500, |t, put| {
            put_all(put, 0..2, STILL);
            for meridian in 0..3 {
                let across = ((meridian as f32 + t) % 3.0 - 1.5) / 1.5;
                let x = 1.0787 * across - 0.0787 * across.powi(3);
                put(
                    2,
                    Pose {
                        scale: (x / 0.35714, 1.0),
                        about: CENTER,
                        ..STILL
                    },
                );
            }
        }),
        // The agents circle each other.
        "agent-preset-outline" => (2600, |t, put| {
            put_all(put, 0..4, turned(TAU * t, (8.005, 8.79)))
        }),
        // The list is written.
        "plan-outline" => (1900, |t, put| {
            let (away, shake) = (bump(t, 0.0, 1.0), (5.0 * TAU * t).sin());
            put(0, redrawn(t, 0.02, 0.55));
            put(1, redrawn(t, 0.25, 0.75));
            put(2, STILL);
            put(3, moved(away * (0.55 * shake - 0.5), -0.5 * away));
            put(
                4,
                Pose {
                    scale: (1.0 - 0.98 * bump(t, 0.45, 0.98), 1.0),
                    about: (11.63, 14.17),
                    ..STILL
                },
            );
        }),
        // The mark tilts and its dot hops.
        "question-outline" => (1900, |t, put| {
            let tilt = 15.0 * (TAU * t).sin() * (1.0 - 0.35 * bump(t, 0.5, 1.0));
            put(0, STILL);
            put(1, turned(tilt.to_radians(), (8.0, 10.0)));
            put(
                2,
                moved(0.0, -1.1 * (bump(t, 0.05, 0.3) + bump(t, 0.55, 0.8))),
            );
        }),
        // The stars twinkle in turn.
        "sparkle" => (1800, |t, put| {
            for (star, (start, end, less, about)) in [
                (0.0, 0.6, 0.4, (5.875, 8.0)),
                (0.3, 0.75, 0.5, (12.375, 4.308)),
                (0.55, 1.0, 0.5, (12.375, 12.442)),
            ]
            .into_iter()
            .enumerate()
            {
                put(
                    star,
                    Pose {
                        turn: TAU / 4.0 * span(t, start, end),
                        ..sized(1.0 - less * bump(t, start, end), about)
                    },
                );
            }
        }),
        // One person hops, then the other.
        "users-outline" => (1500, |t, put| {
            for (person, (start, end)) in [(0.0, 0.5), (0.3, 0.85)].into_iter().enumerate() {
                let hop = -1.5 * bump(t, start, end);
                put(2 * person, moved(0.0, hop));
                put(2 * person + 1, moved(0.0, 0.45 * hop));
            }
        }),
        // Each item pops as its line is drawn.
        "checklist-outline" => (1900, |t, put| {
            for (item, (start, y)) in [(0.0, 4.5), (0.36, 11.5)].into_iter().enumerate() {
                let size = 1.0 - 0.45 * bump(t, start, start + 0.2)
                    + 0.22 * bump(t, start + 0.2, start + 0.4);
                put(2 * item, sized(size, (3.75, y)));
                put(2 * item + 1, redrawn(t, start + 0.05, start + 0.62));
            }
        }),
        // Both hands run round the middle, which the still glyph has them under.
        "clock-outline" => (2800, |t, put| {
            let up = -0.5 * (span(t, 0.0, 0.12) - span(t, 0.88, 1.0));
            put(0, STILL);
            for (piece, rounds) in [(1, 3.0), (2, 1.0), (3, 0.0)] {
                put(
                    piece,
                    Pose {
                        by: (0.0, up),
                        ..turned(rounds * TAU * t, (8.0, 8.5))
                    },
                );
            }
        }),
        // The arrow pulls back and hits the target.
        "goal-outline" => (1500, |t, put| {
            let back = if t < 0.45 {
                span(t, 0.0, 0.45)
            } else {
                1.0 - share(t, 0.45, 0.54)
            };
            let hit = bump(t, 0.52, 0.95);
            put(0, sized(1.0 + 0.05 * hit, CENTER));
            put(1, sized(1.0 + 0.2 * hit, CENTER));
            put_all(put, 2..4, moved(1.5 * back, -1.5 * back));
        }),
        // Clicks round by a quarter turn, after which it looks the same.
        "cordis-plugin-outline" => (1800, |t, put| {
            put(
                0,
                Pose {
                    turn: TAU / 4.0 * span(t, 0.1, 0.7),
                    ..sized(1.0 - 0.1 * bump(t, 0.0, 0.8), CENTER)
                },
            );
            put(1, sized(1.0 + 0.4 * bump(t, 0.35, 1.0), CENTER));
        }),
        // Work runs down both branches.
        "branch-outline" => (1600, |t, put| {
            put_with_gap(put, 0, t, 0.0, 0.6);
            put_with_gap(put, 1, t, 0.12, 0.72);
            put(2, sized(1.0 + 0.35 * bump(t, 0.45, 0.8), (12.45, 3.308)));
            put(3, sized(1.0 + 0.35 * bump(t, 0.6, 0.95), (12.45, 12.692)));
        }),
        // The star turns and the page fills in.
        "skill-outline" => (1900, |t, put| {
            put(0, redrawn(t, 0.02, 0.55));
            put(1, redrawn(t, 0.22, 0.75));
            put(2, STILL);
            put(
                3,
                Pose {
                    turn: TAU / 4.0 * span(t, 0.3, 1.0),
                    ..sized(1.0 - 0.4 * bump(t, 0.3, 1.0), (12.005, 12.451))
                },
            );
        }),
        // Keys go down one after the other, the space bar last.
        "keyboard-outline" => (1200, |t, put| {
            put(0, STILL);
            for (order, key) in [1, 3, 2, 4].into_iter().enumerate() {
                let start = 0.17 * order as f32;
                put(key, moved(0.0, 1.1 * bump(t, start, start + 0.24)));
            }
            put(5, moved(0.0, 0.9 * bump(t, 0.7, 1.0)));
        }),
        // Frames the shot and takes it.
        "screenshot-outline" => (1600, |t, put| {
            put_all(put, 0..4, sized(1.0 - 0.17 * bump(t, 0.0, 0.75), CENTER));
            put(
                4,
                sized(
                    1.0 - 0.5 * bump(t, 0.3, 0.62) + 0.15 * bump(t, 0.62, 0.95),
                    CENTER,
                ),
            );
        }),
        // Something loads along the title bar.
        "window-outline" => (1600, |t, put| {
            put_all(put, 0..2, STILL);
            put(2, moved(6.0 * bump(t, 0.0, 1.0), 0.0));
        }),
        // The pointer goes somewhere, clicks twice and comes back.
        "cursor-outline" => (1500, |t, put| {
            let away = span(t, 0.0, 0.3) - span(t, 0.72, 1.0);
            let press = bump(t, 0.32, 0.5) + bump(t, 0.52, 0.7);
            put(
                0,
                Pose {
                    by: (1.7 * away, 1.5 * away),
                    ..sized(1.0 - 0.24 * press, (3.4, 2.9))
                },
            );
        }),
        "refresh-outline" => (1300, |t, put| {
            put_all(put, 0..2, turned(TAU * span(t, 0.0, 1.0), CENTER))
        }),
        // The page looks out of its envelope.
        "deliver-doc" => (1700, |t, put| {
            let out = bump(t, 0.0, 1.0);
            put(0, moved(0.0, -out));
            put(
                1,
                Pose {
                    scale: (1.0, 1.0 + 0.16 * out),
                    about: (8.0, 9.55),
                    ..STILL
                },
            );
            put_all(put, 2..4, STILL);
            put(4, moved(0.0, -0.75 * out));
        }),
        // The signal goes, then comes back bar by bar from the bottom to the top.
        "wifi-outline" => (1900, |t, put| {
            let shown = |off: f32, on: f32| 1.0 - span(t, off, off + 0.1) + span(t, on, on + 0.13);
            for (wave, (off, on)) in [(0.0, 0.66), (0.04, 0.52), (0.08, 0.38)]
                .into_iter()
                .enumerate()
            {
                let half = shown(off, on) / 2.0;
                put(
                    wave,
                    Pose {
                        from: 0.5 - half,
                        to: 0.5 + half,
                        ..STILL
                    },
                );
            }
            let dot = 0.25 + 0.75 * shown(0.12, 0.24) + 0.35 * bump(t, 0.28, 0.46);
            put(3, sized(dot, (8.0, 12.6)));
        }),
        // The arrow drops in and what it brings is written down.
        "context-injection-outline" => (1700, |t, put| {
            let down = 2.0 * bump(t, 0.2, 0.7) - 0.9 * bump(t, 0.0, 0.3);
            put(0, moved(0.0, 0.35 * bump(t, 0.4, 0.75)));
            put_all(put, 1..3, moved(0.0, down));
            put(3, redrawn(t, 0.36, 0.96));
        }),
        // Glides on the wind.
        "paper-plane-outline" => (1900, |t, put| {
            let (along, across) = ((TAU * t).sin(), (2.0 * TAU * t).sin());
            let pose = Pose {
                by: (along + 0.3 * across, 0.5 * across - along),
                ..turned((8.0 * across).to_radians(), (7.5, 8.0))
            };
            put_all(put, 0..2, pose);
        }),
        // Someone writes in the bubble.
        "queue-outline" | "chat-lines-outline" => (1700, |t, put| {
            put(0, redrawn(t, 0.02, 0.58));
            put(1, redrawn(t, 0.32, 0.9));
            put(2, STILL);
        }),
        // The ring runs round and the triangle sets off.
        "play-outline" => (1600, |t, put| {
            put(0, redrawn(t, 0.02, 0.95));
            put(1, sized(1.0 + 0.25 * bump(t, 0.3, 0.85), (8.0, 8.0)));
        }),
        // The mark shakes.
        "warning-outline" => (1700, |t, put| {
            let shake = 15.0 * bump(t, 0.0, 0.9) * (4.0 * TAU * t).sin();
            put(0, STILL);
            put_all(put, 1..3, turned(shake.to_radians(), CENTER));
        }),
        // The lid opens and shuts.
        "trash-outline" => (1600, |t, put| {
            let open = -13.0 * bump(t, 0.0, 0.62) - 3.0 * bump(t, 0.62, 0.86);
            put_all(put, 0..2, turned(open.to_radians(), (1.6, 3.888)));
            put_all(put, 2..5, STILL);
        }),
        // Turns by a quarter, after which it looks the same.
        "stop-fill" => (1500, |t, put| {
            let turn = TAU / 4.0 * span(t, 0.1, 0.8);
            put(
                0,
                Pose {
                    turn,
                    ..sized(1.0 - 0.28 * bump(t, 0.0, 0.9), CENTER)
                },
            );
        }),
        // The dots hop one after the other.
        "ellipsis-outline" => (1300, |t, put| {
            for dot in 0..3 {
                let start = 0.18 * dot as f32;
                put(dot, moved(0.0, -2.2 * bump(t, start, start + 0.45)));
            }
        }),
        // Layers sink from the top to the bottom.
        "database-outline" => (1800, |t, put| {
            let down = span(t, 0.0, 0.85);
            put_all(put, 0..3, STILL);
            for (from, size) in [(down - 1.0, 0.911), (down, 1.0)] {
                put(
                    3,
                    Pose {
                        by: (0.0, 3.98 * from),
                        // As flat as the lid at the top, as round as the floor.
                        scale: (1.0, size + if size < 1.0 { 0.089 } else { 0.04 } * down),
                        about: (8.0, 7.814),
                        ..STILL
                    },
                );
            }
            put(4, STILL);
        }),
        // A command is typed, runs, and the prompt is ready again.
        "terminal-outline" => (1600, |t, put| {
            put(0, STILL);
            put(1, moved(0.9 * bump(t, 0.0, 0.34), 0.0));
            put(2, redrawn(t, 0.2, 0.86));
        }),
        // The robot nods and blinks; the one behind it follows.
        "agents-outline" => (1900, |t, put| {
            let nod = moved(0.0, 0.7 * bump(t, 0.0, 0.4));
            let blink = 1.0 - 0.85 * (bump(t, 0.42, 0.54) + bump(t, 0.6, 0.72));
            put_all(put, 0..2, nod);
            for (eye, x) in [(2, 5.05), (3, 7.75)] {
                put(eye, Pose { scale: (1.0, blink), about: (x, 6.05), ..nod });
            }
            put(4, STILL);
            put_all(put, 5..7, moved(0.8 * bump(t, 0.3, 0.8), 0.0));
        }),
        // The front page steps forward, then its plus and its minus are written.
        "files-diff-outline" => (1300, |t, put| {
            let apart = 0.7 * bump(t, 0.0, 0.5);
            put(0, moved(apart, -apart));
            put(1, moved(-apart, apart));
            put(2, Pose { by: (-apart, apart), ..sized(1.0 - 0.5 * bump(t, 0.3, 0.75), (6.5, 8.0)) });
            put(3, Pose { by: (-apart, apart), ..redrawn(t, 0.45, 1.0) });
        }),
        "check-circle-outline" => (1000, |t, put| {
            put(0, STILL);
            put(1, redrawn(t, 0.0, 0.86));
        }),
        "close-circle-fill" => (800, |t, put| {
            put(0, sized(1.0 - 0.13 * bump(t, 0.0, 0.85), CENTER));
        }),
        // Written once from the left, down the short side and up the long one.
        "check-outline" => (420, |t, put| {
            let to = 0.08 + 0.92 * span(t, 0.0, 0.95);
            put(0, Pose { to, ..STILL });
        }),
        "like-outline" | "like-fill" => (700, |t, put| {
            let up = 7.0 * bump(t, 0.5, 1.0) - 20.0 * bump(t, 0.0, 0.65);
            put_all(put, 0..2, turned(up.to_radians(), (3.0, 12.5)));
        }),
        "dislike-outline" | "dislike-fill" => (700, |t, put| {
            let down = 7.0 * bump(t, 0.5, 1.0) - 20.0 * bump(t, 0.0, 0.65);
            put_all(put, 0..2, turned(down.to_radians(), (13.0, 3.7)));
        }),
        _ => return None,
    })
}

/// One line of a glyph, or one filled area.
#[derive(Default)]
struct Piece {
    /// Points along each part, and whether it ends where it starts.
    parts: Vec<(Vec<Point>, bool)>,
    filled: bool,
    round: bool,
}

/// A glyph's artwork as pieces that move on their own.
struct Drawing {
    /// Left, top and width of the view box.
    view: (f32, f32, f32),
    pieces: Vec<Piece>,
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag[start..].split('"').next()
}

impl Drawing {
    /// The paths, circles and rounded rectangles of `svg`; `None` when it holds something else.
    fn read(glyph: &str, svg: &str) -> Option<Self> {
        let mut tags = svg.split('<').skip(1).filter(|tag| !tag.starts_with('/'));
        let root = tags.next()?;
        let view: Vec<f32> = attribute(root, "viewBox")?
            .split_whitespace()
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        let inherited = |tag, name| attribute(tag, name).or_else(|| attribute(root, name));
        let mut pieces = Vec::new();
        for tag in tags {
            let parts = if tag.starts_with("path ") {
                read_path(attribute(tag, "d")?)?
            } else if tag.starts_with("rect ") {
                let number = |name| attribute(tag, name)?.parse::<f32>().ok();
                let (x, y, r) = (number("x")?, number("y")?, number("rx")?);
                let (right, bottom) = (x + number("width")?, y + number("height")?);
                read_path(&format!(
                    "M{} {y}H{}A{r} {r} 0 0 1 {right} {}V{}A{r} {r} 0 0 1 {} {bottom}\
                     H{}A{r} {r} 0 0 1 {x} {}V{}A{r} {r} 0 0 1 {} {y}Z",
                    x + r, right - r, y + r, bottom - r, right - r, x + r, bottom - r, y + r, x + r
                ))?
            } else if tag.starts_with("circle ") {
                let number = |name| attribute(tag, name)?.parse::<f32>().ok();
                let (x, y, r) = (number("cx")?, number("cy")?, number("r")?);
                read_path(&format!(
                    "M{} {y}A{r} {r} 0 0 1 {} {y}A{r} {r} 0 0 1 {} {y}Z",
                    x + r,
                    x - r,
                    x + r
                ))?
            } else {
                return None;
            };
            let filled = attribute(tag, "fill").is_some_and(|fill| fill != "none");
            let round = inherited(tag, "stroke-linecap") == Some("round");
            // An area with an outline is two pieces.
            if filled && inherited(tag, "stroke").is_some_and(|stroke| stroke != "none") {
                pieces.push(Piece {
                    parts: parts.clone(),
                    filled: false,
                    round,
                });
            }
            pieces.push(Piece {
                parts,
                filled,
                round,
            });
        }
        // One line of the artwork holds both hands, and one all the keys.
        if matches!(glyph, "clock-outline" | "keyboard-outline") {
            let Piece {
                parts,
                filled,
                round,
            } = pieces.remove(1);
            let apart = parts.into_iter().flat_map(|(points, _)| {
                points
                    .windows(2)
                    .map(|line| vec![(line.to_vec(), false)])
                    .collect::<Vec<_>>()
            });
            let apart: Vec<_> = apart
                .map(|parts| Piece {
                    parts,
                    filled,
                    round,
                })
                .collect();
            pieces.splice(1..1, apart);
        }
        // The hands end square; what joins them is as wide as they are.
        if glyph == "clock-outline" {
            pieces.push(Piece {
                parts: read_path("M8.5 8.5A.5 .5 0 0 1 7.5 8.5A.5 .5 0 0 1 8.5 8.5Z")?,
                filled: true,
                round: false,
            });
        }
        Some(Self {
            view: (*view.first()?, *view.get(1)?, *view.get(2)?),
            pieces,
        })
    }

    /// The still glyph's artwork, read once.
    fn of(glyph: &'static str) -> Option<Rc<Self>> {
        thread_local! {
            static READ: RefCell<HashMap<&'static str, Option<Rc<Drawing>>>> = RefCell::default();
        }
        READ.with_borrow_mut(|read| {
            read.entry(glyph)
                .or_insert_with(|| {
                    let art = artwork(glyph)?.svg(IconWeight::Regular);
                    Self::read(glyph, art).map(Rc::new)
                })
                .clone()
        })
    }
}

/// Points along the parts of a path with absolute `M`, `L`, `H`, `V`, `C`, `A`
/// (of a circle) and `Z`.
fn read_path(path: &str) -> Option<Vec<(Vec<Point>, bool)>> {
    /// Straight pieces a curve is drawn with.
    const STEPS: usize = 12;
    let mut parts: Vec<(Vec<Point>, bool)> = Vec::new();
    let mut rest = path.trim_start();
    while let Some(command) = rest.chars().next() {
        let end = rest[1..]
            .find(|c: char| c.is_ascii_alphabetic())
            .map_or(rest.len(), |at| at + 1);
        let numbers = read_numbers(&rest[1..end])?;
        rest = &rest[end..];
        if command == 'Z' {
            parts.last_mut()?.1 = true;
            continue;
        }
        let size = match command {
            'M' | 'L' => 2,
            'H' | 'V' => 1,
            'C' => 6,
            'A' => 7,
            _ => return None,
        };
        if numbers.is_empty() || !numbers.len().is_multiple_of(size) {
            return None;
        }
        for (ix, n) in numbers.chunks(size).enumerate() {
            if command == 'M' && ix == 0 {
                parts.push((vec![(n[0], n[1])], false));
                continue;
            }
            let points = &mut parts.last_mut()?.0;
            let from = *points.last()?;
            match command {
                'H' => points.push((n[0], from.1)),
                'V' => points.push((from.0, n[0])),
                'C' => points.extend((1..=STEPS).map(|step| {
                    let t = step as f32 / STEPS as f32;
                    let s = 1.0 - t;
                    let at = |a: f32, b: f32, c: f32, d: f32| {
                        s * s * s * a + 3.0 * s * s * t * b + 3.0 * s * t * t * c + t * t * t * d
                    };
                    (at(from.0, n[0], n[2], n[4]), at(from.1, n[1], n[3], n[5]))
                })),
                'A' => {
                    let (to, large, clockwise) = ((n[5], n[6]), n[3] != 0.0, n[4] != 0.0);
                    if n[0] != n[1] {
                        return None;
                    }
                    let (dx, dy) = ((to.0 - from.0) / 2.0, (to.1 - from.1) / 2.0);
                    let half = dx.hypot(dy);
                    let radius = n[0].max(half);
                    let side = if large == clockwise { -1.0 } else { 1.0 };
                    let far = side * (radius * radius - half * half).max(0.0).sqrt() / half;
                    let center = (from.0 + dx - dy * far, from.1 + dy + dx * far);
                    let angle = |p: Point| (p.1 - center.1).atan2(p.0 - center.0);
                    let start = angle(from);
                    let sweep = if clockwise {
                        (angle(to) - start).rem_euclid(TAU)
                    } else {
                        -(start - angle(to)).rem_euclid(TAU)
                    };
                    points.extend((1..STEPS).map(|step| {
                        let (sin, cos) = (start + sweep * step as f32 / STEPS as f32).sin_cos();
                        (center.0 + radius * cos, center.1 + radius * sin)
                    }));
                    points.push(to);
                }
                _ => points.push((n[0], n[1])),
            }
        }
    }
    Some(parts)
}

fn read_numbers(text: &str) -> Option<Vec<f32>> {
    let mut numbers = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
        let ends = c == ' ' || c == ',' || c == '-';
        if ends && let Some(from) = start.take() {
            numbers.push(text[from..at].parse().ok()?);
        }
        if (!ends || c == '-') && start.is_none() {
            start = Some(at);
        }
    }
    Some(numbers)
}

impl Pose {
    fn place(&self, (x, y): Point) -> Point {
        let (sin, cos) = self.turn.sin_cos();
        let (x, y) = (
            (x - self.about.0) * self.scale.0,
            (y - self.about.1) * self.scale.1,
        );
        (
            x * cos - y * sin + self.about.0 + self.by.0,
            x * sin + y * cos + self.about.1 + self.by.1,
        )
    }
}

/// The stretch of a line between two shares of its length; `None` where it is
/// too short to look like a line.
fn stretch(points: &[Point], from: f32, to: f32) -> Option<Vec<Point>> {
    const SHORTEST: f32 = 0.07;
    if to - from < SHORTEST {
        return None;
    }
    let length = |a: Point, b: Point| (b.0 - a.0).hypot(b.1 - a.1);
    let whole: f32 = points.windows(2).map(|line| length(line[0], line[1])).sum();
    let (from, to) = (from * whole, to * whole);
    let (mut out, mut done) = (Vec::new(), 0.0);
    for line in points.windows(2) {
        let (a, b, size) = (line[0], line[1], length(line[0], line[1]));
        let at = |share: f32| (a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share);
        if size > 0.0 && done + size > from && done < to {
            if out.is_empty() {
                out.push(at(((from - done) / size).max(0.0)));
            }
            out.push(at(((to - done) / size).min(1.0)));
        }
        done += size;
    }
    Some(out)
}

/// The lines and areas of `drawing` at a point of its cycle, with whether each
/// is filled, has round ends and is closed.
fn lines(
    drawing: &Drawing,
    motion: Motion,
    at: f32,
    line: &mut dyn FnMut(&Piece, Vec<Point>, bool),
) {
    motion(at, &mut |piece, pose| {
        let Some(piece) = drawing.pieces.get(piece) else {
            return;
        };
        let whole = pose.from <= 0.0 && pose.to >= 1.0;
        for (points, closed) in &piece.parts {
            let points = if whole {
                Some(points.clone())
            } else {
                stretch(points, pose.from, pose.to)
            };
            if let Some(points) = points {
                line(
                    piece,
                    points.into_iter().map(|point| pose.place(point)).collect(),
                    *closed && whole,
                );
            }
        }
    });
}

/// The width of an icon's lines in its view box of 16 units.
fn line_width(weight: IconWeight) -> f32 {
    match weight {
        IconWeight::Regular => 1.0,
        IconWeight::Medium => 1.3,
    }
}

fn paint(
    drawing: &Drawing,
    motion: Motion,
    at: f32,
    line: f32,
    bounds: Bounds<Pixels>,
    color: Hsla,
    window: &mut Window,
) {
    let (left, top, width) = drawing.view;
    let scale = f32::from(bounds.size.width) / width;
    let place =
        |(x, y): Point| bounds.origin + point(px((x - left) * scale), px((y - top) * scale));
    let width = px(scale * line);
    let (mut area, mut line, mut brush) = (
        PathBuilder::fill(),
        PathBuilder::stroke(width),
        PathBuilder::round_stroke(width),
    );
    lines(drawing, motion, at, &mut |piece, points, closed| {
        let builder = match piece {
            Piece { filled: true, .. } => &mut area,
            Piece { round: true, .. } => &mut brush,
            _ => &mut line,
        };
        let mut points = points.into_iter().map(place);
        let Some(first) = points.next() else { return };
        builder.move_to(first);
        points.for_each(|point| builder.line_to(point));
        if closed {
            builder.close();
        }
    });
    for path in [area.build(), line.build(), brush.build()]
        .into_iter()
        .flatten()
    {
        window.paint_path(path, color);
    }
}

/// A row's glyph from when its step starts until the cycle in which it ends.
#[derive(Clone)]
struct Play {
    start: Instant,
    /// When the glyph was painted last; a row out of sight is done at once.
    seen: Rc<Cell<Instant>>,
    end: Option<Instant>,
}

impl Play {
    /// How far the glyph is in its cycle. Over, it stays whole until the still
    /// glyph takes its place.
    fn at(&self, now: Instant, cycle: Duration) -> f32 {
        if self.end.is_some_and(|end| now >= end) {
            return 1.0;
        }
        (now.saturating_duration_since(self.start).as_secs_f32() / cycle.as_secs_f32()).fract()
    }
}

thread_local! {
    static PLAYS: RefCell<HashMap<(String, &'static str), Play>> = RefCell::default();
    static PRESSES: RefCell<HashMap<String, Instant>> = RefCell::default();
}

/// When a glyph moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Moves {
    No,
    /// Until it no longer does.
    Running,
    /// This many cycles from then on.
    Since(Instant, u32),
}

impl From<bool> for Moves {
    fn from(running: bool) -> Self {
        if running { Self::Running } else { Self::No }
    }
}

impl Moves {
    /// For a row that never runs; `came` as [`super::stream::Rows::came`] has it.
    pub(super) fn on_arrival(came: Option<Instant>) -> Self {
        came.map_or(Self::No, |came| Self::Since(came, 2))
    }

    /// For the button `key`, after [`press`].
    pub(super) fn on_press(key: &str) -> Self {
        PRESSES
            .with_borrow(|presses| presses.get(key).copied())
            .map_or(Self::No, |at| Self::Since(at, 1))
    }
}

/// The last change to a live value, excluding its first report.
#[derive(Clone, Copy, Default)]
pub(super) struct ChangeMark(Option<Instant>);

impl ChangeMark {
    pub(super) fn compare<T: Eq>(&mut self, before: Option<T>, after: Option<T>, now: Instant) -> bool {
        match (before, after) {
            (Some(before), Some(after)) if before != after => {
                self.0 = Some(now);
                true
            }
            (Some(_), Some(_)) => false,
            _ => {
                self.0 = None;
                false
            }
        }
    }

    pub(super) fn moves(self) -> Moves {
        self.0.map_or(Moves::No, |at| Moves::Since(at, 1))
    }

    pub(super) fn with_press(self, key: &str) -> Moves {
        let press = Moves::on_press(key);
        match (self.0, press) {
            (Some(change), Moves::Since(at, _)) => Moves::Since(change.max(at), 1),
            (Some(_), _) => self.moves(),
            (None, _) => press,
        }
    }
}

/// The button `key` is pressed.
pub(super) fn press(key: &str) {
    // One press lasts for at most one cycle, even if its button disappears.
    const MAX_PRESS: Duration = Duration::from_secs(3);
    let now = Instant::now();
    PRESSES.with_borrow_mut(|presses| {
        presses.retain(|_, at| now.saturating_duration_since(*at) < MAX_PRESS);
        presses.insert(key.to_owned(), now);
    });
}

pub(super) fn forget_press(key: &str) {
    PRESSES.with_borrow_mut(|presses| presses.remove(key));
}

/// Forget the rows of the conversation being left.
pub(super) fn reset() {
    PLAYS.with_borrow_mut(HashMap::clear);
    PRESSES.with_borrow_mut(HashMap::clear);
}

/// How long the rest of the cycle takes that is `elapsed` into its play.
fn left(cycle: Duration, elapsed: Duration) -> Duration {
    let into = Duration::from_secs_f64(elapsed.as_secs_f64() % cycle.as_secs_f64());
    cycle - into
}

/// The play that the row `key` shows now, and for how long when it is to end.
fn play(
    key: &str,
    glyph: &'static str,
    cycle: Duration,
    moves: Moves,
) -> Option<(Play, Option<Duration>)> {
    /// A glyph on screen is painted more often than this.
    const OUT_OF_SIGHT: Duration = Duration::from_millis(250);
    let now = gpui::frame_now();
    if let Moves::Since(start, cycles) = moves {
        let end = start + cycle * cycles;
        let play = Play {
            start,
            seen: Rc::new(Cell::new(now)),
            end: Some(end),
        };
        return (now < end).then(|| (play, Some(end.saturating_duration_since(now))));
    }
    PLAYS.with_borrow_mut(|plays| {
        let id = (key.to_owned(), glyph);
        if moves == Moves::Running {
            let play = plays.entry(id).or_insert_with(|| Play {
                start: now,
                seen: Rc::new(Cell::new(now)),
                end: None,
            });
            play.end = None;
            return Some((play.clone(), None));
        }
        let play = plays.get_mut(&id)?;
        let hidden = now.saturating_duration_since(play.seen.get()) > OUT_OF_SIGHT;
        let end = *play
            .end
            .get_or_insert_with(|| now + left(cycle, now.saturating_duration_since(play.start)));
        if hidden || now >= end {
            plays.remove(&id);
            return None;
        }
        Some((play.clone(), Some(end.saturating_duration_since(now))))
    })
}

/// See [`live_mark`].
#[derive(IntoElement)]
pub(super) struct LiveMark {
    key: String,
    glyph: &'static str,
    moves: Moves,
    weight: IconWeight,
    size: f32,
    color: Hsla,
}

/// The glyph of the row `key`, which moves as `moves` says. It is the still one for a glyph without a motion, one that a theme put in place, and
/// where motion is reduced.
pub(super) fn live_mark(
    key: &str,
    glyph: &'static str,
    moves: impl Into<Moves>,
    size: f32,
    color: Hsla,
) -> LiveMark {
    LiveMark {
        key: key.to_owned(),
        glyph,
        moves: moves.into(),
        weight: IconWeight::Regular,
        size,
        color,
    }
}

impl LiveMark {
    pub(super) fn medium(mut self) -> Self {
        self.weight = IconWeight::Medium;
        self
    }
}

impl RenderOnce for LiveMark {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            key,
            glyph,
            moves,
            weight,
            size,
            color,
        } = self;
        let still = || icon(glyph).weight(weight).size(size).color(color).into_any_element();
        let Some((cycle, motion)) = motion(glyph) else {
            return still();
        };
        let cycle = Duration::from_millis(cycle);
        if super::motion::reduced() {
            return still();
        }
        let Some((play, rest)) = play(&key, glyph, cycle, moves) else {
            return still();
        };
        if !super::think_mark::is_ours(glyph, cx.asset_source().as_ref()) {
            return still();
        }
        let Some(drawing) = Drawing::of(glyph) else {
            return still();
        };
        if let Some(rest) = rest {
            // Draws the still glyph once the cycle is over.
            let view = window.current_view();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(rest).await;
                let _ = cx.update(|cx| cx.notify(view));
            })
            .detach();
        }
        let frames = 60.0 * cycle.as_secs_f32();
        gpui::live(
            SharedString::from(format!("{key}:{glyph}:live")),
            cycle,
            move |_| {
                let now = gpui::frame_now();
                play.seen.set(now);
                let at = play.at(now, cycle);
                let drawing = drawing.clone();
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| paint(&drawing, motion, at, line_width(weight), bounds, color, window),
                )
                .size(px(size))
                .flex_none()
            },
        )
        .changing_at(move |at| at + 1.0 / frames)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLYPHS: [&str; 44] = [
        "terminal-outline",
        "agents-outline",
        "files-diff-outline",
        "check-circle-outline",
        "close-circle-fill",
        "browse-outline",
        "search-outline",
        "edit-outline",
        "api-outline",
        "code-outline",
        "globe-outline",
        "agent-preset-outline",
        "plan-outline",
        "question-outline",
        "sparkle",
        "users-outline",
        "checklist-outline",
        "clock-outline",
        "goal-outline",
        "cordis-plugin-outline",
        "branch-outline",
        "skill-outline",
        "keyboard-outline",
        "screenshot-outline",
        "window-outline",
        "cursor-outline",
        "refresh-outline",
        "deliver-doc",
        "wifi-outline",
        "context-injection-outline",
        "paper-plane-outline",
        "queue-outline",
        "chat-lines-outline",
        "play-outline",
        "warning-outline",
        "trash-outline",
        "stop-fill",
        "ellipsis-outline",
        "database-outline",
        "check-outline",
        "like-outline",
        "like-fill",
        "dislike-outline",
        "dislike-fill",
    ];

    fn drawn(glyph: &'static str, at: f32) -> Vec<Point> {
        let mut all = Vec::new();
        let drawing = Drawing::of(glyph).unwrap_or_else(|| panic!("{glyph} is read"));
        lines(
            &drawing,
            motion(glyph).expect(glyph).1,
            at,
            &mut |_, points, _| all.extend(points),
        );
        all
    }

    #[test]
    fn a_written_tick_stays_whole_until_the_still_one_takes_its_place() {
        let start = Instant::now();
        let (cycle, _) = motion("check-outline").unwrap();
        let cycle = Duration::from_millis(cycle);
        let play = Play { start, seen: Rc::new(Cell::new(start)), end: Some(start + cycle) };
        let length = |after: u64| -> f32 {
            let points = drawn("check-outline", play.at(start + Duration::from_millis(after), cycle));
            points.windows(2).map(|pair| (pair[0].0 - pair[1].0).hypot(pair[0].1 - pair[1].1)).sum()
        };
        let whole = length(cycle.as_millis() as u64 - 4);
        for late in [0, 8, 16, 40] {
            let shown = length(cycle.as_millis() as u64 + late);
            assert!(shown >= whole * 0.98, "{late} ms after its end only {shown} of {whole} is left");
        }
    }

    #[test]
    fn a_cycle_starts_and_ends_as_the_still_glyph() {
        for glyph in GLYPHS {
            let art: Vec<Point> = Drawing::of(glyph)
                .unwrap()
                .pieces
                .iter()
                .flat_map(|piece| piece.parts.iter().flat_map(|(points, _)| points.clone()))
                .collect();
            for at in [0.0, 1.0] {
                // A tick is written from nothing, once.
                if glyph == "check-outline" && at == 0.0 {
                    continue;
                }
                let drawn = drawn(glyph, at);
                let near = |a: &Point, all: &[Point]| {
                    all.iter().any(|b| (a.0 - b.0).hypot(a.1 - b.1) < 0.1)
                };
                assert!(
                    art.iter().all(|point| near(point, &drawn)),
                    "{glyph} lacks something at {at}"
                );
                // The globe's third meridian lies on its rim then, and the layer
                // that sinks next on the lid of the database.
                if !matches!(glyph, "globe-outline" | "database-outline") {
                    assert!(
                        drawn.iter().all(|point| near(point, &art)),
                        "{glyph} has more at {at}"
                    );
                }
            }
        }
    }

    #[test]
    fn it_moves_all_the_time_and_stays_in_its_seat() {
        for glyph in GLYPHS {
            let (left, top, width) = Drawing::of(glyph).unwrap().view;
            for step in 0..100 {
                let points = drawn(glyph, step as f32 / 100.0);
                assert!(!points.is_empty(), "{glyph} is gone at {step}");
                for (x, y) in points {
                    let seat = -1.3..=width + 1.3;
                    assert!(
                        seat.contains(&(x - left)) && seat.contains(&(y - top)),
                        "{glyph} leaves at {step}: {x} {y}"
                    );
                }
            }
            assert_ne!(
                drawn(glyph, 0.2),
                drawn(glyph, 0.45),
                "{glyph} stands still"
            );
        }
    }

    #[test]
    fn every_step_that_can_run_has_a_motion() {
        use super::super::activity::StepKind::*;
        for kind in [
            Read, ReadImage, Write, Search, Edit, Commands, Code, WebSearch, WebFetch, Subagents,
            Plan, Questions, Computer, Tools,
        ] {
            assert!(motion(kind.glyph()).is_some(), "{}", kind.glyph());
        }
    }

    #[test]
    fn every_session_island_part_has_a_motion() {
        use super::super::session_island::part_icon;
        for id in ["subagents", "background-jobs", "computer-use-apps", "other"] {
            let glyph = part_icon(id);
            assert!(motion(glyph).is_some(), "{id}: {glyph}");
            assert!(Drawing::of(glyph).is_some(), "{id}: {glyph} artwork");
        }
    }

    #[test]
    fn a_path_is_read_as_svg_reads_it() {
        assert_eq!(read_numbers("1-2.5,.5 3"), Some(vec![1.0, -2.5, 0.5, 3.0]));
        assert!(
            read_path("m1 2").is_none(),
            "relative commands are not known"
        );
        // A quarter of a circle around (0, 0), the short way.
        let parts = read_path("M2 0A2 2 0 0 1 0 2").unwrap();
        assert!(
            parts[0]
                .0
                .iter()
                .all(|(x, y)| (x.hypot(*y) - 2.0).abs() < 1e-3 && *x > -1e-3 && *y > -1e-3)
        );
        let line = stretch(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)], 0.25, 0.75).unwrap();
        assert_eq!(line, [(2.0, 0.0), (4.0, 0.0), (4.0, 2.0)]);
    }

    #[test]
    fn a_row_that_is_done_ends_its_cycle_first() {
        let cycle = Duration::from_millis(200);
        assert!(
            play("row", "sparkle", cycle, Moves::No).is_none(),
            "it never ran"
        );
        assert!(
            play("row", "sparkle", cycle, Moves::Running)
                .unwrap()
                .1
                .is_none()
        );
        let (shown, rest) = play("row", "sparkle", cycle, Moves::No).unwrap();
        assert!(rest.unwrap() <= cycle);
        shown.seen.set(Instant::now());
        std::thread::sleep(cycle);
        assert!(play("row", "sparkle", cycle, Moves::No).is_none());
        assert_eq!(
            left(cycle, Duration::from_millis(450)),
            Duration::from_millis(150)
        );
    }

    #[test]
    fn what_comes_or_is_pressed_moves_for_some_cycles_only() {
        let cycle = Duration::from_millis(100);
        let shown = |moves| play("came", "sparkle", cycle, moves).is_some();
        let now = Instant::now();
        assert!(shown(Moves::on_arrival(Some(now))));
        assert!(!shown(Moves::on_arrival(None)), "a chat that is opened");
        std::thread::sleep(cycle * 2);
        assert!(!shown(Moves::on_arrival(Some(now))));
        assert!(!shown(Moves::on_press("like")));
        press("like");
        assert!(shown(Moves::on_press("like")) && !shown(Moves::on_press("other")));
        reset();
        assert!(!shown(Moves::on_press("like")));
    }

    #[test]
    fn only_changed_counts_start_a_cycle() {
        let mut mark = ChangeMark::default();
        let now = Instant::now();
        let old = (4, 1);
        let next = (4, 2);
        assert!(!mark.compare(None, Some(old), now));
        assert_eq!(mark.moves(), Moves::No);
        assert!(!mark.compare(Some(old), Some(old), now));
        assert!(mark.compare(Some(old), Some(next), now));
        assert_eq!(mark.moves(), Moves::Since(now, 1));
        assert!(!mark.compare(Some(next), Some(next), now + Duration::from_secs(1)));
        assert_eq!(mark.moves(), Moves::Since(now, 1), "the equal update does not restart the cycle");
        assert!(!mark.compare(Some(next), None, now));
        assert_eq!(mark.moves(), Moves::No);
        assert!(!mark.compare(None, Some(old), now));
        assert_eq!(mark.moves(), Moves::No);
    }

    #[test]
    fn a_tick_is_written_from_the_left_to_the_right() {
        let ends: Vec<Point> = (0..=20)
            .map(|step| drawn("check-outline", step as f32 / 20.0))
            .map(|points| {
                assert_eq!(points[0], (2.25, 8.5), "it starts at its left end");
                *points.last().unwrap()
            })
            .collect();
        assert!(
            ends.windows(2).all(|pair| pair[1].0 >= pair[0].0),
            "{ends:?}"
        );
        assert!(ends[0].0 < 4.0 && ends[20] == (13.75, 4.0), "{ends:?}");
    }

    #[test]
    fn a_signal_comes_back_from_the_bottom_to_the_top() {
        let top = |at| {
            let points = drawn("wifi-outline", at);
            points.iter().map(|(_, y)| *y).fold(f32::MAX, f32::min)
        };
        let tops = [0.23, 0.45, 0.6, 0.75].map(top);
        assert!(
            tops.windows(2).all(|pair| pair[1] < pair[0] - 1.0),
            "{tops:?}"
        );
    }
}
