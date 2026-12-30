use std::{cell::RefCell, rc::Rc};

use dsh_client_ui_jobs::units::u158a::{
    JobView, JobsCopy, JobsSectionActions, JobsSectionView, JobsSnapshot, ObservedJob,
    RENDER_TAIL_LIMIT,
};
use dsh_ui_prelude::locale::Catalog;
use gpui::prelude::*;
use gpui::{Context, Entity, Window};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Hero;
use crate::transport::{Mux, call};

pub(super) struct Jobs {
    session: String,
    view: Entity<JobsSectionView>,
    /// The roster and observation state the view renders, so the header
    /// activity bar reads the same snapshot without a second stream.
    snapshot: Rc<RefCell<JobsSnapshot>>,
    /// `useAccess('job/kill')` as the view received it.
    may_kill: bool,
    /// Repaints the header pills on every roster/observation frame.
    _frames: gpui::Subscription,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Roster {
    Rows { jobs: Vec<JobView> },
}

/// One `job/follow` frame.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum Follow {
    Opened {
        from: u64,
    },
    Output {
        chunks: Vec<Chunk>,
        next: u64,
        #[serde(default)]
        lossy: bool,
    },
    Status,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Chunk {
    text: String,
    #[serde(default)]
    gap_before: bool,
}

/// Fold one observation frame into `job` (the oracle's `ClientJobsModel`).
pub(super) fn apply_follow(job: &mut ObservedJob, frame: Follow) {
    match frame {
        Follow::Opened { from } => {
            if job.cursor != Some(from) {
                job.text.clear();
                job.gap_before = from > 0;
            }
            job.cursor = Some(from);
            job.streaming = true;
            job.error = None;
        }
        Follow::Output { chunks, next, lossy } => {
            if job.cursor.is_none() {
                return;
            }
            job.cursor = Some(next);
            job.gap_before |= lossy;
            for chunk in chunks {
                job.gap_before |= chunk.gap_before;
                job.text.push_str(&chunk.text);
            }
            if job.text.len() > RENDER_TAIL_LIMIT {
                let mut cut = job.text.len() - RENDER_TAIL_LIMIT;
                while !job.text.is_char_boundary(cut) {
                    cut += 1;
                }
                job.text.drain(..cut);
                job.gap_before = true;
            }
        }
        Follow::Status => job.streaming = false,
    }
}

pub(super) fn follow_request(session: Option<&str>, job_id: &str, from: Option<u64>) -> Value {
    let mut request = json!({"jobId": job_id});
    if let Some(session) = session {
        request["sessionId"] = json!(session);
    }
    if let Some(from) = from {
        request["from"] = json!(from);
    }
    json!({"request": request})
}

impl Hero {
    pub(super) fn reconnect_jobs(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(jobs) = self.jobs.as_ref().filter(|jobs| self.turn.session.as_deref() == Some(jobs.session())) else {
            self.jobs = None;
            return;
        };
        jobs.view.update(cx, |view, _| view.reconnect());
        self.reconnect_activity_jobs(window, cx);
    }

    pub(super) fn sync_jobs(&mut self, visible: bool, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.as_ref().filter(|_| visible) else {
            self.jobs = None;
            return;
        };
        if self
            .jobs
            .as_ref()
            .is_some_and(|jobs| &jobs.session == session)
        {
            return;
        }
        let locale = cx.global::<Catalog>().locale();
        let session = session.clone();
        let target = window.to_async(cx);
        let snapshot = Rc::new(RefCell::new(JobsSnapshot::default()));
        // `useAccess('job/kill')`: the native host is the owner.
        let may_kill = true;
        let view = cx.new(|cx: &mut Context<JobsSectionView>| {
            let owner = cx.weak_entity();
            let snapshot = snapshot.clone();
            let watch_rows = Rc::new({
                let owner = owner.clone();
                let target = target.clone();
                let snapshot = snapshot.clone();
                move |session: &str| -> Box<dyn FnOnce()> {
                    let id = session.to_owned();
                    let args = json!({"request": {"sessionId": session}});
                    let owner = owner.clone();
                    let target = target.clone();
                    let snapshot = snapshot.clone();
                    let mux = Mux::open(
                        &[("job/list", args)],
                        move |_, value| {
                            let Ok(Roster::Rows { jobs }) = serde_json::from_value(value) else {
                                return;
                            };
                            snapshot.borrow_mut().rows.insert(id.clone(), jobs);
                            let _ = target.clone().update(|_, cx| {
                                let _ = owner
                                    .update(cx, |view, cx| view.update(&snapshot.borrow(), cx));
                            });
                        },
                        report_error,
                    );
                    let mux = mux.map_err(report_error).ok();
                    Box::new(move || drop(mux))
                }
            });
            let observe = Rc::new({
                let owner = owner.clone();
                let target = target.clone();
                move |session: Option<&str>, id: &str| -> Box<dyn FnOnce()> {
                    let from = snapshot.borrow().observed.get(id).and_then(|job| job.cursor);
                    let args = follow_request(session, id, from);
                    let publish = Rc::new({
                        let target = target.clone();
                        let owner = owner.clone();
                        let id = id.to_owned();
                        let snapshot = snapshot.clone();
                        move |frame: Result<Follow, String>| {
                            {
                                let mut snapshot = snapshot.borrow_mut();
                                let job =
                                    snapshot.observed.entry(id.clone()).or_insert_with(|| {
                                        ObservedJob {
                                            job_id: id.clone(),
                                            ..ObservedJob::default()
                                        }
                                    });
                                match frame {
                                    Ok(frame) => apply_follow(job, frame),
                                    Err(error) => {
                                        job.streaming = false;
                                        job.error = Some(error);
                                    }
                                }
                            }
                            let _ = target.clone().update(|_, cx| {
                                let _ = owner
                                    .update(cx, |view, cx| view.update(&snapshot.borrow(), cx));
                            });
                        }
                    });
                    let items = publish.clone();
                    let failures = publish.clone();
                    let settled = publish.clone();
                    let mux = Mux::open_finite(
                        "job/follow",
                        args,
                        move |value| {
                            items(serde_json::from_value(value).map_err(|error| error.to_string()))
                        },
                        move |error| failures(Err(error)),
                        move || settled(Ok(Follow::Status)),
                    );
                    if let Err(error) = &mux {
                        report_error(error.clone());
                    }
                    Box::new(move || drop(mux))
                }
            });
            let kill_job = Rc::new(move |session: &str, id: &str| {
                let args = json!({"request": {"sessionId": session, "jobId": id}});
                let id = id.to_owned();
                let owner = owner.clone();
                target
                    .spawn(async move |cx| {
                        let ok = call("job/kill", args).await.is_ok();
                        let _ = owner.update(cx, |view, cx| view.kill_resolved(&id, ok, cx));
                    })
                    .detach();
            });
            let actions = JobsSectionActions {
                watch_rows: Some(watch_rows),
                observe: Some(observe),
                kill_job: Some(kill_job),
                may_kill,
            };
            let mut view = JobsSectionView::new(&session, JobsCopy::new(locale), actions, cx);
            view.set_reduced_motion(super::motion::reduced);
            view
        });
        // The header pills read the same roster; a frame must repaint them.
        let frames = cx.observe(&view, |_, _, cx| cx.notify());
        self.jobs = Some(Jobs {
            session,
            view,
            snapshot,
            may_kill,
            _frames: frames,
        });
    }

    pub(super) fn jobs_section(&self) -> Option<Entity<JobsSectionView>> {
        self.jobs.as_ref().map(|jobs| jobs.view.clone())
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(super) fn publish_jobs_fixture(
        &mut self,
        session: &str,
        rows: Vec<JobView>,
        cx: &mut Context<Self>,
    ) {
        if self.jobs.is_none() {
            let locale = cx.global::<Catalog>().locale();
            let view = cx.new(|cx| {
                let mut view = JobsSectionView::new(
                    session,
                    JobsCopy::new(locale),
                    JobsSectionActions { may_kill: true, ..Default::default() },
                    cx,
                );
                view.set_reduced_motion(super::motion::reduced);
                view
            });
            self.jobs = Some(Jobs {
                session: session.to_owned(),
                snapshot: Rc::default(),
                may_kill: true,
                _frames: cx.observe(&view, |_, _, cx| cx.notify()),
                view,
            });
        }
        let jobs = self.jobs.as_ref().unwrap();
        assert_eq!(jobs.session, session);
        jobs.snapshot
            .borrow_mut()
            .rows
            .insert(session.to_owned(), rows);
        jobs.view
            .update(cx, |view, cx| view.update(&jobs.snapshot.borrow(), cx));
    }
}

impl Jobs {
    /// The session the roster belongs to.
    pub(super) fn session(&self) -> &str {
        &self.session
    }

    /// The published roster and observations.
    pub(super) fn snapshot(&self) -> &Rc<RefCell<JobsSnapshot>> {
        &self.snapshot
    }

    /// The Session-panel section, for the kill verdict.
    pub(super) fn view(&self) -> &Entity<JobsSectionView> {
        &self.view
    }

    /// Whether this reader may stop a job.
    pub(super) fn may_kill(&self) -> bool {
        self.may_kill
    }
}

fn report_error(error: String) {
    log::warn!("{error}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_output_resumes_at_the_next_byte_without_erasing_the_open_panel() {
        let mut job = ObservedJob::default();
        let frame = |job: &mut ObservedJob, value: Value| apply_follow(job, serde_json::from_value(value).unwrap());
        frame(&mut job, json!({"type": "opened", "from": 0}));
        frame(&mut job, json!({"type": "output", "chunks": [{"text": "é\n"}], "next": 3}));
        frame(&mut job, json!({"type": "status"}));
        let request = follow_request(Some("chat"), "job", job.cursor);
        assert_eq!(request["request"]["from"], 3);
        frame(&mut job, json!({"type": "opened", "from": request["request"]["from"]}));
        frame(&mut job, json!({"type": "output", "chunks": [{"text": "after\n"}], "next": 9}));
        assert_eq!(job.text, "é\nafter\n");
        assert!(!job.gap_before);
        assert_eq!(job.cursor, Some(9));
        frame(&mut job, json!({"type": "opened", "from": 20}));
        assert!(job.text.is_empty() && job.gap_before, "a different anchor does not join unrelated bytes");
    }
}
