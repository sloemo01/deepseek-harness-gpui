use std::sync::Arc;

use dsh_api_job_controller::units::u008a as wire;
use dsh_jobs_jobs_local::units::u039c as local;
use tokio::sync::broadcast;

pub(crate) struct Registry {
    registry: local::LocalJobRegistry,
    events: broadcast::Sender<wire::JobRegistryEvent>,
    subscription: local::EventSubscription,
}

impl Registry {
    pub(crate) fn new(registry: local::LocalJobRegistry) -> Arc<Self> {
        let (events, _) = broadcast::channel(256);
        let sender = events.clone();
        let subscription = registry.subscribe(
            None,
            local::JobEventFilter::OwnersAll,
            Arc::new(move |event| {
                if sender.receiver_count() == 0 {
                    return;
                }
                let event = match event {
                    local::JobEvent::Output { id, .. } => wire::JobRegistryEvent::Output {
                        id: id.as_str().to_owned(),
                    },
                    local::JobEvent::Removed { job } => {
                        wire::JobRegistryEvent::Removed { job: view(job) }
                    }
                    local::JobEvent::Registered { job }
                    | local::JobEvent::Progress { job }
                    | local::JobEvent::Stopping { job }
                    | local::JobEvent::Detached { job }
                    | local::JobEvent::Settled { job, .. } => {
                        wire::JobRegistryEvent::Changed { job: view(job) }
                    }
                };
                let _ = sender.send(event);
            }),
        );
        Arc::new(Self {
            registry,
            events,
            subscription,
        })
    }
}

impl Registry {
    /// End `id` because its chat stopped, so the job says that instead of
    /// claiming the user ended it. A finished job answers `AlreadyFinished`.
    pub(crate) fn stop_with_session(&self, session: &str, id: &str) {
        let _ = self.registry.kill(
            &local::JobId::from(id),
            Some(&local::SessionId::from(session)),
            Some("session stopped".into()),
        );
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        self.subscription.dispose();
    }
}

fn view(job: local::JobView) -> wire::JobView {
    wire::JobView {
        id: job.id.as_str().to_owned(),
        kind: job.kind,
        label: job.label,
        description: job.description,
        owner: job.owner.map(|id| id.as_str().to_owned()),
        output_limit_bytes: job.output_limit_bytes,
        status: match job.status {
            local::JobStatus::Running => wire::JobStatus::Running,
            local::JobStatus::Stopping => wire::JobStatus::Stopping,
            local::JobStatus::Completed => wire::JobStatus::Completed,
            local::JobStatus::Killed => wire::JobStatus::Killed,
            local::JobStatus::Failed => wire::JobStatus::Failed,
        },
        attached: job.attached,
        progress: job.progress,
        detail: job.detail,
        exit_code: job.exit_code.map(|code| code as i32),
        started_at: job.started_at,
        finished_at: job.finished_at,
        output: wire::JobOutputCoordinates {
            total: job.output.total,
            earliest: job.output.earliest,
            spill_paths: job.output.spill_paths,
        },
    }
}

impl wire::JobRegistryFacade for Registry {
    fn list(&self, session: &str) -> Vec<wire::JobView> {
        self.registry
            .list(Some(&local::SessionId::from(session)))
            .into_iter()
            .map(view)
            .collect()
    }

    fn get(&self, id: &str, session: Option<&str>) -> Result<wire::JobView, String> {
        self.registry
            .get(
                &local::JobId::from(id),
                session.map(local::SessionId::from).as_ref(),
            )
            .map(view)
            .map_err(|error| error.message)
    }

    fn read_at(
        &self,
        id: &str,
        offset: u64,
        session: Option<&str>,
    ) -> Result<wire::JobRingRead, String> {
        let read = self
            .registry
            .read_at(
                &local::JobId::from(id),
                offset,
                session.map(local::SessionId::from).as_ref(),
            )
            .map_err(|error| error.message)?;
        Ok(wire::JobRingRead {
            chunks: read
                .chunks
                .into_iter()
                .map(|chunk| wire::JobChunk {
                    at: chunk.at,
                    text: chunk.text,
                    channel: chunk.channel.map(|channel| match channel {
                        local::JobChannel::Stdout => wire::JobChannel::Stdout,
                        local::JobChannel::Stderr => wire::JobChannel::Stderr,
                        local::JobChannel::Log => wire::JobChannel::Log,
                    }),
                    gap_before: chunk.gap_before.then_some(true),
                })
                .collect(),
            next: read.next,
            lossy: read.lossy,
        })
    }

    fn subscribe(&self) -> broadcast::Receiver<wire::JobRegistryEvent> {
        self.events.subscribe()
    }

    fn kill(&self, session: &str, id: &str) -> Result<wire::JobKillValue, String> {
        self.registry
            .kill(
                &local::JobId::from(id),
                Some(&local::SessionId::from(session)),
                Some("cancelled by the user".into()),
            )
            .map(|result| match result {
                local::KillResult::Requested => wire::JobKillValue::Requested,
                local::KillResult::AlreadyFinished => wire::JobKillValue::AlreadyFinished,
            })
            .map_err(|error| error.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use std::time::Duration;

    #[tokio::test]
    async fn roster_stream_projects_live_jobs_from_the_registry() {
        let local = local::LocalJobRegistry::new(Default::default()).unwrap();
        let _controller = local.attach_controller(None, "tool-jobs");
        let registry = Registry::new(local.clone());
        let cancellation = tokio_util::sync::CancellationToken::new();
        let mut rows = Box::pin(wire::stream_job_rows(
            registry,
            wire::JobListRequest {
                session_id: "session-a".into(),
            },
            wire::RowsOptions { flush_ms: 1 },
            cancellation.clone(),
        ));
        assert_eq!(
            rows.next().await,
            Some(wire::JobListFrame::Rows { jobs: vec![] })
        );
        let id = local
            .start(local::JobSpec::new("bash", "long command", |_| {
                Ok(local::JobHooks::new(|_| Ok(()), std::future::pending()))
            }))
            .unwrap();
        let Some(wire::JobListFrame::Rows { jobs }) =
            tokio::time::timeout(Duration::from_secs(1), rows.next())
                .await
                .unwrap()
        else {
            panic!("roster did not publish the job");
        };
        assert_eq!(jobs[0].id, id.as_str());
        assert_eq!(jobs[0].label, "long command");
        assert_eq!(jobs[0].status, wire::JobStatus::Running);
        cancellation.cancel();
        assert_eq!(rows.next().await, None);
    }

    #[tokio::test]
    async fn an_attached_job_gets_its_row_when_the_call_stops_waiting() {
        let local = local::LocalJobRegistry::new(Default::default()).unwrap();
        let _controller = local.attach_controller(None, "tool-jobs");
        let registry = Registry::new(local.clone());
        let cancellation = tokio_util::sync::CancellationToken::new();
        let mut rows = Box::pin(wire::stream_job_rows(
            registry.clone(),
            wire::JobListRequest {
                session_id: "session-a".into(),
            },
            wire::RowsOptions { flush_ms: 1 },
            cancellation.clone(),
        ));
        assert_eq!(
            rows.next().await,
            Some(wire::JobListFrame::Rows { jobs: vec![] })
        );
        let reason = Arc::new(std::sync::Mutex::new(None));
        let heard = reason.clone();
        let mut spec = local::JobSpec::new("bash", "npm start", move |_| {
            Ok(local::JobHooks::new(
                move |given| {
                    *heard.lock().unwrap() = given;
                    Ok(())
                },
                std::future::pending(),
            ))
        });
        spec.attached = true;
        spec.description = Some("  Start the server  ".into());
        let id = local.start(spec).unwrap();
        // The row is missing, but the job is there for following and for stopping.
        assert!(wire::JobRegistryFacade::get(&*registry, id.as_str(), None).unwrap().attached);
        local.detach(&id, None).unwrap();
        let Some(wire::JobListFrame::Rows { jobs }) =
            tokio::time::timeout(Duration::from_secs(20), rows.next())
                .await
                .unwrap()
        else {
            panic!("the detached job got no row");
        };
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].description.as_deref(), Some("Start the server"));
        assert!(!jobs[0].attached);
        registry.stop_with_session("session-a", id.as_str());
        assert_eq!(reason.lock().unwrap().as_deref(), Some("session stopped"));
        cancellation.cancel();
    }
}
