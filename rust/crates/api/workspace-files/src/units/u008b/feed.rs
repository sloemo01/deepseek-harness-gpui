//! The `fs/observed` projection behind `workspaceFiles.changes`.
//!
//! One feed owns every open generation. Instrumented observations arrive from
//! the whole Host — the composed filesystem's own watcher callbacks and the
//! first-party mutations published as `fs/observed` — so a generation created
//! while the target is still resolving keeps the invalidations it received.
//!
//! Filtering and freshness are deliberately separated. An observation only
//! names a target; the frame published for it carries the version read at pull
//! time, because replaying the version an observation carried would publish a
//! token the file no longer has.

use std::sync::{Arc, Mutex};

use dsh_prelude::futures::Stream;
use dsh_prelude::tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{WorkspaceFileError, WorkspaceFileWatchFrame, change_frame};

/// Closes the backend watcher one generation opened.
///
/// Closing runs on drop as well as through [`WorkspaceWatchGuard::close`], so a
/// generation abandoned by its consumer cannot leave an OS watch behind.
pub struct WorkspaceWatchGuard(Option<Box<dyn FnOnce() + Send + Sync>>);

impl WorkspaceWatchGuard {
    /// Wrap one backend unwatch operation.
    pub fn new(close: impl FnOnce() + Send + Sync + 'static) -> Self {
        Self(Some(Box::new(close)))
    }

    /// Close the watcher now.
    pub fn close(mut self) {
        self.run();
    }

    fn run(&mut self) {
        if let Some(close) = self.0.take() {
            close();
        }
    }
}

impl Drop for WorkspaceWatchGuard {
    fn drop(&mut self) {
        self.run();
    }
}

/// What one generation watches: the backend guard and its current-version read.
pub struct WorkspaceWatch {
    /// Closes the backend watch when the generation ends.
    pub guard: WorkspaceWatchGuard,
    /// Current stat of the watched target: `Some(version)`, or `None` when gone.
    pub stat: Arc<dyn Fn() -> Result<Option<String>, WorkspaceFileError> + Send + Sync>,
}

impl WorkspaceWatch {
    /// Assemble one watch from its guard and version reader.
    pub fn new(
        guard: WorkspaceWatchGuard,
        stat: Arc<dyn Fn() -> Result<Option<String>, WorkspaceFileError> + Send + Sync>,
    ) -> Self {
        Self { guard, stat }
    }
}

enum FeedMessage {
    /// One observed target key, in arrival order.
    Invalidate(String),
    /// The feed is disposing; every generation stops after its current frame.
    Close,
}

struct Follower {
    sender: mpsc::UnboundedSender<FeedMessage>,
}

/// Owns target invalidations and every open `changes` generation.
#[derive(Default)]
pub struct WorkspaceChangeFeed {
    followers: Mutex<Vec<Arc<Follower>>>,
}

impl WorkspaceChangeFeed {
    /// An empty feed with no generations.
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Publish one target invalidation to every open generation.
    ///
    /// The observation is queued whether or not a generation watches its
    /// target: each generation filters when it produces the frame.
    pub fn observe(&self, target_key: &str) {
        let followers = self
            .followers
            .lock()
            .expect("workspace change feed followers poisoned");
        for follower in followers.iter() {
            let _ = follower
                .sender
                .send(FeedMessage::Invalidate(target_key.to_owned()));
        }
    }

    /// Open one generation: `ready` once the watcher is active, then current
    /// metadata for every invalidation that names this target.
    ///
    /// The returned stream owns the backend watcher; ending it by cancellation,
    /// by the feed's disposal, or by dropping the stream closes that watcher and
    /// unregisters the generation.
    pub fn follow(
        self: &Arc<Self>,
        target_key: impl Into<String>,
        absolute_path: impl Into<String>,
        watch: WorkspaceWatch,
        cancellation: CancellationToken,
    ) -> std::pin::Pin<
        Box<
            dyn Stream<Item = Result<WorkspaceFileWatchFrame, WorkspaceFileError>> + Send + 'static,
        >,
    > {
        let target_key = target_key.into();
        let absolute_path = absolute_path.into();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let follower = Arc::new(Follower { sender });
        self.followers
            .lock()
            .expect("workspace change feed followers poisoned")
            .push(Arc::clone(&follower));
        let registration = FollowerRegistration {
            feed: Arc::clone(self),
            follower,
        };
        let WorkspaceWatch { guard, stat } = watch;
        Box::pin(async_stream::stream! {
            // Both guards close on every exit path, including a dropped consumer.
            let _registration = registration;
            let _guard = guard;
            if cancellation.is_cancelled() {
                return;
            }
            yield Ok(WorkspaceFileWatchFrame::Ready);
            loop {
                // Cancellation wins over an already queued invalidation, like the
                // oracle's checked loop condition.
                if cancellation.is_cancelled() {
                    break;
                }
                let message = tokio::select! {
                    biased;
                    _ = cancellation.cancelled() => break,
                    message = receiver.recv() => message,
                };
                if cancellation.is_cancelled() {
                    break;
                }
                let Some(message) = message else { break };
                match message {
                    FeedMessage::Close => break,
                    FeedMessage::Invalidate(key) => {
                        if key != target_key {
                            continue;
                        }
                        // A failed stat ends the generation after reporting it: the
                        // oracle's throw closes the stream instead of continuing.
                        match change_frame(stat.as_ref()(), absolute_path.clone()) {
                            Ok(frame) => yield Ok(frame),
                            Err(error) => {
                                yield Err(error);
                                break;
                            }
                        }
                    }
                }
            }
        })
    }

    /// Close every open generation and stop accepting new ones' invalidations.
    ///
    /// A generation's own watcher is closed by its guard, which the frame loop
    /// drops as it returns; the caller awaits nothing because a backend unwatch
    /// is synchronous in this Host.
    pub fn close(&self) {
        let followers = std::mem::take(
            &mut *self
                .followers
                .lock()
                .expect("workspace change feed followers poisoned"),
        );
        for follower in followers {
            let _ = follower.sender.send(FeedMessage::Close);
        }
    }

    /// Open generations; `0` after [`WorkspaceChangeFeed::close`].
    pub fn generation_count(&self) -> usize {
        self.followers
            .lock()
            .expect("workspace change feed followers poisoned")
            .len()
    }

    fn release(&self, follower: &Arc<Follower>) {
        self.followers
            .lock()
            .expect("workspace change feed followers poisoned")
            .retain(|current| !Arc::ptr_eq(current, follower));
    }
}

/// Removes one generation from its feed when the stream ends or is dropped.
struct FollowerRegistration {
    feed: Arc<WorkspaceChangeFeed>,
    follower: Arc<Follower>,
}

impl Drop for FollowerRegistration {
    fn drop(&mut self) {
        self.feed.release(&self.follower);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u008b::WorkspaceFileChange;
    use dsh_prelude::futures::StreamExt;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// One generation's backend: a stat the test drives and a close counter.
    fn watch(version: Arc<Mutex<Option<String>>>, closes: Arc<AtomicUsize>) -> WorkspaceWatch {
        let stat_version = Arc::clone(&version);
        WorkspaceWatch::new(
            WorkspaceWatchGuard::new(move || {
                closes.fetch_add(1, Ordering::SeqCst);
            }),
            Arc::new(move || Ok(stat_version.lock().expect("test version poisoned").clone())),
        )
    }

    fn version(value: &str) -> Arc<Mutex<Option<String>>> {
        Arc::new(Mutex::new(Some(value.to_owned())))
    }

    #[tokio::test]
    async fn ready_precedes_the_frames_of_the_target_it_watches() {
        let feed = WorkspaceChangeFeed::new();
        let closes = Arc::new(AtomicUsize::new(0));
        let mut stream = feed.follow(
            "target-a",
            "/workspace/a.txt",
            watch(version("v2"), closes.clone()),
            CancellationToken::new(),
        );
        assert_eq!(
            stream.next().await.unwrap().unwrap(),
            WorkspaceFileWatchFrame::Ready
        );
        feed.observe("target-a");
        assert_eq!(
            stream.next().await.unwrap().unwrap(),
            WorkspaceFileWatchFrame::Change {
                change: WorkspaceFileChange::Changed {
                    absolute_path: "/workspace/a.txt".into(),
                    version: "v2".into(),
                },
            }
        );
        drop(stream);
        assert_eq!(closes.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn invalidations_of_other_targets_never_reach_the_stream() {
        let feed = WorkspaceChangeFeed::new();
        let mut stream = feed.follow(
            "target-a",
            "/workspace/a.txt",
            watch(version("v1"), Arc::default()),
            CancellationToken::new(),
        );
        stream.next().await.unwrap().unwrap();
        feed.observe("target-other");
        feed.observe("a-display-path-that-looks-alike");
        feed.observe("target-a");
        assert!(matches!(
            stream.next().await.unwrap().unwrap(),
            WorkspaceFileWatchFrame::Change {
                change: WorkspaceFileChange::Changed { .. }
            }
        ));
        assert_eq!(feed.generation_count(), 1);
    }

    #[tokio::test]
    async fn each_frame_reads_the_current_version_instead_of_the_observed_one() {
        let feed = WorkspaceChangeFeed::new();
        let current = version("v1");
        let mut stream = feed.follow(
            "target-a",
            "/workspace/a.txt",
            watch(Arc::clone(&current), Arc::default()),
            CancellationToken::new(),
        );
        stream.next().await.unwrap().unwrap();
        *current.lock().unwrap() = Some("v7".into());
        feed.observe("target-a");
        let frame = stream.next().await.unwrap().unwrap();
        assert_eq!(
            frame,
            WorkspaceFileWatchFrame::Change {
                change: WorkspaceFileChange::Changed {
                    absolute_path: "/workspace/a.txt".into(),
                    version: "v7".into(),
                },
            }
        );
    }

    #[tokio::test]
    async fn a_gone_target_reports_absence() {
        let feed = WorkspaceChangeFeed::new();
        let current: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let mut stream = feed.follow(
            "target-a",
            "/workspace/a.txt",
            watch(current, Arc::default()),
            CancellationToken::new(),
        );
        stream.next().await.unwrap().unwrap();
        feed.observe("target-a");
        assert_eq!(
            stream.next().await.unwrap().unwrap(),
            WorkspaceFileWatchFrame::Change {
                change: WorkspaceFileChange::Absent {
                    absolute_path: "/workspace/a.txt".into(),
                    absent: true,
                },
            }
        );
    }

    #[tokio::test]
    async fn one_generation_leaving_keeps_another_of_the_same_target_live() {
        let feed = WorkspaceChangeFeed::new();
        let first = feed.follow(
            "target-a",
            "/workspace/a.txt",
            watch(version("v1"), Arc::default()),
            CancellationToken::new(),
        );
        let mut second = feed.follow(
            "target-a",
            "/workspace/a.txt",
            watch(version("v1"), Arc::default()),
            CancellationToken::new(),
        );
        assert_eq!(feed.generation_count(), 2);
        drop(first);
        assert_eq!(feed.generation_count(), 1);
        second.next().await.unwrap().unwrap();
        feed.observe("target-a");
        assert!(second.next().await.unwrap().is_ok());
    }

    #[tokio::test]
    async fn disposal_ends_every_generation_and_closes_its_watcher() {
        let feed = WorkspaceChangeFeed::new();
        let closes = Arc::new(AtomicUsize::new(0));
        let mut stream = feed.follow(
            "target-a",
            "/workspace/a.txt",
            watch(version("v1"), closes.clone()),
            CancellationToken::new(),
        );
        stream.next().await.unwrap().unwrap();
        feed.close();
        assert_eq!(feed.generation_count(), 0);
        assert!(stream.next().await.is_none());
    }

    #[tokio::test]
    async fn a_cancelled_generation_ends_before_acknowledging_readiness() {
        let feed = WorkspaceChangeFeed::new();
        let cancellation = CancellationToken::new();
        cancellation.cancel();
        let closes = Arc::new(AtomicUsize::new(0));
        let mut stream = feed.follow(
            "target-a",
            "/workspace/a.txt",
            watch(version("v1"), closes.clone()),
            cancellation,
        );
        assert!(stream.next().await.is_none());
        assert_eq!(feed.generation_count(), 0);
    }

    #[tokio::test]
    async fn a_cancelled_generation_drops_queued_invalidations() {
        let feed = WorkspaceChangeFeed::new();
        let cancellation = CancellationToken::new();
        let mut stream = feed.follow(
            "target-a",
            "/workspace/a.txt",
            watch(version("v1"), Arc::default()),
            cancellation.clone(),
        );
        stream.next().await.unwrap().unwrap();
        feed.observe("target-a");
        cancellation.cancel();
        assert!(stream.next().await.is_none());
    }

    #[tokio::test]
    async fn a_stat_failure_propagates_instead_of_publishing_absence() {
        let feed = WorkspaceChangeFeed::new();
        let mut stream = feed.follow(
            "target-a",
            "/workspace/a.txt",
            WorkspaceWatch::new(
                WorkspaceWatchGuard::new(|| {}),
                Arc::new(|| {
                    Err(WorkspaceFileError::new(
                        "gateway/internal",
                        "stat failed",
                        "",
                    ))
                }),
            ),
            CancellationToken::new(),
        );
        stream.next().await.unwrap().unwrap();
        feed.observe("target-a");
        let error = stream.next().await.unwrap().unwrap_err();
        assert_eq!(error.code, "gateway/internal");
        assert_eq!(error.detail, "stat failed");
        // The generation ends with the failure instead of publishing more frames.
        assert!(stream.next().await.is_none());
        assert_eq!(feed.generation_count(), 0);
    }
}
