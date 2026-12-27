//! Native browser pages use WKWebView; iframe frames are absent.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dsh_client_ui_sidebar_browser::units::u169b::BrowserRenderRequest;
use futures::channel::mpsc;
use gpui::{Bounds, IntoElement, Pixels, Styled, div};

pub(crate) enum FrameEvent {
    Loaded(u64),
    Failed(u64),
}

#[derive(Clone)]
pub(crate) struct Frame {
    pub(crate) revision: u64,
}

impl Frame {
    pub(crate) fn open(
        _request: &BrowserRenderRequest,
        _events: &mpsc::UnboundedSender<FrameEvent>,
    ) -> Option<Self> {
        None
    }
}

pub(crate) fn sweep_frames() -> impl IntoElement {
    div().absolute().size_0()
}

#[derive(Clone)]
pub(crate) struct Page {
    pub(crate) frame: Frame,
    #[allow(dead_code)]
    placed: Rc<Cell<bool>>,
}

impl Page {
    pub(crate) fn new(frame: Frame) -> Self {
        Self { frame, placed: Rc::default() }
    }

    pub(crate) fn with_content(_url: &str, _title: &str, _content: String) -> Option<Self> {
        None
    }

    pub(crate) fn viewport(self) -> impl IntoElement {
        div().absolute().size_0()
    }

    #[allow(dead_code)]
    pub(crate) fn place(&self, _bounds: Bounds<Pixels>) {}
}
