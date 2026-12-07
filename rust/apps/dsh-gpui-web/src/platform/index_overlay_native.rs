use std::{cell::RefCell, rc::Rc, time::Duration};

use dsh_client_ui_sidebar_browser::units::u169b::webkit;
use gpui::{AnyElement, Bounds, Context, IntoElement, Pixels, Styled, Task};

use crate::app::Hero;

use super::plugin_bridge_native::make_page;

const PATH: &str = "/gpui/index-overlay.html";
const PUMP: Duration = Duration::from_millis(250);
const INPUT_RECTS: &str = r#"(() => {
  const rects = [];
  for (const el of document.body?.querySelectorAll('*') ?? []) {
    if (el.id === 'root' || el.hidden) continue;
    const style = getComputedStyle(el);
    if (style.pointerEvents === 'none' || style.visibility !== 'visible') continue;
    for (const { x, y, width, height } of el.getClientRects()) {
      if (width > 0 && height > 0) rects.push([x, y, width, height]);
      if (rects.length === 256) return JSON.stringify(rects);
    }
  }
  return JSON.stringify(rects);
})()"#;

type Rect = (f64, f64, f64, f64);

struct OverlayView {
    page: Rc<RefCell<webkit::WebKit>>,
    receiver: async_channel::Receiver<webkit::Event>,
    loaded: bool,
    failed: bool,
    waiting_for_rects: bool,
    rects: Vec<Rect>,
}

impl OverlayView {
    fn pump(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.receiver.try_recv() {
            match event {
                webkit::Event::Changed { loading, error } => {
                    self.loaded = !loading && error.is_none();
                    self.failed = !loading && error.is_some();
                    changed = true;
                }
                webkit::Event::PolicyInstalled(installed) => {
                    self.page.borrow_mut().install_policy(installed);
                    self.failed = !installed;
                    changed = true;
                }
                webkit::Event::Script { reply, .. } => {
                    self.waiting_for_rects = false;
                    let next: Vec<Rect> = reply
                        .and_then(|text| serde_json::from_str(&text).ok())
                        .unwrap_or_default();
                    if self.rects != next {
                        self.rects = next;
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        if self.loaded && !self.waiting_for_rects {
            self.waiting_for_rects = true;
            self.page.borrow().evaluate(INPUT_RECTS, 0);
        }
        changed
    }

    fn present(&self, bounds: Bounds<Pixels>, window: &gpui::Window) {
        let mut page = self.page.borrow_mut();
        page.present(bounds, window);
        page.restrict_input(f64::from(f32::from(bounds.size.height)), &self.rects);
    }
}

#[derive(Default)]
pub(crate) struct IndexOverlay {
    session: Option<String>,
    task: Option<Task<()>>,
    view: Option<Rc<RefCell<OverlayView>>>,
}

impl IndexOverlay {
    pub(crate) fn render(
        &mut self,
        session: Option<&str>,
        visible: bool,
        cx: &mut Context<'_, Hero>,
    ) -> Option<AnyElement> {
        if self.session.as_deref() != session {
            self.task = None;
            if let Some(view) = self.view.take() {
                view.borrow().page.borrow_mut().hide();
            }
            self.session = session.map(str::to_owned);
            self.task = self.session.as_ref().map(|_| cx.spawn(async move |hero, cx| {
                match crate::transport::http("HEAD", PATH).await {
                    Ok((200, _)) => {}
                    Ok((204 | 404, _)) => return,
                    Ok((status, _)) => {
                        eprintln!("desktop index overlay probe returned HTTP {status}");
                        return;
                    }
                    Err(error) => {
                        eprintln!("desktop index overlay probe failed: {error}");
                        return;
                    }
                }
                let (Some(host), Some(cookie)) =
                    (crate::transport::host_origin(), crate::transport::host_cookie())
                else { return };
                let Ok(view) = hero.update(cx, |hero, cx| {
                    let (page, receiver) = make_page(host.to_owned(), cookie.to_owned(), cx);
                    page.borrow_mut().load(&format!("{host}{PATH}"));
                    let view = Rc::new(RefCell::new(OverlayView {
                        page, receiver, loaded: false, failed: false,
                        waiting_for_rects: false, rects: Vec::new(),
                    }));
                    hero.index_overlay.view = Some(view.clone());
                    cx.notify();
                    view
                }) else { return };
                loop {
                    cx.background_executor().timer(PUMP).await;
                    let mut overlay = view.borrow_mut();
                    if overlay.pump() && hero.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                    if overlay.failed {
                        eprintln!("desktop index overlay document did not load");
                        let _ = hero.update(cx, |hero, cx| {
                            hero.index_overlay.view = None;
                            cx.notify();
                        });
                        return;
                    }
                }
            }));
        }
        let view = self.view.as_ref()?.clone();
        if !visible {
            view.borrow().page.borrow_mut().hide();
            return None;
        }
        Some(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    view.borrow().present(bounds, window);
                },
            )
            .absolute()
            .inset_0()
            .into_any_element(),
        )
    }
}
