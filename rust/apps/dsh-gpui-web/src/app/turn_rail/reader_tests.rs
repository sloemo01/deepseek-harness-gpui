use super::super::chat::ChatLine;
use super::{run_memory, *};

#[gpui::test]
fn a_clipped_side_or_subagent_chat_reopens_on_the_same_live_rows(cx: &mut gpui::TestAppContext) {
    use dsh_client_ui_settings_general::units::u158b::general_controls::TranscriptViewMode;
    use dsh_client_ui_subagent::units::u156a::{SubagentAddress, SubagentMode};

    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    for child in [false, true] {
        let id = if child {
            "clipped-child"
        } else {
            "clipped-side"
        };
        let (view, cx) = cx.add_window_view(|window, cx| {
            let host = cx.new(|cx| Hero::new(window, cx));
            let embedding =
                super::super::side_chat::Embedding::fixture(host.downgrade(), id.to_owned());
            let mut pane = Hero::build(Some(embedding), None, window, cx);
            pane.turn.session = Some(id.to_owned());
            if child {
                pane.subagents.know(&SubagentAddress {
                    parent_session_id: "parent".into(),
                    child_session_id: id.into(),
                    mode: SubagentMode::Continuable,
                });
            }
            pane
        });
        view.update_in(cx, |pane, window, cx| {
            assert!(pane.embedded());
            if child {
                assert_eq!(pane.subagents.wire_address(id)["kind"], "subagent");
            }
            pane.turn.transcript.budget.max_rows = 16;
            pane.receive_session(run_memory::start(), window, cx);
            for index in 1..=30 {
                for event in run_memory::step(index) {
                    pane.receive_session(event, window, cx);
                }
            }
            let check = |pane: &mut Hero| {
                let mut rows = Vec::new();
                assert!(pane.turn.running() && pane.turn.transcript.dropped());
                for mode in TranscriptViewMode::ALL {
                    pane.turn.prefs.detail = mode;
                    pane.turn.sync_lines();
                    let lines = pane.turn.lines.borrow();
                    assert!(matches!(lines.last(), Some(ChatLine::Live { .. })));
                    assert_eq!(
                        lines
                            .iter()
                            .filter(|line| matches!(line, ChatLine::Live { .. }))
                            .count(),
                        1
                    );
                    assert!(lines.iter().any(|line| matches!(
                        line,
                        ChatLine::Step { .. } | ChatLine::Summary { .. }
                    )));
                    rows.push(
                        lines
                            .iter()
                            .filter_map(|line| line.key().map(str::to_owned))
                            .collect::<Vec<_>>(),
                    );
                }
                rows
            };
            let before = check(pane);
            pane.turn = super::super::composer::Turn::new();
            pane.turn.session = Some(id.to_owned());
            pane.turn.transcript.budget.max_rows = 16;
            let mut snapshot = run_memory::start();
            snapshot["records"]
                .as_array_mut()
                .unwrap()
                .extend((1..=30).flat_map(run_memory::step));
            snapshot["cursor"] = 61.into();
            pane.receive_session(snapshot, window, cx);
            assert_eq!(
                check(pane),
                before,
                "replay preserves the visible seats in the reopened pane"
            );
        });
        cx.update(|window, cx| window.draw(cx).clear());
        view.read_with(cx, |pane, _| {
            assert!(pane.turn.list.viewport_bounds().size.height > px(0.0))
        });
    }
}

#[gpui::test]
fn a_reader_owns_the_same_row_across_multiple_live_clips(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        dsh_ui_prelude::init(
            cx,
            dsh_ui_prelude::Appearance::Dark,
            dsh_ui_prelude::Locale::En,
        )
    });
    let (view, cx) = cx.add_window_view(Hero::new);
    view.update_in(cx, |chat, window, cx| {
        chat.receive_session(run_memory::start(), window, cx);
        chat.turn.transcript.budget.max_rows = 32;
        let arrive = |chat: &mut Hero, step, window: &mut Window, cx: &mut gpui::Context<Hero>| {
            for event in run_memory::step(step) {
                chat.receive_session(event, window, cx);
            }
            chat.turn.sync_lines();
        };
        for step in 1..=32 {
            arrive(chat, step, window, cx);
        }
        assert!(chat.turn.transcript.dropped());
        let reading = chat
            .turn
            .lines
            .borrow()
            .iter()
            .enumerate()
            .find_map(|(ix, line)| {
                matches!(line, ChatLine::Assistant { .. })
                    .then(|| (ix, line.key().unwrap().to_owned()))
            })
            .unwrap();
        chat.turn.follow.release();
        chat.turn.rail.reader_scrolled = true;
        let inset = px(7.0);
        chat.turn.list.scroll_to(gpui::ListOffset {
            item_ix: reading.0,
            offset_in_item: inset,
        });
        let initial_count = chat.turn.lines.borrow().len();
        for step in 33..=232 {
            arrive(chat, step, window, cx);
            let top = chat.turn.list.logical_scroll_top();
            let lines = chat.turn.lines.borrow();
            assert_eq!(
                lines[top.item_ix].key(),
                Some(reading.1.as_str()),
                "at step {step}"
            );
            assert_eq!(top.offset_in_item, inset, "at step {step}");
        }
        assert!(chat.turn.transcript.rows.len() <= 32);
        assert!(
            chat.turn.lines.borrow().len() <= initial_count + 8,
            "the reader's page is bounded while parked"
        );
        assert_eq!(
            chat.turn.events.len(),
            466,
            "the follow tail still receives every record"
        );
        assert!(chat.turn.running());

        chat.turn.follow.start();
        chat.settle_transcript(window);
        let lines = chat.turn.lines.borrow();
        assert!(lines.iter().any(|line| matches!(line,
            ChatLine::Assistant { text, .. } if text.as_ref() == "Finished checking sample 232.")));
        assert!(
            !lines
                .iter()
                .any(|line| line.key() == Some(reading.1.as_str()))
        );
        assert!(matches!(lines.last(), Some(ChatLine::Live { .. })));
    });
}
