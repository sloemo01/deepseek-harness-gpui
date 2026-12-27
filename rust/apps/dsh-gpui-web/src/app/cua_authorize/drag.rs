//! Outbound file drag for the helper-application chip.
//!
//! GPUI has no outbound drag, so the macOS path calls AppKit directly: the
//! session starts from the window's content view with an NSDraggingItem whose
//! pasteboard writer is the helper's NSURL (which writes public.file-url), and
//! the dragging image is the icon AppKit reports for that bundle. Every AppKit
//! entry point is a raw objc_msgSend declared here; the app crate may not take
//! objc, cocoa or raw-window-handle as dependencies.
//!
//! Off macOS the chip is not draggable and begin_file_drag reports false.

use gpui::{Pixels, Point, Window};

/// Pointer travel that turns a press on the chip into a drag, in px. A plain
/// click stays a click.
pub(super) const DRAG_THRESHOLD_PX: f32 = 4.0;

/// The press a chip drag starts from, armed on mouse down.
#[derive(Default)]
pub(super) struct PressArm {
    origin: Option<Point<Pixels>>,
}

impl PressArm {
    /// Remember where the button went down.
    pub(super) fn arm(&mut self, origin: Point<Pixels>) {
        self.origin = Some(origin);
    }

    /// Forget the armed press, after a release or a started drag.
    pub(super) fn clear(&mut self) {
        self.origin = None;
    }

    /// Whether this move crossed the threshold; the press is consumed when it did.
    pub(super) fn take_past_threshold(&mut self, position: Point<Pixels>) -> bool {
        let Some(origin) = self.origin else {
            return false;
        };
        let dx = f32::from(position.x) - f32::from(origin.x);
        let dy = f32::from(position.y) - f32::from(origin.y);
        if dx * dx + dy * dy < DRAG_THRESHOLD_PX * DRAG_THRESHOLD_PX {
            return false;
        }
        self.origin = None;
        true
    }
}

/// Remember where chip `slot` is drawn. A press on it while another
/// application is in front leaves the window where it is, so the list that
/// takes the drop stays in view.
#[cfg(target_os = "macos")]
pub(super) fn keep_behind(slot: usize, bounds: gpui::Bounds<Pixels>, window: &Window) {
    macos::keep_behind(slot, bounds, f32::from(window.viewport_size().height));
}

/// Only macOS raises a window at the start of a drag.
#[cfg(not(target_os = "macos"))]
pub(super) fn keep_behind(_slot: usize, _bounds: gpui::Bounds<Pixels>, _window: &Window) {}

/// Start one AppKit file drag of the helper application that contains path.
///
/// Returns false when no live gesture exists, the path is not an existing
/// bundle, or the platform has no outbound drag.
#[cfg(target_os = "macos")]
pub(super) fn begin_file_drag(window: &Window, path: &str, position: Point<Pixels>) -> bool {
    let Some(application) = super::bundle::existing_application(path) else {
        log::warn!("the application is not a folder on disk: {path}");
        return false;
    };
    let viewport_height = f32::from(window.viewport_size().height);
    // SAFETY: called on the gpui main thread inside AppKit's own event
    // dispatch, so the shared application and the current event are live for the duration of the call.
    let started = unsafe { macos::begin(&application.to_string_lossy(), viewport_height, position) };
    if !started {
        log::warn!("the helper drag could not start; the chip is presented without a gesture");
    }
    started
}

/// Off macOS the chip carries no drag handlers that can start a session.
#[cfg(not(target_os = "macos"))]
pub(super) fn begin_file_drag(_window: &Window, _path: &str, _position: Point<Pixels>) -> bool {
    false
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::sync::{Mutex, Once, OnceLock};

    use gpui::{Pixels, Point};

    /// Opaque Objective-C object, class and selector handles.
    type Id = *mut c_void;
    type Sel = *mut c_void;
    type Class = *mut c_void;

    /// Side of the square dragging image, in points.
    const DRAG_IMAGE_POINTS: f64 = 32.0;
    /// NSDragOperation copy, link and generic.
    const DRAG_OPERATIONS: usize = 1 | 2 | 4;
    /// The dragging source's only class; AppKit requires one per session.
    const SOURCE_CLASS: &CStr = c"DSHCuaFileDragSource";

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSRect {
        origin: NSPoint,
        size: NSSize,
    }

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Class;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
        fn objc_allocateClassPair(superclass: Class, name: *const c_char, extra: usize) -> Class;
        fn objc_registerClassPair(class: Class);
        fn class_addMethod(
            class: Class,
            name: Sel,
            imp: *const c_void,
            types: *const c_char,
        ) -> bool;
    }

    /// The address of objc_msgSend, retyped per call site.
    fn send_address() -> *const () {
        let send: unsafe extern "C" fn() = objc_msgSend;
        send as *const ()
    }

    /// SAFETY: F must be the exact signature of the message being sent.
    unsafe fn cast<F>(address: *const ()) -> F {
        unsafe { std::mem::transmute_copy(&address) }
    }

    /// SAFETY: name must be a selector the receiver answers.
    unsafe fn selector(name: &CStr) -> Sel {
        unsafe { sel_registerName(name.as_ptr()) }
    }

    /// SAFETY: the class name must be a real AppKit class.
    unsafe fn class(name: &CStr) -> Class {
        unsafe { objc_getClass(name.as_ptr()) }
    }

    /// SAFETY: name must be a selector the receiver answers with this signature.
    unsafe fn send0<R>(object: Id, name: &CStr) -> R {
        let send: unsafe extern "C" fn(Id, Sel) -> R = unsafe { cast(send_address()) };
        unsafe { send(object, selector(name)) }
    }

    /// One-object message send.
    unsafe fn send1<R, A>(object: Id, name: &CStr, argument: A) -> R {
        let send: unsafe extern "C" fn(Id, Sel, A) -> R = unsafe { cast(send_address()) };
        unsafe { send(object, selector(name), argument) }
    }

    /// Three-object message send.
    unsafe fn send3<R, A, B, C>(object: Id, name: &CStr, a: A, b: B, c: C) -> R {
        let send: unsafe extern "C" fn(Id, Sel, A, B, C) -> R = unsafe { cast(send_address()) };
        unsafe { send(object, selector(name), a, b, c) }
    }

    /// setDraggingFrame:contents:: an NSRect argument and an object.
    unsafe fn send_rect(object: Id, name: &CStr, frame: NSRect, contents: Id) {
        let send: unsafe extern "C" fn(Id, Sel, NSRect, Id) = unsafe { cast(send_address()) };
        unsafe { send(object, selector(name), frame, contents) }
    }

    /// setSize:: an NSSize argument.
    unsafe fn send_size(object: Id, name: &CStr, size: NSSize) {
        let send: unsafe extern "C" fn(Id, Sel, NSSize) = unsafe { cast(send_address()) };
        unsafe { send(object, selector(name), size) }
    }

    /// BOOL-returning message, which is a signed byte on macOS.
    unsafe fn send_flag(object: Id, name: &CStr) -> bool {
        let send: unsafe extern "C" fn(Id, Sel) -> i8 = unsafe { cast(send_address()) };
        unsafe { send(object, selector(name)) != 0 }
    }

    /// +[NSString stringWithUTF8String:]; nil for a string with an interior NUL.
    unsafe fn ns_string(value: &str) -> Id {
        let Ok(text) = CString::new(value) else {
            return std::ptr::null_mut();
        };
        unsafe { send1(class(c"NSString"), c"stringWithUTF8String:", text.as_ptr()) }
    }

    /// draggingSession:sourceOperationMaskForDraggingContext: of the source.
    unsafe extern "C" fn operation_mask(
        _source: Id,
        _selector: Sel,
        _session: Id,
        _context: isize,
    ) -> usize {
        DRAG_OPERATIONS
    }

    /// The one stateless dragging source, registered on first use.
    unsafe fn drag_source() -> Id {
        static SOURCE: OnceLock<usize> = OnceLock::new();
        let pointer = SOURCE.get_or_init(|| unsafe {
            let superclass = class(c"NSObject");
            let allocated = objc_allocateClassPair(superclass, SOURCE_CLASS.as_ptr(), 0);
            if allocated.is_null() {
                // Another activation registered the class first; reuse it.
                return class(SOURCE_CLASS) as usize;
            }
            let implementation: unsafe extern "C" fn(Id, Sel, Id, isize) -> usize = operation_mask;
            class_addMethod(
                allocated,
                selector(c"draggingSession:sourceOperationMaskForDraggingContext:"),
                implementation as *const c_void,
                c"Q@:q".as_ptr(),
            );
            objc_registerClassPair(allocated);
            send0::<Id>(allocated, c"new") as usize
        });
        *pointer as Id
    }

    /// The chips in window coordinates, measured up from the bottom left. A
    /// chip that is gone keeps its place here: there, the first press raises
    /// the window when the button goes up instead of down.
    static CHIPS: Mutex<[Option<NSRect>; 2]> = Mutex::new([None; 2]);

    pub(super) fn keep_behind(slot: usize, bounds: gpui::Bounds<Pixels>, viewport_height: f32) {
        static METHOD: Once = Once::new();
        METHOD.call_once(|| {
            let implementation: unsafe extern "C" fn(Id, Sel, Id) -> i8 = delays_ordering;
            // SAFETY: gpui registers its view class before it draws, the class
            // does not implement this method, and the types match NSView's.
            unsafe {
                class_addMethod(
                    class(c"GPUIView"),
                    selector(c"shouldDelayWindowOrderingForEvent:"),
                    implementation as *const c_void,
                    c"c@:@".as_ptr(),
                );
            }
        });
        let bottom = f32::from(bounds.origin.y) + f32::from(bounds.size.height);
        CHIPS.lock().unwrap()[slot] = Some(NSRect {
            origin: NSPoint {
                x: f64::from(f32::from(bounds.origin.x)),
                y: f64::from(viewport_height - bottom),
            },
            size: NSSize {
                width: f64::from(f32::from(bounds.size.width)),
                height: f64::from(f32::from(bounds.size.height)),
            },
        });
    }

    /// Whether a press at `point` lands on a chip.
    fn on_chip(point: NSPoint) -> bool {
        CHIPS.lock().unwrap().iter().flatten().any(|chip| {
            let (x, y) = (point.x - chip.origin.x, point.y - chip.origin.y);
            x >= 0.0 && y >= 0.0 && x < chip.size.width && y < chip.size.height
        })
    }

    /// shouldDelayWindowOrderingForEvent: of gpui's view.
    unsafe extern "C" fn delays_ordering(_view: Id, _selector: Sel, event: Id) -> i8 {
        i8::from(on_chip(unsafe { send0::<NSPoint>(event, c"locationInWindow") }))
    }

    /// Start the drag session of the file at `path` from the content
    /// view of the window that was pressed.
    ///
    /// # Safety
    ///
    /// Runs on the gpui main thread during AppKit event dispatch; the shared
    /// application and its current event are live for the call.
    pub(super) unsafe fn begin(path: &str, viewport_height: f32, position: Point<Pixels>) -> bool {
        unsafe {
            let application = send0::<Id>(class(c"NSApplication"), c"sharedApplication");
            if application.is_null() {
                return false;
            }
            // The session must be attached to the live gesture: a synthetic
            // event would leave AppKit tracking a mouse that is not pressed.
            // Gpui dispatches NSView mouse events synchronously, so the current
            // event is the drag that crossed the threshold.
            let event = send0::<Id>(application, c"currentEvent");
            if event.is_null() {
                return false;
            }
            // Not the key window: a drag may start while DSH is behind.
            let window = send0::<Id>(event, c"window");
            if window.is_null() {
                return false;
            }
            let view = send0::<Id>(window, c"contentView");
            if view.is_null() {
                return false;
            }
            let path = ns_string(path);
            if path.is_null() {
                return false;
            }
            let file_url = send1::<Id, _>(class(c"NSURL"), c"fileURLWithPath:", path);
            if file_url.is_null() {
                return false;
            }
            let item = send1::<Id, _>(
                send0::<Id>(class(c"NSDraggingItem"), c"alloc"),
                c"initWithPasteboardWriter:",
                file_url,
            );
            if item.is_null() {
                return false;
            }
            // A flipped view measures down from its top; the gpui view is not
            // flipped, so the dragging frame is measured up from the base.
            let flipped = send_flag(view, c"isFlipped");
            let icon_side = DRAG_IMAGE_POINTS;
            let x = f64::from(f32::from(position.x)) - icon_side / 2.0;
            let top = f64::from(f32::from(position.y)) - icon_side / 2.0;
            let y = if flipped {
                top
            } else {
                f64::from(viewport_height) - top - icon_side
            };
            let frame = NSRect {
                origin: NSPoint { x, y },
                size: NSSize {
                    width: icon_side,
                    height: icon_side,
                },
            };
            let workspace = send0::<Id>(class(c"NSWorkspace"), c"sharedWorkspace");
            let icon = send1::<Id, _>(workspace, c"iconForFile:", path);
            if !icon.is_null() {
                send_size(
                    icon,
                    c"setSize:",
                    NSSize {
                        width: icon_side,
                        height: icon_side,
                    },
                );
            }
            send_rect(item, c"setDraggingFrame:contents:", frame, icon);
            let items = send1::<Id, _>(class(c"NSArray"), c"arrayWithObject:", item);
            let source = drag_source();
            if items.is_null() || source.is_null() {
                send0::<()>(item, c"release");
                return false;
            }
            send0::<()>(application, c"preventWindowOrdering");
            // Returns when the session ends; the session owns the items while it
            // runs, so the item created above is released after it returns.
            let _: Id = send3(
                view,
                c"beginDraggingSessionWithItems:event:source:",
                items,
                event,
                source,
            );
            send0::<()>(item, c"release");
            true
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_source_offers_copy_link_and_generic() {
            // NSDragOperation: copy 1, link 2, generic 4.
            assert_eq!(DRAG_OPERATIONS, 1 | 2 | 4);
            assert_eq!(SOURCE_CLASS.to_str().unwrap(), "DSHCuaFileDragSource");
        }

        #[test]
        fn a_press_on_a_chip_keeps_the_window_behind() {
            let bounds = gpui::bounds(
                gpui::point(gpui::px(100.0), gpui::px(50.0)),
                gpui::size(gpui::px(80.0), gpui::px(28.0)),
            );
            keep_behind(0, bounds, 600.0);
            // 50 points from the top of a 600 point view is 522 to 550 from its bottom.
            assert!(on_chip(NSPoint { x: 101.0, y: 523.0 }));
            assert!(!on_chip(NSPoint { x: 101.0, y: 60.0 }));
            assert!(!on_chip(NSPoint { x: 181.0, y: 523.0 }));
        }

        #[test]
        fn the_source_method_returns_the_mask() {
            let mask = unsafe {
                operation_mask(
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                )
            };
            assert_eq!(mask, DRAG_OPERATIONS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::point;

    #[test]
    fn a_press_becomes_a_drag_only_after_the_threshold() {
        let mut arm = PressArm::default();
        assert!(!arm.take_past_threshold(point(gpui::px(10.0), gpui::px(10.0))));
        arm.arm(point(gpui::px(10.0), gpui::px(10.0)));
        assert!(!arm.take_past_threshold(point(gpui::px(11.0), gpui::px(11.0))));
        assert!(arm.take_past_threshold(point(gpui::px(20.0), gpui::px(10.0))));
        // The press is consumed, so the following move cannot start a second drag.
        assert!(!arm.take_past_threshold(point(gpui::px(40.0), gpui::px(10.0))));
    }

    #[test]
    fn clearing_the_press_ends_the_gesture() {
        let mut arm = PressArm::default();
        arm.arm(point(gpui::px(0.0), gpui::px(0.0)));
        arm.clear();
        assert!(!arm.take_past_threshold(point(gpui::px(50.0), gpui::px(50.0))));
    }

    #[test]
    fn the_threshold_is_pointer_travel_not_a_click() {
        assert!(DRAG_THRESHOLD_PX >= 2.0);
    }
}
