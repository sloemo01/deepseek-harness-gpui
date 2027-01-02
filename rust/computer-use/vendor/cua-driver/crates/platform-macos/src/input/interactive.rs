// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Cua AI, Inc.

//! Low-latency, stateful input delivery to one macOS window or display.
//!
//! A window session posts to the window's process (background) or through
//! the HID stream after activating it (persistent foreground). A display
//! session (`region`) has no window to address background input to, so it
//! only accepts persistent-foreground delivery and posts through the HID
//! stream at the region's global coordinates, exactly like physical input:
//! what a whole-desktop viewer needs to click the Dock, the menu bar or any
//! window.
//!
//! Automation tools intentionally trade latency for verification, focus
//! containment, and human-readable results. Interactive remoting has a
//! different contract: preserve the source device's event ordering and
//! semantics while doing as little work as possible between receipt and
//! native dispatch. This module provides that lower-level contract without
//! changing the existing one-shot tools.

use std::{
    sync::{
        mpsc::{self, Receiver, SyncSender, TrySendError},
        Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use core_graphics::{
    event::{
        CGEvent, CGEventFlags, CGEventTapLocation, CGEventType, CGMouseButton, EventField,
        ScrollEventUnit,
    },
    event_source::{CGEventSource, CGEventSourceStateID},
    geometry::CGPoint,
};
use foreign_types::ForeignType;

const TEXT_EVENT_UTF16_UNITS: usize = 20;
const SCROLL_PHASE_FIELD: u32 = 99;
/// Presses this close in time and place count as one multiple click.
const MULTI_CLICK_INTERVAL: Duration = Duration::from_millis(500);
const MULTI_CLICK_DISTANCE: f64 = 4.0;
const SCROLL_MOMENTUM_PHASE_FIELD: u32 = 123;
/// The field behind `NSEvent.isDirectionInvertedFromDevice`. The deltas of a
/// person's scroll are already in content direction; a real event with
/// natural scrolling on also carries this flag, and applications that move a
/// view by the fingers' direction, such as Blender's two-finger orbit and pan,
/// read it to undo the inversion. Without it they move the view backwards.
const SCROLL_DIRECTION_INVERTED_FIELD: u32 = 137;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFPreferencesCopyAppValue(
        key: core_foundation::string::CFStringRef,
        application_id: core_foundation::string::CFStringRef,
    ) -> core_foundation::base::CFTypeRef;
}

/// Whether this Mac's natural scrolling is on: the global
/// `com.apple.swipescrolldirection`, on when it is not set.
fn natural_scrolling() -> bool {
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::string::CFString;
    let key = CFString::new("com.apple.swipescrolldirection");
    let any = CFString::new(".GlobalPreferences");
    // SAFETY: both arguments are live CFStrings for the whole call; the result
    // follows the Copy (create) rule.
    let raw =
        unsafe { CFPreferencesCopyAppValue(key.as_concrete_TypeRef(), any.as_concrete_TypeRef()) };
    if raw.is_null() {
        return true;
    }
    // SAFETY: `raw` is an owned, non-null CF object.
    let value = unsafe { CFType::wrap_under_create_rule(raw) };
    // The setting is stored as a boolean or as the number 0 or 1.
    match value.downcast::<CFBoolean>() {
        Some(on) => bool::from(on),
        None => value
            .downcast::<core_foundation::number::CFNumber>()
            .and_then(|number| number.to_i64())
            .map_or(true, |number| number != 0),
    }
}

// The event, batch, receipt and error types are the cross-platform contract
// in `cua_driver_core::interactive_input`; this module is the macOS native
// session behind it.
use cua_driver_core::interactive_input::extract_integral;
pub use cua_driver_core::interactive_input::{
    GesturePhase, InteractiveDeliveryMode, InteractiveInputBatch, InteractiveInputError,
    InteractiveInputEvent, InteractiveInputReceipt, KeyState, Modifier, Pen, PointerButton,
    PointerPhase,
};

#[derive(Debug, Clone)]
pub struct InteractiveInputConfig {
    /// Target window's process (0 for a display region).
    pub pid: i32,
    /// Target window (0 for a display region).
    pub window_id: u32,
    /// A display region in global logical points `(x, y, width, height)`,
    /// used instead of a window when set. Needs
    /// [`InteractiveDeliveryMode::PersistentForeground`].
    pub region: Option<(f64, f64, f64, f64)>,
    pub delivery_mode: InteractiveDeliveryMode,
    /// Post background pointer events the way the background drag does for a
    /// Chromium browser, whose pages take presses and moves only so.
    pub browser_pointer: bool,
    /// Number of batches waiting for the native worker. A full queue returns
    /// backpressure to the caller instead of silently dropping input.
    pub queue_capacity: usize,
}

impl InteractiveInputConfig {
    pub fn persistent_foreground(pid: i32, window_id: u32) -> Self {
        Self {
            pid,
            window_id,
            region: None,
            delivery_mode: InteractiveDeliveryMode::PersistentForeground,
            browser_pointer: false,
            queue_capacity: 32,
        }
    }

    /// A display region (global logical points) with HID delivery.
    pub fn display(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            pid: 0,
            window_id: 0,
            region: Some((x, y, width, height)),
            delivery_mode: InteractiveDeliveryMode::PersistentForeground,
            browser_pointer: false,
            queue_capacity: 32,
        }
    }
}

type Result<T> = std::result::Result<T, InteractiveInputError>;

struct WorkItem {
    batch: InteractiveInputBatch,
    reply: mpsc::Sender<Result<InteractiveInputReceipt>>,
}

/// A persistent, thread-safe handle to one native input worker.
///
/// The worker owns and reuses one `CGEventSource`, pointer-button state, click
/// grouping, and fractional scroll residuals. Native CoreGraphics objects
/// never cross threads.
pub struct InteractiveInputSession {
    sender: Option<SyncSender<WorkItem>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl InteractiveInputSession {
    pub fn open(config: InteractiveInputConfig) -> Result<Self> {
        validate_config(&config)?;
        let capacity = config.queue_capacity.max(1);
        let (sender, receiver) = mpsc::sync_channel(capacity);
        let (ready_tx, ready_rx) = mpsc::channel();
        let worker = thread::Builder::new()
            .name(format!("cua-input-{}-{}", config.pid, config.window_id))
            .spawn(move || run_worker(config, receiver, ready_tx))
            .map_err(|e| InteractiveInputError::Native(e.to_string()))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                sender: Some(sender),
                worker: Mutex::new(Some(worker)),
            }),
            Ok(Err(error)) => {
                let _ = worker.join();
                Err(error)
            }
            Err(_) => {
                let _ = worker.join();
                Err(InteractiveInputError::Closed)
            }
        }
    }

    /// Deliver one ordered batch and wait only until CoreGraphics has accepted
    /// every event. This is a native-dispatch acknowledgement, not application
    /// state verification.
    pub fn dispatch(&self, batch: InteractiveInputBatch) -> Result<InteractiveInputReceipt> {
        validate_batch(&batch)?;
        let (reply, receipt) = mpsc::channel();
        let item = WorkItem { batch, reply };
        let sender = self.sender.as_ref().ok_or(InteractiveInputError::Closed)?;
        match sender.try_send(item) {
            Ok(()) => receipt.recv().map_err(|_| InteractiveInputError::Closed)?,
            Err(TrySendError::Full(_)) => Err(InteractiveInputError::Backpressure),
            Err(TrySendError::Disconnected(_)) => Err(InteractiveInputError::Closed),
        }
    }
}

impl Drop for InteractiveInputSession {
    fn drop(&mut self) {
        // Disconnecting the final sender lets the worker drain accepted input
        // before exiting. No accepted key-up or pointer-up is discarded.
        self.sender.take();
        if let Ok(mut worker) = self.worker.lock() {
            if let Some(worker) = worker.take() {
                let _ = worker.join();
            }
        }
    }
}

fn validate_config(config: &InteractiveInputConfig) -> Result<()> {
    if let Some((x, y, width, height)) = config.region {
        if ![x, y, width, height].iter().all(|v| v.is_finite()) || width <= 0.0 || height <= 0.0 {
            return Err(InteractiveInputError::InvalidTarget(
                "display region must be finite with a positive size".to_owned(),
            ));
        }
        if config.delivery_mode == InteractiveDeliveryMode::Background {
            return Err(InteractiveInputError::WouldRequireActivation(
                "a display region has no window to address background input to".to_owned(),
            ));
        }
        return Ok(());
    }
    if config.pid <= 0 {
        return Err(InteractiveInputError::InvalidTarget(
            "pid must be positive".to_owned(),
        ));
    }
    if config.window_id == 0 {
        return Err(InteractiveInputError::InvalidTarget(
            "window_id must be non-zero".to_owned(),
        ));
    }
    target_window_bounds(config)?;
    Ok(())
}

fn target_window_bounds(config: &InteractiveInputConfig) -> Result<crate::windows::WindowBounds> {
    if let Some((x, y, width, height)) = config.region {
        return Ok(crate::windows::WindowBounds {
            x,
            y,
            width,
            height,
        });
    }
    // Any layer: a dialog can lie above the normal one.
    crate::windows::describe_window(config.window_id)
        .filter(|window| window.pid == config.pid)
        .map(|window| window.bounds)
        .ok_or_else(|| {
            InteractiveInputError::InvalidTarget(format!(
                "window {} is not owned by pid {}",
                config.window_id, config.pid
            ))
        })
}

fn validate_batch(batch: &InteractiveInputBatch) -> Result<()> {
    cua_driver_core::interactive_input::validate_batch(batch).map(|_| ())
}

fn run_worker(
    config: InteractiveInputConfig,
    receiver: Receiver<WorkItem>,
    ready: mpsc::Sender<Result<()>>,
) {
    let source = match CGEventSource::new(CGEventSourceStateID::HIDSystemState) {
        Ok(source) => source,
        Err(_) => {
            let _ = ready.send(Err(InteractiveInputError::Native(
                "CGEventSource::new failed".to_owned(),
            )));
            return;
        }
    };
    let bounds = match target_window_bounds(&config) {
        Ok(bounds) => bounds,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let mut state = NativeInputState::new(config, source, bounds);
    if let Err(error) = state.prepare_target() {
        let _ = ready.send(Err(error));
        return;
    }
    if ready.send(Ok(())).is_err() {
        return;
    }

    for item in receiver {
        let started = Instant::now();
        let result = state
            .dispatch_batch(&item.batch)
            .map(|()| InteractiveInputReceipt {
                through_sequence: item.batch.first_sequence + item.batch.events.len() as u64 - 1,
                event_count: item.batch.events.len(),
                dispatch_micros: started.elapsed().as_micros().min(u64::MAX as u128) as u64,
            });
        let _ = item.reply.send(result);
    }
    state.lift_pen();
}

struct NativeInputState {
    config: InteractiveInputConfig,
    source: CGEventSource,
    pressed_button: Option<PointerButton>,
    /// The last pointer event's position, for a relative move while a button
    /// is held.
    pointer_at: (f64, f64),
    click_group_id: i64,
    /// The click count of the current press: 2 for the second press of a
    /// double click, and so on.
    click_state: i64,
    /// Where and when the last press began, to count multiple clicks.
    last_press: Option<(Instant, CGPoint, PointerButton)>,
    scroll_residual_x: f64,
    scroll_residual_y: f64,
    /// [`natural_scrolling`] when the session opened.
    natural_scrolling: bool,
    bounds: crate::windows::WindowBounds,
    last_bounds_refresh: Instant,
    /// Where the pen is while it is in proximity: a tablet proximity-enter
    /// was posted and its exit has not been.
    pen_near: Option<CGPoint>,
    /// Whether that pen erases.
    pen_erases: bool,
    /// The menu or pop-up of the application that was under the pointer, and
    /// when that was looked up.
    over: Option<(u32, crate::windows::WindowBounds)>,
    over_checked: Option<Instant>,
    /// The web page the pointer was over, if a drag hovers in it, and when
    /// that was looked up.
    page: Option<[f64; 4]>,
    page_checked: Option<Instant>,
    /// The modifier keys that are down, by key code.
    held_modifiers: Vec<(u16, CGEventFlags)>,
    /// A press on the title bar that moves the window so far.
    title_drag: Option<super::title_drag::TitleDrag>,
}

/// Where a pointer event goes: its place on the screen, and the window under
/// it with the place in that window.
struct Aim {
    point: CGPoint,
    local: (f64, f64),
    window: u32,
    origin: (f64, f64),
}

impl NativeInputState {
    fn new(
        config: InteractiveInputConfig,
        source: CGEventSource,
        bounds: crate::windows::WindowBounds,
    ) -> Self {
        Self {
            config,
            source,
            pressed_button: None,
            pointer_at: (0.5, 0.5),
            click_group_id: 1,
            click_state: 1,
            last_press: None,
            scroll_residual_x: 0.0,
            scroll_residual_y: 0.0,
            natural_scrolling: natural_scrolling(),
            bounds,
            last_bounds_refresh: Instant::now(),
            pen_near: None,
            pen_erases: false,
            over: None,
            over_checked: None,
            page: None,
            page_checked: None,
            held_modifiers: Vec::new(),
            title_drag: None,
        }
    }

    fn prepare_target(&self) -> Result<()> {
        // A display has no process to bring forward: input goes wherever
        // the pointer lands, like a physical mouse.
        if self.config.region.is_some() {
            return Ok(());
        }
        // The pointer lands without the keyboard, so an application that
        // never reports its focused window is not refused.
        if self.config.delivery_mode == InteractiveDeliveryMode::PersistentForeground {
            crate::input::skylight::front_window_for_input(
                self.config.pid as libc::pid_t,
                self.config.window_id,
            );
        }
        Ok(())
    }

    fn dispatch_batch(&mut self, batch: &InteractiveInputBatch) -> Result<()> {
        if self.config.region.is_none()
            && self.config.delivery_mode == InteractiveDeliveryMode::PersistentForeground
            && crate::apps::frontmost_pid() != Some(self.config.pid)
        {
            self.prepare_target()?;
        }
        // Between strokes only: a held button belongs to one gesture.
        if !self.is_foreground()
            && self.config.region.is_none()
            && self.pressed_button.is_none()
            && super::drawn::draws_itself(self.config.pid, self.config.window_id)
        {
            super::drawn::enter(self.config.pid, self.config.window_id);
        }
        self.refresh_bounds_if_due()?;
        for event in &batch.events {
            self.dispatch_event(event)?;
        }
        Ok(())
    }

    fn dispatch_event(&mut self, event: &InteractiveInputEvent) -> Result<()> {
        match event {
            InteractiveInputEvent::TextCommit { text } => self.commit_text(text),
            InteractiveInputEvent::Key {
                key,
                state,
                modifiers,
                repeat,
            } => self.key(key, *state, modifiers, *repeat),
            InteractiveInputEvent::Pointer {
                phase,
                button,
                x_normalized,
                y_normalized,
                modifiers,
                pen,
            } => self.pointer(
                *phase,
                *button,
                *x_normalized,
                *y_normalized,
                modifiers,
                *pen,
            ),
            InteractiveInputEvent::RelativeMove {
                delta_x,
                delta_y,
                modifiers,
            } => self.relative_move(*delta_x, *delta_y, modifiers),
            InteractiveInputEvent::Scroll {
                x_normalized,
                y_normalized,
                delta_x,
                delta_y,
                phase,
                momentum_phase,
                precise,
                modifiers,
            } => self.scroll(
                *x_normalized,
                *y_normalized,
                *delta_x,
                *delta_y,
                *phase,
                *momentum_phase,
                *precise,
                modifiers,
            ),
            InteractiveInputEvent::Magnify {
                x_normalized,
                y_normalized,
                amount,
                phase,
                modifiers,
            } => self.touch(
                MAGNIFY_SUBTYPE,
                GESTURE_ZOOM_FIELD,
                (*x_normalized, *y_normalized),
                *amount,
                *phase,
                modifiers,
            ),
            InteractiveInputEvent::Rotate {
                x_normalized,
                y_normalized,
                degrees,
                phase,
                modifiers,
            } => self.touch(
                ROTATE_SUBTYPE,
                GESTURE_ROTATION_FIELD,
                (*x_normalized, *y_normalized),
                *degrees,
                *phase,
                modifiers,
            ),
        }
    }

    /// A trackpad pinch or rotation step: a gesture event whose subtype
    /// AppKit turns into a magnify or rotate event, as a trackpad's are.
    fn touch(
        &mut self,
        subtype: i64,
        value_field: u32,
        (x, y): (f64, f64),
        value: f64,
        phase: GesturePhase,
        modifiers: &[Modifier],
    ) -> Result<()> {
        let Aim { point, local: window_local, window, .. } = self.aim(x, y)?;
        let event = CGEvent::new(self.source.clone())
            .map_err(|_| native("gesture event creation failed"))?;
        unsafe {
            CGEventSetType(event.as_ptr().cast(), GESTURE_EVENT_TYPE);
            CGEventSetLocation(event.as_ptr().cast(), point.x, point.y);
        }
        event.set_integer_value_field(GESTURE_SUBTYPE_FIELD, subtype);
        event.set_double_value_field(value_field, value);
        event.set_integer_value_field(GESTURE_PHASE_FIELD, scroll_phase_value(phase));
        event.set_flags(self.flags(modifiers));
        if self.is_foreground() {
            event.post(CGEventTapLocation::HID);
        } else {
            super::mouse::post_mouse_event(
                self.config.pid,
                &event,
                Some(window_local),
                Some(window),
                // The field this fills holds the event's time.
                Some(event_time()),
                0,
                0,
                0,
            );
        }
        Ok(())
    }

    fn commit_text(&self, text: &str) -> Result<()> {
        for chunk in text_event_chunks(text) {
            let down = CGEvent::new_keyboard_event(self.source.clone(), 0, true)
                .map_err(|_| native("keyboard down creation failed"))?;
            down.set_string_from_utf16_unchecked(&chunk);
            down.set_flags(CGEventFlags::CGEventFlagNull);
            self.post_keyboard(&down);

            let up = CGEvent::new_keyboard_event(self.source.clone(), 0, false)
                .map_err(|_| native("keyboard up creation failed"))?;
            up.set_string_from_utf16_unchecked(&chunk);
            up.set_flags(CGEventFlags::CGEventFlagNull);
            self.post_keyboard(&up);
        }
        Ok(())
    }

    /// The modifiers an event names and those held down as keys.
    fn flags(&self, modifiers: &[Modifier]) -> CGEventFlags {
        modifier_flags(modifiers) | self.held_modifiers.iter().fold(CGEventFlags::CGEventFlagNull, |all, (_, flag)| all | *flag)
    }

    fn key(&mut self, key: &str, state: KeyState, modifiers: &[Modifier], repeat: bool) -> Result<()> {
        let key_code = interactive_key_code(key)
            .map_err(|error| InteractiveInputError::InvalidBatch(error.to_string()))?;
        if let Some(flag) = key_modifier(key_code) {
            // Its own event already says that it is down, or no longer is.
            self.held_modifiers.retain(|(held, _)| *held != key_code);
            if state == KeyState::Down {
                self.held_modifiers.push((key_code, flag));
            }
        }
        let event =
            CGEvent::new_keyboard_event(self.source.clone(), key_code, state == KeyState::Down)
                .map_err(|_| native("keyboard event creation failed"))?;
        event.set_flags(self.flags(modifiers));
        // AppKit drops the repeat of a key that is not down on the keyboard.
        let repeat = repeat && self.is_foreground();
        event.set_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT, i64::from(repeat));
        self.post_keyboard(&event);
        Ok(())
    }

    fn pointer(
        &mut self,
        phase: PointerPhase,
        button: Option<PointerButton>,
        x_normalized: f64,
        y_normalized: f64,
        modifiers: &[Modifier],
        pen: Option<Pen>,
    ) -> Result<()> {
        let Aim { point, local: window_local, window, origin } = self.aim(x_normalized, y_normalized)?;
        self.pointer_at = (x_normalized, y_normalized);
        // A menu that the press opened looks for the real pointer when the
        // button comes up. It takes a click on the item.
        if phase == PointerPhase::Up && self.pressed_button.is_some() && window != self.config.window_id {
            self.pointer(PointerPhase::Down, button, x_normalized, y_normalized, modifiers, None)?;
            std::thread::sleep(MENU_CLICK);
        }
        if self.moves_title(phase, button, window, (point.x, point.y)) {
            return Ok(());
        }
        // A pen that is turned round leaves and comes back with its eraser.
        let erases = pen.is_some_and(|pen| pen.eraser);
        if self.pen_near.is_some() && (pen.is_none() || erases != self.pen_erases) {
            self.pen_proximity(point, false)?;
        }
        if pen.is_some() && self.pen_near.is_none() {
            self.pen_erases = erases;
            self.pen_proximity(point, true)?;
        }
        if pen.is_some() {
            self.pen_near = Some(point);
        }
        // A lifted pen presses with nothing.
        let pen = pen.map(|pen| Pen {
            pressure: if phase == PointerPhase::Up {
                0.0
            } else {
                pen.pressure
            },
            ..pen
        });
        let effective_button = button
            .or(self.pressed_button)
            .unwrap_or(PointerButton::Left);
        let (event_type, cg_button) =
            if phase == PointerPhase::Move && button.is_none() && self.pressed_button.is_none() {
                // See `hover::page_takes_hover`.
                let kind = match self.over_page(window, (point.x, point.y)) {
                    true => CGEventType::LeftMouseDragged,
                    false => CGEventType::MouseMoved,
                };
                (kind, CGMouseButton::Left)
            } else {
                pointer_event_type(phase, effective_button)
            };
        let event = CGEvent::new_mouse_event(self.source.clone(), event_type, point, cg_button)
            .map_err(|_| native("pointer event creation failed"))?;
        event.set_flags(self.flags(modifiers));

        if phase == PointerPhase::Down {
            // What is under the pointer now may not be what was pressed last.
            self.page_checked = None;
            self.pressed_button = Some(effective_button);
            self.click_group_id = self.click_group_id.wrapping_add(1).max(1);
            self.click_state = match self.last_press {
                Some((at, from, button))
                    if button == effective_button
                        && at.elapsed() <= MULTI_CLICK_INTERVAL
                        && (from.x - point.x).hypot(from.y - point.y) <= MULTI_CLICK_DISTANCE =>
                {
                    (self.click_state + 1).min(3)
                }
                _ => 1,
            };
            self.last_press = Some((Instant::now(), point, effective_button));
        }
        if matches!(phase, PointerPhase::Down | PointerPhase::Up) {
            event.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, self.click_state);
        }
        if let Some(pen) = pen {
            write_pen(&event, pen);
        }
        stamp_time(&event);
        if self.config.browser_pointer && !self.is_foreground() {
            super::mouse::post_browser_pointer(
                &self.source,
                self.config.pid,
                window,
                (event_type as u32 != CGEventType::MouseMoved as u32).then_some(event_type),
                (cg_button, pointer_button_number(effective_button)),
                (point.x, point.y),
                origin,
                self.click_group_id,
                if self.pressed_button.is_some() || phase != PointerPhase::Move {
                    self.click_state.max(1)
                } else {
                    0
                },
                self.flags(modifiers),
                |event| {
                    if let Some(pen) = pen {
                        write_pen(event, pen);
                    }
                    stamp_time(event);
                },
            )
            .map_err(|error| native(&error.to_string()))?;
            if matches!(phase, PointerPhase::Up | PointerPhase::Cancel) {
                self.pressed_button = None;
            }
            return Ok(());
        }
        self.post_pointer(
            &event,
            window,
            window_local,
            effective_button,
            matches!(phase, PointerPhase::Down | PointerPhase::Up),
            pen.is_some(),
        );
        if matches!(phase, PointerPhase::Up | PointerPhase::Cancel) {
            self.pressed_button = None;
        }
        Ok(())
    }

    /// A mouse movement that carries only its distance. It is placed where a
    /// held button is, else at the real pointer (foreground) or the middle of
    /// the window (background), so the pointer does not move.
    fn relative_move(&mut self, delta_x: i32, delta_y: i32, modifiers: &[Modifier]) -> Result<()> {
        let (point, window_local) = match self.pressed_button {
            Some(_) => self.resolve_point(self.pointer_at.0, self.pointer_at.1)?,
            None if self.is_foreground() => {
                let (x, y) = pointer_location().ok_or_else(|| native("the pointer cannot be read"))?;
                (CGPoint::new(x, y), (x - self.bounds.x, y - self.bounds.y))
            }
            None => self.resolve_point(0.5, 0.5)?,
        };
        let (event_type, cg_button) = match self.pressed_button {
            Some(button) => pointer_event_type(PointerPhase::Move, button),
            None => (CGEventType::MouseMoved, CGMouseButton::Left),
        };
        let event = CGEvent::new_mouse_event(self.source.clone(), event_type, point, cg_button)
            .map_err(|_| native("pointer event creation failed"))?;
        event.set_flags(self.flags(modifiers));
        event.set_integer_value_field(EventField::MOUSE_EVENT_DELTA_X, i64::from(delta_x));
        event.set_integer_value_field(EventField::MOUSE_EVENT_DELTA_Y, i64::from(delta_y));
        let button = self.pressed_button.unwrap_or(PointerButton::Left);
        self.post_pointer(&event, self.config.window_id, window_local, button, false, false);
        Ok(())
    }

    /// Bring a drawing-tablet pen into proximity or take it away, as a
    /// tablet does before and after the pen's points. Applications such as
    /// Blender read pressure only from a pen they saw enter.
    fn pen_proximity(&mut self, point: CGPoint, enter: bool) -> Result<()> {
        let event = CGEvent::new(self.source.clone())
            .map_err(|_| native("tablet proximity event creation failed"))?;
        unsafe {
            CGEventSetType(event.as_ptr().cast(), TABLET_PROXIMITY_EVENT_TYPE);
            CGEventSetLocation(event.as_ptr().cast(), point.x, point.y);
        }
        for (field, value) in [
            (TABLET_PROXIMITY_DEVICE_ID_FIELD, PEN_DEVICE_ID),
            (TABLET_PROXIMITY_POINTER_TYPE_FIELD, if self.pen_erases { ERASER_POINTER_TYPE } else { PEN_POINTER_TYPE }),
            (TABLET_PROXIMITY_CAPABILITY_FIELD, PEN_CAPABILITIES),
            (TABLET_PROXIMITY_ENTER_FIELD, i64::from(enter)),
        ] {
            event.set_integer_value_field(field, value);
        }
        stamp_time(&event);
        if self.is_foreground() {
            event.post(CGEventTapLocation::HID);
        } else {
            super::mouse::post_to_window(self.config.pid, self.config.window_id, &event);
        }
        self.pen_near = enter.then_some(point);
        Ok(())
    }

    /// Take a pen still in proximity away, where it last was.
    fn lift_pen(&mut self) {
        if let Some(point) = self.pen_near {
            let _ = self.pen_proximity(point, false);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn scroll(
        &mut self,
        x_normalized: f64,
        y_normalized: f64,
        delta_x: f64,
        delta_y: f64,
        phase: GesturePhase,
        momentum_phase: GesturePhase,
        precise: bool,
        modifiers: &[Modifier],
    ) -> Result<()> {
        let Aim { point, local: window_local, window, .. } = self.aim(x_normalized, y_normalized)?;
        self.scroll_residual_x += delta_x;
        self.scroll_residual_y += delta_y;
        let integral_x = extract_integral(&mut self.scroll_residual_x);
        let integral_y = extract_integral(&mut self.scroll_residual_y);

        // Preserve zero-delta phase transitions. AppKit uses the ended/cancelled
        // event to stop momentum and rubber-banding even when its delta is zero.
        if integral_x == 0
            && integral_y == 0
            && phase == GesturePhase::None
            && momentum_phase == GesturePhase::None
        {
            return Ok(());
        }

        let units = if precise {
            ScrollEventUnit::PIXEL
        } else {
            ScrollEventUnit::LINE
        };
        let event =
            CGEvent::new_scroll_event(self.source.clone(), units, 2, integral_y, integral_x, 0)
                .map_err(|_| native("scroll event creation failed"))?;
        event.set_integer_value_field(
            EventField::SCROLL_WHEEL_EVENT_IS_CONTINUOUS,
            i64::from(precise),
        );
        event.set_integer_value_field(SCROLL_PHASE_FIELD, scroll_phase_value(phase));
        event.set_integer_value_field(
            SCROLL_MOMENTUM_PHASE_FIELD,
            momentum_phase_value(momentum_phase),
        );
        event.set_integer_value_field(
            SCROLL_DIRECTION_INVERTED_FIELD,
            i64::from(self.natural_scrolling),
        );
        event.set_flags(self.flags(modifiers));
        unsafe { CGEventSetLocation(event.as_ptr().cast(), point.x, point.y) };

        if self.is_foreground() {
            event.post(CGEventTapLocation::HID);
        } else {
            super::mouse::post_mouse_event(
                self.config.pid,
                &event,
                Some(window_local),
                Some(window),
                // The field this fills holds the event's time.
                Some(event_time()),
                0,
                0,
                0,
            );
        }
        Ok(())
    }

    fn resolve_point(&self, x: f64, y: f64) -> Result<(CGPoint, (f64, f64))> {
        let local = (x * self.bounds.width, y * self.bounds.height);
        Ok((
            CGPoint::new(self.bounds.x + local.0, self.bounds.y + local.1),
            local,
        ))
    }

    /// The place `(x, y)` of the session's window, in the menu or pop-up of the
    /// application that lies over it there, as a person's pointer finds it.
    ///
    /// Background events name their window, so without this they reach the
    /// window below. A held button belongs to the window it went down in: then
    /// only an open menu counts, which a press may have brought up.
    fn aim(&mut self, x: f64, y: f64) -> Result<Aim> {
        let (point, local) = self.resolve_point(x, y)?;
        let held = self.pressed_button.is_some();
        if !self.is_foreground() && self.config.region.is_none() {
            let inside = |b: &crate::windows::WindowBounds| {
                point.x >= b.x && point.x < b.x + b.width && point.y >= b.y && point.y < b.y + b.height
            };
            let due = self.over_checked.is_none_or(|at| at.elapsed() >= OVER_CHECK);
            if due || (!held && self.over.as_ref().is_some_and(|(_, bounds)| !inside(bounds))) {
                self.over = crate::windows::same_app_surface_over(
                    self.config.pid,
                    self.config.window_id,
                    point.x,
                    point.y,
                )
                .filter(|over| !held || over.layer == MENU_LAYER)
                .map(|over| (over.window_id, over.bounds));
                self.over_checked = Some(Instant::now());
            }
            if let Some((window, bounds)) = self.over.as_ref().filter(|(_, bounds)| inside(bounds)) {
                return Ok(Aim {
                    point,
                    local: (point.x - bounds.x, point.y - bounds.y),
                    window: *window,
                    origin: (bounds.x, bounds.y),
                });
            }
        }
        Ok(Aim { point, local, window: self.config.window_id, origin: (self.bounds.x, self.bounds.y) })
    }

    /// Whether a page under `point` in the background takes a drag event with
    /// no button held for a move.
    fn over_page(&mut self, window: u32, point: (f64, f64)) -> bool {
        if self.is_foreground() || self.config.browser_pointer || self.config.region.is_some() {
            return false;
        }
        let inside = self.page.is_some_and(|[x, y, width, height]| {
            point.0 >= x && point.0 < x + width && point.1 >= y && point.1 < y + height
        });
        let recent = self.page_checked.is_some_and(|at| at.elapsed() < PAGE_CHECK);
        if !(recent && (inside || self.page.is_none())) {
            self.page = super::hover::page_takes_hover(self.config.pid, window, point);
            self.page_checked = Some(Instant::now());
            return self.page.is_some();
        }
        inside
    }

    /// Whether a drag by the title bar takes this event: the window moves, and
    /// the application gets only the press and its end, as with a real pointer.
    fn moves_title(
        &mut self,
        phase: PointerPhase,
        button: Option<PointerButton>,
        window: u32,
        point: (f64, f64),
    ) -> bool {
        match phase {
            PointerPhase::Down => {
                self.title_drag = (!self.is_foreground()
                    && self.config.region.is_none()
                    && window == self.config.window_id
                    && button.is_none_or(|button| button == PointerButton::Left))
                .then(|| {
                    super::title_drag::TitleDrag::begin(self.config.pid, window, &self.bounds, point)
                })
                .flatten();
                false
            }
            PointerPhase::Move => {
                self.title_drag.as_mut().is_some_and(|drag| drag.to(point))
            }
            PointerPhase::Up | PointerPhase::Cancel => {
                self.title_drag = None;
                false
            }
        }
    }

    fn refresh_bounds_if_due(&mut self) -> Result<()> {
        // Window enumeration is substantially more expensive than event
        // creation. A short cache preserves resize responsiveness without
        // putting a WindowServer round trip on every pointer sample.
        // Places of a title bar drag count from where the window was.
        if self.config.region.is_none()
            && self.title_drag.is_none()
            && self.last_bounds_refresh.elapsed() >= Duration::from_millis(100)
        {
            self.bounds = target_window_bounds(&self.config)?;
            self.last_bounds_refresh = Instant::now();
        }
        Ok(())
    }

    fn post_keyboard(&self, event: &CGEvent) {
        if self.is_foreground() {
            event.post(CGEventTapLocation::HID);
        } else {
            super::keyboard::post_keyboard_event(self.config.pid, event);
        }
    }

    fn post_pointer(
        &self,
        event: &CGEvent,
        window: u32,
        window_local: (f64, f64),
        button: PointerButton,
        click: bool,
        pen: bool,
    ) {
        if self.is_foreground() {
            event.post(CGEventTapLocation::HID);
        } else {
            super::mouse::post_mouse_event(
                self.config.pid,
                event,
                Some(window_local),
                Some(window),
                // The field this fills holds the event's time.
                Some(event_time()),
                if click { self.click_state.max(1) } else { 0 },
                pointer_button_number(button),
                match (pen, click) {
                    (true, _) => TABLET_POINT_SUBTYPE,
                    (false, true) => 3,
                    (false, false) => 0,
                },
            );
        }
    }

    fn is_foreground(&self) -> bool {
        self.config.delivery_mode == InteractiveDeliveryMode::PersistentForeground
    }
}

/// Where the real pointer is, in global display points.
pub fn pointer_location() -> Option<(f64, f64)> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).ok()?;
    let location = CGEvent::new(source).ok()?.location();
    Some((location.x, location.y))
}

fn modifier_flags(modifiers: &[Modifier]) -> CGEventFlags {
    modifiers
        .iter()
        .fold(CGEventFlags::CGEventFlagNull, |flags, modifier| {
            flags
                | match modifier {
                    Modifier::Command => CGEventFlags::CGEventFlagCommand,
                    Modifier::Shift => CGEventFlags::CGEventFlagShift,
                    Modifier::Option => CGEventFlags::CGEventFlagAlternate,
                    Modifier::Control => CGEventFlags::CGEventFlagControl,
                    Modifier::Function => CGEventFlags::CGEventFlagSecondaryFn,
                }
        })
}

/// The modifier that the key with `key_code` is, with the bit that says on
/// which side of the keyboard it is (`NX_DEVICELSHIFTKEYMASK` and so on).
fn key_modifier(key_code: u16) -> Option<CGEventFlags> {
    let (flag, side) = match key_code {
        54 => (CGEventFlags::CGEventFlagCommand, 0x10),
        55 => (CGEventFlags::CGEventFlagCommand, 0x08),
        56 => (CGEventFlags::CGEventFlagShift, 0x02),
        60 => (CGEventFlags::CGEventFlagShift, 0x04),
        58 => (CGEventFlags::CGEventFlagAlternate, 0x20),
        61 => (CGEventFlags::CGEventFlagAlternate, 0x40),
        59 => (CGEventFlags::CGEventFlagControl, 0x01),
        62 => (CGEventFlags::CGEventFlagControl, 0x2000),
        63 => (CGEventFlags::CGEventFlagSecondaryFn, 0),
        _ => return None,
    };
    Some(CGEventFlags::from_bits_retain(flag.bits() | side))
}

fn pointer_event_type(phase: PointerPhase, button: PointerButton) -> (CGEventType, CGMouseButton) {
    match (phase, button) {
        (PointerPhase::Down, PointerButton::Left) => {
            (CGEventType::LeftMouseDown, CGMouseButton::Left)
        }
        (PointerPhase::Up | PointerPhase::Cancel, PointerButton::Left) => {
            (CGEventType::LeftMouseUp, CGMouseButton::Left)
        }
        (PointerPhase::Move, PointerButton::Left) => {
            (CGEventType::LeftMouseDragged, CGMouseButton::Left)
        }
        (PointerPhase::Down, PointerButton::Right) => {
            (CGEventType::RightMouseDown, CGMouseButton::Right)
        }
        (PointerPhase::Up | PointerPhase::Cancel, PointerButton::Right) => {
            (CGEventType::RightMouseUp, CGMouseButton::Right)
        }
        (PointerPhase::Move, PointerButton::Right) => {
            (CGEventType::RightMouseDragged, CGMouseButton::Right)
        }
        // The side buttons differ from the middle one by their number only.
        (PointerPhase::Down, _) => (CGEventType::OtherMouseDown, CGMouseButton::Center),
        (PointerPhase::Up | PointerPhase::Cancel, _) => {
            (CGEventType::OtherMouseUp, CGMouseButton::Center)
        }
        (PointerPhase::Move, _) => (CGEventType::OtherMouseDragged, CGMouseButton::Center),
    }
}

fn pointer_button_number(button: PointerButton) -> i64 {
    match button {
        PointerButton::Left => 0,
        PointerButton::Right => 1,
        PointerButton::Middle => 2,
        PointerButton::Back => 3,
        PointerButton::Forward => 4,
    }
}

fn text_event_chunks(text: &str) -> Vec<Vec<u16>> {
    let mut chunks = Vec::new();
    let mut current = Vec::with_capacity(TEXT_EVENT_UTF16_UNITS);
    for character in text.chars() {
        let mut encoded = [0_u16; 2];
        let units = character.encode_utf16(&mut encoded);
        if !current.is_empty() && current.len() + units.len() > TEXT_EVENT_UTF16_UNITS {
            chunks.push(std::mem::take(&mut current));
            current = Vec::with_capacity(TEXT_EVENT_UTF16_UNITS);
        }
        current.extend_from_slice(units);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

fn scroll_phase_value(phase: GesturePhase) -> i64 {
    match phase {
        GesturePhase::None => 0,
        GesturePhase::MayBegin => 128,
        GesturePhase::Began => 1,
        GesturePhase::Changed => 2,
        GesturePhase::Ended => 4,
        GesturePhase::Cancelled => 8,
    }
}

fn momentum_phase_value(phase: GesturePhase) -> i64 {
    match phase {
        GesturePhase::None => 0,
        GesturePhase::Began | GesturePhase::MayBegin => 1,
        GesturePhase::Changed => 2,
        GesturePhase::Ended | GesturePhase::Cancelled => 3,
    }
}

/// How long the menu or pop-up under the pointer is taken for the same.
const OVER_CHECK: Duration = Duration::from_millis(40);
/// How long a web page, or none, is taken to be where it was.
const PAGE_CHECK: Duration = Duration::from_millis(300);
/// How long a click on a menu's item is held.
const MENU_CLICK: Duration = Duration::from_millis(20);
/// `kCGPopUpMenuWindowLevel`.
const MENU_LAYER: i32 = 101;

fn native(message: &str) -> InteractiveInputError {
    InteractiveInputError::Native(message.to_owned())
}

extern "C" {
    fn CGEventSetLocation(event: *mut std::ffi::c_void, x: f64, y: f64);
    fn CGEventSetType(event: *mut std::ffi::c_void, kind: u32);
    fn CGEventSetTimestamp(event: *mut std::ffi::c_void, nanoseconds: u64);
    fn clock_gettime_nsec_np(clock: libc::clockid_t) -> u64;
}

/// The time of an event a device makes now, in nanoseconds. One posted to a
/// process keeps the time it was made with, which is 0, and brushes that
/// follow the speed of the hand read it.
pub(super) fn event_time() -> i64 {
    unsafe { clock_gettime_nsec_np(libc::CLOCK_UPTIME_RAW) as i64 }
}

pub(super) fn stamp_time(event: &CGEvent) {
    unsafe { CGEventSetTimestamp(event.as_ptr().cast(), event_time() as u64) };
}

/// Make `event` a point of the pen.
fn write_pen(event: &CGEvent, pen: Pen) {
    event.set_integer_value_field(EventField::MOUSE_EVENT_SUB_TYPE, TABLET_POINT_SUBTYPE);
    event.set_integer_value_field(TABLET_POINT_DEVICE_ID_FIELD, PEN_DEVICE_ID);
    for (field, value) in [
        (EventField::MOUSE_EVENT_PRESSURE, pen.pressure),
        (TABLET_POINT_PRESSURE_FIELD, pen.pressure),
        (TABLET_POINT_TILT_X_FIELD, pen.tilt.0),
        (TABLET_POINT_TILT_Y_FIELD, pen.tilt.1),
        (TABLET_POINT_ROTATION_FIELD, pen.rotation),
    ] {
        event.set_double_value_field(field, value);
    }
}

/// `kCGEventTabletProximity`, and the mouse-event subtype of a pen point.
const TABLET_PROXIMITY_EVENT_TYPE: u32 = 24;
const TABLET_POINT_SUBTYPE: i64 = 1;
/// `kCGTabletEventPointPressure`, `…TiltX`, `…TiltY`, `…Rotation` and
/// `…DeviceID`.
const TABLET_POINT_PRESSURE_FIELD: u32 = 19;
const TABLET_POINT_TILT_X_FIELD: u32 = 20;
const TABLET_POINT_TILT_Y_FIELD: u32 = 21;
const TABLET_POINT_ROTATION_FIELD: u32 = 22;
const TABLET_POINT_DEVICE_ID_FIELD: u32 = 24;
/// `kCGTabletProximityEventDeviceID`, `…CapabilityMask`, `…PointerType` and
/// `…EnterProximity`.
const TABLET_PROXIMITY_DEVICE_ID_FIELD: u32 = 31;
const TABLET_PROXIMITY_CAPABILITY_FIELD: u32 = 36;
const TABLET_PROXIMITY_POINTER_TYPE_FIELD: u32 = 37;
const TABLET_PROXIMITY_ENTER_FIELD: u32 = 38;
/// The one pen DSH draws with: its device id, `NSPointingDeviceTypePen`,
/// and the capabilities of its id, position, buttons, tilt, pressure and
/// rotation.
const PEN_DEVICE_ID: i64 = 0x4453;
const PEN_POINTER_TYPE: i64 = 1;
/// `NSPointingDeviceTypeEraser`.
const ERASER_POINTER_TYPE: i64 = 3;
const PEN_CAPABILITIES: i64 =
    0x0001 | 0x0002 | 0x0004 | 0x0040 | 0x0080 | 0x0100 | 0x0400 | 0x2000;

/// `NSEventTypeGesture`: the container type of trackpad gestures. Its
/// subtype field says which gesture AppKit makes of it.
const GESTURE_EVENT_TYPE: u32 = 29;
const GESTURE_SUBTYPE_FIELD: u32 = 110;
/// Subtypes AppKit reads as `NSEventTypeMagnify` and `NSEventTypeRotate`.
const MAGNIFY_SUBTYPE: i64 = 8;
const ROTATE_SUBTYPE: i64 = 5;
const GESTURE_ZOOM_FIELD: u32 = 113;
const GESTURE_ROTATION_FIELD: u32 = 114;
/// Takes the scroll phase values: began 1, changed 2, ended 4.
const GESTURE_PHASE_FIELD: u32 = 132;

/// Key code for a key name sent by a viewer.
///
/// The tool key table treats `delete` as Backspace, which is right for an
/// agent's `press_key`. A person's live keystrokes arrive with the DOM key
/// names, where `Delete` is forward delete and `Backspace` is its own key, so
/// `delete` resolves to the forward-delete key here.
fn interactive_key_code(key: &str) -> anyhow::Result<u16> {
    if key.trim().eq_ignore_ascii_case("delete") {
        return super::keyboard::key_name_to_code("forward_delete");
    }
    if let Some(base) = super::keyboard::shifted_symbol_base(key) {
        anyhow::bail!("Key {key:?} needs Shift. Use {base:?} with Shift, or use press_key.");
    }
    super::keyboard::key_name_to_code(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_modifier_key_says_which_side_it_is_on() {
        let bits = |code| key_modifier(code).map(|flag| flag.bits());
        assert_eq!(bits(56), Some(CGEventFlags::CGEventFlagShift.bits() | 0x02));
        assert_eq!(bits(60), Some(CGEventFlags::CGEventFlagShift.bits() | 0x04));
        assert_eq!(bits(54), Some(CGEventFlags::CGEventFlagCommand.bits() | 0x10));
        assert_eq!((bits(0), bits(57)), (None, None));
    }

    #[test]
    fn the_side_buttons_are_the_fourth_and_fifth() {
        for (button, number) in [(PointerButton::Back, 3), (PointerButton::Forward, 4)] {
            assert_eq!(pointer_button_number(button), number);
            let (kind, _) = pointer_event_type(PointerPhase::Down, button);
            assert_eq!(kind as u32, CGEventType::OtherMouseDown as u32);
        }
    }

    #[test]
    fn display_regions_need_foreground_delivery() {
        let mut config = InteractiveInputConfig::display(0.0, 0.0, 1024.0, 768.0);
        assert!(validate_config(&config).is_ok());
        config.delivery_mode = InteractiveDeliveryMode::Background;
        assert!(matches!(
            validate_config(&config),
            Err(InteractiveInputError::WouldRequireActivation(_))
        ));
        let empty = InteractiveInputConfig::display(0.0, 0.0, 0.0, 768.0);
        assert!(matches!(
            validate_config(&empty),
            Err(InteractiveInputError::InvalidTarget(_))
        ));
    }

    #[test]
    fn display_regions_map_normalized_points_to_global_points() {
        // A secondary display left of the main one, at 1440x900 points.
        let config = InteractiveInputConfig::display(-1440.0, 0.0, 1440.0, 900.0);
        let bounds = target_window_bounds(&config).unwrap();
        let source = CGEventSource::new(CGEventSourceStateID::Private).unwrap();
        let state = NativeInputState::new(config, source, bounds);
        let (point, local) = state.resolve_point(0.5, 0.25).unwrap();
        assert_eq!((point.x, point.y), (-720.0, 225.0));
        assert_eq!(local, (720.0, 225.0));
        assert!(state.is_foreground());
        assert!(
            state.prepare_target().is_ok(),
            "a display activates nothing"
        );
    }

    #[test]
    fn a_viewers_delete_key_is_forward_delete_and_backspace_stays_backspace() {
        assert_eq!(interactive_key_code("delete").unwrap(), 117);
        assert_eq!(interactive_key_code("Delete").unwrap(), 117);
        assert_eq!(interactive_key_code("backspace").unwrap(), 51);
        assert_eq!(interactive_key_code("enter").unwrap(), 36);
        assert_eq!(interactive_key_code("KP_Enter").unwrap(), 76);
    }

    #[test]
    fn raw_key_events_do_not_add_an_implicit_modifier() {
        let error = interactive_key_code("PLUS").unwrap_err().to_string();
        assert!(error.contains("needs Shift"), "{error}");
        assert!(error.contains("\"=\""), "{error}");
        assert_eq!(interactive_key_code("=").unwrap(), 24);
    }

    #[test]
    fn maps_native_scroll_phases() {
        assert_eq!(scroll_phase_value(GesturePhase::MayBegin), 128);
        assert_eq!(scroll_phase_value(GesturePhase::Began), 1);
        assert_eq!(scroll_phase_value(GesturePhase::Changed), 2);
        assert_eq!(scroll_phase_value(GesturePhase::Ended), 4);
        assert_eq!(momentum_phase_value(GesturePhase::Changed), 2);
        assert_eq!(momentum_phase_value(GesturePhase::Ended), 3);
    }

    #[test]
    fn text_chunks_do_not_split_surrogate_pairs() {
        let chunks = text_event_chunks(&format!("{}😀", "a".repeat(19)));
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].len(), 19);
        assert_eq!(chunks[1], "😀".encode_utf16().collect::<Vec<_>>());
    }
}
