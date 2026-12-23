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
use gpui::{Bounds, Pixels, TextSelection, px};

pub(super) use dsh_session_message_quotes::units::u042b::{
    ACTION_FONT_SIZE, ACTION_LINE_HEIGHT, ACTION_PADDING_X, ACTION_PADDING_Y, ACTION_RADIUS,
};

/// Distance between the selection and the action.
const GAP: f32 = 8.0;

/// One selectable row's share of the selection.
pub(super) struct Row {
    pub(super) row: usize,
    pub(super) text: String,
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
    /// Window bounds of the covered characters.
    pub(super) bounds: Bounds<Pixels>,
}

/// Admit the action for one selection.
///
/// The oracle requires a noncollapsed selection inside one source and clamps a
/// selection that ends after its source when only whitespace lies beyond it
/// (`endInSource`). Native rows are the sources: a selection that reaches into
/// a later row is admitted only while everything after the first row's share
/// is whitespace.
pub(super) fn admit(
    selected: &[gpui::SelectedRow],
    session: &str,
    removed: bool,
    subagent_continuable: Option<bool>,
) -> Option<Target> {
    let rows: Vec<Row> = selected
        .iter()
        .map(|row| Row {
            row: row.row,
            text: row.text.clone(),
        })
        .collect();
    let writability = SessionWritability {
        removed,
        subagent_continuable,
    };
    let admitted = admit_rows(&rows, session, writability)?;
    Some(Target {
        bounds: selected.first()?.bounds,
        ..admitted
    })
}

/// Admission over plain rows, so the rule is testable without a painted
/// transcript.
pub(super) fn admit_rows(
    rows: &[Row],
    session: &str,
    writability: SessionWritability,
) -> Option<Target> {
    let first = rows.first()?;
    let text = first.text.trim();
    if text.is_empty() {
        return None;
    }
    // A paragraph selection that ends after its message leaves only whitespace
    // in the rows beyond it; anything else crossed into another message.
    if rows[1..].iter().any(|row| !row.text.trim().is_empty()) {
        return None;
    }
    if !admit_interaction(InteractionTrigger::Selection, true, true, writability) {
        return None;
    }
    Some(Target {
        session: session.to_owned(),
        row: first.row,
        text: text.to_owned(),
        bounds: Bounds::default(),
    })
}

/// The owning row and clamped text of the selection, for the dismissal key.
pub(super) fn selected(selection: &TextSelection) -> Option<(usize, String)> {
    let rows = selection.selected_rows();
    let first = rows.first()?;
    let text = first.text.trim();
    (!text.is_empty()).then(|| (first.row, text.to_owned()))
}

/// Place the action over the selection: centered above the first covered
/// line, below it when there is no room, and kept inside the transcript.
pub(super) fn place(
    anchor: Bounds<Pixels>,
    layer: Bounds<Pixels>,
    size: (f32, f32),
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
    let top = if above >= top_edge { above } else { below };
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
        rows.iter()
            .map(|(row, text)| Row {
                row: *row,
                text: (*text).to_owned(),
            })
            .collect()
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
    fn admission_refuses_a_selection_across_messages() {
        assert!(admit_rows(&rows(&[(2, "one"), (3, "two")]), "s", writable()).is_none());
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
    fn placement_sits_above_the_selection_and_centers_on_it() {
        let layer = bounds(100.0, 50.0, 800.0, 600.0);
        let anchor = bounds(300.0, 300.0, 200.0, 20.0);
        let (left, top) = place(anchor, layer, (100.0, 30.0)).expect("placed");
        // Center of the selection is 400; a 100-wide action starts at 350.
        assert_eq!(left, 250.0);
        assert_eq!(top, 300.0 - 8.0 - 30.0 - 50.0);
    }

    #[test]
    fn placement_flips_below_when_above_does_not_fit() {
        let layer = bounds(0.0, 0.0, 400.0, 600.0);
        let anchor = bounds(10.0, 4.0, 100.0, 20.0);
        let (left, top) = place(anchor, layer, (80.0, 30.0)).expect("placed");
        assert_eq!(left, 20.0);
        assert_eq!(top, 32.0);
    }

    #[test]
    fn placement_keeps_the_action_inside_the_transcript() {
        let layer = bounds(0.0, 0.0, 400.0, 600.0);
        let anchor = bounds(390.0, 300.0, 10.0, 20.0);
        let (left, _) = place(anchor, layer, (100.0, 30.0)).expect("placed");
        assert_eq!(left, 300.0);
        // A selection taller than the room below it keeps the action inside.
        let anchor = bounds(0.0, 10.0, 10.0, 560.0);
        let (_, top) = place(anchor, layer, (100.0, 30.0)).expect("placed");
        assert_eq!(top, 570.0);
    }

    #[test]
    fn placement_needs_a_laid_out_transcript() {
        assert!(place(bounds(0.0, 0.0, 10.0, 10.0), Bounds::default(), (10.0, 10.0)).is_none());
    }
}
