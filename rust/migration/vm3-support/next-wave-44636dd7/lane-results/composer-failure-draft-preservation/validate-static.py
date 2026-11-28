from pathlib import Path

s = Path('/Users/devin/dsh14-lane-composer-failure-draft-preservation/rust/apps/dsh-gpui/src/main.rs').read_text()
checks = {
    'submit_event_has_no_eager_clear': 'let composer_events = cx.subscribe(&composer, |this, _input, event, cx| {\n            if matches!(event, ComposerInputEvent::Submit { .. }) {\n                this.submit_composer(cx);\n            }\n        });' in s,
    'send_action_has_no_eager_clear': 'fn send(&mut self, _: &SendMessage, _: &mut Window, cx: &mut Context<Self>) {\n        self.submit_composer(cx);\n    }' in s,
    'oracle_machine_sink_settlement': 'dispatch(InputEvent::SinkSettled' in s,
    'commit_only_acceptance': 'InputEffect::CommitDraft' in s,
    'failure_restore_helper': 'fn draft_after_failed_submission' in s,
    'acceptance_roundtrip_race': 'tokio::select!' in s and 'accept_notice.notified()' in s,
    'focused_failure_test': 'failed_or_refused_composer_prompt_retains_draft_and_reopens_slot' in s,
    'focused_disconnect_test': 'disconnected_composer_submission_does_not_consume_or_clear_draft' in s,
    'focused_cancel_test': 'released_composer_submission_cancels_and_stale_settlement_cannot_commit' in s,
    'focused_acceptance_test': 'composer_prompt_acceptance_settles_before_an_open_roundtrip' in s,
}
for key, passed in checks.items():
    print(f'{key}: {"PASS" if passed else "FAIL"}')
raise SystemExit(0 if all(checks.values()) else 1)
