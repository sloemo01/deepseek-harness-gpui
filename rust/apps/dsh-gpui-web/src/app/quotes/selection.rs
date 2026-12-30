//! Quote action admission and placement over the transcript selection.
//!
//! The oracle's selection trigger reads a DOM range inside one
//! `[data-text-interaction-source]` element and positions a floating surface
//! over its first visible rect. Native transcripts expose the same facts
//! through [`TextSelection::selected_rows`]: the owning row, the covered text
//! and the window bounds of the covered characters.

use dsh_session_message_quotes::units::u042b::{
    InteractionTrigger, SessionWritability, admit_interaction,
};
use gpui::{Bounds, Pixels, px};

use super::markdown::Selected;

pub(super) use dsh_session_message_quotes::units::u042b::{
    ACTION_FONT_SIZE, ACTION_LINE_HEIGHT, ACTION_PADDING_X, ACTION_PADDING_Y, ACTION_RADIUS,
};

/// Distance between the selection and the action.
const GAP: f32 = 8.0;

/// One selectable row's share of the selection.
pub(super) struct Row {
    pub(super) row: usize,
    pub(super) share: Selected,
    /// Whether the row is a reply of the agent.
    pub(super) reply: bool,
}

/// Where the action goes when both sides of its anchor have room.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum Side {
    Above,
    Below,
}

/// An admitted selection: the row that owns it and its clamped text.
#[derive(Clone)]
pub(crate) struct Target {
    /// Session whose transcript owns the selection.
    pub(super) session: String,
    /// Owning transcript row.
    pub(super) row: usize,
    /// `readText()` — the clamped selection text, trimmed.
    pub(super) text: String,
    /// What separates the shares, in `text` and in the quote made of them.
    pub(super) separator: &'static str,
    /// The rows the text comes from, with their shares.
    pub(super) shares: Vec<(usize, Selected)>,
    /// Window bounds of the caret at the end the selection was dragged to.
    pub(super) bounds: Bounds<Pixels>,
    /// Whether that end is the first one.
    pub(super) backward: bool,
}

/// Admit the action for one selection.
///
/// The oracle requires a noncollapsed selection and clamps one that ends after
/// its source when only whitespace lies beyond it (`endInSource`). Native rows
/// are the sources. A selection over several of them is admitted where it stays
/// in `one_turn`: it takes the replies and leaves out the steps between them,
/// or takes all of it where it covers no reply.
pub(super) fn admit(
    rows: &[Row],
    one_turn: bool,
    session: &str,
    writability: SessionWritability,
) -> Option<Target> {
    let written: Vec<&Row> = rows.iter().filter(|row| !row.share.text.trim().is_empty()).collect();
    let first = written.first()?.row;
    if written.len() > 1 && !one_turn {
        return None;
    }
    let replies = written.iter().any(|row| row.reply);
    let separator = if replies { "\n\n" } else { "\n" };
    let shares: Vec<_> = written
        .into_iter()
        .filter(|row| row.reply || !replies)
        .map(|row| (row.row, row.share.clone()))
        .collect();
    let text = shares.iter().map(|(_, share)| share.text.trim()).collect::<Vec<_>>().join(separator);
    if !admit_interaction(InteractionTrigger::Selection, true, true, writability) {
        return None;
    }
    Some(Target {
        session: session.to_owned(),
        row: first,
        shares,
        separator,
        backward: false,
        text,
        bounds: Bounds::default(),
    })
}

/// Place the action at `anchor`, centered on it and kept inside the transcript:
/// on the side that `side` prefers while there is room.
pub(super) fn place(
    anchor: Bounds<Pixels>,
    layer: Bounds<Pixels>,
    size: (f32, f32),
    side: Side,
) -> Option<(f32, f32)> {
    let (width, height) = size;
    let left_edge = f32::from(layer.left());
    let top_edge = f32::from(layer.top());
    let right_edge = f32::from(layer.right());
    let bottom_edge = f32::from(layer.bottom());
    if right_edge <= left_edge || bottom_edge <= top_edge {
        return None;
    }
    let center = (f32::from(anchor.left()) + f32::from(anchor.right())) / 2.0;
    let left = (center - width / 2.0)
        .max(left_edge)
        .min(right_edge - width)
        .max(left_edge);
    let above = f32::from(anchor.top()) - GAP - height;
    let below = f32::from(anchor.bottom()) + GAP;
    let over = above >= top_edge && (side == Side::Above || below + height > bottom_edge);
    let top = if over { above } else { below };
    let top = top
        .max(top_edge)
        .min(bottom_edge - height)
        .max(top_edge);
    Some((left - left_edge, top - top_edge))
}

#[cfg(test)]
mod tests {
    use gpui::{point, size};

    use super::*;

    fn bounds(left: f32, top: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(left), px(top)),
            size: size(px(width), px(height)),
        }
    }

    fn writable() -> SessionWritability {
        SessionWritability {
            removed: false,
            subagent_continuable: None,
        }
    }

    fn rows(rows: &[(usize, &str)]) -> Vec<Row> {
        let share = |text: &str| Selected { text: text.to_owned(), ..Selected::default() };
        rows.iter().map(|(row, text)| Row { row: *row, share: share(text), reply: false }).collect()
    }

    fn admit_rows(rows: &[Row], session: &str, writability: SessionWritability) -> Option<Target> {
        admit(rows, true, session, writability)
    }

    #[test]
    fn admission_clamps_a_selection_that_ends_after_its_message() {
        let admitted = admit_rows(&rows(&[(2, "quoted\n\ntext"), (3, "  \n")]), "s", writable())
            .expect("admitted");
        assert_eq!(admitted.row, 2);
        assert_eq!(admitted.text, "quoted\n\ntext");
        assert_eq!(admitted.session, "s");
    }

    #[test]
    fn admission_refuses_a_selection_across_turns() {
        assert!(admit(&rows(&[(2, "one"), (3, "two")]), false, "s", writable()).is_none());
    }

    #[test]
    fn a_selection_over_steps_alone_takes_their_text() {
        let admitted = admit_rows(&rows(&[(2, "read the file\n"), (3, "  "), (4, "it has two lines")]), "s", writable())
            .expect("admitted");
        assert_eq!(admitted.text, "read the file\nit has two lines");
        assert_eq!(admitted.shares.iter().map(|(row, _)| *row).collect::<Vec<_>>(), [2, 4]);
    }

    #[test]
    fn a_selection_over_the_replies_of_a_turn_leaves_out_its_steps() {
        let mut rows = rows(&[(2, "first reply"), (3, "Ran a command"), (4, "second reply"), (5, " ")]);
        rows[0].reply = true;
        rows[2].reply = true;
        let admitted = admit(&rows, true, "s", writable()).expect("admitted");
        assert_eq!(admitted.text, "first reply\n\nsecond reply");
        assert_eq!(admitted.shares.iter().map(|(row, _)| *row).collect::<Vec<_>>(), [2, 4]);
        assert!(admit(&rows, false, "s", writable()).is_none(), "replies of two turns");
        let admitted = admit(&rows[1..], true, "s", writable()).expect("begins in a step");
        assert_eq!(admitted.text, "second reply");
    }

    #[test]
    fn admission_requires_non_blank_text_and_a_writable_session() {
        assert!(admit_rows(&rows(&[(0, " \n ")]), "s", writable()).is_none());
        assert!(admit_rows(&rows(&[]), "s", writable()).is_none());
        assert!(
            admit_rows(
                &rows(&[(0, "x")]),
                "s",
                SessionWritability {
                    removed: true,
                    subagent_continuable: None,
                }
            )
            .is_none()
        );
        assert!(
            admit_rows(
                &rows(&[(0, "x")]),
                "s",
                SessionWritability {
                    removed: false,
                    subagent_continuable: Some(false),
                }
            )
            .is_none()
        );
    }

    #[test]
    fn placement_centers_on_the_end_the_selection_was_dragged_to() {
        let layer = bounds(100.0, 50.0, 800.0, 600.0);
        let anchor = bounds(300.0, 300.0, 200.0, 20.0);
        let (left, top) = place(anchor, layer, (100.0, 30.0), Side::Above).expect("placed");
        // Center of the anchor is 400; a 100-wide action starts at 350.
        assert_eq!(left, 250.0);
        assert_eq!(top, 300.0 - 8.0 - 30.0 - 50.0);
        let (_, top) = place(anchor, layer, (100.0, 30.0), Side::Below).expect("placed");
        assert_eq!(top, 320.0 + 8.0 - 50.0);
        // Without room below, it goes above after all.
        let anchor = bounds(300.0, 610.0, 200.0, 20.0);
        let (_, top) = place(anchor, layer, (100.0, 30.0), Side::Below).expect("placed");
        assert_eq!(top, 610.0 - 8.0 - 30.0 - 50.0);
    }

    #[test]
    fn placement_flips_below_when_above_does_not_fit() {
        let layer = bounds(0.0, 0.0, 400.0, 600.0);
        let anchor = bounds(10.0, 4.0, 100.0, 20.0);
        let (left, top) = place(anchor, layer, (80.0, 30.0), Side::Above).expect("placed");
        assert_eq!(left, 20.0);
        assert_eq!(top, 32.0);
    }

    #[test]
    fn placement_keeps_the_action_inside_the_transcript() {
        let layer = bounds(0.0, 0.0, 400.0, 600.0);
        let anchor = bounds(390.0, 300.0, 10.0, 20.0);
        let (left, _) = place(anchor, layer, (100.0, 30.0), Side::Above).expect("placed");
        assert_eq!(left, 300.0);
        // A selection taller than the room below it keeps the action inside.
        let anchor = bounds(0.0, 10.0, 10.0, 560.0);
        let (_, top) = place(anchor, layer, (100.0, 30.0), Side::Above).expect("placed");
        assert_eq!(top, 570.0);
    }

    #[test]
    fn placement_needs_a_laid_out_transcript() {
        assert!(place(bounds(0.0, 0.0, 10.0, 10.0), Bounds::default(), (10.0, 10.0), Side::Above).is_none());
    }
}
