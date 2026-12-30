//! Trajectory tab: hosts the shared `TrajectoryView` (toolbar, timeline and
//! ledger).
//!
//! The tab opens its own `session/follow` subscription while it is active and
//! drops it, with the retained events, when the Chat tab returns, so the chat
//! transcript keeps its bounded memory.

use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::Duration;

use dsh_client_ui_trajectory::units::u132a::stores::{
    DURATION_STORE_KEY, STRING_WRAPPING_STORE_KEY,
};
use dsh_client_ui_trajectory::units::u132a::{TrajectoryLocale, Translator};
use dsh_client_ui_trajectory::units::u132b::{
    TrajectoryLayoutInput, append_trajectory_partial_layout, derive_trajectory_layout,
};
use dsh_client_ui_trajectory::units::u136b::model::flatten_records;
use dsh_client_ui_trajectory::units::u136b::{InspectTarget, TrajectoryMarkdown, TrajectoryTable, TrajectoryText};
use dsh_client_ui_trajectory::units::u140b::TrajectoryToolbarView;
use dsh_client_ui_trajectory::units::u142a::{
    TrajectoryTimelineView, TrajectoryView, TrajectoryViewEvent, TrajectoryViewInput,
};
use dsh_ui_prelude::{Locale, locale::Catalog};
use gpui::{App, Context, Entity, Subscription, Window, prelude::*};
#[cfg(test)]
use gpui::div;
use serde_json::json;

use super::Hero;
use super::trajectory_feed::{Feed, request_numbers};
use crate::transport::Mux;

const FOLLOW: &str = "session/follow";
/// Messages in the trajectory snapshot; older history is outside the window.
const MAX_MESSAGES: u64 = 400;
/// Changes are laid out together at most this often.
const LAYOUT_INTERVAL: Duration = Duration::from_millis(80);

#[cfg(test)]
mod heavy_tests;

/// Open trajectory tab state.
pub(super) struct Trajectory {
    view: Entity<TrajectoryView>,
    feed: Feed,
    loading: bool,
    scheduled: bool,
    clearance: f32,
    _mux: Option<Mux>,
    _events: Subscription,
}

fn locale_of(cx: &App) -> TrajectoryLocale {
    match cx.global::<Catalog>().locale() {
        Locale::Zh => TrajectoryLocale::Zh,
        Locale::Ja => TrajectoryLocale::Ja,
        Locale::Es => TrajectoryLocale::Es,
        Locale::Fr => TrajectoryLocale::Fr,
        Locale::De => TrajectoryLocale::De,
        Locale::Ru => TrajectoryLocale::Ru,
        Locale::Pt => TrajectoryLocale::Pt,
        _ => TrajectoryLocale::En,
    }
}

fn storage() -> Option<crate::platform::Storage> {
    crate::platform::local_storage()
}

fn stored(key: &str) -> bool {
    storage()
        .and_then(|storage| storage.get_item(key).ok().flatten())
        .as_deref()
        == Some("true")
}

fn store(key: &str, value: bool) {
    if let Some(storage) = storage()
        && let Err(error) = storage.set_item(key, if value { "true" } else { "false" })
    {
        log::warn!("trajectory preference {key}: {error:?}");
    }
}

impl Hero {
    /// Activate the Trajectory tab and follow the open session for it.
    pub(super) fn open_trajectory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A side chat shows only the conversation.
        if self.embedded() {
            return;
        }
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        if self.trajectory.is_some() {
            return;
        }
        cx.set_global(TrajectoryMarkdown(Rc::new(
            |source, place, cx| match place {
                TrajectoryText::Thinking => {
                    let mut text = std::hash::DefaultHasher::new();
                    source.hash(&mut text);
                    let id = format!("trajectory-thinking:{}", text.finish());
                    super::md::render_compact(source, &id, true, None, cx)
                }
                TrajectoryText::Preview => super::md::render_record(source, true, cx),
                TrajectoryText::Full => super::md::render_record(source, false, cx),
            },
        )));
        let locale = locale_of(cx);
        let translator = Translator::new(locale);
        let toolbar = cx.new(|cx| {
            TrajectoryToolbarView::new(TrajectoryView::idle_toolbar(translator.clone()), cx)
        });
        let timeline = cx.new(|cx| TrajectoryTimelineView::new(translator.clone(), cx));
        let table = cx.new(|cx| TrajectoryTable::new(locale, cx));
        let view = cx.new(|cx| TrajectoryView::new(translator, toolbar, timeline, table, cx));
        let events = cx.subscribe(&view, |_, _, event: &TrajectoryViewEvent, _| match event {
            TrajectoryViewEvent::ActualDurationChanged(value) => store(DURATION_STORE_KEY, *value),
            TrajectoryViewEvent::StringWrappingChanged(value) => {
                store(STRING_WRAPPING_STORE_KEY, *value);
            }
            // The followed window is complete; nothing older is requested.
            TrajectoryViewEvent::LoadOlder => {}
        });
        let mux = self.follow_trajectory(&session, window, cx);
        // The page does not say that it is loading unless that takes long.
        if !super::motion::reduced() {
            view.update(cx, |view, cx| view.set_quiet(true, cx));
            let quiet = view.downgrade();
            cx.spawn(async move |_, cx| {
                let patience = Duration::from_secs_f32(super::switching::PATIENCE);
                cx.background_executor().timer(patience).await;
                let _ = quiet.update(cx, |view, cx| view.set_quiet(false, cx));
            })
            .detach();
        }
        self.trajectory = Some(Trajectory {
            view,
            feed: Feed::default(),
            loading: true,
            scheduled: false,
            clearance: 0.0,
            _mux: mux,
            _events: events,
        });
        self.publish_trajectory(cx);
    }

    fn follow_trajectory(&self, session: &str, window: &Window, cx: &mut Context<Self>) -> Option<Mux> {
        let owner = cx.weak_entity();
        let target = window.to_async(cx);
        Mux::open(
            &[(
                FOLLOW,
                json!({
                    "request": {
                        "address": self.subagents.wire_address(session),
                        "activate": false,
                        "assistantStream": true,
                        "maxMessages": MAX_MESSAGES,
                    }
                }),
            )],
            move |_, value| {
                let _ = target.clone().update(|_, cx| {
                    let _ = owner.update(cx, |hero, cx| hero.trajectory_received(&value, cx));
                });
            },
            |error| log::warn!("trajectory follow: {error}"),
        )
        .map_err(|error| log::warn!("trajectory follow: {error}"))
        .ok()
    }

    /// Take one value of the followed stream. The first rows are laid out at
    /// once, so that the page can come in.
    pub(super) fn trajectory_received(&mut self, value: &serde_json::Value, cx: &mut Context<Self>) {
        let Some(trajectory) = self.trajectory.as_mut() else {
            return;
        };
        if !trajectory.feed.receive(value) {
            return;
        }
        if std::mem::replace(&mut trajectory.loading, false) {
            self.publish_trajectory(cx);
        } else {
            self.schedule_trajectory(cx);
        }
    }

    /// Whether the open tab has its rows.
    pub(super) fn trajectory_laid(&self) -> bool {
        self.trajectory.as_ref().is_some_and(|trajectory| !trajectory.loading)
    }

    pub(super) fn trajectory_entity(&self) -> Option<&Entity<TrajectoryView>> {
        self.trajectory.as_ref().map(|trajectory| &trajectory.view)
    }

    /// Follow the open tab's session again: the stream ends with the connection
    /// it came over, and a new one starts with the whole window.
    pub(super) fn follow_trajectory_again(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.trajectory.is_none() {
            return;
        }
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let mux = self.follow_trajectory(&session, window, cx);
        if let Some(trajectory) = &mut self.trajectory {
            trajectory._mux = mux;
        }
    }

    /// Open the tab at one tool call or request.
    pub(super) fn inspect_record(
        &mut self,
        target: impl Into<InspectTarget>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = target.into();
        // A side chat has no Trajectory tab, so its record opens in the window's own chat.
        if let Some(session) = self.turn.session.clone().filter(|_| self.embedded()) {
            self.in_host(window, cx, move |hero, window, cx| {
                hero.open_session(Some(&session), window, cx);
                if hero.turn.session.as_deref() == Some(session.as_str()) {
                    hero.inspect_record(target, window, cx);
                }
            });
            return;
        }
        self.open_trajectory(window, cx);
        if let Some(trajectory) = &self.trajectory {
            trajectory
                .view
                .update(cx, |view, cx| view.inspect(target, cx));
        }
    }

    /// Leaving the tab releases the stream and every retained event. What the
    /// page draws stays until it has faded out.
    pub(super) fn close_trajectory(&mut self) {
        if let Some(trajectory) = self.trajectory.take() {
            self.tab_change.hold(trajectory.view, !trajectory.loading);
        }
        crate::diagnostics::set_trajectory_records(0);
    }

    fn schedule_trajectory(&mut self, cx: &mut Context<Self>) {
        let Some(trajectory) = self.trajectory.as_mut() else {
            return;
        };
        if std::mem::replace(&mut trajectory.scheduled, true) {
            return;
        }
        cx.spawn(async move |hero, cx| {
            cx.background_executor().timer(LAYOUT_INTERVAL).await;
            let _ = hero.update(cx, |hero, cx| {
                if let Some(trajectory) = hero.trajectory.as_mut() {
                    trajectory.scheduled = false;
                }
                hero.publish_trajectory(cx);
            });
        })
        .detach();
    }

    /// Lay the window out as `TrajectoryView.tsx` does: the settled turns, then
    /// the running reply on top.
    fn publish_trajectory(&mut self, cx: &mut Context<Self>) {
        let t = Translator::new(locale_of(cx));
        let Some(trajectory) = self.trajectory.as_ref() else {
            return;
        };
        let snapshot = trajectory.feed.snapshot();
        let mut input = TrajectoryLayoutInput::from_snapshot(&snapshot);
        let partial = input.partial.take();
        input.partial = partial.clone().map(|mut partial| {
            partial.blocks.clear();
            partial
        });
        let finalized = derive_trajectory_layout(&input, &t);
        let last = finalized
            .iter()
            .flat_map(|turn| &turn.groups)
            .flat_map(|group| &group.cells)
            .map(|cell| cell.index)
            .max()
            .unwrap_or(0);
        let turns = append_trajectory_partial_layout(&finalized, partial.as_ref(), last, &t);
        let partial_search_turns =
            append_trajectory_partial_layout(&[], partial.as_ref(), last, &t);
        crate::diagnostics::set_trajectory_records(flatten_records(&turns).len());
        let input = TrajectoryViewInput {
            turns,
            partial_search_turns,
            request_numbers: request_numbers(&snapshot, &t),
            string_wrapping: stored(STRING_WRAPPING_STORE_KEY),
            actual_duration: stored(DURATION_STORE_KEY),
            history_loading: trajectory.loading,
            bottom_clearance: trajectory.clearance,
            ..TrajectoryViewInput::default()
        };
        let laid = !trajectory.loading;
        trajectory.view.update(cx, |view, cx| {
            if laid {
                view.set_quiet(false, cx);
            }
            view.update_input(input, cx);
        });
        cx.notify();
    }

    /// Keep the ledger's end clear of the composer floating over it.
    pub(super) fn set_trajectory_clearance(&mut self, height: f32, cx: &mut Context<Self>) {
        let clearance = height + 16.0;
        if let Some(trajectory) = self.trajectory.as_mut()
            && (trajectory.clearance - clearance).abs() > 0.5
        {
            trajectory.clearance = clearance;
            self.schedule_trajectory(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext as _, TestAppContext, px, size};

    struct Page(Entity<TrajectoryView>);

    impl gpui::Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().relative().size_full().flex().flex_col().child(
                div().flex_1().min_h_0().w_full().child(self.0.clone()),
            )
        }
    }

    /// The place of an open entry, 402 px being the width of a phone.
    fn open_entry(touch: bool, cx: &mut TestAppContext) -> gpui::Bounds<gpui::Pixels> {
        dsh_ui_prelude::touch::set(touch);
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (page, cx) = cx.add_window_view(|_, cx| {
            let t = Translator::new(locale_of(cx));
            let toolbar = cx.new(|cx| TrajectoryToolbarView::new(TrajectoryView::idle_toolbar(t.clone()), cx));
            let timeline = cx.new(|cx| TrajectoryTimelineView::new(t.clone(), cx));
            let table = cx.new(|cx| TrajectoryTable::new(locale_of(cx), cx));
            Page(cx.new(|cx| TrajectoryView::new(t, toolbar, timeline, table, cx)))
        });
        cx.simulate_resize(size(px(402.), px(874.)));
        let mut feed = Feed::default();
        let text = json!([{"type": "text", "text": "Look at /private/tmp/a/very/long/path/that/never/ends/in/this/folder ".repeat(20)}]);
        let records = json!([
            {"event": {"seq": 1, "time": 1, "type": "turn/start", "data": {"turn": 1}}},
            {"event": {"seq": 2, "time": 2, "type": "user/message", "surfaceOp": "append", "data": {
                "turn": 1, "message": {"role": "user", "id": "m1", "content": text, "source": {"kind": "human"}}}}},
        ]);
        feed.receive(&json!({"type": "snapshot", "records": records}));
        let t = Translator::new(cx.update(|_, cx| locale_of(cx)));
        let turns = derive_trajectory_layout(&TrajectoryLayoutInput::from_snapshot(&feed.snapshot()), &t);
        let view = page.read_with(cx, |page, _| page.0.clone());
        view.update(cx, |view, cx| view.update_input(TrajectoryViewInput { turns, ..Default::default() }, cx));
        cx.run_until_parked();
        let filters = cx.debug_bounds("trajectory-toolbar").unwrap();
        assert_eq!(filters.size.width, px(402.));
        // The first row of the ledger, below the filters and the chart.
        for y in (60..400).step_by(20) {
            if cx.debug_bounds("trajectory-details").is_none() {
                cx.simulate_click(gpui::point(px(200.), px(y as f32)), gpui::Modifiers::default());
                cx.run_until_parked();
            }
        }
        cx.debug_bounds("trajectory-details").unwrap()
    }

    #[gpui::test]
    fn an_open_entry_stands_beside_the_ledger(cx: &mut TestAppContext) {
        let entry = open_entry(false, cx);
        assert!(entry.left() > px(0.) && entry.top() > px(0.));
    }

    #[gpui::test]
    fn an_open_entry_takes_the_whole_page_on_a_phone(cx: &mut TestAppContext) {
        assert_eq!(open_entry(true, cx), gpui::Bounds::new(gpui::point(px(0.), px(0.)), size(px(402.), px(874.))));
    }
}
