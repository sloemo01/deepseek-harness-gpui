//! DSH as a small chat while it uses the real pointer and keyboard.
//!
//! Foreground control lasts from the first action that uses the real pointer
//! or keyboard until that turn ends or is stopped
//! ([`live::foreground_active`]). When it starts, DSH closes Live View,
//! confirms that the stop shortcut is registered, and turns its main window
//! into a small chat pinned at the top right of its display, above every app
//! and on every Space; its other windows hide. Foreground calls wait until
//! that window lets clicks through ([`live::set_host_clear`]), which it does
//! only while such a call runs, so the person can still type, answer a
//! question, or press Stop in it between actions. When control ends or the
//! stop shortcut is lost, the window returns to its size and place and DSH
//! comes to the front. Turned on by the `compact` rollout switch.
//!
//! While foreground control is in use, a blue glow lines the edges of every
//! display (the `glow` switch), also when DSH stays its full size.
use super::Hero;
use crate::platform::stop_key;
use dsh_experimental_computer_use_cua_driver_native::{live, rollout::rollout};
use gpui::{Context, Task, Window};
use std::time::Duration;

unsafe extern "C" {
    fn dsh_main_window_mini(view: *mut std::ffi::c_void, width: f64, height: f64, inset: f64) -> bool;
    fn dsh_main_windows_show();
    fn dsh_screen_glow(on: bool);
    fn dsh_window_ignores_mouse(view: *mut std::ffi::c_void, ignore: bool);
}

/// Where the compact control is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Collapse {
    /// DSH shows its windows.
    #[default]
    Off,
    /// DSH is the small pinned chat.
    Collapsed,
    /// The small chat shows a question for the person; no foreground call
    /// runs until it is answered.
    Asking,
    /// The stop shortcut was lost: DSH stays its full size until control ends.
    Dismissed,
}

/// What to do after a check of the foreground state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Wait,
    Collapse,
    Restore,
    /// The stop shortcut was lost while DSH was hidden: stop, then restore.
    StopAndRestore,
}

impl Collapse {
    /// `active`: foreground control is in use. `stop_key`: the shortcut is
    /// registered. `asking`: DSH shows a question for the person.
    pub(super) fn next(self, active: bool, stop_key: bool, asking: bool) -> (Self, Step) {
        match (self, active) {
            (Collapse::Off, true) if stop_key && !asking => (Collapse::Collapsed, Step::Collapse),
            (Collapse::Collapsed | Collapse::Asking, true) if !stop_key => (Collapse::Dismissed, Step::StopAndRestore),
            (Collapse::Collapsed, true) if asking => (Collapse::Asking, Step::Wait),
            (Collapse::Asking, true) if !asking => (Collapse::Collapsed, Step::Wait),
            (Collapse::Collapsed | Collapse::Asking, false) => (Collapse::Off, Step::Restore),
            (Collapse::Dismissed, false) => (Collapse::Off, Step::Wait),
            (state, _) => (state, Step::Wait),
        }
    }
}

#[derive(Default)]
pub(in crate::app) struct Compact {
    state: Collapse,
    glow: bool,
    _watch: Option<Task<()>>,
}

const CHECK: Duration = Duration::from_millis(100);
/// The small chat's size, at DSH's narrowest window width, and its distance
/// from the display's visible edges.
const MINI: (f64, f64) = (520., 680.);
const INSET: f64 = 12.;

impl Compact {
    /// Watch for foreground control. Idle until it starts; checks four times a
    /// second only while it may run.
    pub(in crate::app) fn start(window: &mut Window, cx: &mut Context<Hero>) -> Self {
        if !rollout().compact && !rollout().glow {
            return Self::default();
        }
        // DSH hides only with a stop shortcut; without one, nothing waits for it.
        live::host_watches(rollout().compact && rollout().emergency_stop);
        let watch = cx.spawn_in(window, async move |hero, cx| {
            loop {
                live::foreground_started().await;
                loop {
                    let active = live::foreground_active();
                    let Ok(state) = hero.update_in(cx, |hero, window, cx| hero.check_compact(active, window, cx))
                    else {
                        return;
                    };
                    if state == Collapse::Off && !active {
                        break;
                    }
                    cx.background_executor().timer(CHECK).await;
                }
            }
        });
        Self { _watch: Some(watch), ..Self::default() }
    }
}

impl Hero {
    fn check_compact(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) -> Collapse {
        let glow = active && rollout().glow;
        if glow != self.compact.glow {
            eprintln!("DSH desktop control: glow {}", if glow { "on" } else { "off" });
            self.compact.glow = glow;
        }
        // SAFETY: AppKit calls on the main thread, where GPUI runs this.
        unsafe { dsh_screen_glow(glow) };
        if !rollout().compact {
            return Collapse::Off;
        }
        // An approval question shows only in DSH's window: never leave it hidden.
        let asking = self.approvals.waiting();
        let (state, step) = self.compact.state.next(active, stop_key::registered(), asking);
        self.set_compact(state, step, window, cx);
        if matches!(self.compact.state, Collapse::Collapsed | Collapse::Asking) {
            // The agent's real clicks reach the window under the small chat
            // only while its call runs; foreground calls wait for that.
            let through = self.compact.state == Collapse::Collapsed && live::foreground_call_running();
            // SAFETY: AppKit calls on the main thread, where GPUI runs this.
            unsafe { dsh_window_ignores_mouse(super::host_view(window), through) };
            live::set_host_clear(through);
        }
        self.compact.state
    }

    /// Whether DSH is the small pinned chat; Live View stays closed meanwhile.
    pub(in crate::app) fn compact_shrunk(&self) -> bool {
        matches!(self.compact.state, Collapse::Collapsed | Collapse::Asking)
    }

    fn set_compact(&mut self, state: Collapse, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.compact.state;
        self.compact.state = state;
        self.compact_step(step, window, cx);
        if self.compact.state != before {
            eprintln!("DSH desktop control: {before:?} -> {:?} ({step:?})", self.compact.state);
        }
        // The small chat lets clicks through, and so clears the way, only
        // while a foreground call runs: `check_compact` sets that.
        live::set_host_clear(self.compact.state == Collapse::Dismissed);
    }

    fn compact_step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        match step {
            Step::Wait => {}
            Step::Collapse => {
                // A popped-out view stays; one in the chat reopens by itself
                // once DSH's window shows again.
                let shown = self
                    .live_view
                    .as_ref()
                    .filter(|view| view.popout.is_none())
                    .map(|view| (view.session.clone(), view.screen.read(cx).target.clone()));
                if shown.is_some() {
                    self.close_live_view(window, cx);
                }
                if let Some((session, target)) = shown {
                    self.keep_for_resume(session, target, window, cx);
                }
                // SAFETY: AppKit calls on the main thread, where GPUI runs this.
                if !unsafe { dsh_main_window_mini(super::host_view(window), MINI.0, MINI.1, INSET) } {
                    eprintln!("DSH desktop control: the window cannot shrink; DSH stays its full size");
                    self.compact.state = Collapse::Dismissed;
                }
            }
            Step::Restore => self.restore_from_compact(),
            Step::StopAndRestore => {
                live::emergency_stop();
                self.restore_from_compact();
            }
        }
    }

    fn restore_from_compact(&mut self) {
        // SAFETY: AppKit calls on the main thread, where GPUI runs this.
        unsafe { dsh_main_windows_show() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dsh_shrinks_only_with_a_stop_shortcut_and_always_comes_back() {
        // No shortcut yet: wait, never shrink.
        assert_eq!(Collapse::Off.next(true, false, false), (Collapse::Off, Step::Wait));
        assert_eq!(Collapse::Off.next(true, true, false), (Collapse::Collapsed, Step::Collapse));
        assert_eq!(Collapse::Collapsed.next(true, true, false), (Collapse::Collapsed, Step::Wait));
        // Control ended.
        assert_eq!(Collapse::Collapsed.next(false, true, false), (Collapse::Off, Step::Restore));
        assert_eq!(Collapse::Collapsed.next(false, false, false), (Collapse::Off, Step::Restore));
        // The shortcut was lost: stop, and stay full size until control ends.
        assert_eq!(Collapse::Collapsed.next(true, false, false), (Collapse::Dismissed, Step::StopAndRestore));
        assert_eq!(Collapse::Asking.next(true, false, true), (Collapse::Dismissed, Step::StopAndRestore));
        assert_eq!(Collapse::Dismissed.next(true, true, false), (Collapse::Dismissed, Step::Wait));
        assert_eq!(Collapse::Dismissed.next(false, true, false), (Collapse::Off, Step::Wait));
        assert_eq!(Collapse::Off.next(false, true, false), (Collapse::Off, Step::Wait));
    }

    #[test]
    fn a_question_shows_in_the_small_chat() {
        // A question before control starts: DSH stays full size until it is answered.
        assert_eq!(Collapse::Off.next(true, true, true), (Collapse::Off, Step::Wait));
        // During control the small chat stays; it only stops letting clicks through.
        assert_eq!(Collapse::Collapsed.next(true, true, true), (Collapse::Asking, Step::Wait));
        assert_eq!(Collapse::Asking.next(true, true, true), (Collapse::Asking, Step::Wait));
        assert_eq!(Collapse::Asking.next(true, true, false), (Collapse::Collapsed, Step::Wait));
        // Control ended while asking: DSH returns to its size.
        assert_eq!(Collapse::Asking.next(false, true, true), (Collapse::Off, Step::Restore));
    }
}
