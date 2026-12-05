//! SPIKE: native stand-in for `web_sys`. There is no browser window natively,
//! so code that asks for one takes its existing no-window path.

pub use web_sys::*;

pub fn window() -> Option<Window> {
    None
}
