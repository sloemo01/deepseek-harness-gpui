//! When the agent may read a window with a picture of it: after three failed
//! actions in a row there, and while its last full read listed few controls.

use std::collections::{HashMap, HashSet};

/// Failed actions in a row that make a picture available.
pub const PICTURE_AFTER: u32 = 3;
/// Windows remembered at once; older counts are forgotten.
const KEPT: usize = 256;

#[derive(Default)]
pub struct Failures {
    counts: HashMap<(String, i64, i64), u32>,
    sparse: HashSet<(String, i64, i64)>,
}

impl Failures {
    /// Note whether a full read of a window listed few controls.
    pub fn read(&mut self, session: &str, pid: i64, window: i64, sparse: bool) {
        let key = (session.to_owned(), pid, window);
        if !sparse {
            self.sparse.remove(&key);
            return;
        }
        if self.sparse.len() >= KEPT {
            self.sparse.clear();
        }
        self.sparse.insert(key);
    }

    /// Note an action's outcome in a window. Returns the failures in a row.
    pub fn record(&mut self, session: &str, pid: i64, window: i64, failed: bool) -> u32 {
        let key = (session.to_owned(), pid, window);
        if !failed {
            self.counts.remove(&key);
            return 0;
        }
        if self.counts.len() >= KEPT && !self.counts.contains_key(&key) {
            self.counts.clear();
        }
        let count = self.counts.entry(key).or_default();
        *count = count.saturating_add(1);
        *count
    }

    /// Failed actions in a row in a window.
    pub fn count(&self, session: &str, pid: i64, window: i64) -> u32 {
        self.counts
            .get(&(session.to_owned(), pid, window))
            .copied()
            .unwrap_or(0)
    }

    /// Whether a picture of the window is available now. After failures,
    /// taking it starts a new count, so the next needs three more failures.
    pub fn take_picture(&mut self, session: &str, pid: i64, window: i64) -> bool {
        let key = (session.to_owned(), pid, window);
        if self.sparse.contains(&key) {
            return true;
        }
        if self
            .counts
            .get(&key)
            .is_some_and(|count| *count >= PICTURE_AFTER)
        {
            self.counts.remove(&key);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_comes_after_three_failures_in_a_row_in_one_window() {
        let mut failures = Failures::default();
        assert_eq!(failures.record("a", 7, 1, true), 1);
        assert_eq!(failures.record("a", 7, 1, true), 2);
        assert_eq!(failures.count("a", 7, 1), 2);
        assert_eq!(failures.count("a", 7, 2), 0);
        assert!(
            !failures.take_picture("a", 7, 1),
            "two failures are not enough"
        );
        // Another window and another chat keep their own counts.
        assert_eq!(failures.record("a", 7, 2, true), 1);
        assert_eq!(failures.record("b", 7, 1, true), 1);
        assert_eq!(failures.record("a", 7, 1, true), 3);
        assert!(failures.take_picture("a", 7, 1));
        assert!(
            !failures.take_picture("a", 7, 1),
            "one picture per three failures"
        );
        // A success starts over.
        for _ in 0..2 {
            failures.record("a", 7, 1, true);
        }
        assert_eq!(failures.record("a", 7, 1, false), 0);
        assert_eq!(failures.record("a", 7, 1, true), 1);
    }

    #[test]
    fn a_window_with_few_controls_has_a_picture_until_a_read_lists_more() {
        let mut failures = Failures::default();
        failures.read("a", 7, 1, true);
        assert!(failures.take_picture("a", 7, 1));
        assert!(failures.take_picture("a", 7, 1), "not used up");
        assert!(!failures.take_picture("a", 7, 2));
        failures.read("a", 7, 1, false);
        assert!(!failures.take_picture("a", 7, 1));
    }
}
