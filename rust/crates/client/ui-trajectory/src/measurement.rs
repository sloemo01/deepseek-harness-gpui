//! Counts from the actual ledger and chart code, enabled only for fixtures.

use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default)]
pub struct Counts {
    pub ledger_inputs: usize,
    pub ledger_built: usize,
    pub ledger_painted: usize,
    pub ledger_in_clip: usize,
    pub chart_inputs: usize,
    pub chart_span_visits: usize,
    pub chart_spans_painted: usize,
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

pub(crate) fn active() -> bool {
    COUNTS.get().is_some()
}

pub(crate) fn record(f: impl FnOnce(&mut Counts)) {
    if let Some(mut counts) = COUNTS.get() {
        f(&mut counts);
        COUNTS.set(Some(counts));
    }
}
