//! The commands and workflows that a chat's Claude Code runs, as jobs of DSH.
use std::{
    io::{Read as _, Seek as _, SeekFrom},
    path::{Path, PathBuf},
    sync::Arc,
};

use dsh_boot_app_boot::units::u093a::jobs_factories::JobsService;
use dsh_jobs_jobs_local::units::u039c::{
    JobHooks, JobOutcome, JobOutcomeStatus, JobOutputSource, JobSourceRead, JobSpec, JobToolCall,
    SessionId,
};
use dsh_subagent_subagent_claude_code::chat::session::{WeakChat, Work};

/// The most that is taken over at once. More than that is left out.
const READ_BYTES: u64 = 256 * 1024;
/// The longest wait that the jobs allow, 24 days.
const LONGEST_WAIT_MS: f64 = i32::MAX as f64;

/// Lists `work` with the jobs of the chat `owner` until it ends. Work that went on
/// in the background stays in the list as finished, like that of DSH's own shell.
pub(super) fn follow(
    jobs: &Arc<JobsService>,
    owner: &str,
    chat: Option<WeakChat>,
    work: Work,
) -> Result<(), String> {
    let output = output(work.session, work.id.clone());
    let (id, ended, background) = (work.id, work.ended, work.background);
    // As DSH's own workflows are listed.
    let kind = if work.workflow { "workflow" } else { "bash" };
    let mut job = JobSpec::new(kind, work.title, move |_| {
        let stop = move |_| {
            if let Some(chat) = chat.as_ref().and_then(WeakChat::upgrade) {
                chat.stop_task(&id);
            }
            Ok(())
        };
        let done = async move {
            let (status, detail) = match ended.await {
                Ok(done) if done.status == "completed" => (JobOutcomeStatus::Completed, None),
                Ok(done) if done.status == "failed" => {
                    (JobOutcomeStatus::Failed, Some(done.summary))
                }
                // It was stopped, or Claude Code ended.
                _ => (JobOutcomeStatus::Killed, None),
            };
            Ok(JobOutcome {
                status,
                detail,
                exit_code: None,
                result: None,
            })
        };
        Ok(JobHooks::new(stop, done))
    });
    let owner = SessionId::from(owner);
    job.owner = Some(owner.clone());
    job.tool_call = Some(JobToolCall {
        call_id: work.call.clone(),
        root_call_id: work.call,
    });
    job.output = vec![output];
    // Claude Code tells Claude itself.
    job.reported = true;
    let id = jobs.start(job).map_err(|error| error.message)?;
    let jobs = jobs.clone();
    tokio::spawn(async move {
        let jobs = jobs.registry();
        let ended = jobs.wait(&id, LONGEST_WAIT_MS, Some(&owner)).await;
        if ended.is_ok() && !*background.borrow() {
            // The chat closed if this fails, and its jobs with it.
            let _ = jobs.remove(&id, Some(&owner));
        }
    });
    Ok(())
}

fn output(session: String, task: String) -> JobOutputSource {
    let mut file = None;
    JobOutputSource::new(None, move |from| {
        if file.is_none() {
            file = find(&root(), &session, &task);
        }
        let read = file.as_deref().and_then(|file| read(file, from).ok());
        Ok(read.unwrap_or(JobSourceRead {
            text: String::new(),
            next_offset: from,
            lossy: false,
            spill_path: None,
        }))
    })
}

/// Where Claude Code keeps the output of its tasks.
fn root() -> PathBuf {
    let folder = std::env::var_os("TMPDIR").filter(|_| !cfg!(target_os = "macos"));
    // SAFETY: getuid has no preconditions.
    let user = unsafe { libc::getuid() };
    PathBuf::from(folder.unwrap_or_else(|| "/tmp".into())).join(format!("claude-{user}"))
}

/// The folder between is named after the project in a way of Claude Code's own.
fn find(root: &Path, session: &str, task: &str) -> Option<PathBuf> {
    let projects = std::fs::read_dir(root).ok()?;
    let file = Path::new(session).join(format!("tasks/{task}.output"));
    let mut files = projects.filter_map(|project| Some(project.ok()?.path().join(&file)));
    files.find(|file| file.is_file())
}

/// What `file` has since `from`, up to its last whole character.
fn read(file: &Path, from: u64) -> std::io::Result<JobSourceRead> {
    let mut open = std::fs::File::open(file)?;
    let end = open.metadata()?.len();
    let lossy = end > from + READ_BYTES;
    let start = if lossy { end - READ_BYTES } else { from };
    open.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    open.take(READ_BYTES).read_to_end(&mut bytes)?;
    let whole = match std::str::from_utf8(&bytes) {
        // The rest of a character is still to come.
        Err(error) if error.error_len().is_none() => error.valid_up_to(),
        _ => bytes.len(),
    };
    Ok(JobSourceRead {
        text: String::from_utf8_lossy(&bytes[..whole]).into_owned(),
        next_offset: start + whole as u64,
        lossy,
        spill_path: Some(file.to_string_lossy().into_owned()),
    })
}

#[cfg(test)]
mod tests {
    use dsh_subagent_subagent_claude_code::chat::wire::AgentDone;
    use tokio::sync::{oneshot, watch};

    use super::*;
    use crate::backend::tests::DesktopProfile;

    #[test]
    fn output_is_read_on_from_where_it_was_left() {
        let folder = tempfile::tempdir().unwrap();
        let tasks = folder.path().join("-a-project/s1/tasks");
        std::fs::create_dir_all(&tasks).unwrap();
        std::fs::write(tasks.join("t1.output"), "caf\u{e9}".as_bytes()).unwrap();
        let file = find(folder.path(), "s1", "t1").unwrap();
        assert!(find(folder.path(), "s2", "t1").is_none());

        // The last byte of the character is missing.
        std::fs::write(&file, &"caf\u{e9}".as_bytes()[..4]).unwrap();
        let first = read(&file, 0).unwrap();
        assert_eq!((first.text.as_str(), first.next_offset), ("caf", 3));
        std::fs::write(&file, "caf\u{e9}!").unwrap();
        let rest = read(&file, 3).unwrap();
        assert_eq!((rest.text.as_str(), rest.next_offset), ("\u{e9}!", 6));

        std::fs::write(&file, "x".repeat(READ_BYTES as usize + 10)).unwrap();
        let long = read(&file, 6).unwrap();
        assert!(long.lossy);
        assert_eq!(long.next_offset, READ_BYTES + 10);
    }

    /// A command, with what tells its end and what moves it to the background.
    fn command(background: bool) -> (Work, oneshot::Sender<AgentDone>, watch::Sender<bool>) {
        let (end, ended) = oneshot::channel();
        let (moves, background) = watch::channel(background);
        let work = Work {
            id: "t1".to_owned(),
            call: "toolu_1".to_owned(),
            parent: None,
            title: "cargo test".to_owned(),
            background,
            agent: None,
            workflow: false,
            session: "s1".to_owned(),
            ended,
        };
        (work, end, moves)
    }

    fn done() -> AgentDone {
        AgentDone {
            status: "completed".to_owned(),
            summary: String::new(),
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn background_work_is_a_job_whose_end_starts_no_turn() {
        let profile = DesktopProfile::open().await;
        let agent = profile.chat().await;
        let chat = agent.session().id().as_str().to_owned();
        let services = profile.backend.background_jobs.services.clone().unwrap();
        let jobs = services.get::<JobsService>("jobs").unwrap();
        let (work, end, _moves) = command(true);
        follow(&jobs, &chat, None, work).unwrap();
        assert!(profile.backend.has_running_jobs(&chat));
        let listed = || jobs.registry().list(Some(&SessionId::from(chat.as_str())));
        assert_eq!(
            (listed()[0].kind.as_str(), listed()[0].label.as_str()),
            ("bash", "cargo test")
        );

        end.send(done()).unwrap();
        while profile.backend.has_running_jobs(&chat) {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert!(agent.is_settled());
        assert!(!agent.inbox_state().has_pending());
        assert_eq!(listed().len(), 1, "it is listed as finished");
        profile.close().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_command_that_claude_waits_for_leaves_the_list_at_its_end() {
        let profile = DesktopProfile::open().await;
        let agent = profile.chat().await;
        let chat = agent.session().id().as_str().to_owned();
        let services = profile.backend.background_jobs.services.clone().unwrap();
        let jobs = services.get::<JobsService>("jobs").unwrap();
        let listed = || jobs.registry().list(Some(&SessionId::from(chat.as_str())));

        let (finishes, end, _waits) = command(false);
        let (breaks_off, lost, _waits_too) = command(false);
        let (goes_on, last_end, moves) = command(false);
        for work in [finishes, breaks_off, goes_on] {
            follow(&jobs, &chat, None, work).unwrap();
        }
        assert_eq!(listed().len(), 3);
        end.send(done()).unwrap();
        // Claude Code ended.
        drop(lost);
        while listed().len() > 1 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }

        moves.send_replace(true);
        last_end.send(done()).unwrap();
        while profile.backend.has_running_jobs(&chat) {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert_eq!(listed().len(), 1, "it went on in the background");
        assert!(agent.is_settled());
        profile.close().await;
    }
}
