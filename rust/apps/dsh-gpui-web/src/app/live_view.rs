//! Local, opt-in window video for the active chat. The agent never receives
//! preview frames. The capture, poll task and input surface have one lifetime.
//!
//! DSH in a browser shows this same view. `platform::live` and
//! `platform::live_capture` then reach the Mac over the network, and the
//! pop-out is a panel inside the page (`page.rs`).
#[cfg(target_os = "macos")]
pub(super) mod compact;
mod aim;
mod copy;
#[cfg(target_arch = "wasm32")]
mod page;
#[cfg(any(target_arch = "wasm32", test))]
mod place;
mod pointer;
mod popout;
mod screen;
mod zoom;

use super::Hero;
use super::cua_authorize::previews_blocked;
use crate::platform::live::{self, Target, rollout};
use crate::platform::live_capture::Capture;
use copy::Label;
use dsh_ui_prelude::ActiveTheme;
use gpui::{AnyElement, App, Context, Entity, Instant, Keystroke, Subscription, Task, Window, div, prelude::*, px};
pub(in crate::app) use screen::Screen;
use std::time::Duration;

/// Where the one viewer stream is shown. Changing it moves the same screen;
/// it never starts a second capture.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Layout {
    /// A row below the chat header.
    #[default]
    Inline,
    /// The same row, taller.
    Expanded,
    /// A tab in the right dock.
    Docked,
    /// Its own floating window, shown also while DSH's main window hides.
    Window,
}

impl Layout {
    /// The largest captured frame this layout shows.
    fn ceiling(self) -> u32 {
        match self {
            Layout::Inline => screen::ROW_EDGE,
            Layout::Expanded | Layout::Docked | Layout::Window => screen::LARGE_EDGE,
        }
    }
}

/// Layout choices kept while the app runs. No live state or pixels.
#[derive(Clone, Copy, Default)]
pub(super) struct Prefs {
    pub(super) layout: Layout,
    pub(super) pinned: bool,
}

pub(super) struct LiveView {
    session: String,
    follow_generation: u64,
    layout: Layout,
    screen: Entity<Screen>,
    /// The pop-out window while the layout is [`Layout::Window`].
    popout: Option<popout::Handle>,
    _poll: Task<()>,
    _activation: Subscription,
}

/// Recovery belongs to one window generation in one chat. Closing, Stop and
/// the end of the turn forget it. Only transient failures reopen by themselves.
pub(super) struct Resume {
    session: String,
    target: Target,
    tried: Instant,
    recovery: Recovery,
}

/// Only transient loss of visibility or geometry owns a retry timer. A failed
/// preview holds neither a capture nor a timer until the person retries it.
enum Recovery {
    Waiting { _retry: Task<()> },
    Failed(Failure),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Permission,
    Unavailable,
    Capture,
    Display,
    /// Only a page hears of it: the app's own window is behind the lock too.
    Locked,
}

impl Failure {
    fn from_reason(reason: &str) -> Option<Self> {
        match reason {
            "hidden" | "target" => None,
            "permission" => Some(Self::Permission),
            "unavailable" => Some(Self::Unavailable),
            "display" => Some(Self::Display),
            "locked" => Some(Self::Locked),
            _ => Some(Self::Capture),
        }
    }

    fn label(self) -> Label {
        match self {
            Self::Permission => Label::PermissionRequired,
            Self::Unavailable => Label::Unavailable,
            Self::Capture => Label::CaptureFailed,
            Self::Display => Label::DisplayFailed,
            Self::Locked => Label::Locked,
        }
    }
}

impl Resume {
    fn failed_for(&self, session: &str, target: &Target) -> Option<Failure> {
        match self.recovery {
            Recovery::Failed(failure) if resumes(self, session, target) => Some(failure),
            _ => None,
        }
    }
}

/// How often a quiet reopen is tried.
/// Height of the card's row of buttons.
const TOOLBAR: f32 = 40.;
const RESUME_EVERY: Duration = Duration::from_millis(500);

/// Whether a waiting view reopens on the chat's current target.
fn resumes(resume: &Resume, session: &str, now: &Target) -> bool {
    session == resume.session && same_window(&resume.target, now)
}

/// Poll faster while the person drives the window, for 60 frames a second,
/// and while the agent may use the real pointer under a pop-out, so the panel
/// lets an agent click through before the click lands.
fn view_poll(hero: &Hero, cx: &Context<Hero>) -> Duration {
    match &hero.live_view {
        Some(view) if view.screen.read(cx).manual => screen::POLL_DRIVING,
        #[cfg(target_os = "macos")]
        Some(view) if view.popout.is_some() && live::foreground_armed() => screen::POLL_DRIVING,
        _ => screen::POLL_WATCHING,
    }
}

/// The `NSView` of DSH's window, or null when it has none.
#[cfg(target_os = "macos")]
pub(super) fn host_view(window: &Window) -> *mut std::ffi::c_void {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::AppKit(handle)) => handle.ns_view.as_ptr(),
        _ => std::ptr::null_mut(),
    }
}

/// Start a capture of the chat's window, to be shown in `window`.
#[cfg(target_os = "macos")]
fn capture(_session: &str, target: &Target, window: &Window) -> Result<Capture, String> {
    let host = host_view(window);
    if host.is_null() {
        return Err("unavailable".to_owned());
    }
    Capture::start(host, target.pid, target.window_id, screen::FIRST_EDGE)
}

#[cfg(target_arch = "wasm32")]
fn capture(session: &str, target: &Target, _window: &Window) -> Result<Capture, String> {
    Capture::start(session, target, screen::FIRST_EDGE)
}

fn same_window(a: &Target, b: &Target) -> bool {
    a.generation == b.generation && a.pid == b.pid && a.window_id == b.window_id && a.app == b.app
}

/// What a viewer showing `shown` does when the chat's target is `current`.
#[derive(Debug, PartialEq)]
enum Next {
    /// The agent works in the shown window.
    Keep,
    /// Pinned: keep the shown window; the agent works in this application.
    Elsewhere(String),
    /// Unpinned and the agent moved: reopen on its window when Follow is on.
    Moved,
    /// The task ended or was stopped.
    Close,
}

fn next(shown: &Target, pinned: bool, current: Option<&Target>) -> Next {
    match current {
        None => Next::Close,
        Some(now) if same_window(shown, now) => Next::Keep,
        Some(now) if pinned => Next::Elsewhere(now.app.clone()),
        Some(_) => Next::Moved,
    }
}

/// What a popped-out view does next: it follows only its chat's target.
fn popout_next(view: &LiveView, cx: &App) -> Next {
    let screen = view.screen.read(cx);
    next(&screen.target, screen.pinned, live::target(&view.session).as_ref())
}

impl Hero {
    fn live_target(&self) -> Option<(&str, Target)> {
        if !rollout().preview
            || self.embedded()
            || self.turn.opening
            || self.trajectory.is_some()
            || self.plugin_view.is_some()
            || self.dock_covers_main()
            || self.pages.active.is_some()
            || !self.turn_running()
        {
            return None;
        }
        let session = self.turn.session.as_deref()?;
        Some((session, live::target(session)?))
    }

    /// Called before every root render (including page changes), and while the
    /// preview is running. Never silently retarget a viewer to a different app.
    ///
    /// A view opens only after the draw: opening a pop-out draws its window at
    /// once, and that clears the element memory the running draw still uses.
    pub(super) fn check_live_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if previews_blocked(cx) {
            self.live_resume = None;
            if self.live_view.is_some() {
                cx.defer_in(window, |hero, window, cx| hero.close_live_view(window, cx));
            }
            return;
        }
        let Some(view) = &self.live_view else {
            if let Some(resume) = &self.live_resume {
                if matches!(resume.recovery, Recovery::Waiting { .. }) {
                    cx.defer_in(window, |hero, window, cx| hero.resume_live_view(window, cx));
                } else if self.pages.active.is_none()
                    && !self.live_target().is_some_and(|(id, now)| resumes(resume, id, &now))
                {
                    self.live_resume = None;
                }
            }
            return;
        };
        // A popped-out view does not depend on the chat's window: it follows
        // only its chat's target.
        if view.popout.is_some() {
            if !matches!(popout_next(view, cx), Next::Keep | Next::Elsewhere(_)) {
                cx.defer_in(window, |hero, window, cx| hero.check_popout(window, cx));
            }
            return;
        }
        // DSH need not be the active app: the native capture ends when its
        // window is hidden, covered, minimized, on another Space or locked.
        let visible = !self.text_fixture
            && !super::plugin_bridge::full_client_active()
            && !self.overlay_open()
            && self.conversing()
            && self.turn.follow_generation == view.follow_generation
            && self.column_width(window) > 1.
            && (view.layout != Layout::Docked || self.panels.live_tab_showing());
        let current = self.live_target().map(|(session, target)| (session.to_owned(), target));
        let screen = view.screen.read(cx);
        let ours = current.as_ref().filter(|(session, _)| *session == view.session);
        let next = next(&screen.target, screen.pinned, ours.map(|(_, target)| target));
        if visible && matches!(next, Next::Keep | Next::Elsewhere(_)) {
            return;
        }
        // Follow moves an open viewer to the next approved window of the same
        // task. The old pixels and input mapping go with the old screen.
        let follow = visible
            && next == Next::Moved
            && rollout().follow;
        self.close_live_view(window, cx);
        if follow && let Some((session, target)) = current {
            cx.defer_in(window, move |hero, window, cx| hero.open_live_view(session, target, window, cx));
        }
    }

    /// Follow or close a popped-out view whose chat's target changed.
    fn check_popout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.live_view.as_ref().filter(|view| view.popout.is_some()) else { return };
        let now = live::target(&view.session);
        match popout_next(view, cx) {
            Next::Keep | Next::Elsewhere(_) => {}
            Next::Moved if rollout().follow => {
                let session = view.session.clone();
                self.close_live_view(window, cx);
                if let Some(target) = now {
                    self.open_live_view(session, target, window, cx);
                }
            }
            _ => self.close_live_view(window, cx),
        }
    }

    fn close_live_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.live_resume = None;
        #[cfg(target_os = "macos")]
        live::set_popout_clear(false, false);
        if let Some(view) = self.live_view.take() {
            #[cfg(target_os = "macos")]
            if let Some(popout) = view.popout {
                let screen = view.screen.clone();
                let _ = popout.update(cx, |_, popout, cx| {
                    screen.update(cx, |screen, cx| screen.close(popout, cx));
                    popout.remove_window();
                });
                return;
            }
            view.screen.update(cx, |screen, cx| screen.close(window, cx));
            if self.panels.drop_live_tabs() {
                self.sync_right_width(window);
            }
        }
    }

    /// Move the open screen between the chat row and the right dock.
    pub(super) fn set_live_layout(&mut self, layout: Layout, window: &mut Window, cx: &mut Context<Self>) {
        self.live_prefs.layout = layout;
        // While DSH is the small full-control chat, which shows no Live View,
        // a popped-out view sent back to the chat closes its panel and reopens
        // in the chat once DSH's window returns.
        if layout != Layout::Window
            && self.compact_shrunk()
            && let Some(view) = self.live_view.as_ref().filter(|view| view.popout.is_some())
        {
            let shown = (view.session.clone(), view.screen.read(cx).target.clone());
            self.close_live_view(window, cx);
            self.keep_for_resume(shown.0, shown.1, window, cx);
            cx.notify();
            return;
        }
        let Some(view) = &mut self.live_view else { return };
        if (layout == Layout::Window) != (view.layout == Layout::Window) && !self.move_live_window(layout, window, cx) {
            return;
        }
        let Some(view) = &mut self.live_view else { return };
        let was = std::mem::replace(&mut view.layout, layout);
        let screen = view.screen.clone();
        screen.update(cx, |screen, _| screen.ceiling = layout.ceiling());
        if layout == Layout::Docked && was != Layout::Docked {
            self.open_right();
            self.panels.open_live(screen);
            self.sync_right_width(window);
        } else if layout != Layout::Docked && was == Layout::Docked && self.panels.drop_live_tabs() {
            self.sync_right_width(window);
        }
        cx.notify();
    }

    /// Move the open screen into or out of its own window, restarting the
    /// capture with the new window as host. False when that failed: the
    /// view is closed then.
    #[cfg(target_os = "macos")]
    fn move_live_window(&mut self, layout: Layout, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(view) = &mut self.live_view else { return false };
        let screen = view.screen.clone();
        let session = view.session.clone();
        let target = screen.read(cx).target.clone();
        let mut failure = "unavailable".to_owned();
        let moved = if layout == Layout::Window {
            if view.layout == Layout::Docked && self.panels.drop_live_tabs() {
                self.sync_right_width(window);
            }
            popout::open(window, cx).ok().and_then(|popout| {
                let capture = popout
                    .update(cx, |_, popout, _| capture(&session, &target, popout))
                    .unwrap_or_else(|_| Err("unavailable".to_owned()));
                let capture = match capture {
                    Ok(capture) => capture,
                    Err(reason) => {
                        failure = reason;
                        let _ = popout.update(cx, |_, popout, _| popout.remove_window());
                        return None;
                    }
                };
                screen.update(cx, |screen, cx| screen.rehost(capture, window, cx));
                popout::show(popout, session.clone(), screen.clone(), cx);
                Some(popout)
            })
        } else {
            let popout = view.popout;
            let capture = capture(&session, &target, window).inspect_err(|reason| failure.clone_from(reason)).ok();
            capture.map(|capture| {
                match popout {
                    Some(popout) => {
                        let _ = popout.update(cx, |_, popout, cx| {
                            screen.update(cx, |screen, cx| screen.rehost(capture, popout, cx));
                            popout.remove_window();
                        });
                    }
                    None => screen.update(cx, |screen, cx| screen.rehost(capture, window, cx)),
                }
                window.window_handle()
            })
        };
        match moved {
            Some(handle) => {
                let following = self.turn.follow_generation;
                let open = self.turn.session.clone();
                if let Some(view) = &mut self.live_view {
                    view.popout = (layout == Layout::Window).then_some(handle);
                    // A message sent from the pop-out can restart the chat's
                    // follow; the view coming back is still its chat's view.
                    if layout != Layout::Window && open.as_deref() == Some(view.session.as_str()) {
                        view.follow_generation = following;
                    }
                }
                true
            }
            None => {
                self.close_live_view(window, cx);
                self.recover_preview(session, target, &failure, window, cx);
                false
            }
        }
    }

    /// Run `act` on the open screen in the window that shows it.
    fn in_view_window<R>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Screen, &mut Window, &mut Context<Screen>) -> R,
    ) -> Option<R> {
        let view = self.live_view.as_ref()?;
        let screen = view.screen.clone();
        match view.popout {
            #[cfg(target_os = "macos")]
            Some(popout) => popout.update(cx, |_, popout, cx| screen.update(cx, |screen, cx| act(screen, popout, cx))).ok(),
            _ => Some(screen.update(cx, |screen, cx| act(screen, window, cx))),
        }
    }

    /// A Live View control from the pop-out window, for the view it shows.
    pub(super) fn live_view_action(&mut self, action: Label, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &self.live_view else { return };
        let session = view.session.clone();
        let expected = view.screen.read(cx).target.clone();
        self.live_action(action, &session, &expected, window, cx);
    }

    fn recover_preview(&mut self, session: String, target: Target, reason: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(failure) = Failure::from_reason(reason) {
            self.live_resume = Some(Resume {
                session, target, tried: Instant::now(), recovery: Recovery::Failed(failure),
            });
        } else {
            self.keep_for_resume(session, target, window, cx);
        }
        cx.notify();
    }

    /// Remember an open view whose capture ended on its own, and retry it.
    fn keep_for_resume(&mut self, session: String, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let retry = cx.spawn_in(window, async move |owner, cx| {
            loop {
                cx.background_executor().timer(RESUME_EVERY).await;
                let waiting = owner
                    .update_in(cx, |hero, window, cx| {
                        hero.resume_live_view(window, cx);
                        hero.live_resume.as_ref().is_some_and(|r| matches!(r.recovery, Recovery::Waiting { .. }))
                    })
                    .unwrap_or(false);
                if !waiting {
                    break;
                }
            }
        });
        self.live_resume = Some(Resume { session, target, tried: Instant::now(), recovery: Recovery::Waiting { _retry: retry } });
    }

    /// Reopen a view that ended on its own, once its window is the same
    /// chat's target again and DSH's window can show it.
    fn resume_live_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(resume) = &self.live_resume else { return };
        if !matches!(resume.recovery, Recovery::Waiting { .. }) {
            return;
        }
        let current = self.live_target().map(|(session, target)| (session.to_owned(), target));
        let Some((session, target)) = current.filter(|(session, now)| resumes(resume, session, now)) else {
            self.live_resume = None;
            return;
        };
        if self.live_view.is_some()
            || self.overlay_open()
            || self.compact_shrunk()
            || resume.tried.elapsed() < RESUME_EVERY / 2
            || !self.conversing()
        {
            return;
        }
        if let Some(resume) = &mut self.live_resume {
            resume.tried = Instant::now();
        }
        match self.start_live_view(session, target, window, cx) {
            Ok(()) => cx.notify(),
            Err(reason) => {
                if let Some(failure) = Failure::from_reason(&reason)
                    && let Some(resume) = &mut self.live_resume
                {
                    resume.recovery = Recovery::Failed(failure);
                    cx.notify();
                }
            }
        }
    }

    fn open_live_view(
        &mut self,
        session: String,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if previews_blocked(cx) || self.live_view.is_some() || self.overlay_open() {
            return;
        }
        match self.start_live_view(session.clone(), target.clone(), window, cx) {
            Ok(()) => {}
            Err(reason) => self.recover_preview(session, target, &reason, window, cx),
        }
    }

    /// Start the capture with the window that shows it as host: DSH's own, or
    /// a new pop-out.
    ///
    /// A view waiting to reopen tries every few hundred milliseconds, so a
    /// capture that cannot start must fail before its window opens, or each
    /// try flashes an empty window.
    #[cfg(target_os = "macos")]
    fn host_capture(
        session: &str,
        target: &Target,
        layout: Layout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(Capture, Option<popout::Handle>), String> {
        if layout != Layout::Window {
            return Ok((capture(session, target, window)?, None));
        }
        Capture::ready(target.pid, target.window_id)?;
        let popout = popout::open(window, cx).map_err(|_| "unavailable".to_owned())?;
        let started = popout
            .update(cx, |_, popout, _| capture(session, target, popout))
            .unwrap_or_else(|_| Err("unavailable".to_owned()));
        match started {
            Ok(capture) => Ok((capture, Some(popout))),
            Err(reason) => {
                let _ = popout.update(cx, |_, popout, _| popout.remove_window());
                Err(reason)
            }
        }
    }

    /// Start the one viewer stream; the error is the capture's reason.
    fn start_live_view(
        &mut self,
        session: String,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let layout = self.live_prefs.layout;
        #[cfg(target_arch = "wasm32")]
        let capture = capture(&session, &target, window)?;
        #[cfg(target_os = "macos")]
        let (capture, popout) = Self::host_capture(&session, &target, layout, window, cx)?;
        self.live_resume = None;
        let pinned = self.live_prefs.pinned;
        let screen = cx.new(|cx| {
            let mut screen = Screen::new(session.clone(), target, capture, window, cx);
            screen.pinned = pinned;
            screen.ceiling = layout.ceiling();
            screen
        });
        // Losing focus keeps the view: input waits until DSH is active again.
        let activation = cx.observe_window_activation(window, |_, _, cx| cx.notify());
        // Never detach the timer. Dropping LiveView cancels it, including on a
        // fast close/reopen. The future holds only a weak reference to Hero.
        let poll = cx.spawn_in(window, async move |owner, cx| {
            let mut every = screen::POLL_WATCHING;
            loop {
                #[cfg(target_os = "macos")]
                cx.background_executor().timer(every).await;
                // A page learns of each picture as it arrives.
                #[cfg(target_arch = "wasm32")]
                crate::platform::live_capture::arrival(cx.background_executor().clone(), every).await;
                match owner.update_in(cx, |hero, window, cx| hero.poll_live_view(window, cx)) {
                    Ok(Some(next)) => every = next,
                    _ => break,
                }
            }
        });
        if layout == Layout::Docked {
            self.open_right();
            self.panels.open_live(screen.clone());
            self.sync_right_width(window);
        }
        #[cfg(target_arch = "wasm32")]
        let popout = (layout == Layout::Window).then(|| popout::open(session.clone(), screen.clone(), window, cx));
        #[cfg(target_os = "macos")]
        if let Some(popout) = popout {
            popout::show(popout, session.clone(), screen.clone(), cx);
        }
        self.live_view = Some(LiveView {
            session,
            follow_generation: self.turn.follow_generation,
            layout,
            screen,
            popout,
            _activation: activation,
            _poll: poll,
        });
        Ok(())
    }

    /// One poll of the open view. The time until the next poll, or None once
    /// the view has closed.
    fn poll_live_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Duration> {
        self.check_live_view(window, cx);
        #[cfg(target_os = "macos")]
        let popped_out = self.live_view.as_ref().is_some_and(|view| view.popout.is_some());
        if self.live_view.is_none() {
            #[cfg(target_os = "macos")]
            live::set_popout_clear(false, false);
            cx.notify();
            return None;
        }
        // While the agent may use the real pointer, clicks pass through the
        // pop-out: all of it during a real-pointer action, the picture between.
        #[cfg(target_os = "macos")]
        let pass = popped_out.then(live::foreground_armed);
        #[cfg(target_os = "macos")]
        let acting = live::foreground_call_running();
        let result = self
            .in_view_window(window, cx, |screen, view_window, cx| {
                #[cfg(target_os = "macos")]
                if let Some(pass) = pass {
                    popout::pass_clicks(view_window, pass, acting);
                }
                screen.tick(view_window, cx)
            })
            .unwrap_or_else(|| Err("hidden".into()));
        // Foreground calls wait for this before they move the real pointer.
        #[cfg(target_os = "macos")]
        live::set_popout_clear(pass.is_some(), pass == Some(true) && acting);
        let Some(view) = &self.live_view else { return None };
        match result {
            Ok(true) => cx.notify(), // toolbar changed; frames notify only the child
            Ok(false) => {}
            Err(reason) => {
                let shown = (view.session.clone(), view.screen.read(cx).target.clone());
                self.close_live_view(window, cx);
                self.recover_preview(shown.0, shown.1, &reason, window, cx);
                return None;
            }
        }
        Some(view_poll(self, cx))
    }

    /// Route keys before the chat shortcuts, only after an explicit takeover
    /// and a click inside the image. Escape releases keyboard focus locally.
    pub(super) fn live_view_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(view) = &self.live_view else { return false };
        let popped = view.popout.is_some();
        if !view.screen.read(cx).focused(window) || (!popped && self.overlay_open()) {
            return false;
        }
        // `window` is the one the key reached: the pop-out's own, when popped.
        if !popped {
            self.check_live_view(window, cx);
        }
        if let Some(view) = &self.live_view {
            view.screen.update(cx, |screen, cx| screen.key(key, window, cx));
        }
        true
    }

    fn live_action(
        &mut self,
        action: Label,
        session: &str,
        expected: &Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A click may have been rendered for an earlier turn or window. This
        // applies to Stop too: never cancel a new turn in the same chat.
        let popped = self.live_view.as_ref().is_some_and(|view| view.popout.is_some() && view.session == session);
        let now = if popped { live::target(session) } else { self.live_target().filter(|(id, _)| *id == session).map(|(_, now)| now) };
        let Some(target) = now.filter(|now| same_window(expected, now)) else {
            self.check_live_view(window, cx);
            cx.notify();
            return;
        };
        match action {
            Label::Close => self.close_live_view(window, cx),
            Label::Stop => {
                // This already cancels the agent locally. A second asynchronous
                // session cancellation could race the beginning of another turn.
                live::stop(session, &target);
                self.close_live_view(window, cx);
            }
            Label::Open => self.open_live_view(session.to_owned(), target, window, cx),
            Label::Retry | Label::Permissions => {
                let failure = self.live_resume.as_ref().and_then(|r| r.failed_for(session, &target));
                if action == Label::Retry && failure.is_some() {
                    self.open_live_view(session.to_owned(), target, window, cx);
                } else if action == Label::Permissions && failure == Some(Failure::Permission) {
                    self.open_panel(super::pages::Panel::Plugins, window, cx);
                    if let Some(page) = self.pages.plugins() {
                        page.update(cx, |page, cx| page.show_cua_bundle(cx));
                    }
                }
            }
            Label::TakeOver => {
                if self.live_view.is_none() {
                    return;
                }
                if live::take_over(session, &target) {
                    self.in_view_window(window, cx, |screen, window, cx| screen.arm(window, cx));
                } else {
                    let why = if target.busy { Label::Busy } else { Label::Refused };
                    self.show_warning_toast(why.text(cx).into(), window, cx);
                }
            }
            Label::Pin | Label::Follow => {
                let pinned = action == Label::Pin;
                self.live_prefs.pinned = pinned;
                if let Some(view) = &self.live_view {
                    view.screen.update(cx, |screen, cx| {
                        screen.pinned = pinned;
                        cx.notify();
                    });
                }
                // Unpinning while the agent works elsewhere follows it now.
                self.check_live_view(window, cx);
            }
            Label::Keyboard => {
                self.in_view_window(window, cx, |screen, window, _| screen.type_in(window));
            }
            Label::Expand => self.set_live_layout(Layout::Expanded, window, cx),
            Label::Shrink | Label::Undock => self.set_live_layout(Layout::Inline, window, cx),
            Label::Dock => self.set_live_layout(Layout::Docked, window, cx),
            Label::PopOut => self.set_live_layout(Layout::Window, window, cx),
            Label::Resume if target.paused => {
                if !live::resume(session, &target) {
                    self.show_warning_toast(Label::Busy.text(cx).into(), window, cx);
                } else {
                    self.in_view_window(window, cx, |screen, window, cx| screen.sync_target(window, cx));
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// Whether a phone's keyboard is open for the window in the Live View
    /// card. The message box then leaves its room to the picture.
    pub(super) fn typing_into_view(&self, window: &Window, cx: &App) -> bool {
        self.touch_keyboard.open(window.viewport_size())
            && self.live_view.as_ref().is_some_and(|view| {
                !matches!(view.layout, Layout::Docked | Layout::Window) && view.screen.read(cx).focused(window)
            })
    }

    /// The Live View card, directly above the composer. It shares the
    /// composer dock's material: card width, large radius and panel elevation.
    pub(super) fn live_view_row(&self, asking: bool, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        use dsh_client_ui_primitives::units::u129a::{ButtonKind, ButtonSize, button};
        use dsh_client_ui_primitives::units::u131b::controls::{StateDotAppearance, StateDotState, state_dot};
        use dsh_ui_prelude::metrics::radius;

        let (session, target) = self.live_target()?;
        let theme = cx.theme();
        let p = theme.palette;
        let screen = self
            .live_view
            .as_ref()
            .filter(|view| {
                let screen = view.screen.read(cx);
                view.session == session && (screen.pinned || same_window(&screen.target, &target))
            })
            .map(|view| &view.screen);
        let ready = screen.is_some_and(|screen| screen.read(cx).ready());
        let failure = self.live_resume.as_ref().and_then(|r| r.failed_for(session, &target));
        let act = |label: Label| {
            let session = session.to_owned();
            let expected = target.clone();
            cx.listener(move |hero, _: &gpui::ClickEvent, window, cx| {
                hero.live_action(label, &session, &expected, window, cx);
            })
        };
        let text_button = |label: Label, kind: ButtonKind, enabled: bool| {
            button(
                ("live-view-button", label as usize),
                kind,
                ButtonSize::Small,
                label.text(cx),
                enabled.then(|| act(label)),
                cx,
            )
        };
        let tool = |id: &'static str, glyph: &'static str, label: Label, on: bool| {
            super::file_view::toggle_tool(id, glyph, label.text(cx).into(), on, cx).on_click(act(label))
        };
        let manual = screen.is_some_and(|s| s.read(cx).manual);
        let status = if target.paused && (target.input_failed || screen.is_some_and(|s| s.read(cx).input_rejected)) {
            Some(Label::InputFailed)
        } else if screen.is_some() && !ready {
            Some(Label::Loading)
        } else if let Some(hint) = screen.and_then(|s| s.read(cx).hint).filter(|hint| match hint {
            Label::Busy => target.busy,
            // Only while the person drives: Resume hands control back.
            _ => target.paused,
        }) {
            Some(hint)
        } else if target.paused {
            Some(if manual { Label::Manual } else { Label::Paused })
        } else if target.busy && screen.is_some() {
            Some(Label::Active)
        } else {
            None
        };
        let dot = if failure.is_some() || status == Some(Label::InputFailed) {
            StateDotState::Error
        } else if target.paused {
            StateDotState::Warning
        } else if ready {
            StateDotState::Ongoing
        } else {
            StateDotState::Idle
        };
        let elsewhere = screen.and_then(|s| {
            let s = s.read(cx);
            s.elsewhere.as_ref().map(|app| (s.target.app.clone(), app.clone()))
        });
        let detail = match (&elsewhere, status) {
            (Some((_, working)), _) => Some(format!("{} {working}", Label::WorkingIn.text(cx))),
            (None, Some(s)) => Some(s.text(cx).to_owned()),
            (None, None) => None,
        };
        let app = elsewhere.as_ref().map_or_else(|| target.app.clone(), |(shown, _)| shown.clone());
        let layout = self.live_view.as_ref().map_or(self.live_prefs.layout, |view| view.layout);
        let pinned = screen.is_some_and(|s| s.read(cx).pinned);
        let follow = rollout().follow;
        let width = self.dock_column(window);
        // A narrow column keeps Pop out and Close; Expand and Dock need room.
        let roomy = width >= 440.;
        let finger = dsh_ui_prelude::touch::is();
        // The buttons leave no room for it there, and say the same.
        let detail = detail.filter(|_| !finger || !matches!(status, Some(Label::Manual | Label::Paused)));
        let toolbar = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_w_0()
            .h(px(TOOLBAR))
            .pl(px(12.))
            .pr(px(6.))
            .text_size(px(13.))
            .line_height(px(18.))
            .whitespace_nowrap()
            .child(state_dot(
                dot,
                None,
                StateDotAppearance::Dot,
                crate::platform::reduced_motion(),
                "live-view-dot",
                cx,
            ))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .items_baseline()
                    .gap(px(6.))
                    .overflow_hidden()
                    .child(div().flex_none().text_color(p.alias_label_primary).child(app))
                    .children(detail.map(|detail| {
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_color(p.alias_label_tertiary)
                            .child(detail)
                    })),
            )
            .when(target.paused, |bar| bar.child(text_button(Label::Resume, ButtonKind::Primary, true)))
            .when(screen.is_some() && !manual && elsewhere.is_none(), |bar| {
                bar.child(text_button(Label::TakeOver, ButtonKind::Toolbar, ready && !target.busy))
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(2.))
                    // The narrowest phones have no room for it beside Resume.
                    .when(screen.is_some() && follow && !(manual && width < 300.), |tools| {
                        tools.child(tool(
                            "live-view-pin",
                            if pinned { "pin-fill" } else { "pin-outline" },
                            if pinned { Label::Follow } else { Label::Pin },
                            pinned,
                        ))
                    })
                    // The picture has no text field that a tap could open the
                    // keyboard for.
                    .when(finger && manual && elsewhere.is_none(), |tools| {
                        tools.child(tool("live-view-keyboard", "keyboard-outline", Label::Keyboard, false))
                    })
                    .when(screen.is_some() && !matches!(layout, Layout::Docked | Layout::Window), |tools| {
                        let expanded = layout == Layout::Expanded;
                        tools
                            .when(roomy || expanded || finger, |tools| {
                                tools.child(tool(
                                    "live-view-expand",
                                    "fullscreen-outline",
                                    if expanded { Label::Shrink } else { Label::Expand },
                                    expanded,
                                ))
                            })
                            .when(roomy, |tools| {
                                tools.child(tool("live-view-dock", "panel-right-outline", Label::Dock, false))
                            })
                            // On a phone the panel would cover the chat it floats over.
                            .when(roomy || !finger, |tools| {
                                tools.child(tool("live-view-pop-out", "share-outline", Label::PopOut, false))
                            })
                    })
                    .when(matches!(layout, Layout::Docked | Layout::Window) && screen.is_some(), |tools| {
                        tools.child(tool("live-view-undock", "panel-right-outline", Label::Undock, true))
                    })
                    .child(if screen.is_some() || failure.is_some() {
                        tool("live-view-close", "close-outline", Label::Close, false)
                    } else {
                        tool("live-view-open", "eye-outline", Label::Open, false)
                    }),
            )
            .child(button(
                ("live-view-button", Label::Stop as usize),
                ButtonKind::Ghost,
                ButtonSize::Small,
                div().text_color(p.alias_state_error_primary).child(Label::Stop.text(cx)),
                Some(act(Label::Stop)),
                cx,
            ));
        let screen = screen.filter(|_| !asking && !matches!(layout, Layout::Docked | Layout::Window));
        // Fit the picture's aspect, up to a share of the window's height, so
        // the view has no letterbox bars and the transcript stays visible.
        let share = if layout == Layout::Expanded { 0.72 } else { 0.4 };
        let page = window.viewport_size();
        let typing = self.typing_into_view(window, cx);
        // All that the header, the toolbar and the message box leave.
        let taken = super::chat::HEADER_HEIGHT + TOOLBAR + self.touch_keyboard.beside_card(!typing);
        let room = f32::from(page.height) - taken - 8.;
        let share = (f32::from(page.height) * share).clamp(160., 1400.);
        let fills = finger && (typing || layout == Layout::Expanded);
        let tallest = tallest(share, room, fills, self.touch_keyboard.open(page));
        // Magnified, the picture fills all of that.
        let aspect = screen.and_then(|s| s.read(cx).aspect()).filter(|_| !(finger && layout == Layout::Expanded));
        let height = aspect.map_or(tallest, |aspect| (width / aspect).clamp(tallest.min(120.), tallest));
        Some(
            div()
                .flex_none()
                .relative()
                .w(px(width))
                .mx_auto()
                // The same gap as the cards stacked under it.
                .mb(px(6.))
                .overflow_hidden()
                .children(finger.then(|| self.touch_keyboard.measure_card()))
                .rounded(px(radius::LG))
                .backdrop_filter(px(40.0), 1.5)
                .bg(p.specific_menu)
                .shadow(theme.elevation_panel(p.alias_border_l1))
                .flex()
                .flex_col()
                .child(toolbar)
                .when_some(failure, |panel, failure| {
                    panel.child(
                        div().flex().flex_col().gap(px(6.)).px(px(12.)).pb(px(10.))
                            .text_size(px(13.)).line_height(px(18.)).text_color(p.alias_label_primary)
                            .child(failure.label().text(cx))
                            .child(div().flex().flex_wrap().gap(px(6.))
                                .when(failure == Failure::Permission, |actions| {
                                    actions.child(text_button(Label::Permissions, ButtonKind::Toolbar, true))
                                })
                                .child(text_button(Label::Retry, ButtonKind::Toolbar, true)))
                    )
                })
                .when_some(screen, |panel, screen| panel.child(div().w_full().h(px(height)).child(screen.clone())))
                .into_any_element(),
        )
    }
}

/// How high the picture may be: a share of the window, or all the `room` that a
/// phone has for it. With the keyboard open over a message, the picture gives
/// way, so that all of the message box stays in view.
fn tallest(share: f32, room: f32, fills: bool, keyboard: bool) -> f32 {
    match (fills, keyboard) {
        (true, _) => room.max(120.),
        (false, true) => share.min(room.max(60.)),
        (false, false) => share,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_leaves_the_message_box_its_room_above_the_keyboard() {
        assert_eq!(tallest(160., 124., false, true), 124.);
        assert_eq!(tallest(160., 20., false, true), 60., "a long draft");
        assert_eq!(tallest(160., 300., false, true), 160.);
        assert_eq!(tallest(286., 124., false, false), 286., "no keyboard");
        assert_eq!(tallest(160., 240., true, true), 240., "the picture is typed into");
    }

    fn window(generation: u64, window_id: u32, app: &str) -> Target {
        Target {
            generation,
            pid: 7,
            window_id,
            app: app.into(),
            paused: false,
            busy: false,
            input_failed: false,
            pointer: None,
        }
    }

    #[test]
    fn a_pinned_viewer_keeps_its_window_and_an_unpinned_one_follows() {
        let shown = window(1, 70, "Notes");
        let moved = window(2, 80, "Blender");
        assert_eq!(next(&shown, false, Some(&shown.clone())), Next::Keep);
        assert_eq!(next(&shown, true, Some(&shown.clone())), Next::Keep);
        assert_eq!(next(&shown, true, Some(&moved)), Next::Elsewhere("Blender".into()));
        assert_eq!(next(&shown, false, Some(&moved)), Next::Moved);
        // A new generation of the same window is a new target, never the old one.
        assert_eq!(next(&shown, false, Some(&window(3, 70, "Notes"))), Next::Moved);
        assert_eq!(next(&shown, true, None), Next::Close);
    }

    #[test]
    fn a_view_that_ended_by_itself_reopens_only_on_the_same_window_of_the_same_chat() {
        let resume = Resume {
            session: "chat".into(),
            target: window(1, 70, "Blender"),
            tried: Instant::now(),
            recovery: Recovery::Waiting { _retry: Task::ready(()) },
        };
        assert!(resumes(&resume, "chat", &window(1, 70, "Blender")));
        assert!(!resumes(&resume, "other", &window(1, 70, "Blender")));
        assert!(!resumes(&resume, "chat", &window(1, 80, "Blender")));
        assert!(!resumes(&resume, "chat", &window(2, 70, "Blender")));
        assert!(resume.failed_for("chat", &resume.target).is_none());
    }

    #[cfg(target_os = "macos")]
    #[gpui::test]
    fn no_view_starts_while_previews_are_blocked(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.update(|window, cx| {
            crate::app::cua_authorize::block_previews(true, cx);
            hero.update(cx, |hero, cx| {
                hero.open_live_view("chat".into(), self::window(1, 70, "Notes"), window, cx);
                // A start that was tried leaves its failure to retry.
                assert!(hero.live_view.is_none() && hero.live_resume.is_none());
            });
        });
    }

    #[test]
    fn preview_failures_distinguish_permission_capture_and_display() {
        assert_eq!(Failure::from_reason("hidden"), None);
        assert_eq!(Failure::from_reason("locked"), Some(Failure::Locked));
        assert_eq!(Failure::from_reason("target"), None);
        assert_eq!(Failure::from_reason("permission"), Some(Failure::Permission));
        assert_eq!(Failure::from_reason("unavailable"), Some(Failure::Unavailable));
        assert_eq!(Failure::from_reason("display"), Some(Failure::Display));
        assert_eq!(Failure::from_reason("capture"), Some(Failure::Capture));
        assert_eq!(Failure::from_reason("unknown"), Some(Failure::Capture));
    }

    #[test]
    fn manual_preview_retry_belongs_to_the_failed_chat_and_window_generation() {
        let failed = Resume {
            session: "chat".into(),
            target: window(1, 70, "Notes"),
            tried: Instant::now(),
            recovery: Recovery::Failed(Failure::Permission),
        };
        assert_eq!(failed.failed_for("chat", &failed.target), Some(Failure::Permission));
        assert_eq!(failed.failed_for("other", &failed.target), None);
        assert_eq!(failed.failed_for("chat", &window(2, 70, "Notes")), None);
        assert_eq!(failed.failed_for("chat", &window(1, 80, "Notes")), None);
    }
}
