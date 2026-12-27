//! The emergency stop shortcut, Control-Option-Command-Period, through a
//! Carbon hot key that needs no added macOS permission.
//!
//! [`install`] asks the computer-use provider to call back whenever foreground
//! control may start. Only then is the shortcut registered; the native side
//! unregisters it once [`live::foreground_active`] is false: after the turn
//! that used the real pointer or keyboard ends, or a stop.
use dsh_experimental_computer_use_cua_driver_native::provider::live;
use dsh_experimental_computer_use_cua_driver_native::rollout::rollout;

unsafe extern "C" {
    fn dsh_stop_key_arm(stop: extern "C" fn(), armed: extern "C" fn() -> bool);
    fn dsh_stop_key_registered() -> bool;
}

extern "C" fn stop() {
    // A panic must not unwind into AppKit.
    let _ = std::panic::catch_unwind(live::emergency_stop);
}

extern "C" fn armed() -> bool {
    std::panic::catch_unwind(live::foreground_active).unwrap_or(false)
}

fn arm() {
    // SAFETY: both callbacks are plain functions that never unwind.
    unsafe { dsh_stop_key_arm(stop, armed) };
}

/// Register the shortcut whenever foreground control may start. Does nothing
/// unless the `emergency-stop` rollout switch is on.
pub(crate) fn install() {
    if rollout().emergency_stop {
        live::on_foreground(arm);
    }
}

/// Whether the shortcut is registered now.
pub(crate) fn registered() -> bool {
    // SAFETY: reads an atomic.
    unsafe { dsh_stop_key_registered() }
}
