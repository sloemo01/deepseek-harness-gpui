//! Motion of sidebar rows when the listed rows or their order change.
//!
//! Rows that stay glide from where they were drawn, new rows fade in, and
//! removed rows fade out in place. Offsets are measured in the scrolled content.

use std::collections::HashMap;
use std::time::Duration;

use dsh_client_ui_core::layout::metrics::motion::cubic_bezier;
use gpui::{Context, Instant, IntoElement, Window, div, prelude::*, px};

use super::{NavigationId, NavigationList, NavigationMode, NavigationRow, ROW_GAP, row_element};
use crate::metrics::{focus::RING_WIDTH, sidebar};

const FADE: Duration = Duration::from_millis(100);
const GLIDE: Duration = Duration::from_millis(200);

#[derive(Clone, Copy)]
struct Start {
    /// Distance above the row's place, negative when it started below.
    above: f32,
    opacity: f32,
    entering: bool,
}

pub(super) struct Glide {
    started: Instant,
    starts: HashMap<NavigationId, Start>,
    exits: Vec<(NavigationRow, f32, f32)>,
}

fn progress(started: Instant, duration: Duration) -> f32 {
    let elapsed = gpui::frame_now().saturating_duration_since(started).as_secs_f32() / duration.as_secs_f32();
    cubic_bezier((0.0, 0.0, 0.58, 1.0), elapsed.min(1.0))
}

/// Top of every row, as `Render` lays them out.
fn tops(rows: &[NavigationRow]) -> Vec<f32> {
    let mut y = 0.0;
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            if index > 0 && matches!(row, NavigationRow::WorkspaceGroup { depth: 0, .. }) {
                y += 2.0;
            }
            let top = y;
            y += match row {
                NavigationRow::Overflow { .. } => crate::touch::pick(28.0 - 2.0, crate::touch::ROW),
                _ => NavigationMode::Tree.row_height(),
            } + crate::touch::gap(ROW_GAP);
            top
        })
        .collect()
}

impl Glide {
    /// Motion from `previous`, drawn as `running` left it, to `rows`. `None`
    /// when both list the same rows in the same order.
    pub(super) fn between(
        previous: &[NavigationRow],
        rows: &[NavigationRow],
        running: Option<&Glide>,
    ) -> Option<Self> {
        if previous.len() == rows.len()
            && previous
                .iter()
                .zip(rows)
                .all(|(old, new)| old.id() == new.id())
        {
            return None;
        }
        let mut before: HashMap<_, _> = previous
            .iter()
            .zip(tops(previous))
            .map(|(row, top)| {
                let id = row.id();
                let (above, opacity) = running.map_or((0.0, 1.0), |glide| glide.frame(&id));
                (id, (top - above, opacity))
            })
            .collect();
        let starts = rows
            .iter()
            .zip(tops(rows))
            .map(|(row, top)| {
                let id = row.id();
                let start = match before.remove(&id) {
                    Some((drawn, opacity)) => Start {
                        above: top - drawn,
                        opacity,
                        entering: false,
                    },
                    None => Start {
                        above: 0.0,
                        opacity: 0.0,
                        entering: true,
                    },
                };
                (id, start)
            })
            .collect();
        let exits = previous
            .iter()
            .filter_map(|row| {
                let (top, opacity) = before.remove(&row.id())?;
                Some((row.clone(), top, opacity))
            })
            .collect();
        Some(Self {
            started: gpui::frame_now(),
            starts,
            exits,
        })
    }

    pub(super) fn finished(&self) -> bool {
        gpui::frame_now().saturating_duration_since(self.started) >= GLIDE
    }

    /// Distance above its place and opacity of a listed row.
    pub(super) fn frame(&self, id: &NavigationId) -> (f32, f32) {
        let Some(start) = self.starts.get(id) else {
            return (0.0, 1.0);
        };
        let done = progress(self.started, if start.entering { FADE } else { GLIDE });
        (
            start.above * (1.0 - done),
            start.opacity + (1.0 - start.opacity) * done,
        )
    }
}

impl NavigationList {
    /// Publish the next rows without motion, as after a change of view or when
    /// hidden rows are revealed.
    pub fn settle_next(&mut self) {
        self.settle = true;
    }

    /// The fading rows that left the list, drawn over it.
    pub(super) fn exiting_rows(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let glide = self.glide.as_ref()?;
        window.request_frame_here();
        let left = 1.0 - progress(glide.started, FADE);
        let scrolled = self.scroll.offset().y;
        let rows: Vec<_> = glide
            .exits
            .iter()
            .filter(|_| left > 0.0)
            .map(|(row, top, opacity)| {
                div()
                    .absolute()
                    .top(px(*top) + scrolled)
                    .left(px(sidebar::PAINT_INSET))
                    .right(px(sidebar::PAINT_INSET))
                    .opacity(opacity * left)
                    .child(
                        row_element(row, self.mode, None, None, None, true, cx)
                            .border(px(RING_WIDTH))
                            .border_color(gpui::transparent_black()),
                    )
            })
            .collect();
        Some(div().absolute().inset_0().overflow_hidden().children(rows))
    }
}

#[cfg(test)]
mod tests {
    use super::super::SessionRow;
    use super::*;

    fn session(id: &'static str) -> NavigationRow {
        NavigationRow::Session {
            id: id.into(),
            title: id.into(),
            depth: 1,
            row: SessionRow::default(),
        }
    }

    #[test]
    fn unchanged_rows_do_not_move() {
        let rows = [session("a"), session("b")];
        assert!(Glide::between(&rows, &rows, None).is_none());
    }

    #[test]
    fn rows_start_where_they_were_drawn() {
        let before = [session("a"), session("b"), session("c")];
        let after = [session("b"), session("new"), session("a")];
        let glide = Glide::between(&before, &after, None).unwrap();
        let start = |id: &'static str| glide.starts[&NavigationId::Session(id.into())];
        assert_eq!(start("a").above, 68.0);
        assert_eq!(start("b").above, -34.0);
        assert!(start("new").entering);
        assert_eq!(glide.exits.len(), 1);
        assert_eq!(glide.exits[0].1, 68.0);
    }
}
