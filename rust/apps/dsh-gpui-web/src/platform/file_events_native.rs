//! Native composer files arrive through gpui's OS drop events instead.

use std::cell::Cell;
use std::rc::Rc;

use futures::channel::mpsc;

pub(crate) enum FileEvent {
    Dragging(bool),
    Files(Incoming),
}

#[derive(Default)]
pub(crate) struct Incoming {
    pub(crate) files: Vec<crate::platform::File>,
    pub(crate) directory: bool,
    /// Where a picture that was dragged out of a web page is.
    pub(crate) address: Option<String>,
}

/// No document listeners exist natively.
pub(crate) struct DocumentFileEvents {
    pub(crate) mounted: Rc<Cell<bool>>,
    pub(crate) accepts: Rc<Cell<bool>>,
}

impl DocumentFileEvents {
    pub(crate) fn install(_listen: bool, _send: mpsc::UnboundedSender<FileEvent>) -> Self {
        Self { mounted: Rc::default(), accepts: Rc::default() }
    }
}
