//! Golden wire-shape checks for the TypeScript-compatible serde vocabulary.

#[cfg(test)]
mod tests {
    use crate::units::u044::types::*;
    use serde_json::json;

    #[test]
    fn tagged_local_scope_uses_kebab_case_kind() {
        let scope = ForgeLocalScope::Branch {
            head: None,
            base: Some("main".into()),
            commits: None,
        };
        assert_eq!(
            serde_json::to_value(&scope).unwrap(),
            json!({"kind":"branch","base":"main","commits":null})
        );
        assert_eq!(
            serde_json::to_value(&ForgeLocalScope::Unstaged { head: None }).unwrap(),
            json!({"kind":"unstaged"})
        );
    }

    #[test]
    fn change_request_ref_uses_camel_case_fields() {
        let r = ChangeRequestRef {
            repository: ForgeRepository {
                forge: "github".into(),
                host: "github.com".into(),
                owner: "o".into(),
                name: "r".into(),
            },
            number: 42,
        };
        let value = serde_json::to_value(&r).unwrap();
        assert_eq!(
            value,
            json!({"repository":{"forge":"github","host":"github.com","owner":"o","name":"r"},"number":42})
        );
    }

    #[test]
    fn review_write_result_boolean_envelope_round_trips() {
        assert_eq!(
            serde_json::to_value(&ForgeReviewWriteResult::Ok).unwrap(),
            json!({"ok":true})
        );
        let failure = ForgeReviewWriteResult::Failure {
            code: ReviewWriteFailureCode::Stale,
            message: "moved".into(),
        };
        assert_eq!(
            serde_json::to_value(&failure).unwrap(),
            json!({"ok":false,"code":"stale","message":"moved"})
        );
        assert_eq!(
            serde_json::from_value::<ForgeReviewWriteResult>(json!({"ok":true})).unwrap(),
            ForgeReviewWriteResult::Ok
        );
    }

    #[test]
    fn branch_head_is_sent_only_when_chosen() {
        let chosen = ForgeLocalScope::Branch {
            head: Some("refs/heads/topic".into()),
            base: Some("refs/remotes/origin/main".into()),
            commits: Some(ForgeCommitRange {
                from: "a".into(),
                to: "b".into(),
            }),
        };
        assert_eq!(
            serde_json::to_value(&chosen).unwrap(),
            json!({
                "kind": "branch",
                "head": "refs/heads/topic",
                "base": "refs/remotes/origin/main",
                "commits": {"from": "a", "to": "b"},
            })
        );
        let head_only = ForgeLocalScope::Unstaged {
            head: Some("refs/heads/topic".into()),
        };
        assert_eq!(
            serde_json::to_value(&head_only).unwrap(),
            json!({"kind": "unstaged", "head": "refs/heads/topic"})
        );
    }

    #[test]
    fn branch_worktree_and_local_diff_worktree_are_optional() {
        let branch = ForgeBaseBranch {
            r#ref: "refs/heads/topic".into(),
            name: "topic".into(),
            worktree: Some("/repo/topic".into()),
        };
        assert_eq!(
            serde_json::to_value(&branch).unwrap(),
            json!({"ref": "refs/heads/topic", "name": "topic", "worktree": "/repo/topic"})
        );
        let absent = ForgeBaseBranch {
            r#ref: "refs/heads/main".into(),
            name: "main".into(),
            worktree: None,
        };
        assert_eq!(
            serde_json::to_value(&absent).unwrap(),
            json!({"ref": "refs/heads/main", "name": "main"})
        );
        let diff: ForgeLocalDiff = serde_json::from_value(json!({
            "base": null, "files": [], "omitted": 0, "worktree": "/repo/wt"
        }))
        .unwrap();
        assert_eq!(diff.worktree.as_deref(), Some("/repo/wt"));
        let older: ForgeLocalDiff =
            serde_json::from_value(json!({"base": null, "files": [], "omitted": 0})).unwrap();
        assert_eq!(older.worktree, None);
    }

    #[test]
    fn frames_use_type_discriminator() {
        let frame = ForgeChangeRequestStatesFrame::Baseline { states: vec![] };
        assert_eq!(
            serde_json::to_value(&frame).unwrap(),
            json!({"type":"baseline","states":[]})
        );
    }
}
