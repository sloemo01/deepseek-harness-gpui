//! Live View in its own window: a floating panel that stays shown when DSH's
//! main window hides for foreground control, with the view's controls and a
//! message box that sends to the same chat.
//!
//! The panel shows the same screen as the chat row; moving between them
//! restarts the capture with the new window as its host, never a second
//! stream. While the agent may use the real pointer, clicks pass through the
//! panel to the window underneath: all of it during a real-pointer action,
//! the picture between actions, so Back to chat and Stop still work.
//!
//! In a browser the panel is drawn inside the page (`page.rs`).
#[cfg(target_os = "macos")]
use super::Layout;
use super::{Hero, Label, Screen, live};
use dsh_client_ui_primitives::units::u146c::text_input::{TextInput, TextInputEvent, text_input_mouse_handlers};
use dsh_ui_prelude::{ActiveTheme, metrics::radius};
use gpui::{AnyWindowHandle, App, Context, Entity, Render, Subscription, WeakEntity, Window, div, prelude::*, px};
#[cfg(target_os = "macos")]
use gpui::{Bounds, TitlebarOptions, WindowBounds, WindowKind, WindowOptions, point, size};

/// What holds the open pop-out.
#[cfg(target_os = "macos")]
pub(super) type Handle = AnyWindowHandle;
#[cfg(any(windows, target_arch = "wasm32"))]
pub(super) type Handle = Entity<PopOut>;

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn dsh_window_ignores_mouse(view: *mut std::ffi::c_void, ignore: bool);
    fn dsh_window_pointer_in_bands(view: *mut std::ffi::c_void, top: f64, bottom: f64) -> bool;
    fn dsh_window_floats(view: *mut std::ffi::c_void);
}

/// The panel's first size, and its distance from the display's edges.
#[cfg(target_os = "macos")]
const SIZE: (f32, f32) = (720., 520.);
#[cfg(target_os = "macos")]
const INSET: f32 = 16.;
/// Room on the left of the toolbar for the window buttons.
#[cfg(target_os = "macos")]
const TRAFFIC_LIGHTS: f32 = 72.;
#[cfg(any(windows, target_arch = "wasm32"))]
const TRAFFIC_LIGHTS: f32 = 12.;
const BAR: f32 = 36.;
/// Height of the message box row under the picture.
#[cfg(target_os = "macos")]
const COMPOSER: f32 = 46.;

pub(super) struct PopOut {
    hero: WeakEntity<Hero>,
    main: AnyWindowHandle,
    /// The chat and picture shown, handed over by the chat: drawing never
    /// reads the chat, which may be mid-update when this window first draws.
    shown: Option<(String, Entity<Screen>)>,
    message: Entity<TextInput>,
    _events: Subscription,
    #[cfg(any(windows, target_arch = "wasm32"))]
    pub(super) place: super::place::Place,
}

/// Show the chat's picture in a panel of the page.
#[cfg(any(windows, target_arch = "wasm32"))]
pub(super) fn open(session: String, screen: Entity<Screen>, window: &mut Window, cx: &mut Context<Hero>) -> Handle {
    let hero = cx.entity().downgrade();
    let main = window.window_handle();
    cx.new(|cx| {
        let mut panel = PopOut::new(hero, main, window, cx);
        panel.shown = Some((session, screen));
        panel
    })
}

/// Show the chat's picture in the pop-out `window`.
#[cfg(target_os = "macos")]
pub(super) fn show(window: AnyWindowHandle, session: String, screen: Entity<Screen>, cx: &mut App) {
    if let Some(window) = window.downcast::<PopOut>() {
        let _ = window.update(cx, |popout, _, cx| {
            popout.shown = Some((session, screen));
            cx.notify();
        });
    }
}

/// Open the panel at the bottom right of the main window's display.
#[cfg(target_os = "macos")]
pub(super) fn open(main: &mut Window, cx: &mut Context<Hero>) -> anyhow::Result<AnyWindowHandle> {
    let display = main.display(cx);
    let area = display.as_ref().map(|d| d.bounds()).unwrap_or_else(|| main.bounds());
    let origin = point(
        area.origin.x + area.size.width - px(SIZE.0 + INSET),
        area.origin.y + area.size.height - px(SIZE.1 + INSET),
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, size(px(SIZE.0), px(SIZE.1))))),
        titlebar: Some(TitlebarOptions {
            title: Some("Live View".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(12.), px(12.))),
        }),
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: true,
        is_minimizable: false,
        display_id: display.map(|d| d.id()),
        window_min_size: Some(size(px(360.), px(260.))),
        ..WindowOptions::default()
    };
    let hero = cx.entity().downgrade();
    let main = main.window_handle();
    let panel = cx.open_window(options, |window, cx| {
        // SAFETY: AppKit calls on the main thread, where GPUI runs this.
        unsafe { dsh_window_floats(super::host_view(window)) };
        let close_hero = hero.clone();
        window.on_window_should_close(cx, move |_, cx| {
            // Closing the panel puts the view back in the chat; the chat side
            // removes this window.
            let hero = close_hero.clone();
            cx.defer(move |cx| {
                let _ = main.update(cx, |_, main, cx| {
                    let _ = hero.update(cx, |hero, cx| hero.set_live_layout(Layout::Inline, main, cx));
                });
            });
            false
        });
        cx.new(|cx| PopOut::new(hero, main, window, cx))
    })?;
    Ok(panel.into())
}

/// Let clicks pass through the panel while the agent may use the real
/// pointer (`pass`): all of it while a real-pointer action runs (`acting`),
/// and the picture between actions. Between actions the toolbar and the
/// message box take clicks, so Back to chat, Stop and the field stay usable.
/// A foreground call waits for the poll after it starts to clear the panel
/// ([`live::set_popout_clear`]) before it moves the real pointer.
#[cfg(target_os = "macos")]
pub(super) fn pass_clicks(window: &Window, pass: bool, acting: bool) {
    let view = super::host_view(window);
    // SAFETY: AppKit calls on the main thread, where GPUI runs this.
    let over_controls =
        pass && !acting && unsafe { dsh_window_pointer_in_bands(view, BAR as f64, COMPOSER as f64) };
    // SAFETY: as above.
    unsafe { dsh_window_ignores_mouse(view, pass && !over_controls) };
}

impl PopOut {
    fn new(hero: WeakEntity<Hero>, main: AnyWindowHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let message = cx.new(|cx| {
            let mut input = TextInput::new("", 13.0, window, cx);
            input.configure(Label::Message.text(cx).into(), false, cx);
            input
        });
        let events = cx.subscribe(&message, |panel: &mut Self, _, event, cx| match event {
            TextInputEvent::Enter => panel.send(cx),
            TextInputEvent::Focus | TextInputEvent::Blur => cx.notify(),
            TextInputEvent::Changed => {}
        });
        Self {
            hero,
            main,
            shown: None,
            message,
            _events: events,
            #[cfg(any(windows, target_arch = "wasm32"))]
            place: Default::default(),
        }
    }

    /// Run `act` on the chat, in the main window, after the panel's own
    /// update ends: an action that moves the view back into the chat or
    /// stops it updates this panel's window too, which cannot be done from
    /// inside it.
    fn with_hero(&self, cx: &mut App, act: impl FnOnce(&mut Hero, &mut Window, &mut Context<Hero>) + 'static) {
        let hero = self.hero.clone();
        let main = self.main;
        cx.defer(move |cx| {
            let _ = main.update(cx, |_, main, cx| {
                let _ = hero.update(cx, |hero, cx| act(hero, main, cx));
            });
        });
    }

    /// Send the typed message to the chat: it steers the running turn.
    fn send(&mut self, cx: &mut Context<Self>) {
        let text = self.message.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.message.update(cx, |input, cx| input.set_value("", cx));
        self.with_hero(cx, move |hero, main, cx| hero.submit(&text, true, main, cx));
    }
}

impl Render for PopOut {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let shown = self.shown.clone();
        let target = shown.as_ref().and_then(|(session, _)| live::target(session));
        let manual = shown.as_ref().is_some_and(|(_, screen)| screen.read(cx).manual);
        let ready = shown.as_ref().is_some_and(|(_, screen)| screen.read(cx).ready());
        let app = target.as_ref().map(|target| target.app.clone()).unwrap_or_default();
        let paused = target.as_ref().is_some_and(|target| target.paused);
        let busy = target.as_ref().is_some_and(|target| target.busy);
        let button = |id: &'static str, label: Label, cx: &mut Context<Self>| {
            div()
                .id(id)
                .flex_none()
                .px(px(8.))
                .py(px(2.))
                .rounded(px(6.))
                .border_1()
                .border_color(p.alias_border_l1)
                .cursor_pointer()
                // In a page, pressing a button must not grab the band behind it.
                .when(cfg!(target_arch = "wasm32"), |button| button.occlude())
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .text_color(if label == Label::Stop { p.alias_state_error_primary } else { p.alias_label_primary })
                .child(label.text(cx))
                .on_click(cx.listener(move |panel, _, _, cx| {
                    panel.with_hero(cx, move |hero, main, cx| hero.live_view_action(label, main, cx));
                }))
        };
        #[cfg(target_os = "macos")]
        let band = super::super::shell::window_drag_band(BAR);
        #[cfg(any(windows, target_arch = "wasm32"))]
        let band = super::page::drag_band(BAR, cx);
        #[cfg(target_os = "macos")]
        let handles = None::<gpui::AnyElement>;
        #[cfg(any(windows, target_arch = "wasm32"))]
        let handles = super::page::handles(cx);
        let toolbar = div()
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(BAR))
            .pl(px(TRAFFIC_LIGHTS))
            .pr(px(8.))
            .text_size(px(12.))
            .text_color(p.alias_label_primary)
            .child(band)
            .child(div().flex_1().min_w_0().truncate().child(app))
            .when(paused, |bar| bar.child(button("popout-resume", Label::Resume, cx)))
            .when(!manual && !paused && ready && !busy, |bar| bar.child(button("popout-take-over", Label::TakeOver, cx)))
            .child(button("popout-back", Label::Undock, cx))
            .child(button("popout-stop", Label::Stop, cx));
        let field = text_input_mouse_handlers(div(), self.message.clone())
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .h(px(30.))
            .px(px(10.))
            .overflow_hidden()
            .rounded(px(8.))
            .bg(p.alias_bg_layer_1)
            .border_1()
            .border_color(p.alias_border_l1)
            .text_color(p.alias_label_primary)
            .cursor_text()
            .child(self.message.clone());
        let composer = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .p(px(8.))
            .child(field)
            .child(
                div()
                    .id("popout-send")
                    .flex_none()
                    .px(px(10.))
                    .py(px(5.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .bg(p.alias_state_business_primary)
                    .text_color(gpui::white())
                    .text_size(px(12.))
                    .child(Label::Send.text(cx))
                    .on_click(cx.listener(|panel, _, _, cx| panel.send(cx))),
            );
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.specific_menu)
            // The page's panel has no window that rounds its corners.
            .when(cfg!(target_arch = "wasm32"), |panel| panel.rounded(px(radius::LG)))
            .text_size(px(13.))
            .child(toolbar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .when_some(shown.map(|(_, screen)| screen), |body, screen| body.child(screen)),
            )
            .child(composer)
            .children(handles)
    }
}
