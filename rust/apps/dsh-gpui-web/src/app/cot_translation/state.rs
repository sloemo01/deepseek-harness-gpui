//! Port of the `ReasoningTranslation` lifecycle controller in
//! `packages/experimental/client-ui-cot-translation/src/client/translation.ts`.
//!
//! One controller owns one reasoning disclosure's cancellation, request
//! ordering, cache and stale-result exclusion. The oracle starts a promise chain
//! from `update`; the native client drives the same state machine from the
//! render path: [`Controller::begin`] hands out the next eligible source,
//! [`Controller::settle`] adopts a translation, and [`Controller::fail`] marks
//! the disclosure failed until an explicit [`Controller::retry`].

use std::collections::HashMap;

use super::fragments::{Fragment, reasoning_fragments};

/// Display-only state of one reasoning disclosure.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct View {
    /// Reasoning with every cached fragment replaced by its translation.
    pub text: String,
    /// Whether a translation request is in flight.
    pub pending: bool,
    /// Whether a request failed; the original stays visible until a retry.
    pub failed: bool,
}

/// Controller for one expanded reasoning body.
pub(super) struct Controller {
    max_text_chars: usize,
    fragments: Vec<Fragment>,
    cache: HashMap<String, String>,
    /// Source text of the request in flight; suppresses duplicate runs.
    in_flight: Option<String>,
    pending: bool,
    failed: bool,
    disposed: bool,
    /// Monotonic publication counter, so a disposed controller is provably
    /// silent in tests.
    published: u64,
}

impl Controller {
    /// Create a controller for one disclosure.
    pub(super) fn new(max_text_chars: usize) -> Self {
        Self {
            max_text_chars,
            fragments: Vec::new(),
            cache: HashMap::new(),
            in_flight: None,
            pending: false,
            failed: false,
            disposed: false,
            published: 0,
        }
    }

    /// Adopt the current source and recompute its fragments.
    pub(super) fn update(&mut self, text: &str, running: bool) {
        if self.disposed {
            return;
        }
        self.fragments = reasoning_fragments(text, running, self.max_text_chars);
        self.published += 1;
    }

    /// Current display state.
    pub(super) fn view(&self) -> View {
        let text = self
            .fragments
            .iter()
            .map(|fragment| {
                let content = if fragment.complete {
                    self.cache
                        .get(&fragment.text)
                        .map(String::as_str)
                        .unwrap_or(&fragment.text)
                } else {
                    &fragment.text
                };
                format!("{content}{}", fragment.suffix)
            })
            .collect();
        View {
            text,
            pending: self.pending,
            failed: self.failed,
        }
    }

    /// Source text a translation request should now carry, if any.
    ///
    /// Returns `None` while another request is in flight, after a failure until
    /// a retry, and when every completed fragment is cached or empty. A `None`
    /// answer also ends the pending state.
    pub(super) fn begin(&mut self) -> Option<String> {
        if self.disposed || self.failed || self.in_flight.is_some() {
            return None;
        }
        let next = self
            .fragments
            .iter()
            .find(|fragment| {
                fragment.complete
                    && !fragment.text.trim().is_empty()
                    && !self.cache.contains_key(&fragment.text)
            })
            .map(|fragment| fragment.text.clone());
        match &next {
            Some(source) => {
                self.in_flight = Some(source.clone());
                self.pending = true;
            }
            None => self.pending = false,
        }
        self.published += 1;
        next
    }

    /// Adopt one completed translation for the request in flight.
    pub(super) fn settle(&mut self, translated: String) {
        if self.disposed {
            return;
        }
        let Some(source) = self.in_flight.take() else {
            return;
        };
        self.cache.insert(source, translated);
        self.published += 1;
    }

    /// Mark the request in flight failed; only [`Controller::retry`] resumes.
    pub(super) fn fail(&mut self) {
        if self.disposed {
            return;
        }
        self.in_flight = None;
        self.pending = false;
        self.failed = true;
        self.published += 1;
    }

    /// Retry untranslated fragments after a failed request.
    pub(super) fn retry(&mut self) {
        if self.disposed {
            return;
        }
        self.failed = false;
        self.published += 1;
    }

    /// Abort this disclosure's requests and suppress all later publications.
    pub(super) fn dispose(&mut self) {
        self.disposed = true;
        self.in_flight = None;
    }

    /// Whether the controller was disposed.
    pub(super) fn is_disposed(&self) -> bool {
        self.disposed
    }

    /// Publication counter, for tests that prove a disposed controller is mute.
    pub(super) fn published(&self) -> u64 {
        self.published
    }

    /// Whether a failed request left display unchanged.
    pub(super) fn failed(&self) -> bool {
        self.failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Oracle "does not restart an in-flight paragraph on streaming updates
    /// and caches repeated completed text".
    #[test]
    fn streaming_updates_do_not_restart_the_request_in_flight() {
        let mut controller = Controller::new(4000);
        controller.update("First\n\nTail", true);
        assert_eq!(controller.begin().as_deref(), Some("First"));
        controller.update("First\n\nTail continues", true);
        // In flight: no second request, and the tail stays original.
        assert_eq!(controller.begin(), None);
        assert_eq!(controller.view().text, "First\n\nTail continues");
        controller.settle("\u{7b2c}\u{4e00}\u{6bb5}".to_owned());
        assert_eq!(
            controller.view().text,
            "\u{7b2c}\u{4e00}\u{6bb5}\n\nTail continues"
        );
        // A repeated completed paragraph reuses the cache.
        controller.update("First\n\nFirst\n\nTail continues", true);
        assert_eq!(controller.begin(), None);
        assert_eq!(
            controller.view().text,
            "\u{7b2c}\u{4e00}\u{6bb5}\n\n\u{7b2c}\u{4e00}\u{6bb5}\n\nTail continues"
        );
    }

    /// Oracle "keeps a repeated unfinished tail original until the paragraph
    /// completes".
    #[test]
    fn an_unfinished_tail_stays_original_until_it_completes() {
        let mut controller = Controller::new(4000);
        controller.update("First\n\nFirst", true);
        assert_eq!(controller.begin().as_deref(), Some("First"));
        controller.settle("\u{8bd1}:First".to_owned());
        assert_eq!(controller.view().text, "\u{8bd1}:First\n\nFirst");
        controller.update("First\n\nFirst words", true);
        assert_eq!(controller.begin(), None);
        assert_eq!(controller.view().text, "\u{8bd1}:First\n\nFirst words");
        controller.update("First\n\nFirst words", false);
        assert_eq!(controller.begin().as_deref(), Some("First words"));
        controller.settle("\u{8bd1}:First words".to_owned());
        assert_eq!(
            controller.view().text,
            "\u{8bd1}:First\n\n\u{8bd1}:First words"
        );
    }

    /// Oracle "requires an explicit retry after failure and does not publish
    /// provider messages".
    #[test]
    fn a_failure_waits_for_an_explicit_retry_and_keeps_the_original() {
        let mut controller = Controller::new(4000);
        controller.update("First", false);
        assert_eq!(controller.begin().as_deref(), Some("First"));
        controller.fail();
        assert!(controller.view().failed);
        assert_eq!(controller.view().text, "First");
        controller.update("First\n\nSecond", false);
        assert_eq!(controller.begin(), None);
        assert_eq!(controller.view().text, "First\n\nSecond");
        controller.retry();
        assert!(!controller.view().failed);
        assert_eq!(controller.begin().as_deref(), Some("First"));
        controller.settle("\u{8bd1}:First".to_owned());
        assert_eq!(controller.begin().as_deref(), Some("Second"));
        controller.settle("\u{8bd1}:Second".to_owned());
        assert_eq!(controller.begin(), None);
        assert_eq!(
            controller.view().text,
            "\u{8bd1}:First\n\n\u{8bd1}:Second"
        );
    }

    /// Oracle "aborts on disposal and ignores a late resolve".
    #[test]
    fn disposal_is_mute_and_ignores_a_late_result() {
        let mut controller = Controller::new(4000);
        controller.update("First", false);
        assert_eq!(controller.begin().as_deref(), Some("First"));
        let published = controller.published();
        controller.dispose();
        assert!(controller.is_disposed());
        controller.update("Second", false);
        controller.retry();
        controller.settle("late".to_owned());
        controller.fail();
        assert_eq!(controller.published(), published);
        assert_eq!(controller.begin(), None);
        assert_eq!(controller.view().text, "First");
    }

    /// Paragraph boundaries split the submission, and pending is true exactly
    /// while a request is outstanding.
    #[test]
    fn pending_tracks_the_request_lifecycle() {
        let mut controller = Controller::new(4000);
        controller.update("First\r\n \r\nSecond", false);
        assert!(!controller.view().pending);
        assert_eq!(controller.begin().as_deref(), Some("First"));
        assert!(controller.view().pending);
        controller.settle("eins".to_owned());
        assert!(controller.view().pending);
        assert_eq!(controller.begin().as_deref(), Some("Second"));
        controller.settle("zwei".to_owned());
        assert_eq!(controller.begin(), None);
        assert!(!controller.view().pending);
    }
}
