//! DOM paste and drag events for composer files.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use futures::channel::mpsc;
use wasm_bindgen::{JsCast, closure::Closure};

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

fn incoming(transfer: &web_sys::DataTransfer) -> Incoming {
    let mut incoming = Incoming::default();
    let items = transfer.items();
    for item in (0..items.length()).filter_map(|ix| items.get(ix)) {
        if item.kind() != "file" {
            continue;
        }
        incoming.directory |= item
            .webkit_get_as_entry()
            .ok()
            .flatten()
            .is_some_and(|entry| entry.is_directory());
        incoming.files.extend(item.get_as_file().ok().flatten());
    }
    if incoming.files.is_empty() && !incoming.directory {
        let data = |kind: &str| transfer.get_data(kind).unwrap_or_default();
        incoming.address = gpui::dragged_picture_address(&data("text/html")).or_else(|| {
            let links = data("text/uri-list");
            let link = links.lines().map(str::trim).find(|line| !line.starts_with('#'));
            link.filter(|link| link.starts_with("http")).map(str::to_owned)
        });
    }
    incoming
}

/// Whether a drag has files, or a link such as a picture of a page has.
fn carries_files(transfer: &web_sys::DataTransfer) -> bool {
    let types = transfer.types();
    types.includes(&"Files".into(), 0) || types.includes(&"text/uri-list".into(), 0)
}

struct Listener {
    kind: &'static str,
    callback: Closure<dyn FnMut(web_sys::Event)>,
}

/// The page's paste and drag listeners, removed when dropped.
pub(crate) struct DocumentFileEvents {
    document: Option<web_sys::Document>,
    listeners: Vec<Listener>,
    pub(crate) mounted: Rc<Cell<bool>>,
    pub(crate) accepts: Rc<Cell<bool>>,
}

impl Drop for DocumentFileEvents {
    fn drop(&mut self) {
        let Some(document) = &self.document else {
            return;
        };
        for Listener { kind, callback } in &self.listeners {
            let _ = document
                .remove_event_listener_with_callback(kind, callback.as_ref().unchecked_ref());
        }
    }
}

impl DocumentFileEvents {
    pub(crate) fn install(listen: bool, send: mpsc::UnboundedSender<FileEvent>) -> Self {
        let document = web_sys::window().and_then(|window| window.document());
        let mut events = Self {
            document,
            listeners: Vec::new(),
            mounted: Rc::default(),
            accepts: Rc::default(),
        };
        if !listen || events.document.is_none() {
            return events;
        }
        let (mounted, pasted) = (events.mounted.clone(), send.clone());
        events.listen("paste", move |event| {
            let event = event.unchecked_into::<web_sys::ClipboardEvent>();
            let Some(transfer) = event.clipboard_data().filter(|_| mounted.get()) else {
                return;
            };
            let incoming = incoming(&transfer);
            if !incoming.files.is_empty() {
                let _ = pasted.unbounded_send(FileEvent::Files(incoming));
            }
        });
        let depth = Rc::new(Cell::new(0_u32));
        for kind in ["dragenter", "dragover", "dragleave", "drop"] {
            let (mounted, accepts) = (events.mounted.clone(), events.accepts.clone());
            let (depth, send) = (depth.clone(), send.clone());
            events.listen(kind, move |event| {
                let event = event.unchecked_into::<web_sys::DragEvent>();
                let Some(transfer) = event.data_transfer().filter(|transfer| {
                    mounted.get() && carries_files(transfer)
                }) else {
                    return;
                };
                if kind != "dragleave" {
                    event.prevent_default();
                }
                let before = depth.get();
                match kind {
                    "dragenter" => depth.set(before + 1),
                    "dragover" => {
                        transfer.set_drop_effect(if accepts.get() { "copy" } else { "none" });
                    }
                    "dragleave" => depth.set(before.saturating_sub(1)),
                    _ => {
                        depth.set(0);
                        let incoming = incoming(&transfer);
                        if accepts.get()
                            && (!incoming.files.is_empty() || incoming.address.is_some())
                        {
                            let _ = send.unbounded_send(FileEvent::Files(incoming));
                        }
                    }
                }
                if (before > 0) != (depth.get() > 0) {
                    let _ = send.unbounded_send(FileEvent::Dragging(depth.get() > 0));
                }
            });
        }
        events
    }

    fn listen(&mut self, kind: &'static str, handler: impl FnMut(web_sys::Event) + 'static) {
        let callback = Closure::<dyn FnMut(web_sys::Event)>::new(handler);
        self.document
            .as_ref()
            .expect("listen runs only with a document")
            .add_event_listener_with_callback(kind, callback.as_ref().unchecked_ref())
            .expect("document events take listeners");
        self.listeners.push(Listener { kind, callback });
    }
}
