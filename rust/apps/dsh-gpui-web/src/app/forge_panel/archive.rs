//! The worktree plugin may schedule cleanup only after the archive completes.
use super::{unary, worktree_ui};
use crate::app::Hero;
use gpui::{Context, Window};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Cleanup {
    revision: u64,
    status: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum CleanupNotice {
    Scheduled,
    Failed,
    Retained,
}

fn notice(status: &str, single: bool, following: bool) -> Option<CleanupNotice> {
    match status {
        "failed" => Some(CleanupNotice::Failed),
        "scheduled" if single && !following => Some(CleanupNotice::Scheduled),
        "retained" if single && following => Some(CleanupNotice::Retained),
        _ => None,
    }
}

impl Hero {
    pub(in crate::app) fn follow_archive_cleanup(
        &mut self,
        session: String,
        single: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.forge_enabled != Some(true) {
            return;
        }
        cx.spawn_in(window, async move |owner, cx| {
            let mut revision = None;
            let mut own = true;
            loop {
                let args = json!({"sessionId":session, "revision":revision});
                let method = worktree_ui::endpoint(own, "forgePanel/worktreeCleanup");
                let state = match unary::<Cleanup>(method, args).await {
                    Ok(state) => state,
                    Err(failure) if own && worktree_ui::not_served(&failure) => {
                        own = false;
                        continue;
                    }
                    Err(_) => return,
                };
                if let Some(update) = notice(&state.status, single, revision.is_some()) {
                    let _ = owner.update_in(cx, |hero, window, cx| {
                        if hero.forge_enabled == Some(true) {
                            hero.archive_cleanup_notice(&session, single, update, window, cx);
                        }
                    });
                }
                if revision.is_some() || state.status != "scheduled" {
                    return;
                }
                revision = Some(state.revision);
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_announced_cleanup_can_restore_the_plain_notice() {
        assert_eq!(
            notice("scheduled", true, false),
            Some(CleanupNotice::Scheduled)
        );
        assert_eq!(
            notice("retained", true, true),
            Some(CleanupNotice::Retained)
        );
        assert_eq!(notice("retained", true, false), None);
        assert_eq!(notice("scheduled", false, false), None);
        assert_eq!(notice("retained", false, true), None);
        for single in [true, false] {
            for following in [true, false] {
                assert_eq!(
                    notice("failed", single, following),
                    Some(CleanupNotice::Failed)
                );
                assert_eq!(notice("removed", single, following), None);
            }
        }
    }
}
