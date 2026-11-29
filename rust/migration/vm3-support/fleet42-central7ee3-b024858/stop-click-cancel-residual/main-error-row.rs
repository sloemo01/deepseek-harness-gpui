                    open,
                }));
            }
            if let Some(error) = runtime_error {
                transcript_rows.push(Row::Error {
                    seq: 0,
                    text: error,
                });
                compaction_bindings.push(None);
            }
            let workflow_rows: Vec<_> = workflow_nodes
                .iter()
                .filter_map(|node| self.workflow_panels.get(&node.key).cloned())
                .collect();
            let chat_row_count = transcript_rows.len();
            let workflow_row_count = workflow_rows.len();
            // The session-level running indicator is already the final
            // transcript row above, so it participates in tail retention and
            // memory budgeting. Do not add a second copy outside that window.
            let row_count = chat_row_count + workflow_row_count;
            if self.transcript_list.item_count() != row_count {
                self.transcript_list.reset(row_count);
            }
            let detailed_usage = self
                .setting("ui-chat", "performanceUsage")
                .and_then(Value::as_str)
                .and_then(PerformanceUsageMode::parse)
                .unwrap_or_default()
                == PerformanceUsageMode::Detailed;
            let usage_open_turns = self.usage_open_turns.clone();
            let copied_turn = self.copied_turn.map(|(turn, _)| turn);
            let shell_entity = cx.entity();
            let transcript_session_key = compaction_session
                .as_ref()
                .map(|session| session.as_str().to_owned())
                .unwrap_or_else(|| "offline".to_owned());
            let now_ms = chrono::Utc::now().timestamp_millis();
            let latest_tail_turn = transcript_rows
                .iter()
                .filter_map(|row| match row {
                    Row::TurnTail { data, .. } => Some(data.turn),
                    _ => None,
                })
                .max();
            let transcript_scroll_entity = cx.entity();
            self.transcript_list
                .set_scroll_handler(move |event, _, cx| {
                    let scrolled_up = event.is_scrolled && event.visible_range.end < event.count;
                    let _ = transcript_scroll_entity.update(cx, |this, cx| {
                        if this.transcript_scrolled_up != scrolled_up {
                            this.transcript_scrolled_up = scrolled_up;
                            cx.notify();
                        }
                    });
                });
            let transcript_list = gpui::list(self.transcript_list.clone(), move |index, _, cx| {
