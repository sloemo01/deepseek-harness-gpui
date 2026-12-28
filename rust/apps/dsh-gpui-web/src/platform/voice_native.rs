//! The web view that runs a voice call in a native window, and draws its orb.
use super::plugin_bridge::host_parts;
use dsh_client_ui_sidebar_browser::units::u169b::webkit::{Event, WebKit};
use dsh_ui_prelude::hint::bubble_bounds;
use futures::channel::mpsc;
use gpui::{App, IntoElement, Styled, px, size};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const PATH: &str = "/gpui/voice.html";

/// Dropping the last one ends what the page runs.
#[derive(Clone)]
pub(crate) struct VoicePage {
    page: Rc<RefCell<WebKit>>,
    placed: Rc<Cell<bool>>,
}

impl VoicePage {
    /// A window of the app needs no tap for the microphone or for sound.
    pub(crate) fn preload() {}
    pub(crate) fn prime(_: bool) {}
    pub(crate) fn unlock() {}

    /// The page, and the events it reports. `None` when it cannot be opened.
    pub(crate) fn open(cx: &mut App) -> Option<(Self, mpsc::UnboundedReceiver<String>)> {
        let (host, cookie) = host_parts()?;
        let origin = url::Url::parse(&host).ok()?;
        let (events, loading) = async_channel::unbounded();
        let (bridge, posted) = async_channel::unbounded();
        let mut page = WebKit::host_voice(origin, PATH, events, bridge, cx, &cookie);
        page.load(&format!("{}{PATH}", host.trim_end_matches('/')));
        // The orb takes no clicks.
        page.restrict_input(0., &[]);
        let page = Rc::new(RefCell::new(page));
        let weak = Rc::downgrade(&page);
        cx.spawn(async move |_| {
            while let Ok(event) = loading.recv().await {
                let Some(page) = weak.upgrade() else { return };
                if let Event::PolicyInstalled(installed) = event {
                    page.borrow_mut().install_policy(installed);
                }
            }
        })
        .detach();
        let (out, receiver) = mpsc::unbounded();
        cx.spawn(async move |_| {
            while let Ok(event) = posted.recv().await {
                if out.unbounded_send(event).is_err() {
                    return;
                }
            }
        })
        .detach();
        Some((Self { page, placed: Rc::default() }, receiver))
    }

    pub(crate) fn send(&self, command: &str) {
        let text = serde_json::Value::from(command);
        self.page.borrow().evaluate(&format!("dshVoice.send({text})"), 0);
    }

    /// Where the orb shows. A native view is above everything GPUI draws, so
    /// menus and tooltips over it are cut out of the page.
    pub(crate) fn orb(&self) -> impl IntoElement + use<> {
        let Self { page, placed } = self.clone();
        gpui::canvas(
            |bounds, window, _| window.insert_native_hitbox(bounds),
            move |bounds, hitbox, window, _| {
                if bounds.intersect(&hitbox.content_mask.bounds).is_empty() {
                    return;
                }
                let covers: Vec<_> = window
                    .occlusions_above(&hitbox)
                    .into_iter()
                    .chain(bubble_bounds())
                    .chain(window.tooltip_bounds())
                    .map(|cover| (cover, 0.))
                    .collect();
                placed.set(true);
                let mut page = page.borrow_mut();
                page.present(bounds, window);
                page.cut_out(bounds, &covers);
            },
        )
        .absolute()
        .inset_0()
    }

    /// Drawn after the orb's place in every frame. WebKit gives a microphone
    /// only to a page that is in a window, so where the orb has no place the
    /// page keeps one clear pixel.
    pub(crate) fn keep(&self) -> impl IntoElement + use<> {
        let Self { page, placed } = self.clone();
        gpui::canvas(
            |_, _, _| (),
            move |mut bounds, (), window, _| {
                if !placed.replace(false) {
                    bounds.size = size(px(1.), px(1.));
                    let mut page = page.borrow_mut();
                    page.present(bounds, window);
                    page.cut_out(bounds, &[]);
                }
            },
        )
        .absolute()
        .size_0()
    }
}
