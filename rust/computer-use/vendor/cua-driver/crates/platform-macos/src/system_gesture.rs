//! System gestures and keys a person makes for the whole Mac: Mission
//! Control, the windows of the front application, showing the desktop,
//! Launchpad, moving one Space left or right and Spotlight; key
//! combinations on the real keyboard queue, where system shortcuts see
//! them; and the special keys for brightness, volume and media.
//!
//! The Dock owns the first four and answers its own notifications. Spaces
//! and Spotlight use the person's own keyboard shortcuts, posted to the
//! keyboard queue as they are set; when a shortcut is off it is refused.

use core_foundation::array::CFArray;
use core_foundation::base::{CFGetTypeID, CFType, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use cua_driver_core::security_prompt::PromptInput;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn CoreDockSendNotification(notification: CFStringRef, unused: i32);
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFPreferencesCopyAppValue(key: CFStringRef, application_id: CFStringRef) -> CFTypeRef;
}

/// The gestures [`perform`] knows.
pub const NAMES: &[&str] = &[
    "mission_control",
    "app_windows",
    "show_desktop",
    "launchpad",
    "space_left",
    "space_right",
    "spotlight",
];

/// The special keys [`special_key`] presses, with their `NX_KEYTYPE_*`
/// numbers.
pub const SPECIAL_KEYS: &[(&str, i64)] = &[
    ("volume_up", 0),
    ("volume_down", 1),
    ("brightness_up", 2),
    ("brightness_down", 3),
    ("mute", 7),
    ("play_pause", 16),
    ("next_track", 17),
    ("previous_track", 18),
    ("keyboard_light_up", 21),
    ("keyboard_light_down", 22),
];

/// The symbolic hotkeys for moving one Space left and right, and their
/// default keys: Control with the arrow.
const SPACE_LEFT: (&str, u16) = ("79", 123);
const SPACE_RIGHT: (&str, u16) = ("81", 124);
/// Spotlight's symbolic hotkey and its default key, Space with Command.
const SPOTLIGHT: (&str, u16) = ("64", 49);
/// The modifier keys a shortcut can hold, with their flags.
const MODIFIER_KEYS: [(u16, CGEventFlags); 4] = [
    (55, CGEventFlags::CGEventFlagCommand),
    (56, CGEventFlags::CGEventFlagShift),
    (58, CGEventFlags::CGEventFlagAlternate),
    (59, CGEventFlags::CGEventFlagControl),
];

/// Make one system gesture. The Dock's own gestures are sent as requests to
/// the Dock, which shows or hides them; calling one again hides it.
pub fn perform(name: &str) -> Result<(), String> {
    let notification = match name {
        "mission_control" => "com.apple.expose.awake",
        "app_windows" => "com.apple.expose.front.awake",
        "show_desktop" => "com.apple.showdesktop.awake",
        "launchpad" => "com.apple.launchpad.toggle",
        "space_left" => return symbolic(SPACE_LEFT, ARROW_FLAGS, "moving between Spaces"),
        "space_right" => return symbolic(SPACE_RIGHT, ARROW_FLAGS, "moving between Spaces"),
        "spotlight" => {
            return symbolic(SPOTLIGHT, CGEventFlags::CGEventFlagCommand, "Spotlight");
        }
        _ => return Err(format!("unknown system gesture {name}")),
    };
    let notification = CFString::new(notification);
    // SAFETY: the string lives for the whole call.
    unsafe { CoreDockSendNotification(notification.as_concrete_TypeRef(), 0) };
    Ok(())
}

/// The flags of an arrow-key shortcut that was never changed.
const ARROW_FLAGS: CGEventFlags = CGEventFlags::from_bits_truncate(
    CGEventFlags::CGEventFlagControl.bits()
        | CGEventFlags::CGEventFlagSecondaryFn.bits()
        | CGEventFlags::CGEventFlagNumericPad.bits(),
);

/// Press the person's own keys for a symbolic hotkey: its modifiers down,
/// the key down and up, the modifiers up.
fn symbolic(
    (hotkey, default_key): (&str, u16),
    default_flags: CGEventFlags,
    what: &str,
) -> Result<(), String> {
    let Some((key, flags)) = shortcut(hotkey, default_key, default_flags) else {
        return Err(format!(
            "This Mac's shortcut for {what} is off (System Settings, Keyboard, Keyboard Shortcuts)."
        ));
    };
    crate::security_prompt::refuse_frontmost_keys(PromptInput::Refuse)
        .map_err(|_| "A password or permission prompt is in front: the person answers it.")?;
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|_| "no keyboard event source")?;
    let post = |code: u16, down: bool, flags: CGEventFlags| -> Result<(), String> {
        let event = CGEvent::new_keyboard_event(source.clone(), code, down)
            .map_err(|_| "keyboard event creation failed")?;
        event.set_flags(flags);
        event.post(CGEventTapLocation::HID);
        Ok(())
    };
    let held: Vec<_> = MODIFIER_KEYS
        .iter()
        .filter(|(_, flag)| flags.contains(*flag))
        .collect();
    let mut down = CGEventFlags::CGEventFlagNull;
    for (code, flag) in &held {
        down |= *flag;
        post(*code, true, down)?;
    }
    post(key, true, flags)?;
    post(key, false, flags)?;
    for (code, flag) in held.iter().rev() {
        down.remove(*flag);
        post(*code, false, down)?;
    }
    Ok(())
}

/// Press a key combination such as `["cmd", "space"]` on the real keyboard
/// queue, as a person's keyboard does: the last name is the key, the others
/// are modifiers held around it. System shortcuts see it.
pub fn combination(keys: &[&str]) -> Result<(), String> {
    let Some((key, modifiers)) = keys.split_last() else {
        return Err("keys must name at least one key".into());
    };
    crate::input::keyboard::press_key_global(PromptInput::Refuse, key, modifiers)
        .map_err(|error| error.to_string())
}

/// Press and release one special key: brightness, volume, media or the
/// keyboard light, as the keyboard's own special keys do.
pub fn special_key(name: &str) -> Result<(), String> {
    let Some(&(_, code)) = SPECIAL_KEYS.iter().find(|(known, _)| *known == name) else {
        return Err(format!("unknown special key {name}"));
    };
    crate::security_prompt::refuse_frontmost_keys(PromptInput::Refuse)
        .map_err(|_| "A password or permission prompt is in front: the person answers it.")?;
    for state in [0x0a, 0x0b] {
        post_special(code, state)?;
    }
    Ok(())
}

/// `NSEventTypeSystemDefined` with the subtype of special keys; `data1`
/// carries the key and whether it goes down (0x0a) or up (0x0b).
fn post_special(code: i64, state: i64) -> Result<(), String> {
    use objc2::{class, msg_send, runtime::AnyObject};
    use objc2_foundation::NSPoint;
    const SYSTEM_DEFINED: u64 = 14;
    const SPECIAL_KEY_SUBTYPE: i16 = 8;
    let data = ((code << 16) | (state << 8)) as isize;
    // SAFETY: the event is autoreleased in the pool; its CGEvent is posted
    // before the pool drains.
    let posted = unsafe {
        objc2::rc::autoreleasepool(|_| {
            let event: *mut AnyObject = msg_send![class!(NSEvent),
                otherEventWithType: SYSTEM_DEFINED
                location: NSPoint { x: 0.0, y: 0.0 }
                modifierFlags: (if state == 0x0a { 0xa00u64 } else { 0xb00u64 })
                timestamp: 0.0_f64
                windowNumber: 0isize
                context: std::ptr::null::<AnyObject>()
                subtype: SPECIAL_KEY_SUBTYPE
                data1: data
                data2: -1isize
            ];
            if event.is_null() {
                return false;
            }
            let cg: *mut std::ffi::c_void = msg_send![event, CGEvent];
            if cg.is_null() {
                return false;
            }
            CGEventPost(CGEventTapLocation::HID as u32, cg);
            true
        })
    };
    posted
        .then_some(())
        .ok_or_else(|| "special key event creation failed".into())
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn CGEventPost(tap: u32, event: *mut std::ffi::c_void);
}

/// The key and modifier flags of a symbolic hotkey, or `None` when the
/// person turned it off. One that was never changed has no entry and uses
/// its default keys.
fn shortcut(
    hotkey: &str,
    default_key: u16,
    default_flags: CGEventFlags,
) -> Option<(u16, CGEventFlags)> {
    let fallback = (default_key, default_flags);
    let all = CFString::new("AppleSymbolicHotKeys");
    let domain = CFString::new("com.apple.symbolichotkeys");
    // SAFETY: both strings live for the call; the result follows the create
    // rule and is wrapped once.
    let raw = unsafe {
        CFPreferencesCopyAppValue(all.as_concrete_TypeRef(), domain.as_concrete_TypeRef())
    };
    if raw.is_null() {
        return Some(fallback);
    }
    let all = unsafe { CFType::wrap_under_create_rule(raw) };
    let Some(entry) = dictionary(&all).and_then(|all| value(&all, hotkey)) else {
        return Some(fallback);
    };
    let entry = dictionary(&entry)?;
    if !value(&entry, "enabled").is_some_and(|on| truth(&on)) {
        return None;
    }
    let parameters = value(&entry, "value")
        .and_then(|value| dictionary(&value))
        .and_then(|value| self::value(&value, "parameters"))
        .filter(|parameters| unsafe { CFGetTypeID(parameters.as_CFTypeRef()) } == CFArray::<CFType>::type_id())
        .map(|parameters| unsafe {
            CFArray::<CFType>::wrap_under_get_rule(parameters.as_CFTypeRef().cast())
        });
    let numbers: Vec<i64> = parameters
        .iter()
        .flat_map(|parameters| {
            parameters
                .iter()
                .map(|item| number(&item))
                .collect::<Vec<_>>()
        })
        .collect::<Option<_>>()
        .unwrap_or_default();
    match numbers[..] {
        [_, key, flags] if (0..128).contains(&key) && flags >= 0 => {
            Some((key as u16, CGEventFlags::from_bits_truncate(flags as u64)))
        }
        _ => Some(fallback),
    }
}

fn dictionary(item: &CFType) -> Option<CFDictionary<CFType, CFType>> {
    // SAFETY: the type is checked first; the get rule retains the object.
    (unsafe { CFGetTypeID(item.as_CFTypeRef()) } == CFDictionary::<CFType, CFType>::type_id())
        .then(|| unsafe { CFDictionary::wrap_under_get_rule(item.as_CFTypeRef().cast()) })
}

fn value(dictionary: &CFDictionary<CFType, CFType>, key: &str) -> Option<CFType> {
    let key = CFString::new(key);
    dictionary.find(key.as_CFType()).map(|item| item.clone())
}

fn number(item: &CFType) -> Option<i64> {
    item.downcast::<CFNumber>()
        .and_then(|number| number.to_i64())
}

fn truth(item: &CFType) -> bool {
    item.downcast::<CFBoolean>()
        .map(bool::from)
        .or_else(|| number(item).map(|n| n != 0))
        == Some(true)
}
