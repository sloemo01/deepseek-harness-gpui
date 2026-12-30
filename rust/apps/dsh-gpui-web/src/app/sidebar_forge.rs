//! The two passive forge seats of each sidebar Session share a single URL map.
//! Session summaries own membership; the stream never guesses it from a URL.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use dsh_experimental_client_ui_forge::units::{
    u044::types::{
        ForgeChangeRequestListState, ForgeChangeRequestStatesFrame, ForgeSessionWorktree,
    },
    u048a::source::fold_states,
    u067b::{
        render::{session_hover_section, session_row_icons},
        session_hover::session_hover_model,
        session_row::{checks_label_key, row_checks},
    },
    u067c::session_list::{ForgeSessionBinding, SessionProjectionForgeValues, session_forge_facts},
};
use dsh_ui_prelude::navigation::SessionDecoration;
use gpui::{AnyElement, App, Context, Window, prelude::*};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Hero, forge_panel::copy, sessions::SessionSummary};
use crate::transport::Mux;

const STATES: &str = "forgePanel/changeRequestStates";
const CONTROL: &str = "session/control";
const WORKTREE: &str = "forgeWorktree";
/// What newer packages call the same projection; read first.
const SESSION_WORKTREE: &str = "sessionWorktree";
const REQUESTS: &str = "forgeChangeRequests";
type States = Rc<RefCell<HashMap<String, ForgeChangeRequestListState>>>;

/// `sidebar.session.row.trailing` and `sidebar.session.row.hover`. Navigation
/// creates the latter only on dwell, rather than building every card eagerly.
#[derive(Debug)]
struct ForgeRow {
    values: SessionProjectionForgeValues,
    states: States,
}

impl SessionDecoration for ForgeRow {
    fn trailing(&self, cx: &App) -> AnyElement {
        let facts = session_forge_facts(Some(&self.values), &self.states.borrow());
        let top = facts
            .change_requests
            .first()
            .map(|entry| (entry.tone, row_checks(entry)));
        session_row_icons(facts.worktree.is_some(), top, cx).into_any_element()
    }

    fn hover(&self, cx: &App) -> AnyElement {
        let facts = session_forge_facts(Some(&self.values), &self.states.borrow());
        let model = session_hover_model(&facts).expect("only nonempty contributions are mounted");
        let copy = copy(cx);
        let base = model
            .worktree
            .as_ref()
            .map(|tree| {
                copy.t_with("checkout.worktreeFrom", &[("base", &tree.base)])
                    .to_string()
            })
            .unwrap_or_default();
        let more = (model.omitted > 0).then(|| {
            copy.t_with("list.more", &[("count", &model.omitted.to_string())])
                .to_string()
        });
        session_hover_section(
            &model,
            base,
            |entry| {
                (
                    copy.t(entry.tone.label_key()),
                    checks_label_key(entry.checks).map(|name| copy.t(name)),
                )
            },
            more,
            cx,
        )
        .into_any_element()
    }
}

fn projection(row: &SessionSummary) -> Option<SessionProjectionForgeValues> {
    let forge_worktree = [SESSION_WORKTREE, WORKTREE].into_iter().find_map(|name| {
        row.listed_value(name)
            .and_then(|v| ForgeSessionWorktree::deserialize(v).ok())
    });
    let forge_change_requests: Vec<_> = row
        .listed_value(REQUESTS)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|binding| {
            let url = binding.get("url")?.as_str()?.trim();
            if url.is_empty() || binding.get("dismissed").is_some_and(|v| v != false) {
                return None;
            }
            Some(ForgeSessionBinding {
                url: url.to_owned(),
                dismissed: false,
            })
        })
        .collect();
    (forge_worktree.is_some() || !forge_change_requests.is_empty()).then_some(
        SessionProjectionForgeValues {
            forge_worktree,
            forge_change_requests,
        },
    )
}

/// A binding change (including dismissal/undo) need not change any polled
/// state. Reconcile only affected summary changes via the existing coalesced
/// list read; never publish another session's full control snapshot as hints.
fn needs_listing(frame: &Value, rows: &[SessionSummary]) -> bool {
    match frame["type"].as_str() {
        Some("baseline") => {
            let Some(blocks) = frame
                .pointer("/value/projections")
                .and_then(Value::as_object)
            else {
                return false;
            };
            rows.iter().any(|row| {
                blocks.get(row.session_id.as_ref()).is_some_and(|block| {
                    [SESSION_WORKTREE, WORKTREE, REQUESTS].iter().any(|name| {
                        block["values"]
                            .get(*name)
                            .is_some_and(|next| row.listed_value(name) != Some(next))
                    })
                })
            })
        }
        Some("projection") => frame["changes"].as_array().is_some_and(|changes| {
            changes.iter().any(|change| {
                matches!(
                    change["key"].as_str(),
                    Some(SESSION_WORKTREE | WORKTREE | REQUESTS)
                )
            }) && rows
                .iter()
                .any(|row| Some(row.session_id.as_ref()) == frame["sessionId"].as_str())
        }),
        _ => false,
    }
}

#[derive(Default)]
pub(super) struct SidebarForge {
    pub(super) drawn: bool,
    pub(super) has_rows: bool,
    enabled: bool,
    paused: bool,
    #[cfg(target_arch = "wasm32")]
    hiding: Option<gpui::Task<()>>,
    states: States,
    generation: u64,
    // A failed stream stays subscribed but disconnected until reset or remount.
    subscribed: bool,
    disconnected: bool,
    mux: Option<Mux>,
}

impl SidebarForge {
    pub(super) fn decoration(&self, row: &SessionSummary) -> Option<Rc<dyn SessionDecoration>> {
        if !self.enabled {
            return None;
        }
        Some(Rc::new(ForgeRow {
            values: projection(row)?,
            states: self.states.clone(),
        }))
    }

    pub(super) fn stop(&mut self) {
        self.subscribed = false;
        self.mux = None;
    }

    pub(super) fn reset(&mut self, enabled: bool) {
        self.stop();
        self.enabled = enabled;
        if !enabled {
            self.states.borrow_mut().clear();
        }
    }

    fn subscribe(&mut self) -> Option<u64> {
        if !(self.drawn && self.has_rows && self.enabled) || self.paused {
            self.stop();
            return None;
        }
        if self.subscribed {
            return None;
        }
        self.subscribed = true;
        self.disconnected = false;
        self.generation += 1;
        Some(self.generation)
    }

    fn current(&self, generation: u64) -> bool {
        self.subscribed && !self.disconnected && self.generation == generation
    }

    fn receive(&self, generation: u64, value: Value) -> bool {
        if !self.current(generation) {
            return false;
        }
        let Ok(frame) = serde_json::from_value::<ForgeChangeRequestStatesFrame>(value) else {
            return false;
        };
        let mut states = self.states.borrow_mut();
        let next = fold_states(&states, &frame);
        if *states == next {
            return false;
        }
        *states = next;
        true
    }
}

impl Hero {
    pub(super) fn sync_sidebar_forge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(target_arch = "wasm32")]
        if crate::platform::page_hidden() {
            self.sidebar_visibility(true, cx);
        }
        let Some(generation) = self.sidebar_forge.subscribe() else {
            return;
        };
        let owner = cx.weak_entity();
        let failed = owner.clone();
        let items = window.to_async(cx);
        let errors = cx.to_async();
        self.sidebar_forge.mux = Mux::open(
            &[(STATES, json!({})), (CONTROL, json!({}))],
            move |endpoint, frame| {
                let _ = items.clone().update(|window, cx| {
                    let _ = owner.update(cx, |hero, cx| {
                        if endpoint == CONTROL {
                            if hero.sidebar_forge.current(generation)
                                && needs_listing(&frame, &hero.sessions.items)
                            {
                                hero.refresh_sessions(window, cx);
                            }
                        } else if hero.sidebar_forge.receive(generation, frame) {
                            hero.sessions.list.update(cx, |_, cx| cx.notify());
                        }
                    });
                });
            },
            move |_| {
                let _ = failed.update(&mut errors.clone(), |hero, _| {
                    if hero.sidebar_forge.current(generation) {
                        hero.sidebar_forge.disconnected = true;
                    }
                });
            },
        )
        .ok();
        self.sidebar_forge.disconnected = self.sidebar_forge.mux.is_none();
    }

    /// Browser visibility, not focus: brief switches retain the same connection.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn sidebar_visibility(&mut self, hidden: bool, cx: &mut Context<Self>) {
        let source = &mut self.sidebar_forge;
        if !hidden {
            source.hiding = None;
            if std::mem::take(&mut source.paused) {
                cx.notify();
            }
        } else if !source.paused
            && source.hiding.is_none()
            && source.enabled
            && source.has_rows
            && source.drawn
        {
            source.hiding = Some(cx.spawn(async move |owner, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(30))
                    .await;
                let _ = owner.update(cx, |hero, _| {
                    hero.sidebar_forge.paused = true;
                    hero.sidebar_forge.stop();
                });
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_experimental_client_ui_forge::units::{
        u044::types::ChecksRollup, u048a::status::ChangeRequestTone,
    };
    use dsh_ui_prelude::navigation::{
        NavigationEvent, NavigationList, NavigationMode, NavigationRow, RowActionLabels,
        SessionCard, SessionRow,
    };
    use gpui::{Entity, Modifiers, TestAppContext, div, point, px, size};

    fn listed(id: &str, values: Value) -> SessionSummary {
        serde_json::from_value(
            json!({"sessionId":id,"projections":{"kind":"sequenced","asOfSeq":42,"values":values}}),
        )
        .unwrap()
    }
    fn state(url: &str, status: &str, checks: &str) -> Value {
        json!({"url":url,"title":"Fix tests","state":status,"number":42,"draft":false,
            "checksRollup":checks,"reviewDecision":"none","mergeability":"unknown"})
    }
    fn worktree() -> Value {
        json!({"path":"/repo/topic", "branch":"topic", "from":null, "baseCommit":"0123456789", "repositoryRoot":"/repo"})
    }
    #[test]
    fn one_subscription_replaces_baselines_and_rejects_obsolete_frames() {
        let mut source = SidebarForge::default();
        source.drawn = true;
        source.has_rows = true;
        assert!(source.subscribe().is_none());
        source.reset(true);
        let first = source.subscribe().unwrap();
        let seed = json!({"type":"baseline","states":[state("a","open","failure"),state("b","open","pending")]});
        assert!(source.receive(first, seed.clone()));
        let left = listed("one", json!({"forgeChangeRequests":[{"url":"a"}]}));
        let right = listed("two", json!({"forgeChangeRequests":[{"url":"b"}]}));
        for row in [&left, &right] {
            assert!(source.decoration(row).is_some());
            assert!(source.subscribe().is_none());
        }
        assert!(source.receive(
            first,
            json!({"type":"changed","states":[state("a","merged","failure")]})
        ));
        assert_eq!(source.states.borrow().len(), 2);
        assert_eq!(
            source.states.borrow()["a"].state,
            dsh_experimental_client_ui_forge::units::u044::types::ChangeRequestState::Merged
        );
        assert!(!source.receive(first, json!({"type":"baseline","states":[{}]})));
        source.disconnected = true;
        assert!(source.subscribe().is_none());
        source.reset(true);
        let second = source.subscribe().unwrap();
        assert!(!source.receive(first, seed.clone()));
        assert!(source.receive(
            second,
            json!({"type":"baseline","states":[state("b","closed","success")]})
        ));
        assert_eq!(source.states.borrow().len(), 1);
        source.paused = true;
        assert!(source.subscribe().is_none());
        assert!(!source.receive(second, seed.clone()));
        source.paused = false;
        let resume = source.subscribe().unwrap();
        source.has_rows = false;
        assert!(source.subscribe().is_none());
        assert!(!source.receive(resume, seed));
        assert_eq!(source.states.borrow().len(), 1);
        source.reset(false);
        assert!(source.states.borrow().is_empty());
        assert!(source.decoration(&left).is_none());
    }

    #[test]
    fn listed_membership_and_live_status_have_separate_owners() {
        let row = listed(
            "one",
            json!({"forgeWorktree":worktree(),"forgeChangeRequests":[
            {"url":"removed","dismissed":true},{"url":"merged"},{"url":"unknown"},
            {"url":"blocked"},{"url":"also-blocked"},{"url":"closed"}]}),
        );
        let values = projection(&row).unwrap();
        assert!(
            projection(&listed(
                "other",
                json!({"forgeChangeRequests":[{"url":"removed","dismissed":true}]})
            ))
            .is_none()
        );
        let mut source = SidebarForge {
            enabled: true,
            drawn: true,
            has_rows: true,
            ..Default::default()
        };
        let generation = source.subscribe().unwrap();
        source.receive(generation,json!({"type":"baseline","states":[state("merged","merged","failure"),state("closed","closed","pending"),state("also-blocked","open","failure"),state("blocked","open","failure")]}));
        let facts = session_forge_facts(Some(&values), &source.states.borrow());
        assert_eq!(facts.change_requests[0].tone, ChangeRequestTone::Blocked);
        assert_eq!(row_checks(&facts.change_requests[3]), ChecksRollup::None);
        assert_eq!(row_checks(&facts.change_requests[4]), ChecksRollup::None);
        let card = session_hover_model(&facts).unwrap();
        assert_eq!(card.worktree.unwrap().base, "0123456");
        assert_eq!(
            card.changes
                .iter()
                .map(|c| c.url.as_str())
                .collect::<Vec<_>>(),
            ["blocked", "also-blocked", "unknown"]
        );
        assert_eq!(card.changes[0].title, "#42 Fix tests");
        assert_eq!(card.changes[2].title, "unknown");
        assert_eq!(card.omitted, 2);
        let rows = [row];
        let update = |name: &str| json!({"type":"projection","sessionId":"one","seq":43,"changes":[{"key":name,"val":null}]});
        assert!(needs_listing(&update(WORKTREE), &rows));
        assert!(needs_listing(&update(REQUESTS), &rows));
        assert!(!needs_listing(&update("title"), &rows));
        let baseline = |tree: Value| json!({"type":"baseline","value":{"projections":{"one":{"values":{"forgeWorktree":tree}}}}});
        assert!(!needs_listing(&baseline(worktree()), &rows));
        assert!(needs_listing(&baseline(Value::Null), &rows));
    }

    #[test]
    fn the_worktree_is_read_under_either_name() {
        let other = json!({"path":"/repo/newer","branch":"newer","from":null,"baseCommit":"fedcba9876","repositoryRoot":"/repo"});
        let base = |values: Value| {
            projection(&listed("one", values))
                .unwrap()
                .forge_worktree
                .unwrap()
        };
        let old = base(json!({"forgeWorktree":worktree()}));
        assert_eq!(base(json!({"sessionWorktree":worktree()})), old);
        let new = base(json!({"sessionWorktree":other.clone()}));
        assert_eq!(
            base(json!({"sessionWorktree":other,"forgeWorktree":worktree()})),
            new
        );
        let rows = [listed("one", json!({}))];
        let update = json!({"type":"projection","sessionId":"one","seq":1,"changes":[{"key":"sessionWorktree","val":null}]});
        assert!(needs_listing(&update, &rows));
    }

    // GPUI's debug bounds survive frame reuse. Count actual draw requests to
    // test absence instead of treating last-known geometry as visibility.
    #[derive(Debug)]
    struct Observed {
        row: Rc<dyn SessionDecoration>,
        resting: std::cell::Cell<bool>,
        card: std::cell::Cell<bool>,
    }
    impl SessionDecoration for Observed {
        fn trailing(&self, cx: &App) -> AnyElement {
            self.resting.set(true);
            self.row.trailing(cx)
        }
        fn hover(&self, cx: &App) -> AnyElement {
            self.card.set(true);
            self.row.hover(cx)
        }
    }

    struct Fixture(Entity<NavigationList>);
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .flex()
                .flex_col()
                .w(px(250.))
                .h(px(440.))
                .child(self.0.clone())
        }
    }

    #[gpui::test]
    fn badges_are_passive_and_hover_follows_the_navigation_row(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::init(
                cx,
                dsh_ui_prelude::Appearance::Light,
                dsh_ui_prelude::Locale::En,
            )
        });
        let source = SidebarForge {
            enabled: true,
            ..Default::default()
        };
        let row = listed(
            "one",
            json!({"forgeWorktree":worktree(),"forgeChangeRequests":[{"url":"https://example.test/p/pull/1"}]}),
        );
        let observed = Rc::new(Observed {
            row: source.decoration(&row).unwrap(),
            resting: Default::default(),
            card: Default::default(),
        });
        let nav = NavigationRow::Session {
            id: row.session_id.clone(),
            title: "Session".into(),
            depth: 0,
            row: SessionRow {
                decoration: Some(observed.clone()),
                card: Some(SessionCard::default()),
                trailing: Some("1m".into()),
                ..Default::default()
            },
        };
        let opened = Rc::new(RefCell::new(Vec::new()));
        let received = opened.clone();
        let (fixture, cx) = cx.add_window_view(|_, cx| {
            let list = cx.new(|cx| {
                let mut list = NavigationList::new(NavigationMode::Tree, vec![nav], cx);
                list.set_row_actions(
                    Some(RowActionLabels {
                        new_session_keys: Vec::new,
                        menu: "More".into(),
                        archive: "Archive".into(),
                        unarchive: "Restore".into(),
                        pin: "Pin".into(),
                        unpin: "Unpin".into(),
                        new_session: "New".into(),
                    }),
                    cx,
                );
                list
            });
            cx.subscribe(&list, move |_, _, event: &NavigationEvent, _| {
                received.borrow_mut().push(event.clone())
            })
            .detach();
            Fixture(list)
        });
        cx.simulate_resize(size(px(760.), px(480.)));
        cx.run_until_parked();
        let badge = cx.debug_bounds("forge-row-change").unwrap();
        let branch = cx.debug_bounds("forge-row-worktree").unwrap();
        assert_eq!(badge.size, size(px(14.), px(20.)));
        assert_eq!(branch.size, size(px(13.), px(20.)));
        assert_eq!(badge.left() - branch.right(), px(6.));
        cx.simulate_click(badge.center(), Modifiers::default());
        cx.run_until_parked();
        assert_eq!(
            *opened.borrow(),
            [NavigationEvent::OpenSession("one".into())]
        );
        cx.simulate_mouse_move(point(px(65.), badge.center().y), None, Modifiers::default());
        cx.run_until_parked();
        let menu = cx
            .debug_bounds("row-menu:one")
            .expect("actions replace badges");
        assert!(!observed.card.get());
        observed.resting.set(false);
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(801));
        cx.run_until_parked();
        assert!(cx.debug_bounds("forge-hover-section").is_some());
        assert!(observed.card.replace(false));
        assert!(!observed.resting.get());
        cx.simulate_click(menu.center(), Modifiers::default());
        cx.run_until_parked();
        assert!(
            matches!(opened.borrow().as_slice(), [NavigationEvent::OpenSession(_), NavigationEvent::SessionMenu { session, .. }] if session == "one")
        );
        observed.card.set(false);
        fixture.update(cx, |fixture, cx| {
            fixture
                .0
                .update(cx, |list, cx| list.set_plain_rows(true, cx))
        });
        cx.run_until_parked();
        assert!(!observed.card.get());
        cx.simulate_mouse_move(point(px(700.), px(420.)), None, Modifiers::default());
        cx.run_until_parked();
        assert!(observed.resting.get());
    }
}
