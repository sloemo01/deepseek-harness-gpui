//! Task tree and report schedule counts for keyless window fixtures.

use std::cell::Cell;
use std::collections::HashMap;

use dsh_ui_prelude::gpui::{IntoElement, Styled, canvas};

use crate::units::u053b::records::Task;
use crate::units::u053b::tasks::{Measure, measure_all};

#[derive(Clone, Copy, Debug, Default)]
pub struct Counts {
    pub task_inputs: usize,
    pub progress_passes: usize,
    pub progress_inputs: usize,
    pub tasks_built: usize,
    pub tasks_painted: usize,
    pub tasks_in_clip: usize,
    pub report_inputs: usize,
    pub reports_built: usize,
    pub reports_painted: usize,
    pub reports_in_clip: usize,
}

thread_local! {
    static COUNTS: Cell<Option<Counts>> = const { Cell::new(None) };
}

pub fn start() {
    COUNTS.set(Some(Counts::default()));
}

pub fn take() -> Counts {
    COUNTS.take().unwrap_or_default()
}

pub(super) fn active() -> bool {
    COUNTS.get().is_some()
}

pub(super) fn count(f: impl FnOnce(&mut Counts)) {
    if let Some(mut counts) = COUNTS.get() {
        f(&mut counts);
        COUNTS.set(Some(counts));
    }
}

pub(super) fn measure_task_progress(
    tasks: &[Task],
    segmented: bool,
) -> HashMap<Option<String>, Measure> {
    count(|counts| {
        counts.progress_passes += 1;
        counts.progress_inputs += tasks.len();
    });
    measure_all(tasks, segmented)
}

pub(super) fn paint_probe(report: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let in_clip = usize::from(bounds.intersects(&window.content_mask().bounds));
            count(|counts| {
                if report {
                    counts.reports_painted += 1;
                    counts.reports_in_clip += in_clip;
                } else {
                    counts.tasks_painted += 1;
                    counts.tasks_in_clip += in_clip;
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
