//! Browser panes use a WebView2 profile separate from the authenticated client.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use dsh_client_ui_sidebar_browser::units::u169b::BrowserRenderRequest;
use dsh_ui_prelude::hint::bubble_bounds;
use futures::channel::mpsc;
use gpui::{HitboxBehavior, IntoElement, Styled, canvas};
use url::Url;

use super::plugin_frame_windows::PageView;

pub(crate) enum FrameEvent {
    Loaded(u64),
    Failed(u64),
}

struct BrowserPage {
    origin: Url,
    address: String,
    mode: PageMode,
    view: RefCell<Option<PageView>>,
    attempted: Cell<bool>,
    placed: Cell<bool>,
}

enum PageMode {
    Browser(Rc<dyn Fn(bool)>),
    Preview(Rc<str>),
}

thread_local! {
    static PAGES: RefCell<Vec<Weak<BrowserPage>>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone)]
pub(crate) struct Frame {
    pub(crate) revision: u64,
    inner: Rc<BrowserPage>,
}

impl Frame {
    pub(crate) fn open(
        request: &BrowserRenderRequest,
        events: &mpsc::UnboundedSender<FrameEvent>,
    ) -> Option<Self> {
        let origin = Url::parse(crate::transport::host_origin()?).ok()?;
        let revision = request.revision;
        let events = events.clone();
        let report = Rc::new(move |loaded| {
            let event = if loaded {
                FrameEvent::Loaded(revision)
            } else {
                FrameEvent::Failed(revision)
            };
            let _ = events.unbounded_send(event);
        });
        Some(Self::new(
            revision,
            origin,
            request.target.url.clone(),
            PageMode::Browser(report),
        ))
    }

    fn new(revision: u64, origin: Url, address: String, mode: PageMode) -> Self {
        let inner = Rc::new(BrowserPage {
            origin,
            address,
            mode,
            view: RefCell::default(),
            attempted: Cell::default(),
            placed: Cell::default(),
        });
        PAGES.with_borrow_mut(|pages| pages.push(Rc::downgrade(&inner)));
        Self { revision, inner }
    }
}

pub(crate) fn sweep_frames() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |_, (), _, _| {
            PAGES.with_borrow_mut(|pages| {
                pages.retain(|page| {
                    let Some(page) = page.upgrade() else {
                        return false;
                    };
                    if !page.placed.replace(false)
                        && let Some(view) = page.view.borrow_mut().as_mut()
                    {
                        view.hide();
                    }
                    true
                })
            });
        },
    )
    .absolute()
    .size_0()
}

pub(crate) fn capture_browser_pages(dir: &std::path::Path, name: &str) {
    PAGES.with_borrow(|pages| {
        for (index, page) in pages.iter().filter_map(Weak::upgrade).enumerate() {
            if let Some(view) = page.view.borrow().as_ref() {
                view.capture(dir.join(format!("{name}-browser-{index}.png")));
            }
        }
    });
}

#[derive(Clone)]
pub(crate) struct Page {
    pub(crate) frame: Frame,
}

impl Page {
    pub(crate) fn new(frame: Frame) -> Self {
        Self { frame }
    }

    pub(crate) fn with_content(url: &str, _title: &str, content: String) -> Option<Self> {
        let origin = Url::parse(crate::transport::host_origin()?).ok()?;
        Some(Self::new(Frame::new(
            0,
            origin,
            url.to_owned(),
            PageMode::Preview(content.into()),
        )))
    }

    pub(crate) fn viewport(self) -> impl IntoElement {
        let page = self.frame.inner;
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                let visible = bounds.intersect(&hitbox.content_mask.bounds);
                if visible.is_empty() || cx.has_active_drag() {
                    return;
                }
                let mut view = page.view.borrow_mut();
                if !page.attempted.replace(true) {
                    let opened = match &page.mode {
                        PageMode::Browser(report) => PageView::guest(
                            window,
                            page.origin.clone(),
                            page.address.clone(),
                            report.clone(),
                        ),
                        PageMode::Preview(content) => PageView::preview(
                            window,
                            page.origin.clone(),
                            &page.address,
                            content.clone(),
                        ),
                    };
                    match opened {
                        Ok(opened) => *view = Some(opened),
                        Err(error) => {
                            log::warn!("WebView2 browser pane: {error}");
                            if let PageMode::Browser(report) = &page.mode {
                                report(false);
                            }
                        }
                    }
                }
                if let Some(view) = view.as_mut() {
                    let covers = window
                        .occlusions_above(&hitbox)
                        .into_iter()
                        .chain(bubble_bounds())
                        .chain(window.tooltip_bounds())
                        .map(|bounds| (bounds, 0.0))
                        .collect::<Vec<_>>();
                    page.placed.set(true);
                    view.present(bounds, window);
                    view.cut_out(visible, &covers);
                }
            },
        )
        .absolute()
        .inset_0()
    }
}
