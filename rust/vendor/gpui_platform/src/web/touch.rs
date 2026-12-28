//! What fingers on the canvas mean, and whether the software keyboard
//! follows. No DOM here, so that native tests cover it. Positions are CSS
//! pixels, times milliseconds.

use crate::UnderFinger;

/// Travel within which a finger still rests.
const SLOP: f32 = 8.0;
/// The same on something that goes with the finger.
const GRIP_SLOP: f32 = 2.0;
/// A finger resting this long holds: a menu on lifting, a drag on moving.
const HOLD_MS: f64 = 450.0;
/// A finger resting this long shows what it is on, long enough to tell a tap
/// from the start of a scroll.
const PRESS_MS: f64 = 60.0;
/// Speed kept after each millisecond of momentum, as on iOS.
const DECAY: f32 = 0.998;
/// Momentum ends below this many pixels a millisecond.
const MIN_SPEED: f32 = 0.02;
const MAX_SPEED: f32 = 5.0;
/// Finger travel within this time of lifting gives the speed of the flick.
const FLICK_MS: f64 = 100.0;
/// A second finger this soon after the first turns a scroll into a pinch.
const JOIN_MS: f64 = 150.0;
/// Fingers closer than this count as this far apart.
const MIN_SPREAD: f32 = 24.0;

pub(crate) type At = (f32, f32);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Action {
    Press(At),
    Unpress,
    Tap(At),
    Hold(At),
    /// A finger rested on text long enough to select it. It drags from then on.
    Select(At),
    /// `at` is where the finger went down; what was there scrolls.
    Scroll { at: At, delta: At, phase: Phase },
    DragStart { from: At, to: At },
    Drag(At),
    DragEnd(At),
    /// Two fingers with their middle at `at`, now `factor` times as far apart.
    Pinch { at: At, factor: f32, phase: Phase },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Phase {
    Started,
    Moved,
    Ended,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Down {
        id: i32,
        from: At,
        since: f64,
        pressed: bool,
        /// The finger only stopped a momentum scroll.
        stopped: bool,
        under: UnderFinger,
    },
    Scrolling {
        id: i32,
        from: At,
        since: f64,
        last: At,
        sideways: bool,
        trail: Vec<(f64, f32)>,
    },
    Dragging {
        id: i32,
    },
    Pinching([(i32, At); 2]),
    /// The finger left over from a pinch: nothing happens until it lifts.
    Spoiled {
        id: i32,
    },
    Gliding {
        from: At,
        sideways: bool,
        speed: f32,
        since: f64,
    },
}

/// What a scroll by a finger moved.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum Moved {
    Nothing,
    /// The content at this left, top, width and height.
    Within([f32; 4]),
    #[default]
    Unknown,
}

#[derive(Default)]
pub(crate) struct Touch {
    state: State,
    moved: Moved,
}

fn along(sideways: bool, amount: f32) -> At {
    if sideways { (amount, 0.0) } else { (0.0, amount) }
}

/// The middle between two fingers and their distance.
fn pair([(_, a), (_, b)]: [(i32, At); 2]) -> (At, f32) {
    (((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), (a.0 - b.0).hypot(a.1 - b.1).max(MIN_SPREAD))
}

impl Touch {
    /// Whether a finger is on the canvas.
    pub(crate) fn is_down(&self) -> bool {
        !matches!(self.state, State::Idle | State::Gliding { .. })
    }

    /// Whether [`Self::frame`] has something left to do.
    pub(crate) fn wants_frames(&self) -> bool {
        matches!(
            self.state,
            State::Gliding { .. }
                | State::Down { pressed: false, stopped: false, .. }
                | State::Down { under: UnderFinger::Text, stopped: false, .. }
        )
    }

    pub(crate) fn down(&mut self, id: i32, at: At, now: f64) -> Vec<Action> {
        let mut actions = Vec::new();
        let stopped = match self.state {
            State::Idle => false,
            State::Gliding { from, .. } => {
                actions.push(Action::Scroll { at: from, delta: (0.0, 0.0), phase: Phase::Ended });
                match self.moved {
                    Moved::Within([left, top, width, height]) => {
                        (left..left + width).contains(&at.0) && (top..top + height).contains(&at.1)
                    }
                    _ => true,
                }
            }
            State::Down { id: first, from, pressed, .. } if first != id => {
                if pressed {
                    actions.push(Action::Unpress);
                }
                actions.push(self.pinch([(first, from), (id, at)]));
                return actions;
            }
            State::Scrolling { id: first, from, since, last, .. } if first != id && now - since <= JOIN_MS => {
                actions.push(Action::Scroll { at: from, delta: (0.0, 0.0), phase: Phase::Ended });
                actions.push(self.pinch([(first, last), (id, at)]));
                return actions;
            }
            // Another finger leaves these as they are. A first finger whose end
            // never came is replaced.
            State::Scrolling { id: first, .. } | State::Dragging { id: first } | State::Spoiled { id: first }
                if first != id =>
            {
                return actions;
            }
            State::Pinching(fingers) if fingers.iter().all(|(finger, _)| *finger != id) => return actions,
            _ => false,
        };
        self.state = State::Down { id, from: at, since: now, pressed: false, stopped, under: UnderFinger::Nothing };
        actions
    }

    /// What the finger that just went down is on.
    pub(crate) fn rests_on(&mut self, what: UnderFinger) {
        if let State::Down { under, .. } = &mut self.state {
            *under = what;
        }
    }

    fn pinch(&mut self, fingers: [(i32, At); 2]) -> Action {
        self.state = State::Pinching(fingers);
        Action::Pinch { at: pair(fingers).0, factor: 1.0, phase: Phase::Started }
    }

    /// One of the two fingers is gone.
    fn end_pinch(&mut self, fingers: [(i32, At); 2], gone: i32) -> Vec<Action> {
        let left = fingers.iter().map(|(id, _)| *id).find(|id| *id != gone);
        self.state = left.map_or(State::Idle, |id| State::Spoiled { id });
        vec![Action::Pinch { at: pair(fingers).0, factor: 1.0, phase: Phase::Ended }]
    }

    pub(crate) fn moved(&mut self, finger: i32, at: At, now: f64) -> Vec<Action> {
        match &mut self.state {
            State::Down { id, from, since, pressed, stopped, under } if *id == finger => {
                let (dx, dy) = (at.0 - from.0, at.1 - from.1);
                let grip = *under == UnderFinger::Grip;
                if dx.hypot(dy) <= if grip { GRIP_SLOP } else { SLOP } {
                    return Vec::new();
                }
                let held = grip || now - *since >= HOLD_MS && !*stopped;
                let (from, pressed) = (*from, *pressed);
                let mut actions = Vec::new();
                if held {
                    self.state = State::Dragging { id: finger };
                    actions.push(Action::DragStart { from, to: at });
                    return actions;
                }
                if pressed {
                    actions.push(Action::Unpress);
                }
                let sideways = dx.abs() > dy.abs();
                let travel = if sideways { dx } else { dy };
                let start = if sideways { from.0 } else { from.1 };
                let end = if sideways { at.0 } else { at.1 };
                let since = *since;
                self.moved = Moved::Unknown;
                self.state = State::Scrolling {
                    id: finger,
                    from,
                    since,
                    last: at,
                    sideways,
                    trail: vec![(since, start), (now, end)],
                };
                actions.push(Action::Scroll { at: from, delta: along(sideways, travel), phase: Phase::Started });
                actions
            }
            State::Scrolling { id, from, last, sideways, trail, .. } if *id == finger => {
                let step = if *sideways { at.0 - last.0 } else { at.1 - last.1 };
                *last = at;
                trail.push((now, if *sideways { at.0 } else { at.1 }));
                trail.retain(|(time, _)| now - time <= FLICK_MS);
                vec![Action::Scroll { at: *from, delta: along(*sideways, step), phase: Phase::Moved }]
            }
            State::Dragging { id } if *id == finger => vec![Action::Drag(at)],
            State::Pinching(fingers) => {
                let before = pair(*fingers).1;
                let Some(moved) = fingers.iter_mut().find(|(id, _)| *id == finger) else {
                    return Vec::new();
                };
                moved.1 = at;
                let (middle, after) = pair(*fingers);
                vec![Action::Pinch { at: middle, factor: after / before, phase: Phase::Moved }]
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn up(&mut self, finger: i32, at: At, now: f64) -> Vec<Action> {
        match std::mem::take(&mut self.state) {
            State::Down { id, from, since, stopped, .. } if id == finger => {
                if stopped {
                    Vec::new()
                } else if now - since >= HOLD_MS {
                    vec![Action::Hold(from)]
                } else {
                    vec![Action::Tap(from)]
                }
            }
            State::Scrolling { id, from, sideways, trail, .. } if id == finger => {
                // A finger that stopped before lifting throws nothing.
                let speed = match (trail.first(), trail.last()) {
                    (Some(&(start, a)), Some(&(end, b))) if now - end <= 50.0 && end > start => {
                        ((b - a) / (end - start) as f32).clamp(-MAX_SPEED, MAX_SPEED)
                    }
                    _ => 0.0,
                };
                if speed.abs() < MIN_SPEED * 5.0 || self.moved == Moved::Nothing {
                    vec![Action::Scroll { at: from, delta: (0.0, 0.0), phase: Phase::Ended }]
                } else {
                    self.state = State::Gliding { from, sideways, speed, since: now };
                    Vec::new()
                }
            }
            State::Dragging { id } if id == finger => vec![Action::DragEnd(at)],
            State::Spoiled { id } if id == finger => Vec::new(),
            State::Pinching(fingers) if fingers.iter().any(|(id, _)| *id == finger) => {
                self.end_pinch(fingers, finger)
            }
            other => {
                self.state = other;
                Vec::new()
            }
        }
    }

    /// What the last [`Action::Scroll`] with a distance moved. Momentum that
    /// moves nothing ends, or the next tap would only stop it.
    pub(crate) fn scrolled(&mut self, moved: Moved) -> Vec<Action> {
        self.moved = moved;
        match self.state {
            State::Gliding { from, .. } if moved == Moved::Nothing => {
                self.state = State::Idle;
                vec![Action::Scroll { at: from, delta: (0.0, 0.0), phase: Phase::Ended }]
            }
            _ => Vec::new(),
        }
    }

    /// The browser took the finger away.
    pub(crate) fn cancel(&mut self, finger: i32, at: At) -> Vec<Action> {
        match std::mem::take(&mut self.state) {
            State::Down { id, pressed, .. } if id == finger => {
                pressed.then_some(Action::Unpress).into_iter().collect()
            }
            State::Scrolling { id, from, .. } if id == finger => {
                vec![Action::Scroll { at: from, delta: (0.0, 0.0), phase: Phase::Ended }]
            }
            State::Dragging { id } if id == finger => vec![Action::DragEnd(at)],
            State::Spoiled { id } if id == finger => Vec::new(),
            State::Pinching(fingers) if fingers.iter().any(|(id, _)| *id == finger) => {
                self.end_pinch(fingers, finger)
            }
            other => {
                self.state = other;
                Vec::new()
            }
        }
    }

    /// One animation frame: the look of a resting finger, and momentum.
    pub(crate) fn frame(&mut self, now: f64) -> Vec<Action> {
        match &mut self.state {
            State::Down { from, since, pressed, stopped: false, .. }
                if !*pressed && now - *since >= PRESS_MS =>
            {
                *pressed = true;
                vec![Action::Press(*from)]
            }
            State::Down { id, from, since, stopped: false, under: UnderFinger::Text, .. }
                if now - *since >= HOLD_MS =>
            {
                let (id, from) = (*id, *from);
                self.state = State::Dragging { id };
                vec![Action::Select(from)]
            }
            State::Gliding { from, sideways, speed, since } => {
                let elapsed = (now - *since).clamp(0.0, 64.0) as f32;
                *since = now;
                let kept = DECAY.powf(elapsed);
                let travel = *speed * (kept - 1.0) / DECAY.ln();
                *speed *= kept;
                let (at, sideways) = (*from, *sideways);
                if speed.abs() < MIN_SPEED {
                    self.state = State::Idle;
                    vec![Action::Scroll { at, delta: along(sideways, travel), phase: Phase::Ended }]
                } else {
                    vec![Action::Scroll { at, delta: along(sideways, travel), phase: Phase::Moved }]
                }
            }
            _ => Vec::new(),
        }
    }
}

/// What the app asked for while a tap was handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Wish {
    #[default]
    None,
    /// The tap was on a button whose purpose is typing.
    Open,
    /// Leave the keyboard as it is, as after sending.
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keyboard {
    Open,
    Leave,
    Close,
}

/// What a tap does to the keyboard. `field` is the focused text field after the
/// tap, as left, top, width and height; `on_control` whether the tap was on
/// something clickable, such as a menu row lying over the field.
pub(crate) fn keyboard_after_tap(
    tap: At,
    field: Option<Option<[f32; 4]>>,
    on_control: bool,
    wish: Wish,
) -> Keyboard {
    /// A field's padding belongs to it.
    const AROUND: f32 = 14.0;
    if wish == Wish::Open {
        return Keyboard::Open;
    }
    let Some(bounds) = field else {
        return Keyboard::Close;
    };
    if wish == Wish::Keep {
        return Keyboard::Leave;
    }
    let inside = bounds.is_some_and(|[left, top, width, height]| {
        tap.0 >= left - AROUND
            && tap.0 <= left + width + AROUND
            && tap.1 >= top - AROUND
            && tap.1 <= top + height + AROUND
    });
    if inside && !on_control {
        Keyboard::Open
    } else {
        Keyboard::Close
    }
}

/// Whether the browser draws with WebKit: Safari, and every browser on an
/// iPhone or iPad. Blink also names WebKit, beside `Chrome/`.
pub(crate) fn is_webkit(user_agent: &str) -> bool {
    user_agent.contains("AppleWebKit")
        && !user_agent.contains("Chrome/")
        && !user_agent.contains("Chromium/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scroll(at: At, delta: At, phase: Phase) -> Action {
        Action::Scroll { at, delta, phase }
    }

    #[test]
    fn a_finger_that_stays_put_taps() {
        let mut touch = Touch::default();
        assert!(touch.down(1, (10.0, 10.0), 0.0).is_empty());
        assert!(touch.moved(1, (14.0, 13.0), 20.0).is_empty());
        assert_eq!(touch.up(1, (14.0, 13.0), 40.0), [Action::Tap((10.0, 10.0))]);
        assert!(!touch.wants_frames());
    }

    #[test]
    fn a_resting_finger_shows_what_it_is_on() {
        let mut touch = Touch::default();
        touch.down(1, (10.0, 10.0), 0.0);
        assert!(touch.wants_frames());
        assert!(touch.frame(30.0).is_empty());
        assert_eq!(touch.frame(80.0), [Action::Press((10.0, 10.0))]);
        assert!(!touch.wants_frames());
        assert_eq!(touch.moved(1, (10.0, 30.0), 90.0)[0], Action::Unpress);
    }

    #[test]
    fn a_scroll_follows_the_finger_in_one_direction() {
        let mut touch = Touch::default();
        touch.down(1, (100.0, 300.0), 0.0);
        assert_eq!(
            touch.moved(1, (105.0, 280.0), 16.0),
            [scroll((100.0, 300.0), (0.0, -20.0), Phase::Started)]
        );
        assert_eq!(
            touch.moved(1, (150.0, 250.0), 32.0),
            [scroll((100.0, 300.0), (0.0, -30.0), Phase::Moved)]
        );
    }

    #[test]
    fn a_flick_glides_slower_and_ends() {
        let mut touch = Touch::default();
        touch.down(1, (0.0, 500.0), 0.0);
        touch.moved(1, (0.0, 450.0), 16.0);
        touch.moved(1, (0.0, 400.0), 32.0);
        assert!(touch.up(1, (0.0, 400.0), 40.0).is_empty());
        let step = |actions: Vec<Action>| match actions[..] {
            [Action::Scroll { delta, phase, .. }] => (delta.1, phase),
            _ => panic!("{actions:?}"),
        };
        let first = step(touch.frame(56.0)).0;
        let second = step(touch.frame(72.0)).0;
        assert!(first < 0.0 && second > first, "{first} {second}");
        let mut now = 72.0;
        let mut frames = 0;
        while touch.wants_frames() {
            now += 16.0;
            frames += 1;
            if step(touch.frame(now)).1 == Phase::Ended {
                break;
            }
            assert!(frames < 1000);
        }
        assert!(!touch.wants_frames());
    }

    #[test]
    fn a_finger_that_stops_a_glide_does_not_tap() {
        let mut touch = Touch::default();
        touch.down(1, (0.0, 500.0), 0.0);
        touch.moved(1, (0.0, 400.0), 16.0);
        touch.up(1, (0.0, 400.0), 20.0);
        assert_eq!(touch.down(2, (50.0, 50.0), 100.0), [scroll((0.0, 500.0), (0.0, 0.0), Phase::Ended)]);
        assert!(touch.up(2, (50.0, 50.0), 130.0).is_empty());
    }

    /// Flicks up within the first 40 ms.
    fn flick(touch: &mut Touch, moved: Moved) -> Vec<Action> {
        touch.down(1, (0.0, 500.0), 0.0);
        touch.moved(1, (0.0, 450.0), 16.0);
        touch.scrolled(moved);
        touch.moved(1, (0.0, 400.0), 32.0);
        touch.scrolled(moved);
        touch.up(1, (0.0, 400.0), 40.0)
    }

    #[test]
    fn a_tap_beside_a_gliding_list_counts() {
        let mut touch = Touch::default();
        assert!(flick(&mut touch, Moved::Within([0.0, 60.0, 400.0, 600.0])).is_empty());
        touch.down(2, (20.0, 20.0), 100.0);
        assert_eq!(touch.up(2, (20.0, 20.0), 130.0), [Action::Tap((20.0, 20.0))]);
        assert!(flick(&mut touch, Moved::Within([0.0, 60.0, 400.0, 600.0])).is_empty());
        touch.down(2, (20.0, 300.0), 100.0);
        assert!(touch.up(2, (20.0, 300.0), 130.0).is_empty());
    }

    #[test]
    fn a_flick_that_moves_nothing_glides_nowhere() {
        let mut touch = Touch::default();
        let end = [scroll((0.0, 500.0), (0.0, 0.0), Phase::Ended)];
        assert_eq!(flick(&mut touch, Moved::Nothing), end);
        assert!(!touch.wants_frames());
        // A list that reaches its end while it glides.
        assert!(flick(&mut touch, Moved::Unknown).is_empty());
        touch.frame(56.0);
        assert_eq!(touch.scrolled(Moved::Nothing), end);
        assert!(!touch.wants_frames());
        touch.down(2, (20.0, 300.0), 100.0);
        assert_eq!(touch.up(2, (20.0, 300.0), 130.0), [Action::Tap((20.0, 300.0))]);
    }

    #[test]
    fn a_hold_opens_the_menu_or_drags() {
        let mut touch = Touch::default();
        touch.down(1, (10.0, 10.0), 0.0);
        assert_eq!(touch.up(1, (10.0, 10.0), 500.0), [Action::Hold((10.0, 10.0))]);
        touch.down(1, (10.0, 10.0), 1000.0);
        assert_eq!(
            touch.moved(1, (40.0, 10.0), 1500.0),
            [Action::DragStart { from: (10.0, 10.0), to: (40.0, 10.0) }]
        );
        assert_eq!(touch.moved(1, (60.0, 10.0), 1516.0), [Action::Drag((60.0, 10.0))]);
        assert_eq!(touch.up(1, (60.0, 10.0), 1600.0), [Action::DragEnd((60.0, 10.0))]);
    }

    #[test]
    fn two_fingers_pinch_and_then_the_last_does_nothing() {
        let pinch = |at, factor, phase| Action::Pinch { at, factor, phase };
        let mut touch = Touch::default();
        touch.down(1, (100.0, 100.0), 0.0);
        touch.frame(80.0);
        assert_eq!(
            touch.down(2, (200.0, 100.0), 90.0),
            [Action::Unpress, pinch((150.0, 100.0), 1.0, Phase::Started)]
        );
        assert_eq!(touch.moved(2, (300.0, 100.0), 100.0), [pinch((200.0, 100.0), 2.0, Phase::Moved)]);
        assert_eq!(touch.moved(1, (200.0, 100.0), 110.0), [pinch((250.0, 100.0), 0.5, Phase::Moved)]);
        // A third finger changes nothing.
        assert!(touch.down(3, (0.0, 0.0), 120.0).is_empty());
        assert!(touch.moved(3, (9.0, 90.0), 130.0).is_empty());
        assert!(touch.up(3, (9.0, 90.0), 140.0).is_empty());
        assert_eq!(touch.up(1, (200.0, 100.0), 150.0), [pinch((250.0, 100.0), 1.0, Phase::Ended)]);
        assert!(touch.moved(2, (300.0, 300.0), 160.0).is_empty());
        assert!(touch.up(2, (300.0, 300.0), 170.0).is_empty());
        assert!(!touch.is_down());
    }

    #[test]
    fn only_a_scroll_that_just_started_becomes_a_pinch() {
        let mut touch = Touch::default();
        touch.down(1, (100.0, 100.0), 0.0);
        touch.moved(1, (100.0, 120.0), 16.0);
        let actions = touch.down(2, (200.0, 120.0), 40.0);
        assert_eq!(
            actions,
            [
                scroll((100.0, 100.0), (0.0, 0.0), Phase::Ended),
                Action::Pinch { at: (150.0, 120.0), factor: 1.0, phase: Phase::Started },
            ]
        );
        let mut touch = Touch::default();
        touch.down(1, (100.0, 100.0), 0.0);
        touch.moved(1, (100.0, 120.0), 16.0);
        assert!(touch.down(2, (200.0, 120.0), 400.0).is_empty());
        assert_eq!(
            touch.moved(1, (100.0, 130.0), 416.0),
            [scroll((100.0, 100.0), (0.0, 10.0), Phase::Moved)]
        );
    }

    #[test]
    fn a_second_finger_or_a_cancel_ends_a_tap() {
        let mut touch = Touch::default();
        touch.down(1, (10.0, 10.0), 0.0);
        touch.down(2, (50.0, 10.0), 10.0);
        touch.up(2, (50.0, 10.0), 20.0);
        assert!(touch.up(1, (10.0, 10.0), 30.0).is_empty());
        touch.down(3, (10.0, 10.0), 40.0);
        assert!(touch.cancel(3, (10.0, 10.0)).is_empty());
        assert!(touch.up(3, (10.0, 10.0), 50.0).is_empty());
    }

    #[test]
    fn only_a_tap_on_a_field_or_a_typing_button_opens_the_keyboard() {
        let field = Some(Some([20.0, 600.0, 300.0, 40.0]));
        let on_field = (100.0, 620.0);
        let elsewhere = (30.0, 20.0);
        let cases = [
            (on_field, field, false, Wish::None, Keyboard::Open),
            // The field's padding.
            ((100.0, 590.0), field, false, Wish::None, Keyboard::Open),
            // A menu row or button over or beside it.
            (on_field, field, true, Wish::None, Keyboard::Close),
            // New chat, a chat row, a drawer: the app focuses the field itself.
            (elsewhere, field, true, Wish::None, Keyboard::Close),
            (elsewhere, None, false, Wish::None, Keyboard::Close),
            // Send.
            (elsewhere, field, true, Wish::Keep, Keyboard::Leave),
            // The picture of a Mac's window, which takes text and is no field.
            (on_field, field, false, Wish::Keep, Keyboard::Leave),
            (on_field, None, false, Wish::Keep, Keyboard::Close),
            // Search and rename.
            (elsewhere, field, true, Wish::Open, Keyboard::Open),
        ];
        for (tap, field, on_control, wish, expected) in cases {
            assert_eq!(keyboard_after_tap(tap, field, on_control, wish), expected, "{tap:?} {wish:?}");
        }
    }

    #[test]
    fn only_webkit_browsers_are_webkit() {
        let safari = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.2 Mobile/15E148 Safari/604.1";
        let ios_chrome = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/140.0 Mobile/15E148 Safari/604.1";
        let chrome = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
        let firefox = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:140.0) Gecko/20100101 Firefox/140.0";
        assert!(super::is_webkit(safari) && super::is_webkit(ios_chrome));
        assert!(!super::is_webkit(chrome) && !super::is_webkit(firefox));
    }

    #[test]
    fn what_goes_with_the_finger_does_so_at_once() {
        let mut touch = Touch::default();
        touch.down(1, (10.0, 10.0), 0.0);
        touch.rests_on(UnderFinger::Grip);
        assert!(touch.moved(1, (11.0, 10.0), 10.0).is_empty());
        let start = Action::DragStart { from: (10.0, 10.0), to: (14.0, 10.0) };
        assert_eq!(touch.moved(1, (14.0, 10.0), 20.0), [start]);
        assert_eq!(touch.moved(1, (90.0, 10.0), 30.0), [Action::Drag((90.0, 10.0))]);
        assert_eq!(touch.up(1, (90.0, 10.0), 40.0), [Action::DragEnd((90.0, 10.0))]);
        touch.down(1, (10.0, 10.0), 100.0);
        touch.rests_on(UnderFinger::Grip);
        assert_eq!(touch.up(1, (10.0, 10.0), 150.0), [Action::Tap((10.0, 10.0))]);
    }

    #[test]
    fn a_finger_that_rests_on_text_selects_before_it_lifts() {
        let mut touch = Touch::default();
        touch.down(1, (10.0, 10.0), 0.0);
        touch.rests_on(UnderFinger::Text);
        assert_eq!(touch.frame(80.0), [Action::Press((10.0, 10.0))]);
        assert!(touch.wants_frames() && touch.frame(400.0).is_empty());
        assert_eq!(touch.frame(460.0), [Action::Select((10.0, 10.0))]);
        assert_eq!(touch.moved(1, (12.0, 10.0), 480.0), [Action::Drag((12.0, 10.0))]);
        assert_eq!(touch.up(1, (12.0, 10.0), 500.0), [Action::DragEnd((12.0, 10.0))]);
        // One that sets off first scrolls.
        touch.down(1, (10.0, 100.0), 1000.0);
        touch.rests_on(UnderFinger::Text);
        let scroll = Action::Scroll { at: (10.0, 100.0), delta: (0.0, -30.0), phase: Phase::Started };
        assert_eq!(touch.moved(1, (10.0, 70.0), 1100.0), [scroll]);
    }
}
