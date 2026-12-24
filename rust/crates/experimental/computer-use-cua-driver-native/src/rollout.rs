//! Separate switches for each part of Desktop Control, so a regression can
//! be turned off without removing the rest. They are read once per process
//! from `DSH_DESKTOP_CONTROL`, a comma-separated list of `name` or `+name`
//! (on) and `-name` (off). Unknown names are ignored with a warning.
//!
//! Every part is on by default. Turning `emergency-stop` off also turns
//! `compact` off, since the compact panel hides DSH.
use std::sync::OnceLock;

/// The environment variable naming switched parts.
pub const VARIABLE: &str = "DSH_DESKTOP_CONTROL";

/// Environment value the helper reads to drop the fast cursor and drag
/// tracking and use the driver's default path.
pub const HELPER_PERFORMANCE: &str = "DSH_CU_PERFORMANCE";

/// The driver's operator switch for batch pacing (`step_pacing.rs` in the
/// vendored `cua-driver-core`). `full` gives every step of a batch the full
/// cursor and window-change waits of a direct call.
pub const BATCH_PACING: &str = "CUA_DRIVER_BATCH_PACING";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rollout {
    /// The in-chat Live View of one window.
    pub preview: bool,
    /// Take Over: forwarding the person's input from the preview.
    pub manual: bool,
    /// Agent requests for foreground input, each confirmed by the person.
    pub foreground: bool,
    /// The 8 ms cursor glide and local drag tracking in the helper.
    pub performance: bool,
    /// Follow: the viewer moves to the next approved window of the task.
    pub follow: bool,
    /// Timed real-pointer grants: once, this window, approved apps.
    pub grants: bool,
    /// The compact top-right controller while the real pointer is granted.
    pub compact: bool,
    /// A global shortcut that stops computer use from any application.
    pub emergency_stop: bool,
    /// A blue glow along the edges of every display while the agent uses
    /// the real pointer and keyboard.
    pub glow: bool,
    /// Live View streams every pointer, trackpad and key event after Take
    /// over: hover, all buttons, trackpad phases, pinch and held keys.
    pub stream: bool,
    /// The agent may park a window, also a minimized one, on a hidden
    /// display after the person approves each time. Off unless turned on.
    pub park: bool,
    /// Live View in DSH in a browser, for the owner's own browser only:
    /// pictures of the agent's window and the person's input to it.
    pub web_view: bool,
    /// A Live View click on web content presses the element under it through
    /// accessibility when it advertises a press, as the agent's element
    /// clicks do, instead of the routed pixel click that crashed Chrome tabs.
    pub live_press: bool,
    /// Every full window read includes a picture with the read's controls
    /// numbered on it, not only reads of canvas applications or under full
    /// control.
    pub pictures: bool,
}

impl Default for Rollout {
    fn default() -> Self {
        Self {
            preview: true,
            manual: true,
            foreground: true,
            performance: true,
            follow: true,
            grants: true,
            compact: true,
            emergency_stop: true,
            glow: true,
            stream: true,
            park: false,
            web_view: true,
            live_press: true,
            pictures: true,
        }
    }
}

impl Rollout {
    /// Variables to add to the helper's environment. With `performance` off,
    /// the helper uses the default cursor and drag path, and batches wait as
    /// long after each step as a direct call does.
    pub fn helper_env(&self) -> &'static [(&'static str, &'static str)] {
        if self.performance {
            &[]
        } else {
            &[(HELPER_PERFORMANCE, "0"), (BATCH_PACING, "full")]
        }
    }

    /// Apply a `DSH_DESKTOP_CONTROL` value to the defaults.
    pub fn parse(value: &str) -> Self {
        let mut rollout = Self::default();
        for item in value
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
        {
            let (on, name) = match item.as_bytes()[0] {
                b'-' => (false, &item[1..]),
                b'+' => (true, &item[1..]),
                _ => (true, item),
            };
            let slot = match name {
                "preview" => &mut rollout.preview,
                "manual" => &mut rollout.manual,
                "foreground" => &mut rollout.foreground,
                "performance" => &mut rollout.performance,
                "follow" => &mut rollout.follow,
                "grants" => &mut rollout.grants,
                "compact" => &mut rollout.compact,
                "emergency-stop" => &mut rollout.emergency_stop,
                "glow" => &mut rollout.glow,
                "stream" => &mut rollout.stream,
                "park" => &mut rollout.park,
                "web-view" => &mut rollout.web_view,
                "live-press" => &mut rollout.live_press,
                "pictures" => &mut rollout.pictures,
                _ => {
                    dsh_prelude::tracing::warn!("{VARIABLE}: unknown part {name:?}");
                    continue;
                }
            };
            *slot = on;
        }
        // Each part depends on the one before it.
        rollout.manual &= rollout.preview;
        rollout.follow &= rollout.preview;
        rollout.live_press &= rollout.manual;
        rollout.stream &= rollout.manual;
        // The compact panel hides DSH, so it needs the stop shortcut too.
        rollout.compact &= rollout.grants && rollout.emergency_stop;
        rollout
    }
}

/// The switches of this process.
pub fn rollout() -> Rollout {
    static ROLLOUT: OnceLock<Rollout> = OnceLock::new();
    *ROLLOUT.get_or_init(|| {
        let flags = std::env::var(VARIABLE).map_or_else(|_| Rollout::default(), |value| Rollout::parse(&value));
        #[cfg(windows)]
        let flags = Rollout {
            manual: false, foreground: false, grants: false, compact: false,
            emergency_stop: false, glow: false, stream: false, park: false, live_press: false,
            ..flags
        };
        flags
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_is_on_by_default() {
        let rollout = Rollout::parse("");
        assert!(rollout.preview && rollout.manual && rollout.foreground && rollout.performance);
        assert!(rollout.grants && rollout.compact && rollout.emergency_stop && rollout.glow);
        assert!(!Rollout::parse("-glow").glow);
        assert!(!rollout.park && Rollout::parse("park").park);
        assert!(rollout.web_view && !Rollout::parse("-web-view").web_view);
        assert!(rollout.stream && !Rollout::parse("-manual").stream);
        assert!(
            !Rollout::parse("-emergency-stop").compact,
            "compact needs the stop shortcut"
        );
        assert!(rollout.live_press);
        assert!(!Rollout::parse("-live-press").live_press);
        assert!(
            !Rollout::parse("-manual").live_press,
            "live press needs manual input"
        );
    }

    #[test]
    fn parts_switch_independently_and_dependents_follow_their_base() {
        let rollout =
            Rollout::parse("-preview, +compact, grants,emergency-stop,-performance,bogus");
        assert!(!rollout.preview && !rollout.manual && !rollout.follow);
        assert!(rollout.grants && rollout.compact && rollout.emergency_stop);
        assert!(!rollout.performance && rollout.foreground);
        assert!(!Rollout::parse("-grants").compact, "compact needs grants");
    }

    #[test]
    fn turning_performance_off_also_restores_full_batch_waits() {
        assert!(Rollout::parse("").helper_env().is_empty());
        assert_eq!(
            Rollout::parse("-performance").helper_env(),
            [(HELPER_PERFORMANCE, "0"), (BATCH_PACING, "full")]
        );
    }
}
