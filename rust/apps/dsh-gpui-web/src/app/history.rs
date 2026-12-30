//! The loaded history keeps its sequence and row facts after releasing a result.

use std::collections::HashSet;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, IntoElement, SharedString, WeakEntity, Window, canvas, div,
    prelude::*, px,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::activity::Activity;
use super::tool_call::{ResultAccess, ToolCall};
use super::{Hero, composer::Turn};
use dsh_ui_prelude::{ActiveTheme, Localize};

#[cfg(test)]
mod frame_trim_tests;

/// Budget for the loaded journal text. Visible, open and required replay data
/// can exceed it; no whole-turn exception prevents eviction of settled results.
pub(super) const CHAT_HISTORY_BYTES: usize = 32 << 20;
/// The layout can still be showing the frame before these events arrived.
const RECENT_EVENTS: usize = 16;
/// Bound the result bytes decoded for eviction in one frame. A result larger
/// than this can be trimmed by itself, so large results do not stall eviction.
const FRAME_TRIM_BYTES: usize = 192 << 10;

pub(super) struct Entry {
    pub(super) seq: Option<i64>,
    pub(super) raw: Arc<str>,
    pub(super) replay: Option<ToolCall>,
}

impl Entry {
    pub(super) fn new(event: &Value) -> Self {
        Self {
            seq: event["seq"].as_i64(),
            raw: Arc::from(event.to_string()),
            replay: None,
        }
    }

    pub(super) fn fold(&self, event: &Value, activity: &mut Activity) {
        if let Some(call) = &self.replay {
            activity.apply_record(event, &self.raw, Some(call));
        } else {
            activity.apply_saved(event, &self.raw);
        }
    }

    pub(super) fn slim_result(&mut self, call: &ToolCall, cx: &App) -> usize {
        if call.access() != ResultAccess::Present || self.raw.len() <= 512 {
            return 0;
        }
        let Ok(mut event) = serde_json::from_str::<Value>(&self.raw) else {
            return 0;
        };
        let fields = match event["type"].as_str() {
            Some("tool/result") => &["meta", "error"][..],
            Some("tool/ptc-dispatch") => &["meta", "error", "content"][..],
            _ => return 0,
        };
        if let Some(data) = event["data"].as_object_mut() {
            for field in fields {
                data.remove(*field);
            }
            // The conversation uses ToolCall's saved heading, not the generic
            // projection's ToolResult text. The latter still counts the step.
            data.remove("content");
            if let Some(message) = data.get_mut("message").and_then(Value::as_object_mut) {
                message.remove("content");
            }
        }
        let compact = event.to_string();
        let freed = self.raw.len().saturating_sub(compact.len());
        if freed == 0 || !call.evict_result(cx) {
            return 0;
        }
        self.raw = Arc::from(compact);
        self.replay = Some(call.clone());
        freed
    }
}

impl Turn {
    /// Trim settled, unpinned results; return true if another slice can help.
    pub(super) fn trim_history(&mut self, cx: &App) -> bool {
        self.trim_history_up_to(FRAME_TRIM_BYTES, cx)
    }

    pub(super) fn trim_history_up_to(&mut self, bytes: usize, cx: &App) -> bool {
        if self.history_bytes <= CHAT_HISTORY_BYTES {
            return false;
        }
        let mut pinned: HashSet<_> = self.moving_rows.tool_body_seqs().into_iter().collect();
        let mut pin = |member: &super::steps::Member| {
            if let Some(seq) = member.step.call.as_ref().and_then(ToolCall::result_seq) {
                pinned.insert(seq);
            }
        };
        {
            use super::chat::ChatLine;
            let lines = self.lines.borrow();
            let viewport = self.list.viewport_bounds();
            let start = self.list.logical_scroll_top().item_ix;
            for (ix, line) in lines.iter().enumerate() {
                let near = ix >= start
                    && self
                        .list
                        .bounds_for_item(ix)
                        .is_some_and(|row| row.top() < viewport.bottom() + px(80.0));
                match line {
                    ChatLine::Step { member, .. } if near || member.expanded => pin(member),
                    ChatLine::Summary { key, members, .. } => {
                        let near_members =
                            near.then(|| super::steps::near_members(key, members.len()));
                        for member in members.iter().filter(|member| member.expanded) {
                            pin(member);
                        }
                        if let Some(near_members) = near_members {
                            for member in &members[near_members] {
                                pin(member);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        let calls: std::collections::HashMap<_, _> = self
            .activity
            .settled_calls()
            .filter_map(|call| Some((call.result_seq()?, call)))
            .collect();
        let eligible = self.events.len().saturating_sub(RECENT_EVENTS);
        let mut processed = 0usize;
        for entry in &mut self.events[..eligible] {
            if self.history_bytes <= CHAT_HISTORY_BYTES {
                break;
            }
            if entry.raw.len() > 512
                && let Some(seq) = entry.seq.filter(|seq| !pinned.contains(seq))
                && let Some(call) = calls.get(&seq)
                && call.can_evict_result()
            {
                let next = processed.saturating_add(entry.raw.len());
                if processed > 0 && next > bytes {
                    return true;
                }
                processed = next;
                self.history_bytes -= entry.slim_result(call, cx);
            }
        }
        false
    }

    pub(super) fn restore_history_result(&mut self, call: &ToolCall, raw: Option<Arc<str>>) {
        let Some(seq) = call.result_seq() else { return };
        let Ok(ix) = self
            .events
            .binary_search_by_key(&Some(seq), |entry| entry.seq)
        else {
            return;
        };
        let entry = &mut self.events[ix];
        if entry.replay.as_ref() != Some(call) || call.access() != ResultAccess::Loading {
            return;
        }
        if let Some(raw) = &raw {
            self.history_bytes = self.history_bytes - entry.raw.len() + raw.len();
            entry.raw = raw.clone();
        }
        call.finish_result_read(raw);
        for (ix, line) in self.lines.borrow().iter().enumerate() {
            use super::chat::ChatLine;
            let shows = |member: &super::steps::Member| member.step.call.as_ref() == Some(call);
            let found = match line {
                ChatLine::Step { member, .. } => shows(member),
                ChatLine::Summary { members, .. } => members.iter().any(shows),
                _ => false,
            };
            if found {
                self.list.remeasure(ix..ix + 1);
            }
        }
    }
}

#[derive(Deserialize)]
struct ExactRecord {
    cursor: i64,
    records: Vec<Envelope>,
}

#[derive(Deserialize)]
struct Envelope {
    event: Value,
}

fn exact_result(page: ExactRecord, seq: i64, call_id: &str) -> Option<Arc<str>> {
    if page.cursor != seq {
        return None;
    }
    let event = &page.records.last()?.event;
    if event["seq"].as_i64() != Some(seq) {
        return None;
    }
    let id = match event["type"].as_str()? {
        "tool/result" => event
            .pointer("/data/message/source/callId")
            .or_else(|| event.pointer("/data/message/toolCallId")),
        "tool/ptc-dispatch" => event.pointer("/data/subCallId"),
        _ => return None,
    }?
    .as_str()?;
    (id == call_id).then(|| Arc::from(event.to_string()))
}

fn finish_read(turn: &mut Turn, session: &str, call: &ToolCall, raw: Option<Arc<str>>) {
    // A carrier reconnect may retain this exact call in the older prefix.
    // The immutable result belongs to the session and retained call, not the carrier.
    if turn.session.as_deref() == Some(session) {
        turn.restore_history_result(call, raw);
    }
    if call.access() == ResultAccess::Loading {
        // The call may still be parked, even when the current history discarded it.
        call.finish_result_read(None);
    }
}

fn read_result(
    call: ToolCall,
    retry: bool,
    hero: &WeakEntity<Hero>,
    window: &mut Window,
    cx: &mut App,
) {
    let _ = hero.update(cx, |hero: &mut Hero, cx: &mut Context<Hero>| {
        let (Some(session), Some(seq)) = (hero.turn.session.clone(), call.result_seq()) else { return };
        if !call.begin_result_read(retry) {
            return;
        }
        let address = hero.subagents.wire_address(&session);
        cx.spawn_in(window, async move |owner, cx| {
            let page = super::super::transport::unary_result_within::<ExactRecord>(
                // Old Hosts ignore atSeq but still bound the reply to this cut.
                "session/events", json!({"request": {"address": address, "atSeq": seq, "throughSeq": seq, "maxMessages": 1}}),
                super::composer::HISTORY_PAGE_LIMIT,
            ).await;
            let raw = page.ok().flatten().and_then(|page| exact_result(page, seq, call.call_id()));
            let _ = owner.update(cx, |hero, cx| {
                finish_read(&mut hero.turn, &session, &call, raw);
                cx.notify();
            });
        }).detach();
    });
}

/// Only a row actually in sight can start a read. Open group layouts also
/// measure faraway members, which must not fetch all their evicted results.
pub(super) fn fetch_when_visible(call: &ToolCall, hero: &WeakEntity<Hero>) -> impl IntoElement {
    let (call, hero) = (call.clone(), hero.clone());
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            if call.access() != ResultAccess::Evicted {
                return;
            }
            window.needs_every_frame();
            if bounds.intersects(&window.sight()) {
                window.defer(cx, move |window, cx| {
                    read_result(call, false, &hero, window, cx)
                });
            }
        },
    )
    .absolute()
    .inset_0()
}

pub(super) fn unavailable_body(
    key: &str,
    call: &ToolCall,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let failed = call.access() == ResultAccess::Failed;
    let body = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .py(px(4.0))
        .min_h(px(28.0))
        .text_color(cx.theme().palette.alias_label_tertiary);
    if failed {
        let (call, hero) = (call.clone(), hero.clone());
        body.child(cx.t("conversation", "history.resultFailed"))
            .child(
                div()
                    .id(SharedString::from(format!("{key}:retry-result")))
                    .cursor_pointer()
                    .text_color(cx.theme().palette.alias_label_primary)
                    .on_click(move |_, window, cx| {
                        read_result(call.clone(), true, &hero, window, cx)
                    })
                    .child(cx.t("conversation", "history.resultRetry")),
            )
            .into_any_element()
    } else {
        body.child(super::tool_cards::spinner(
            format!("{key}:history-result"),
            14.0,
            cx.theme().palette.alias_label_tertiary.into(),
        ))
        .child(cx.t("conversation", "history.resultLoading"))
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn a_reloaded_call_keeps_original_output_after_failure_and_retry(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(|cx| {
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            let mut turn = Turn::new();
            turn.session = Some("owner".into());
            turn.fold_record(&json!({"type":"turn/start","seq":0,"time":3,"data":{"turn":1}}));
            turn.fold_record(&json!({"type":"assistant/message","seq":1,"time":4,"data":{"turn":1,"message":{"content":[
                {"type":"tool-call","id":"r1","name":"fixture","arguments":{"path":"fixture.txt"}}
            ]}}}));
            let result = json!({"type":"tool/result","seq":2,"time":5,"surfaceOp":"append","data":{"turn":1,
                "message":{"source":{"callId":"r1"},"content":[{"type":"text","text":"example text\n".repeat(2048)}]},
                "meta":{"foreign":{"float":-0.0,"string":"It stays exact"}}}});
            turn.fold_record(&result);
            let call = turn.activity.settled_calls().next().unwrap().clone();
            let original = (call.for_plugin("fixture").read)().unwrap();
            let title = call.head(cx).summary.clone();
            turn.history_bytes -= turn.events[2].slim_result(&call, cx);
            assert!(!turn.events[2].raw.contains("example text"));
            assert!(call.head(cx).expandable);
            assert_eq!(call.head(cx).summary, title);
            assert!(call.begin_result_read(false));
            assert!(!call.begin_result_read(false), "coalesce concurrent requests");
            assert!((call.for_plugin("fixture").read)().is_none(), "never send a result stub to a plugin");

            let mismatched = serde_json::from_value(json!({"cursor":3,"records":[{"event":result}]})).unwrap();
            finish_read(&mut turn, "owner", &call, exact_result(mismatched, 2, "r1"));
            assert!(call.access() == ResultAccess::Failed);
            assert!(!call.begin_result_read(false));
            assert!(call.begin_result_read(true));
            let page = serde_json::from_value(json!({"cursor":2,"records":[{"event":result}]})).unwrap();
            let raw = exact_result(page, 2, "r1");
            finish_read(&mut turn, "other", &call, raw.clone());
            assert!(call.access() == ResultAccess::Failed);
            assert!(call.begin_result_read(true));
            turn.follow_generation += 1;
            finish_read(&mut turn, "owner", &call, raw);
            assert!(call.access() == ResultAccess::Present);
            assert_eq!((call.for_plugin("fixture").read)().as_deref(), Some(original.as_str()));
            assert!(call.view(cx).body.is_some(), "the native card can copy the restored output");
        });
    }
}
