//! Before DSH takes the front or the real pointer, it waits until the person
//! has stopped typing, and gives up after a few seconds.

use super::*;

pub const USER_BUSY: &str = "user_busy";

/// Time without a key press before a window may come forward, and the longest
/// wait for it.
const KEYS_QUIET: Duration = Duration::from_millis(1000);
const KEYS_WAIT: Duration = Duration::from_millis(4000);
/// The same for the mouse, before the real pointer moves.
const MOUSE_QUIET: Duration = Duration::from_millis(500);
const MOUSE_WAIT: Duration = Duration::from_millis(1000);
const POLL: Duration = Duration::from_millis(50);

#[derive(Debug, PartialEq)]
enum Busy {
    Keys,
    Mouse,
}

/// What the person is busy with, from the helper's `user_activity` answer.
/// `mouse` says the real pointer is about to move. Mouse input older than the
/// person's answer to DSH's question, `answered` ago, is that answer.
fn busy(activity: &Value, mouse: bool, answered: Option<Duration>) -> Option<Busy> {
    let age = |key: &str| activity[key].as_u64().map(Duration::from_millis);
    if age("key_ms").is_some_and(|age| age < KEYS_QUIET) {
        return Some(Busy::Keys);
    }
    let recent = |key: &str| {
        age(key)
            .is_some_and(|age| age < MOUSE_QUIET && answered.is_none_or(|answered| age < answered))
    };
    (mouse && (activity["button_held"] == true || recent("mouse_ms") || recent("pointer_ms")))
        .then_some(Busy::Mouse)
}

impl ComputerUse {
    /// Return once the person is quiet. It holds no lock, and ends with the
    /// call when the person presses Stop.
    ///
    /// # Errors
    /// The person was still busy after the longest wait.
    pub(super) async fn wait_for_quiet(
        &self,
        mouse: bool,
        answered: Option<Instant>,
    ) -> Result<(), HarnessError> {
        let started = Instant::now();
        let mut mouse_since = None;
        loop {
            let request = self.helper.request(json!({ "method": "user_activity" }));
            // A helper that cannot tell does not stand in the way.
            let Ok(Ok(activity)) = tokio::time::timeout(KEYS_WAIT, request).await else {
                return Ok(());
            };
            let over = match busy(&activity, mouse, answered.map(|at| at.elapsed())) {
                None => return Ok(()),
                Some(Busy::Keys) => started.elapsed() >= KEYS_WAIT,
                Some(Busy::Mouse) => {
                    mouse_since.get_or_insert_with(Instant::now).elapsed() >= MOUSE_WAIT
                        || started.elapsed() >= KEYS_WAIT
                }
            };
            if over {
                return Err(HarnessError::harness(
                    "Nothing was sent: the person is using the keyboard or mouse. Continue with background input if you can, or retry this action in a moment.",
                    USER_BUSY,
                ));
            }
            tokio::time::sleep(POLL).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_always_count_and_the_click_on_the_question_does_not() {
        let at = |key_ms: u64, mouse_ms: u64| json!({ "key_ms": key_ms, "mouse_ms": mouse_ms });
        let ms = Duration::from_millis;
        assert_eq!(busy(&at(999, 9000), false, None), Some(Busy::Keys));
        assert_eq!(busy(&at(1000, 9000), true, None), None);
        assert_eq!(busy(&at(9000, 100), true, None), Some(Busy::Mouse));
        assert_eq!(
            busy(&at(9000, 100), false, None),
            None,
            "only a window comes forward"
        );
        // Clicked 100 ms ago, answered 40 ms ago: that click is the answer.
        assert_eq!(busy(&at(9000, 100), true, Some(ms(40))), None);
        assert_eq!(busy(&at(9000, 100), true, Some(ms(300))), Some(Busy::Mouse));
        assert_eq!(busy(&at(100, 100), true, Some(ms(40))), Some(Busy::Keys));
        assert_eq!(
            busy(&json!({ "button_held": true }), true, None),
            Some(Busy::Mouse)
        );
        assert_eq!(busy(&json!({ "key_ms": null }), true, None), None);
    }
}
