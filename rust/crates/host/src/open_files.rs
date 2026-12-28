//! How many files this process may hold open.
//!
//! macOS starts an application with a limit of 256. An open chat holds its
//! lock file, and a connection of the window to the Host in the same process
//! holds two sockets, so a chat with many subagents reaches that limit. Saving,
//! listing and sending then fail.

/// Enough for thousands of open chats. A hard limit can be far higher.
#[cfg(unix)]
const WANTED: libc::rlim_t = 65_536;
/// What macOS accepts on every version (`OPEN_MAX`).
#[cfg(unix)]
const ALWAYS_ACCEPTED: libc::rlim_t = 10_240;

/// Raise the soft limit on open files and return the limit now in force.
///
/// Call it before the Host opens chats. Processes started later inherit the
/// limit. A limit that is already high enough stays as it is.
#[cfg(unix)]
pub fn raise_open_file_limit() -> std::io::Result<u64> {
    let mut limit = read()?;
    for soft in candidates(limit.rlim_cur, limit.rlim_max, most_per_process()) {
        let raised = libc::rlimit {
            rlim_cur: soft,
            rlim_max: limit.rlim_max,
        };
        // SAFETY: `raised` is a valid `rlimit` for the whole call.
        if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raised) } == 0 {
            break;
        }
    }
    limit = read()?;
    Ok(limit.rlim_cur)
}

/// Other systems have no such limit on file handles.
#[cfg(not(unix))]
pub fn raise_open_file_limit() -> std::io::Result<u64> {
    Ok(u64::MAX)
}

#[cfg(unix)]
fn read() -> std::io::Result<libc::rlimit> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `limit` is a valid place for the answer.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(limit)
}

/// The limits to try, highest first; none when `soft` needs no change.
#[cfg(unix)]
fn candidates(
    soft: libc::rlim_t,
    hard: libc::rlim_t,
    per_process: Option<libc::rlim_t>,
) -> Vec<libc::rlim_t> {
    let most = WANTED.min(hard).min(per_process.unwrap_or(WANTED));
    let mut limits = vec![most, most.min(ALWAYS_ACCEPTED)];
    limits.dedup();
    limits.retain(|limit| *limit > soft);
    limits
}

/// The kernel's own ceiling for one process, which `setrlimit` may refuse to exceed.
#[cfg(target_os = "macos")]
fn most_per_process() -> Option<libc::rlim_t> {
    let mut most: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>();
    // SAFETY: the name ends in NUL, and `most` and `size` describe a place of `size` bytes.
    let answered = unsafe {
        libc::sysctlbyname(
            c"kern.maxfilesperproc".as_ptr(),
            (&raw mut most).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (answered == 0)
        .then_some(most)
        .and_then(|most| libc::rlim_t::try_from(most).ok())
        .filter(|most| *most > 0)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn most_per_process() -> Option<libc::rlim_t> {
    None
}

#[cfg(all(test, unix))]
mod tests {
    use super::candidates;

    #[test]
    fn an_application_gets_the_most_a_process_may_have() {
        assert_eq!(
            candidates(256, libc::RLIM_INFINITY, Some(61_440)),
            [61_440, 10_240]
        );
        assert_eq!(candidates(256, libc::RLIM_INFINITY, None), [65_536, 10_240]);
    }

    #[test]
    fn the_hard_limit_is_kept() {
        assert_eq!(candidates(256, 4_096, Some(61_440)), [4_096]);
        assert_eq!(
            candidates(4_096, 4_096, Some(61_440)),
            [] as [libc::rlim_t; 0]
        );
    }

    #[test]
    fn a_limit_is_never_lowered() {
        assert_eq!(
            candidates(1_048_576, libc::RLIM_INFINITY, Some(61_440)),
            [] as [libc::rlim_t; 0]
        );
        assert_eq!(
            candidates(20_000, libc::RLIM_INFINITY, Some(61_440)),
            [61_440]
        );
    }
}
