//! Process-lifetime desktop ownership and activation routing.
//!
//! Oracles: `apps/desktop/src/single-instance.ts` (Electron
//! `requestSingleInstanceLock` plus `second-instance`) and the `open-url` and
//! `activate` handlers in `apps/desktop/src/main.ts`. A later launch never
//! carries workspace state; the owner only focuses its existing window.

use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// URL scheme the desktop shell registers.
pub const DEEP_LINK_SCHEME: &str = "dsh";

/// Activation requested by the platform or by a later launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Activation {
    /// Focus (or recreate) the primary window.
    Focus,
}

/// Map a platform URL to an activation. Unknown `dsh:` URLs are accepted by
/// the platform registration but intentionally ignored.
pub fn deep_link(url: &str) -> Option<Activation> {
    matches!(url, "dsh://open" | "dsh://open/").then_some(Activation::Focus)
}

/// Wire message a later launch sends to the owner. URLs are forwarded only
/// after validation so the owner never parses untrusted argv.
fn encode(activation: &Activation) -> &'static [u8] {
    match activation {
        Activation::Focus => b"focus\n",
    }
}

fn decode(line: &str) -> Option<Activation> {
    (line == "focus").then_some(Activation::Focus)
}

const ACCEPTED: u8 = b'a';
const QUITTING: u8 = b'q';
const FORWARD_TIMEOUT: Duration = Duration::from_secs(2);
// An owner that explicitly declines needs time to finish Host teardown.
const REOPEN_TIMEOUT: Duration = Duration::from_secs(25);

/// Outcome of claiming desktop ownership.
pub enum Claim {
    /// This process owns the desktop profile; accept later launches with it.
    Primary(Owner),
    /// Another process owns it and was asked to focus.
    Forwarded,
}

/// Held for the lifetime of the owning process.
pub struct Owner {
    _lock: File,
    #[cfg(unix)]
    listener: std::os::unix::net::UnixListener,
    socket: PathBuf,
}

impl Owner {
    /// Serve later launches until exit. Return false from `on_activation` once
    /// quitting begins; the request is declined without releasing the lock.
    #[cfg(unix)]
    pub fn accept(self, mut on_activation: impl FnMut(Activation) -> bool + Send + 'static) {
        use std::io::Read as _;

        std::thread::Builder::new()
            .name("dsh-single-instance".into())
            .spawn(move || {
                for stream in self.listener.incoming() {
                    let Ok(mut stream) = stream else { continue };
                    let _ = stream.set_read_timeout(Some(FORWARD_TIMEOUT));
                    let _ = stream.set_write_timeout(Some(FORWARD_TIMEOUT));
                    let mut line = String::new();
                    let read = BufReader::new((&mut stream).take(64)).read_line(&mut line);
                    if read.is_ok()
                        && let Some(activation) = decode(line.trim_end())
                    {
                        let reply = if on_activation(activation) { ACCEPTED } else { QUITTING };
                        let _ = stream.write_all(&[reply]);
                    }
                }
                let _keep = &self;
            })
            .expect("spawn single-instance listener");
    }

    pub fn socket(&self) -> &Path {
        &self.socket
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
    }
}

/// Claim ownership under `directory` (created with owner-only permissions),
/// or forward `activation` to the current owner and wait for confirmation.
///
/// An advisory lock decides ownership atomically; the socket only carries
/// activation, so a stale socket from a crashed owner is replaced safely.
///
/// Fails with `TimedOut` when the profile has an owner that does not answer:
/// the caller must not open the profile then. A quitting owner gets a longer
/// deadline to release the lock; forwarding resumes if another owner takes it.
#[cfg(unix)]
pub fn claim(directory: &Path, activation: &Activation) -> io::Result<Claim> {
    let started = Instant::now();
    let mut deadline = started + FORWARD_TIMEOUT;
    loop {
        let time_left = deadline.saturating_duration_since(Instant::now());
        match try_claim(directory, activation, time_left)? {
            ClaimAttempt::Settled(claim) => return Ok(claim),
            ClaimAttempt::Pending => {}
            ClaimAttempt::Quitting => deadline = started + REOPEN_TIMEOUT,
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "another start owns this profile but does not answer",
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(unix)]
enum ClaimAttempt {
    Settled(Claim),
    Pending,
    Quitting,
}

#[cfg(unix)]
fn try_claim(directory: &Path, activation: &Activation, time_left: Duration) -> io::Result<ClaimAttempt> {
    use std::io::Read as _;
    use std::os::{fd::AsRawFd, unix::fs::DirBuilderExt, unix::net::UnixListener};
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(directory.join("instance.lock"))?;
    let socket = socket_path(directory);
    // SAFETY: flock on a descriptor we own.
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::WouldBlock {
            return Err(error);
        }
        let mut stream = match std::os::unix::net::UnixStream::connect(&socket) {
            Ok(stream) => stream,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) =>
            {
                return Ok(ClaimAttempt::Pending);
            }
            Err(error) => return Err(error),
        };
        let timeout = time_left.max(Duration::from_millis(1)).min(FORWARD_TIMEOUT);
        stream.set_write_timeout(Some(timeout))?;
        stream.set_read_timeout(Some(timeout))?;
        let mut reply = [0];
        let answer = stream.write_all(encode(activation)).and_then(|()| stream.read_exact(&mut reply));
        return match answer {
            Ok(()) if reply[0] == ACCEPTED => Ok(ClaimAttempt::Settled(Claim::Forwarded)),
            Ok(()) if reply[0] == QUITTING => Ok(ClaimAttempt::Quitting),
            Ok(()) => Ok(ClaimAttempt::Pending),
            Err(error) if matches!(error.kind(), io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset
                | io::ErrorKind::UnexpectedEof | io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) =>
            {
                Ok(ClaimAttempt::Pending)
            }
            Err(error) => Err(error),
        };
    }
    match fs::remove_file(&socket) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let listener = UnixListener::bind(&socket)?;
    fs::set_permissions(&socket, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    Ok(ClaimAttempt::Settled(Claim::Primary(Owner {
        _lock: lock,
        listener,
        socket,
    })))
}

/// `sockaddr_un` paths are limited to about 104 bytes; long profile
/// directories use a per-user, per-directory name under `/tmp` instead.
#[cfg(unix)]
fn socket_path(directory: &Path) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    const MAX_SOCKET_PATH: usize = 100;
    let preferred = directory.join("instance.sock");
    if preferred.as_os_str().len() < MAX_SOCKET_PATH {
        return preferred;
    }
    let hash = directory
        .as_os_str()
        .as_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
    // SAFETY: getuid has no preconditions.
    let uid = unsafe { libc::getuid() };
    PathBuf::from(format!("/tmp/dsh-{uid}-{hash:016x}.sock"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn only_open_deep_links_focus() {
        assert_eq!(deep_link("dsh://open"), Some(Activation::Focus));
        assert_eq!(deep_link("dsh://open/"), Some(Activation::Focus));
        for url in [
            "dsh://open/session/1",
            "dsh://settings",
            "https://open",
            "dsh:open",
        ] {
            assert_eq!(deep_link(url), None, "{url}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn later_launches_forward_focus_to_the_owner() {
        let directory = std::env::temp_dir().join(format!("dsh-instance-{}", uuid::Uuid::new_v4()));
        let Claim::Primary(owner) = claim(&directory, &Activation::Focus).unwrap() else {
            panic!("first claim must own the profile");
        };
        let (sender, received) = mpsc::channel();
        owner.accept(move |activation| sender.send(activation).is_ok());
        assert!(matches!(
            claim(&directory, &Activation::Focus).unwrap(),
            Claim::Forwarded
        ));
        assert_eq!(
            received.recv_timeout(Duration::from_secs(5)).unwrap(),
            Activation::Focus
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[cfg(unix)]
    #[test]
    fn reopening_owns_the_profile_after_the_quitting_owner_exits() {
        let directory = std::env::temp_dir().join(format!("dsh-instance-{}", uuid::Uuid::new_v4()));
        let Claim::Primary(owner) = claim(&directory, &Activation::Focus).unwrap() else {
            panic!("first claim must own the profile");
        };
        let second = std::thread::scope(|scope| {
            let second = scope.spawn(|| claim(&directory, &Activation::Focus));
            let (mut stream, _) = owner.listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut request = String::new();
            BufReader::new(&mut stream).read_line(&mut request).unwrap();
            assert_eq!(request, "focus\n");
            let _ = stream.write_all(b"q");
            drop(owner);
            second.join().unwrap().unwrap()
        });
        let owns_profile = matches!(&second, Claim::Primary(_));
        drop(second);
        let _ = fs::remove_dir_all(directory);
        assert!(owns_profile, "quitting did not accept the activation");
    }

    /// The first start has the lock, but its socket comes a moment later.
    #[cfg(unix)]
    #[test]
    fn a_second_launch_waits_for_an_owner_that_still_starts() {
        use std::os::{fd::AsRawFd, unix::net::UnixListener};
        let directory = std::env::temp_dir().join(format!("dsh-instance-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let lock = File::create(directory.join("instance.lock")).unwrap();
        // SAFETY: flock on a descriptor we own.
        assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }, 0);
        let second = {
            let directory = directory.clone();
            std::thread::spawn(move || claim(&directory, &Activation::Focus))
        };
        std::thread::sleep(Duration::from_millis(200));
        assert!(!second.is_finished());
        let listener = UnixListener::bind(socket_path(&directory)).unwrap();
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut request = String::new();
        BufReader::new(&mut stream).read_line(&mut request).unwrap();
        assert_eq!(request, "focus\n");
        stream.write_all(&[ACCEPTED]).unwrap();
        assert!(matches!(second.join().unwrap().unwrap(), Claim::Forwarded));
        drop(listener);
        // An owner that never answers still owns the profile.
        let refused = claim(&directory, &Activation::Focus).err().unwrap();
        assert_eq!(refused.kind(), io::ErrorKind::TimedOut);
        let _ = fs::remove_dir_all(directory);
    }
}
