//! On-demand, single-window ScreenCaptureKit preview, for DSH's own window
//! and for a browser page ([`serve_pages`]). No agent observations or disk
//! I/O here. The native object of DSH's window never retains a Rust pointer.

use std::ffi::c_void;
use std::ptr::{self, NonNull};

use dsh_experimental_computer_use_cua_driver_native::provider::web::{Ask, Pictures, Seen, Sink, Stream, serve_pictures};

/// A retained Objective-C token. `NonNull` keeps it !Send and !Sync: starting,
/// polling and dropping a session all happen on GPUI's AppKit thread.
pub struct Capture(NonNull<c_void>);

/// Packed top-down BGRA for GPUI. Only allocated when a new frame arrives.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

type Receive = unsafe extern "C" fn(*mut c_void, *const u8, usize, usize, usize);

/// Long-edge limits of a captured frame, in pixels, matching the bridge.
pub const MIN_EDGE: u32 = 320;
pub const MAX_EDGE: u32 = 4096;

unsafe extern "C" {
    fn dsh_live_start(
        host: *mut c_void,
        pid: i32,
        window: u32,
        edge: u32,
        token: *mut *mut c_void,
    ) -> i32;
    fn dsh_live_ready(pid: i32, window: u32) -> i32;
    fn dsh_live_resize(token: *mut c_void, edge: u32);
    fn dsh_live_rate(token: *mut c_void, rate: u32);
    fn dsh_live_check_target(token: *mut c_void) -> i32;
    fn dsh_live_poll(token: *mut c_void, receive: Receive, context: *mut c_void) -> i32;
    fn dsh_live_drop(token: *mut c_void);
    fn dsh_live_counts(out: *mut i64);
    fn dsh_live_page_start(
        pid: i32,
        window: u32,
        edge: u32,
        rate: u32,
        deliver: Deliver,
        release: unsafe extern "C" fn(*mut c_void),
        page: *mut c_void,
    ) -> *mut c_void;
    fn dsh_live_page_want(token: *mut c_void);
    fn dsh_live_page_tune(token: *mut c_void, edge: u32, rate: u32);
    fn dsh_live_page_same(token: *mut c_void) -> bool;
    fn dsh_live_locked() -> bool;
}

type Deliver = unsafe extern "C" fn(*mut c_void, i32, *const u8, usize, usize, usize);

/// Let Live View in a browser show windows through this process, which may
/// record the screen and has the AppKit thread a capture needs.
pub fn serve_pages() {
    serve_pictures(Pictures {
        open: |ask, seen| Box::new(PageStream::open(ask, seen)),
        // SAFETY: reads the login session's state only.
        locked: || unsafe { dsh_live_locked() },
    });
}

/// The capture one page shows. Its native object is made for use from any
/// thread: it moves its own work to the AppKit thread.
struct PageStream(NonNull<c_void>);

// SAFETY: see above; the token itself is only an ARC retain.
unsafe impl Send for PageStream {}

impl PageStream {
    fn open(ask: Ask, seen: Sink) -> Self {
        let page = Box::into_raw(Box::new(seen)).cast();
        // SAFETY: `page` is owned by the native object from here and freed by
        // `forget` when that object goes away, after its last delivery.
        let token = unsafe {
            dsh_live_page_start(ask.pid, ask.window_id, ask.edge, ask.rate, deliver, forget, page)
        };
        Self(NonNull::new(token).expect("a capture object"))
    }
}

impl Stream for PageStream {
    fn want(&mut self) {
        // SAFETY: the token is retained until drop.
        unsafe { dsh_live_page_want(self.0.as_ptr()) };
    }

    fn tune(&mut self, edge: u32, rate: u32) {
        // SAFETY: as above.
        unsafe { dsh_live_page_tune(self.0.as_ptr(), edge, rate) };
    }

    fn check(&self) -> bool {
        // SAFETY: as above; the native side reads window lists only.
        unsafe { dsh_live_page_same(self.0.as_ptr()) }
    }
}

impl Drop for PageStream {
    fn drop(&mut self) {
        // SAFETY: the sole transferred retain is released once here.
        unsafe { dsh_live_drop(self.0.as_ptr()) };
    }
}

unsafe extern "C" fn deliver(page: *mut c_void, code: i32, bytes: *const u8, length: usize, width: usize, height: usize) {
    // SAFETY: the pointer PageStream::open made, not freed before `forget`.
    let seen = unsafe { &*page.cast::<Sink>() };
    let edge = |edge: usize| u32::try_from(edge).ok().filter(|edge| (1..=MAX_EDGE).contains(edge));
    let said = match (code, edge(width), edge(height)) {
        (0, Some(width), Some(height)) if !bytes.is_null() => {
            // SAFETY: base64 text of this length, valid during the call.
            let data = unsafe { std::slice::from_raw_parts(bytes, length) };
            Seen::Picture { width, height, data: String::from_utf8_lossy(data).into_owned() }
        }
        (1, ..) => Seen::Ended("hidden"),
        (2, ..) => Seen::Ended("target"),
        (3, ..) => Seen::Ended("permission"),
        _ => Seen::Ended("capture"),
    };
    // A page that left no longer listens.
    let _ = seen.send(said);
}

unsafe extern "C" fn forget(page: *mut c_void) {
    // SAFETY: called once, by the native object's own end.
    drop(unsafe { Box::from_raw(page.cast::<Sink>()) });
}

/// Native Live View resources alive in this process. Every field is zero
/// once all viewers have closed and their streams have stopped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Capture sessions not yet deallocated.
    pub captures: i64,
    /// Streams started and not yet stopped by ScreenCaptureKit.
    pub streams: i64,
    /// Pixel buffers retained by the bridge.
    pub surfaces: i64,
    /// One-second liveness timers not yet cancelled.
    pub timers: i64,
}

impl Counts {
    /// Read the native counters.
    pub fn now() -> Self {
        let mut out = [0i64; 4];
        // SAFETY: the native function writes exactly four values.
        unsafe { dsh_live_counts(out.as_mut_ptr()) };
        let [captures, streams, surfaces, timers] = out;
        Self {
            captures,
            streams,
            surfaces,
            timers,
        }
    }

    /// Whether nothing of a viewer remains.
    pub fn idle(self) -> bool {
        self == Self::default()
    }
}

// Stable error identifiers for the viewer's localized copy (LiveStatus in .m).
fn status(code: i32) -> Result<(), String> {
    match code {
        0 => Ok(()),
        1 => Err("hidden".into()),
        2 => Err("target".into()),
        3 => Err("permission".into()),
        _ => Err("capture".into()),
    }
}

impl Capture {
    /// Whether a capture of this window could start in a shown DSH window:
    /// every check of [`Self::start`] except the hosting window's own.
    pub fn ready(pid: i32, window_id: u32) -> Result<(), String> {
        // SAFETY: plain values; the native side reads window lists only.
        status(unsafe { dsh_live_ready(pid, window_id) })
    }

    /// Begin asynchronous discovery of this exact window, shown in DSH's
    /// window whose `NSView` is `host`. An error from poll ends this stream;
    /// the caller may start a new one. `edge` is the first frame's long edge
    /// in pixels, clamped to the limits.
    pub fn start(host: *mut c_void, pid: i32, window_id: u32, edge: u32) -> Result<Self, String> {
        let mut token = ptr::null_mut();
        // SAFETY: host is null or the NSView of a live GPUI window on this
        // thread. token is an out parameter; success transfers one ARC retain.
        status(unsafe { dsh_live_start(host, pid, window_id, edge, &mut token) })?;
        NonNull::new(token).map(Self).ok_or_else(|| "capture".into())
    }

    /// Call at manual dispatch, not at the 30 Hz UI cadence. Re-check the
    /// host, session lock, target identity, visibility and original bounds.
    pub fn check_target(&mut self) -> Result<(), String> {
        // SAFETY: the token is exclusively borrowed and remains retained.
        status(unsafe { dsh_live_check_target(self.0.as_ptr()) })
    }

    /// Ask for frames whose long edge is `edge` pixels, clamped to the limits.
    pub fn resize(&mut self, edge: u32) {
        // SAFETY: the token is exclusively borrowed and remains retained.
        unsafe { dsh_live_resize(self.0.as_ptr(), edge) };
    }

    /// Ask for up to `rate` frames per second, clamped to 15 to 60.
    pub fn set_rate(&mut self, rate: u32) {
        // SAFETY: the token is exclusively borrowed and remains retained.
        unsafe { dsh_live_rate(self.0.as_ptr(), rate) };
    }

    pub fn poll(&mut self) -> Result<Option<Frame>, String> {
        let mut frame: Option<Frame> = None;
        // SAFETY: the native function consumes at most one surface, calling
        // receive synchronously during the exclusive borrow of `frame`.
        status(unsafe { dsh_live_poll(self.0.as_ptr(), receive, (&raw mut frame).cast()) })?;
        Ok(frame)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: the sole transferred retain is released once here. Native
        // code invalidates pending callbacks before asynchronous teardown.
        unsafe { dsh_live_drop(self.0.as_ptr()) };
    }
}

/// `pixels` stays read-locked and valid for `height` rows during this call.
unsafe extern "C" fn receive(
    context: *mut c_void,
    pixels: *const u8,
    width: usize,
    height: usize,
    stride: usize,
) {
    if !(1..=MAX_EDGE as usize).contains(&width)
        || !(1..=MAX_EDGE as usize).contains(&height)
        || stride < width * 4
        || stride > isize::MAX as usize / height
    {
        return;
    }
    let row = width * 4;
    let len = row * height;
    let mut bgra = Vec::<u8>::with_capacity(len);
    // SAFETY: the bridge checked the locked surface length and format. Copy
    // only initialized pixel bytes, never the row padding, into fresh storage.
    unsafe {
        if stride == row {
            ptr::copy_nonoverlapping(pixels, bgra.as_mut_ptr(), len);
        } else {
            for y in 0..height {
                ptr::copy_nonoverlapping(pixels.add(y * stride), bgra.as_mut_ptr().add(y * row), row);
            }
        }
        bgra.set_len(len);
        *context.cast::<Option<Frame>>() = Some(Frame {
            width: width as u32,
            height: height as u32,
            bgra,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_pixels_without_swizzling_or_leaking_padding() {
        let pixels = [1, 2, 3, 255, 99, 99, 99, 99, 4, 5, 6, 255, 99, 99, 99, 99];
        let mut result: Option<Frame> = None;
        // SAFETY: two rows of eight bytes and a valid out parameter.
        unsafe { receive((&raw mut result).cast(), pixels.as_ptr(), 1, 2, 8) };
        let frame = result.unwrap();
        assert_eq!((frame.width, frame.height), (1, 2));
        assert_eq!(frame.bgra, [1, 2, 3, 255, 4, 5, 6, 255]);
    }

    #[test]
    fn invalid_or_own_window_cannot_start_capture() {
        for (pid, window) in [(0, 1), (7, 0), (std::process::id() as i32, 1)] {
            assert_eq!(
                Capture::start(ptr::null_mut(), pid, window, 1024)
                    .err()
                    .as_deref(),
                Some("target")
            );
        }
        // A refused start allocates nothing that a close would have to release.
        assert!(Counts::now().idle(), "{:?}", Counts::now());
    }
}
