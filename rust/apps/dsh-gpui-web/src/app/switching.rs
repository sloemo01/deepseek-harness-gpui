//! Going from one conversation to another: the transcript being left fades out,
//! the next one fades in once it is there, and the header, the message box and
//! the figures below it stay where they are.

use std::{cell::RefCell, rc::Rc, time::Duration};

use dsh_client_ui_core::spring::Instant;
use dsh_ui_prelude::{ActiveTheme, Localize};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, Window, div, px,
};

use super::{Hero, chat::ProjectionValues, composer::Turn};

/// Seconds the transcript being left takes to go, and the next one to come.
const OUT: f32 = 0.08;
pub(super) const IN: f32 = 0.18;
/// How far below its place the next transcript starts.
pub(super) const RISE: f32 = 6.0;
/// How far the message box is down when the transcript starts to show above it.
const CLEAR: f32 = 0.7;
/// Seconds before a conversation that is still loading says so.
pub(super) const PATIENCE: f32 = 0.45;
/// How long the figures of the conversation being left stand in for figures
/// that have not been read.
const STAND_IN: Duration = Duration::from_millis(900);

/// How many conversations keep what they last showed.
const KNOWN: usize = 24;

/// What conversations showed when they were left: the goal, the to-dos, the
/// Timeline and the figures. It shows until the Host has answered again.
#[derive(Default)]
pub(super) struct Known(Vec<(String, ProjectionValues)>);

impl Known {
    pub(super) fn keep(&mut self, id: &str, values: &ProjectionValues) {
        self.0.retain(|(kept, _)| kept != id);
        if self.0.len() == KNOWN {
            self.0.remove(0);
        }
        self.0.push((id.to_owned(), values.clone()));
    }

    pub(super) fn of(&self, id: &str) -> Option<ProjectionValues> {
        self.0.iter().find(|(kept, _)| kept == id).map(|(_, values)| values.clone())
    }
}

/// Retain only explicit turn folds; work groups and old transcript rows are
/// never part of this cache. Keep the newest choices when a chat has many.
#[derive(Default)]
pub(super) struct KnownFolds(Vec<(String, Box<[u64]>)>);

impl KnownFolds {
    pub(super) fn keep(&mut self, id: &str, expanded: &std::collections::HashSet<String>) {
        use std::{cmp::Reverse, collections::BinaryHeap};
        const PER_CHAT: usize = 128;
        let mut newest = BinaryHeap::<Reverse<u64>>::new();
        for turn in expanded.iter().filter_map(|key| key.strip_prefix("turn:")?.strip_suffix(":closed")?.parse::<u64>().ok()) {
            if newest.len() < PER_CHAT {
                newest.push(Reverse(turn));
            } else if let Some(mut oldest) = newest.peek_mut() && turn > oldest.0 {
                *oldest = Reverse(turn);
            }
        }
        self.0.retain(|(kept, _)| kept != id);
        if newest.is_empty() { return; }
        if self.0.len() == KNOWN { self.0.remove(0); }
        self.0.push((id.to_owned(), newest.into_iter().map(|turn| turn.0).collect()));
    }

    pub(super) fn restore(&mut self, id: &str, expanded: &mut std::collections::HashSet<String>) {
        if let Some(ix) = self.0.iter().position(|(kept, _)| kept == id) {
            let (_, turns) = self.0.remove(ix);
            expanded.extend(turns.iter().map(|turn| format!("turn:{turn}:closed")));
        }
    }
}

/// The way from one conversation to the next.
pub(super) struct Switch {
    /// The conversation being left, and its opacity when it was left.
    left: Option<(Box<Turn>, f32)>,
    since: Instant,
    /// When the next one first showed.
    came: Option<Instant>,
}

/// What the transcript's place shows now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Shown {
    /// The conversation being left, at this opacity.
    Left(f32),
    /// Nothing yet; `true` once the reader should hear about it.
    Waiting(bool),
    /// The open conversation, at this opacity and offset.
    Open(f32, f32),
}

pub(super) fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

impl Switch {
    fn at(&mut self, has_rows: bool, now: Instant) -> Shown {
        let past = |from: Instant| now.saturating_duration_since(from).as_secs_f32();
        if let Some((_, from)) = &self.left {
            let t = past(self.since) / OUT;
            if t < 1.0 {
                return Shown::Left(from * (1.0 - t));
            }
            self.left = None;
        }
        if !has_rows {
            return Shown::Waiting(past(self.since) >= PATIENCE);
        }
        let t = ease(past(*self.came.get_or_insert(now)) / IN);
        Shown::Open(t, RISE * (1.0 - t))
    }
}

impl Hero {
    /// Whether the page shows a conversation, which one that is still loading
    /// already does.
    pub(super) fn conversing(&self) -> bool {
        self.turn.opening || self.turn.has_rows() || !self.turn.has_no_turns()
    }

    /// `left` was just replaced by the conversation in `self.turn`.
    pub(super) fn switch_from(&mut self, mut left: Turn, window: &Window, cx: &mut Context<Self>) {
        let figures = if left.limits_settled() {
            Some(left.projections.clone())
        } else {
            left.stand_in.take()
        };
        left.close();
        if self.turn.opening && figures.is_some() {
            self.turn.stand_in = figures;
            let generation = self.turn.follow_generation;
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(STAND_IN).await;
                let _ = this.update_in(cx, |hero, window, cx| {
                    if hero.turn.follow_generation == generation && hero.turn.stand_in.take().is_some() {
                        hero.sync_composer(window, cx);
                    }
                });
            })
            .detach();
        }
        let now = Instant::now();
        let before = self.switch.take();
        if self.embedded() || super::motion::reduced() || !self.turn.opening {
            self.forget_rows();
            return;
        }
        // Leaving a conversation that never showed keeps the one before it.
        let left = match before {
            Some(Switch { left: Some((earlier, from)), since, .. }) if !left.has_rows() => {
                let t = now.saturating_duration_since(since).as_secs_f32() / OUT;
                (t < 1.0).then(|| (earlier, from * (1.0 - t)))
            }
            Some(Switch { came: Some(came), .. }) if left.has_rows() => {
                let t = now.saturating_duration_since(came).as_secs_f32() / IN;
                Some((Box::new(left), ease(t)))
            }
            _ => left.has_rows().then(|| (Box::new(left), 1.0)),
        };
        if left.is_none() {
            self.forget_rows();
        }
        self.switch = Some(Switch { left, since: now, came: None });
    }

    /// Drop what the cards and groups of the conversation being left kept.
    fn forget_rows(&self) {
        if !self.embedded() {
            super::steps::reset();
            super::secrets::reset();
            super::tool_cards::reset();
        }
    }

    /// Where the switch under way is, if any.
    pub(super) fn switch_shows(&mut self, window: &Window) -> Shown {
        let has_rows = self.turn.has_rows();
        let Some(switch) = &mut self.switch else {
            return if has_rows { Shown::Open(1.0, 0.0) } else { Shown::Waiting(false) };
        };
        let leaving = switch.left.is_some();
        let shown = switch.at(has_rows, Instant::now());
        let gone = leaving && switch.left.is_none();
        if shown == Shown::Open(1.0, 0.0) {
            self.switch = None;
        } else if shown != Shown::Waiting(true) {
            window.request_motion_frame();
        }
        if gone {
            self.forget_rows();
        }
        shown
    }

    /// [`Self::switch_shows`], with nothing under a message box on its way down.
    pub(super) fn transcript_shows(&mut self, window: &Window) -> Shown {
        match self.switch_shows(window) {
            Shown::Open(opacity, rise) if !self.embedded() => {
                let clear = (super::flight::arrived() - CLEAR) / (1.0 - CLEAR);
                Shown::Open(opacity.min(clear.max(0.0)), rise)
            }
            shown => shown,
        }
    }

    /// Run `draw` with the conversation being left in place of the open one.
    pub(super) fn with_left<R>(&mut self, draw: impl FnOnce(&mut Self) -> R) -> R {
        let Some((mut left, from)) = self.switch.as_mut().and_then(|switch| switch.left.take()) else {
            return draw(self);
        };
        std::mem::swap(&mut self.turn, &mut left);
        let drawn = draw(self);
        std::mem::swap(&mut self.turn, &mut left);
        if let Some(switch) = &mut self.switch {
            switch.left = Some((left, from));
        }
        drawn
    }

    /// The figures to show for the open conversation.
    pub(super) fn shown_projections(&self) -> Rc<RefCell<ProjectionValues>> {
        let turn = &self.turn;
        turn.stand_in.as_ref().unwrap_or(&turn.projections).clone()
    }
}

/// The transcript's place in the column, with `content` as `shown` says.
pub(super) fn place(shown: Shown, content: Option<AnyElement>, cx: &gpui::App) -> AnyElement {
    let seat = div().relative().flex().flex_col().flex_1().min_h_0().w_full();
    match shown {
        Shown::Open(opacity, rise) if opacity < 1.0 => {
            seat.opacity(opacity).top(px(rise)).children(content).into_any_element()
        }
        Shown::Open(..) => seat.children(content).into_any_element(),
        Shown::Left(opacity) => seat
            .opacity(opacity)
            .children(content)
            // Its buttons would act on the conversation that is opening.
            .child(div().absolute().inset_0().occlude())
            .into_any_element(),
        Shown::Waiting(told) => seat
            .items_center()
            .justify_center()
            .children(told.then(|| {
                super::motion::message_enter(
                    "loading-history",
                    div()
                        .text_size(px(13.0))
                        .text_color(cx.theme().palette.alias_label_tertiary)
                        .child(cx.t("chat", "chat.loadingHistory")),
                )
            }))
            .into_any_element(),
    }
}

/// `element`, which floats over the transcript, as `shown` says.
pub(super) fn over(shown: Shown, element: AnyElement) -> AnyElement {
    match shown {
        Shown::Open(opacity, _) | Shown::Left(opacity) if opacity < 1.0 => {
            div().absolute().inset_0().opacity(opacity).child(element).into_any_element()
        }
        _ => element,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn switch(left: bool) -> (Switch, Instant) {
        let since = Instant::now();
        let left = left.then(|| (Box::new(Turn::new()), 1.0));
        (Switch { left, since, came: None }, since)
    }

    fn after(start: Instant, seconds: f32) -> Instant {
        start + Duration::from_secs_f32(seconds)
    }

    #[test]
    fn a_conversation_keeps_what_it_showed_last() {
        let mut known = Known::default();
        let values = |_| {
            let mut values = ProjectionValues::default();
            values.todos = Some(Vec::new());
            values
        };
        known.keep("a", &ProjectionValues::default());
        known.keep("a", &values(1));
        assert!(known.of("a").unwrap().todos.is_some());
        assert!(known.of("b").is_none());
        for n in 0..KNOWN {
            known.keep(&format!("s{n}"), &values(n));
        }
        assert!(known.of("a").is_none() && known.of("s0").is_some());
        assert_eq!(known.0.len(), KNOWN);
    }

    #[test]
    fn the_next_conversation_waits_for_the_last_to_go() {
        let (mut switch, start) = switch(true);
        assert_eq!(switch.at(true, start), Shown::Left(1.0));
        assert!(matches!(switch.at(true, after(start, OUT / 2.0)), Shown::Left(t) if t < 0.6));
        assert_eq!(switch.at(true, after(start, OUT)), Shown::Open(0.0, RISE));
        assert!(matches!(switch.at(true, after(start, OUT + IN / 2.0)), Shown::Open(t, _) if t > 0.5));
        assert_eq!(switch.at(true, after(start, OUT + IN + 0.001)), Shown::Open(1.0, 0.0));
    }

    #[test]
    fn a_slow_conversation_says_so_and_then_fades_in() {
        let (mut switch, start) = switch(true);
        assert_eq!(switch.at(false, after(start, 0.2)), Shown::Waiting(false));
        assert_eq!(switch.at(false, after(start, 0.5)), Shown::Waiting(true));
        assert_eq!(switch.at(true, after(start, 2.0)), Shown::Open(0.0, RISE));
        assert_eq!(switch.at(true, after(start, 2.3)), Shown::Open(1.0, 0.0));
    }
}
