//! Reuse the review controls for a bound request without opening review lists,
//! a second request stream, a conversation, or the activity/description reads.
use super::*;
use dsh_experimental_client_ui_forge::units::u044::types::ForgePanelChangeRequest;

pub(super) struct Owner {
    pub(super) panel: WeakEntity<forge_panel::ForgePanel>,
    session: String,
}

impl Owner {
    fn remote(&self, method: &'static str, mut args: Value) -> (&'static str, Value) {
        // Card actions must never fall through to a review-page write: they
        // require the binding and permissions of this specific session.
        let method = match method {
            "forgePanel/reviewChecks" => "forgePanel/changeRequestChecks",
            "forgePanel/reviewRerunChecks" => "forgePanel/rerunChecks",
            "forgePanel/reviewReviewerCandidates" => "forgePanel/reviewerCandidates",
            "forgePanel/reviewRequestReviews" => "forgePanel/requestReviews",
            "forgePanel/reviewUpdateBranch" => "forgePanel/updateBranch",
            "forgePanel/reviewMerge" => "forgePanel/merge",
            "forgePanel/reviewSetAutoMerge" => "forgePanel/setAutoMerge",
            "forgePanel/reviewMarkReady" => "forgePanel/markReady",
            _ => unreachable!("not a session card action"),
        };
        args["sessionId"] = json!(self.session);
        (method, args)
    }
}

impl ReviewPage {
    pub(in crate::app) fn for_card(
        panel: WeakEntity<forge_panel::ForgePanel>,
        session: String,
        url: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut page = Self::build(
            WeakEntity::new_invalid(),
            Some(Owner { panel, session }),
            window,
            cx,
        );
        page.select(url, cx);
        page
    }

    pub(in crate::app) fn card_snapshot(
        &mut self,
        entry: &ForgePanelChangeRequest,
        cx: &mut Context<Self>,
    ) {
        let Some(reference) = entry.r#ref.clone() else {
            return;
        };
        if self
            .detail
            .as_ref()
            .and_then(|d| d.frame.as_ref())
            .is_some_and(|frame| {
                frame.snapshot == entry.snapshot && frame.review_revision == entry.review_revision
            })
        {
            return;
        }
        let frame = ReviewFrame {
            r#ref: reference,
            forge: entry.forge.clone(),
            update: None,
            snapshot: entry.snapshot.clone(),
            review_revision: entry.review_revision,
        };
        self.received(&entry.url, 0, frame, None, cx);
    }

    pub(super) fn card_remote(&self, method: &'static str, args: Value) -> (&'static str, Value) {
        match &self.card {
            Some(card) => card.remote(method, args),
            None => (method, args),
        }
    }

    pub(super) fn card_body(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let body = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap(px(6.))
            .debug_selector(|| "session-card-status".into())
            .on_key_down(cx.listener(|page, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && page.escape(cx) {
                    cx.stop_propagation();
                }
            }));
        let Some(detail) = &self.detail else {
            return body;
        };
        let Some(snapshot) = detail.snapshot() else {
            return body;
        };
        let copy = forge_panel::copy(cx);
        body.child(self.render_status(detail, snapshot, copy, window, cx))
            .children(self.primary(detail, snapshot, copy, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn card_routes_keep_session_and_action_payload(cx: &mut TestAppContext) {
        let panel = cx.new(|cx| forge_panel::ForgePanel::watch(String::new(), cx));
        let owner = Owner {
            panel: panel.downgrade(),
            session: "s".into(),
        };
        for (page, session) in [
            ("forgePanel/reviewChecks", "forgePanel/changeRequestChecks"),
            ("forgePanel/reviewRerunChecks", "forgePanel/rerunChecks"),
            (
                "forgePanel/reviewReviewerCandidates",
                "forgePanel/reviewerCandidates",
            ),
            (
                "forgePanel/reviewRequestReviews",
                "forgePanel/requestReviews",
            ),
            ("forgePanel/reviewUpdateBranch", "forgePanel/updateBranch"),
            ("forgePanel/reviewMerge", "forgePanel/merge"),
            ("forgePanel/reviewSetAutoMerge", "forgePanel/setAutoMerge"),
            ("forgePanel/reviewMarkReady", "forgePanel/markReady"),
        ] {
            let (method, args) =
                owner.remote(page, json!({"url":"u","headSha":"sha","method":"merge"}));
            assert_eq!(method, session);
            assert_eq!(
                args,
                json!({"sessionId":"s","url":"u","headSha":"sha","method":"merge"})
            );
        }
    }

    #[gpui::test]
    fn expanded_session_request_draws_status_without_review_page_streams(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let reference = json!({"repository":{"forge":"github","host":"example.test","owner":"team","name":"repo"},"number":1});
        let url = "https://example.test/team/repo/pull/1";
        let state = json!({"directory":"/repo","checkout":{"state":"none"},"worktree":{"editable":false,"namePrefix":""},"changeRequests":[{"origin":"referenced","url":url,"ref":reference,"reviewRevision":1,"snapshot":{
            "ref":reference,"url":url,"title":"A request","state":"open","draft":false,"headBranch":"topic","headSha":"a","baseBranch":"main","additions":1,"deletions":1,"mergeability":"mergeable","mergeReady":true,"reviewDecision":"none","reviewers":[],"checks":[],"checksRollup":"none","checksTruncated":false,"closingIssues":[],"closingIssuesTruncated":false,"threadsTruncated":false,"unresolvedThreads":0,"reviewersTruncated":false,"mergeMethods":["merge"],"branchUpdates":["merge"],"canMarkReady":false,"canRequestReviews":true,"canRerunChecks":false,"canEnableAutoMerge":false,"canDisableAutoMerge":false,"updatedAt":"2026-01-01T00:00:00Z"
        }}]});
        let (panel, cx) = cx.add_window_view(|_, cx| {
            let mut panel = forge_panel::ForgePanel::watch(String::new(), cx);
            panel.wire = Some(Box::new(serde_json::from_value(state.clone()).unwrap()));
            panel.state = Some(serde_json::from_value(state).unwrap());
            panel
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("session-change-requests").is_some());
        assert!(cx.debug_bounds("session-card-status").is_some());
        panel.read_with(cx, |panel, cx| {
            let page = panel.card_for_test(url).read(cx);
            let d = page.detail.as_ref().unwrap();
            assert!(page._mux.is_none() && d._mux.is_none());
            assert!(d.description.key.is_none() && d.activity.key.is_none());
            assert_eq!(d.snapshot().unwrap().head_sha, "a");
        });
    }
}
