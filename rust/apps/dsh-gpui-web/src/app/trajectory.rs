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
use serde_json::{Value, json};

use super::Hero;
use super::trajectory_feed::{Feed, request_numbers};
use crate::transport::{self, Mux};

const FOLLOW: &str = "session/follow";
/// Bounds of one Trajectory history page.
const MAX_MESSAGES: u64 = 400;
const MAX_PAGE_BYTES: usize = 4 << 20;
/// Changes are laid out together at most this often.
const LAYOUT_INTERVAL: Duration = Duration::from_millis(80);
const FOLLOW_AGAIN: Duration = Duration::from_millis(500);

#[cfg(test)]
mod heavy_tests;

/// Open trajectory tab state.
pub(super) struct Trajectory {
    view: Entity<TrajectoryView>,
    feed: Feed,
    loading: bool,
    loading_older: bool,
    following: bool,
    followed: bool,
    generation: Rc<()>,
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
        if self.turn.session.is_none() {
            return;
        }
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
        let events = cx.subscribe_in(&view, window, |hero, _, event: &TrajectoryViewEvent, window, cx| match event {
            TrajectoryViewEvent::ActualDurationChanged(value) => store(DURATION_STORE_KEY, *value),
            TrajectoryViewEvent::StringWrappingChanged(value) => {
                store(STRING_WRAPPING_STORE_KEY, *value);
            }
            TrajectoryViewEvent::LoadOlder => hero.load_older_trajectory(window, cx),
        });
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
            loading_older: false,
            following: false,
            followed: false,
            generation: Rc::new(()),
            scheduled: false,
            clearance: 0.0,
            _mux: None,
            _events: events,
        });
        self.follow_trajectory_again(window, cx);
        self.publish_trajectory(cx);
    }

    /// Open or replace the stream while leaving the tab and its loaded rows mounted.
    pub(super) fn follow_trajectory_again(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.as_deref() else { return };
        let Some(trajectory) = self.trajectory.as_mut() else { return };
        let generation = Rc::new(());
        trajectory.generation = generation.clone();
        trajectory.following = true;
        trajectory.followed = false;
        let cancelled_page = std::mem::take(&mut trajectory.loading_older);
        let owner = cx.weak_entity();
        let target = window.to_async(cx);
        let failed_owner = owner.clone();
        let failed_window = target.clone();
        let failed_generation = generation.clone();
        let result = Mux::open(
            &[(
                FOLLOW,
                json!({
                    "request": {
                        "address": self.subagents.wire_address(session),
                        "activate": false,
                        "assistantStream": true,
                        "maxMessages": MAX_MESSAGES,
                        "maxBytes": MAX_PAGE_BYTES,
                    }
                }),
            )],
            move |_, value| {
                let _ = target.clone().update(|window, cx| {
                    let _ = owner.update(cx, |hero, cx| {
                        let Some(trajectory) = hero.trajectory.as_mut().filter(|trajectory| {
                            trajectory.following && Rc::ptr_eq(&trajectory.generation, &generation)
                        }) else { return };
                        let snapshot = value["type"] == "snapshot";
                        if !snapshot && !trajectory.followed {
                            return;
                        }
                        if trajectory.feed.gap_before(&value) {
                            hero.trajectory_follow_lost(&generation, "missing committed record", window, cx);
                        } else if !hero.trajectory_received(&value, cx) && snapshot {
                            hero.trajectory_follow_lost(&generation, "invalid history snapshot", window, cx);
                        }
                    });
                });
            },
            move |error| {
                let _ = failed_window.clone().update(|window, cx| {
                    let _ = failed_owner.update(cx, |hero, cx| {
                        hero.trajectory_follow_lost(&failed_generation, &error, window, cx);
                    });
                });
            },
        );
        trajectory._mux = match result {
            Ok(mux) => Some(mux),
            Err(error) => {
                log::warn!("trajectory follow: {error}");
                trajectory.loading = false;
                trajectory.following = false;
                None
            }
        };
        if cancelled_page {
            self.schedule_trajectory(cx);
        }
    }

    /// Take one value of the followed stream, and say whether it was used. The
    /// first rows are laid out at once, so that the page can come in.
    pub(super) fn trajectory_received(&mut self, value: &Value, cx: &mut Context<Self>) -> bool {
        let Some(trajectory) = self.trajectory.as_mut() else {
            return false;
        };
        if !trajectory.feed.receive(value) {
            return false;
        }
        trajectory.followed |= value["type"] == "snapshot";
        if std::mem::replace(&mut trajectory.loading, false) {
            self.publish_trajectory(cx);
        } else {
            self.schedule_trajectory(cx);
        }
        true
    }

    /// Whether the open tab has its rows.
    pub(super) fn trajectory_laid(&self) -> bool {
        self.trajectory.as_ref().is_some_and(|trajectory| !trajectory.loading)
    }

    /// Wait for rows as if the stream had been opened.
    #[cfg(test)]
    pub(super) fn trajectory_waits(&mut self, cx: &mut Context<Self>) {
        let trajectory = self.trajectory.as_mut().expect("the tab is open");
        trajectory.loading = true;
        trajectory.view.update(cx, |view, cx| view.set_quiet(true, cx));
        self.publish_trajectory(cx);
    }

    pub(super) fn trajectory_entity(&self) -> Option<&Entity<TrajectoryView>> {
        self.trajectory.as_ref().map(|trajectory| &trajectory.view)
    }

    fn trajectory_follow_lost(&mut self, generation: &Rc<()>, error: &str, window: &Window, cx: &mut Context<Self>) {
        let Some(trajectory) = self.trajectory.as_mut().filter(|trajectory| {
            trajectory.following && Rc::ptr_eq(&trajectory.generation, generation)
        }) else { return };
        log::warn!("trajectory follow: {error}");
        trajectory.following = false;
        let retry = trajectory.followed;
        if std::mem::take(&mut trajectory.loading) {
            self.schedule_trajectory(cx);
        }
        if retry {
            let generation = generation.clone();
            cx.spawn_in(window, async move |hero, cx| {
                cx.background_executor().timer(FOLLOW_AGAIN).await;
                let _ = hero.update_in(cx, |hero, window, cx| {
                    if hero.trajectory.as_ref().is_some_and(|trajectory| Rc::ptr_eq(&trajectory.generation, &generation)) {
                        hero.follow_trajectory_again(window, cx);
                    }
                });
            }).detach();
        }
    }

    fn load_older_trajectory(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.as_deref() else { return };
        let Some(trajectory) = self.trajectory.as_mut().filter(|trajectory| !trajectory.loading_older) else { return };
        let Some(before) = trajectory.feed.older_before() else { return };
        trajectory.loading_older = true;
        let generation = trajectory.generation.clone();
        let request = json!({"request": {
            "address": self.subagents.wire_address(session),
            "beforeSeq": before,
            "maxMessages": MAX_MESSAGES,
            "maxBytes": MAX_PAGE_BYTES,
        }});
        self.schedule_trajectory(cx);
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary_result_within::<Value>(
                "session/events", request, super::composer::HISTORY_PAGE_LIMIT,
            ).await;
            let _ = owner.update_in(cx, |hero, _, cx| {
                let Some(trajectory) = hero.trajectory.as_mut().filter(|trajectory| {
                    Rc::ptr_eq(&trajectory.generation, &generation)
                }) else { return };
                trajectory.loading_older = false;
                match result {
                    Ok(Some(page)) if trajectory.feed.prepend(before, &page) => {}
                    Ok(_) => log::warn!("trajectory history: noncontiguous page before {before}"),
                    Err(transport::UnaryFailure::Transport(error)) => log::warn!("trajectory history: {error}"),
                    Err(transport::UnaryFailure::Remote(error)) => log::warn!("trajectory history: {error}"),
                }
                hero.schedule_trajectory(cx);
            });
        }).detach();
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
            self.open_in_host(session, window, cx, move |hero, window, cx| {
                hero.inspect_record(target, window, cx);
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
        let view = trajectory.view.entity_id();
        cx.spawn(async move |hero, cx| {
            cx.background_executor().timer(LAYOUT_INTERVAL).await;
            let _ = hero.update(cx, |hero, cx| {
                let Some(trajectory) = hero.trajectory.as_mut().filter(|trajectory| trajectory.view.entity_id() == view)
                else { return };
                trajectory.scheduled = false;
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
            older_history_loading: trajectory.loading_older,
            history_start_seq: trajectory.feed.first_seq(),
            has_older_records: trajectory.feed.older_before().is_some(),
            bottom_clearance: trajectory.clearance,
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
            trajectory.view.update(cx, |view, cx| view.set_bottom_clearance(clearance, cx));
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

    #[gpui::test]
    fn the_composers_height_does_not_derive_the_trajectory_again(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(Hero::new);
        hero.update_in(cx, |hero, window, cx| {
            hero.load_fixture(window, cx);
            hero.open_trajectory(window, cx);
            hero.trajectory.as_mut().unwrap().scheduled = false;
            hero.set_trajectory_clearance(321.0, cx);
            let trajectory = hero.trajectory.as_ref().unwrap();
            assert_eq!(trajectory.clearance, 337.0);
            assert!(!trajectory.scheduled, "a second pass over the whole chat");
        });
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
