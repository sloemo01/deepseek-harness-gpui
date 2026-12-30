//! The sketch board of a chat (sketch-workspace.jsx): the pen button that opens
//! it, the window, and the status of an agent that draws while it is closed.
#[cfg(not(target_arch = "wasm32"))]
#[path = "local.rs"]
mod reach;
#[cfg(target_arch = "wasm32")]
#[path = "remote.rs"]
mod reach;
mod studio;
#[cfg(test)]
mod tests;
mod view;

use super::{super::Hero, t};
use crate::platform::File;
use dsh_experimental_codex_sketch::RunState;
use dsh_ui_prelude::{ActiveTheme, components::hairline, hint::{Side, hint}, icon};
use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, IntoElement, Stateful, Task, WeakEntity, Window, div,
    prelude::*, px,
};
use reach::{Board, boards};
use std::{collections::HashMap, sync::Arc};
use studio::{Manner, Studio};

#[cfg(test)]
thread_local! {
    pub(in crate::app) static FIXTURE_BOARDS_AVAILABLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The key context of the board's window.
const CONTEXT: &str = "SketchBoard";
/// Whether the keys belong to an open board.
pub(crate) fn has_keys(window: &Window) -> bool {
    window.context_stack().iter().any(|context| context.contains(CONTEXT))
}

/// What the main window keeps of the boards.
#[derive(Default)]
pub(crate) struct Sketching {
    manner: Manner,
    open: Option<Entity<Studio>>,
    /// The chat whose board is open.
    session: String,
    /// What had the focus before the board.
    focus: Option<FocusHandle>,
    /// The latest run the board was opened for, by chat.
    shown: HashMap<String, u64>,
    /// The result the user put away: chat, run and state.
    hidden: Option<(String, u64, RunState)>,
    follow: Option<Task<()>>,
    /// The board of the chat on screen, where the Host has to be asked about it.
    followed: Option<Arc<Board>>,
}

/// The pen button beside the composer.
pub(crate) fn pen(hero: WeakEntity<Hero>, locked: bool, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    div()
        .id("composer-sketch")
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.))
        .rounded(px(8.))
        .text_color(p.alias_label_secondary)
        .when(locked, |button| button.opacity(0.4))
        .when(!locked, |button| {
            button
                .cursor_pointer()
                .hover(|style| style.bg(p.alias_interactive_bg_hover))
                .on_click(move |_, window, cx| {
                    let _ = hero.update(cx, |hero, cx| hero.open_sketch(None, window, cx));
                })
        })
        .child(icon("sketch-pen").size(17.))
        .child(hint("composer-sketch", t(cx, "sketch"), Side::Top))
        .into_any_element()
}

/// How an agent's drawing goes, and what the user can do about it.
fn run_status(board: &Arc<Board>, state: RunState, floating: bool, hero: WeakEntity<Hero>, cx: &App) -> Stateful<Div> {
    let p = cx.theme().palette;
    let (glyph, label) = match state {
        RunState::Drawing => ("sketch-pen", "sketchRun_drawing"),
        RunState::Finished => ("sketch-check", "sketchRun_finished"),
        RunState::Stopped => ("sketch-rectangle", "sketchRun_stopped"),
        _ => ("sketch-rectangle", "sketchRun_failed"),
    };
    let button = |id: &'static str| {
        div()
            .id(id)
            .relative()
            .flex()
            .items_center()
            .gap(px(5.))
            .min_h(px(26.))
            .px(px(8.))
            .rounded_full()
            .cursor_pointer()
            .bg(p.alias_interactive_bg_hover)
            .hover(|style| style.bg(p.alias_interactive_bg_active))
    };
    let act = board.clone();
    let action = match state {
        RunState::Drawing => button("sketch-run-stop")
            .child(icon("sketch-stop").size(12.))
            .child(t(cx, "sketchRunStop"))
            .on_click(move |_, _, _| act.stop()),
        RunState::Finished => {
            let hero = hero.clone();
            button("sketch-run-dismiss")
                .bg(gpui::transparent_black())
                .child(icon("sketch-close").size(13.))
                .child(hint("sketch-run-dismiss", t(cx, "sketchDismissStatus"), Side::Bottom))
                .on_click(move |_, _, cx| {
                    // Inside the board the result itself is put away.
                    if !floating {
                        act.resume();
                    }
                    let _ = hero.update(cx, |hero, cx| hero.hide_sketch_status(cx));
                })
        }
        _ => button("sketch-run-resume")
            .child(t(cx, "sketchRunResume"))
            .child(hint("sketch-run-resume", t(cx, "sketchRunResumeHint"), Side::Bottom))
            .on_click(move |_, _, _| act.resume()),
    };
    div()
        .id("sketch-run")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .min_h(px(30.))
        .text_size(px(12.))
        .text_color(if floating { p.alias_label_primary } else { p.alias_label_secondary })
        .child(icon(glyph).size(15.))
        .child(div().id("sketch-run-label").child(t(cx, label)).when(floating, |label| {
            label.cursor_pointer().on_click(move |_, window, cx| {
                let _ = hero.update(cx, |hero, cx| hero.open_sketch(None, window, cx));
            })
        }))
        .child(action)
}

impl Hero {
    /// Whether a board covers the window.
    pub(in crate::app) fn sketching(&self) -> bool {
        self.sketch.open.is_some()
    }
    /// Whether this chat has a board.
    pub(in crate::app) fn sketches(&self) -> bool {
        #[cfg(test)]
        let fixture = FIXTURE_BOARDS_AVAILABLE.get();
        #[cfg(not(test))]
        let fixture = false;
        self.turn.session.is_some() && self.turn.codex_picker.choices.sketches() && (fixture || boards().is_some())
    }

    /// Opens the board of the chat; a file is added to it as a picture.
    pub(in crate::app) fn open_sketch(&mut self, file: Option<File>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((boards, session)) = boards().zip(self.turn.session.clone()).filter(|_| self.sketches()) else {
            return;
        };
        if let Some(open) = self.sketch.open.clone().filter(|_| self.sketch.session == session) {
            if let Some(file) = file {
                open.update(cx, |studio, cx| studio.import(vec![file], window, cx));
            }
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let board = reach::aside(cx.background_executor(), reach::open(boards, session.clone())).await;
            let _ = this.update_in(cx, |hero, window, cx| {
                if hero.turn.session.as_ref() != Some(&session) || hero.sketch.open.is_some() && hero.sketch.session == session {
                    return;
                }
                let Some(board) = board else {
                    return hero.show_warning_toast(t(cx, "sketchStorageFailed").into(), window, cx);
                };
                let (owner, manner) = (cx.weak_entity(), hero.sketch.manner.clone());
                hero.sketch.focus = window.focused(cx);
                hero.sketch.shown.insert(session.clone(), board.watch().borrow().runs);
                let studio = cx.new(|cx| Studio::new(owner, board, manner, window, cx));
                if let Some(file) = file {
                    studio.update(cx, |studio, cx| studio.import(vec![file], window, cx));
                }
                (hero.sketch.open, hero.sketch.session) = (Some(studio), session);
                cx.notify();
            });
        })
        .detach();
    }
    /// Puts files dropped or pasted into the page on the open board.
    #[cfg(target_arch = "wasm32")]
    pub(in crate::app) fn sketch_files(&mut self, files: Vec<File>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.sketch.open.clone() {
            open.update(cx, |studio, cx| studio.import(files, window, cx));
        }
    }
    /// The board's window has closed.
    fn sketch_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sketch.open = None;
        if let Some(focus) = self.sketch.focus.take() {
            window.focus(&focus);
        }
        cx.notify();
    }
    fn hide_sketch_status(&mut self, cx: &mut Context<Self>) {
        self.sketch.hidden = self.sketch_run().map(|(session, _, run, state)| (session, run, state));
        cx.notify();
    }
    /// The board of the chat an agent may draw in, its latest run and how that went.
    fn sketch_run(&mut self) -> Option<(String, Arc<Board>, u64, RunState)> {
        let session = self.turn.session.clone().filter(|_| self.turn.codex_picker.choices.agent_sketches())?;
        let board = reach::find(&mut self.sketch.followed, &session)?;
        let (run, state) = {
            let watch = board.watch();
            let view = watch.borrow();
            (view.runs, view.run)
        };
        Some((session, board, run, state))
    }
    /// Draws again when an agent starts or stops drawing, and opens the board
    /// of the chat on screen when it starts.
    fn follow_sketches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(boards) = boards().filter(|_| self.sketch.follow.is_none()) else { return };
        let mut activity = boards.activity();
        self.sketch.follow = Some(cx.spawn_in(window, async move |this, cx| {
            while activity.changed().await.is_ok() {
                activity.borrow_and_update();
                let shown = this.update_in(cx, |hero, window, cx| {
                    if let Some((session, _, run, RunState::Drawing)) = hero.sketch_run()
                        && hero.sketch.shown.get(&session).is_none_or(|shown| *shown < run)
                    {
                        hero.sketch.shown.insert(session, run);
                        hero.open_sketch(None, window, cx);
                    }
                    cx.notify();
                });
                if shown.is_err() {
                    break;
                }
            }
        }));
    }

    /// The open board, or the status of a drawing made behind a closed one.
    pub(in crate::app) fn sketch_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.follow_sketches(window, cx);
        // Another chat's board, or one turned off meanwhile, keeps its drawing.
        if self.sketch.open.is_some() && (self.turn.session.as_ref() != Some(&self.sketch.session) || !self.sketches()) {
            (self.sketch.open, self.sketch.focus) = (None, None);
        }
        if let Some(open) = &self.sketch.open {
            return Some(open.clone().into_any_element());
        }
        let (session, board, run, state) = self.sketch_run()?;
        let put_away = self.sketch.hidden.as_ref() == Some(&(session, run, state));
        if state == RunState::Idle || put_away {
            return None;
        }
        let theme = cx.theme();
        let p = theme.palette;
        let status = run_status(&board, state, true, cx.weak_entity(), cx)
            .occlude()
            .px(px(10.))
            .py(px(4.))
            .rounded(px(12.))
            .border(hairline())
            .border_color(p.alias_border_l2)
            .bg(p.alias_bg_layer_1)
            .shadow(theme.elevation_prominent(p.alias_border_l1));
        Some(
            div()
                .absolute()
                .top(px(56.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(status)
                .into_any_element(),
        )
    }
}
