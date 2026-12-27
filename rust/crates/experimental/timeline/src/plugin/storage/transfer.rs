//! Derive a transfer and its optional notice under the same Session write lock.

use crate::units::u053a::TimelineStore;
use crate::units::u053b::{TimelineResult, UserEdit, UserEditResult};
use dsh_core_agent::UserMessage;
use dsh_prelude::serde_json::json;

pub(super) fn apply(
    store: &mut TimelineStore,
    input: UserEdit,
) -> TimelineResult<(UserEditResult, Option<UserMessage>)> {
    // Retain only the small reference needed by the notice, not a second
    // copy of the entire uploaded file while the checkpoint is being parsed.
    let removal = match &input {
        UserEdit::Remove { tree, .. } => store
            .view()
            .trees
            .iter()
            .find(|row| row.id == *tree)
            .map(|row| (row.id.clone(), row.title.clone())),
        _ => None,
    };
    let continuation = match &input {
        UserEdit::Import {
            id,
            continue_work: true,
            ..
        } => Some(id.clone()),
        _ => None,
    };
    let result = store.edit(input)?;
    let notice = match (&result, removal, continuation) {
        (
            UserEditResult::Remove {
                removed: true,
                draft: false,
                ..
            },
            Some((tree, title)),
            _,
        ) => {
            let text = format!(
                "User removed task tree {} ({tree}) from this session. Leave it removed unless the user requests it again.",
                json!(title)
            );
            Some(UserMessage::new_text(&text, "user"))
        }
        (UserEditResult::Import { tree, .. }, _, Some(id)) => {
            let saved = store
                .state()
                .calls
                .iter()
                .find(|call| call.id == id && call.tree == *tree)
                .and_then(|call| call.continuation.as_ref());
            saved.and_then(|saved| {
                UserMessage::from_value(json!({
                    "id": saved.id, "role": "user", "content": [{"type":"text", "text":saved.text}],
                    "source":{"kind":"user"},
                }))
                .ok()
            })
        }
        _ => None,
    };
    Ok((result, notice))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u053b::{Config, TimelineState};

    fn import(id: &str, proceed: bool) -> UserEdit {
        UserEdit::Import {
            session_id: "s".into(),
            id: id.into(),
            copy: false,
            continue_work: proceed,
            content: r#"{"format":"dsh-timeline-tree","version":1,"title":"Plan","tasks":[]}"#
                .into(),
        }
    }
    fn remove(draft: bool) -> UserEdit {
        UserEdit::Remove {
            session_id: "s".into(),
            tree: "tree-e68d8f8855a14511".into(),
            draft: draft.then_some(true),
        }
    }
    #[test]
    fn notifications_belong_only_to_the_selected_request() {
        let mut store = TimelineStore::new("s", 0.0, Config::default());
        let (_, first) = apply(&mut store, import("first", true)).unwrap();
        let first = first.unwrap();
        let (_, silent) = apply(&mut store, import("silent", false)).unwrap();
        assert!(silent.is_none());
        let (_, second) = apply(&mut store, import("second", true)).unwrap();
        let second = second.unwrap();
        assert_ne!(first.id(), second.id());
        let (_, retry) = apply(&mut store, import("second", true)).unwrap();
        assert_eq!(retry.unwrap().id(), second.id());
        assert!(
            apply(&mut store, import("second", false))
                .unwrap()
                .1
                .is_none()
        );
    }
    #[test]
    fn draft_removal_is_silent_and_never_deletes_a_started_plan() {
        let mut store = TimelineStore::new("s", 0.0, Config::default());
        apply(&mut store, import("draft", false)).unwrap();
        let (result, notice) = apply(&mut store, remove(true)).unwrap();
        assert!(matches!(
            result,
            UserEditResult::Remove {
                removed: true,
                draft: true,
                ..
            }
        ));
        assert!(notice.is_none());
        let mut started = TimelineStore::recover(
            TimelineState::new("s", 0.0, 0, true),
            vec![],
            Config::default(),
        );
        apply(&mut started, import("started", false)).unwrap();
        assert!(apply(&mut started, remove(true)).is_err());
        assert_eq!(started.view().trees.len(), 1);
        assert!(apply(&mut started, remove(false)).unwrap().1.is_some());
        assert!(apply(&mut started, remove(false)).unwrap().1.is_none());
    }
}
