//! The start of the packaged app: profile, log and runtime paths, as the
//! bundle's launch script (`release-launch.sh`) sets them.
//!
//! The script has to run this program a second time, and macOS checks and maps
//! a program of this size again on each exec. Setting the same values here
//! leaves the script for the one start that copies an old profile.

use std::{
    ffi::OsString,
    net::{Ipv4Addr, SocketAddr, TcpStream},
    os::{fd::AsRawFd, unix::ffi::OsStrExt},
    path::{Path, PathBuf},
    time::Duration,
};

const NAME: &str = "DeepSeek Harness GPUI";
/// Makes large freed blocks go back to macOS. `malloc` reads it before `main`,
/// so the bundle's Info.plist sets it.
const LARGE_CACHE: &str = "MallocLargeCache";
/// Where a `dsh-web` that serves the same store listens.
const ATTACH_PORT: u16 = 3080;

pub enum Start {
    /// This process carries on.
    Ready,
    /// The environment is set, but `malloc` started without its setting.
    Again,
    /// The profile of a release up to v0.1.3 is still to be copied.
    Script,
    /// The reason is in the log.
    Refused,
}

struct Paths {
    /// Folder that holds `profile` and `profile-web`.
    support: PathBuf,
    logs: PathBuf,
    /// The folder of the app, where older releases kept their data.
    legacy: PathBuf,
}

impl Paths {
    fn new(programs: &Path, home: Option<&Path>) -> Self {
        let legacy = programs
            .ancestors()
            .nth(3)
            .unwrap_or(programs)
            .to_path_buf();
        match home.filter(|home| !home.as_os_str().is_empty()) {
            Some(home) => Self {
                support: home.join("Library/Application Support").join(NAME),
                logs: home.join("Library/Logs").join(NAME),
                legacy,
            },
            None => Self {
                support: legacy.clone(),
                logs: legacy.join("profile"),
                legacy,
            },
        }
    }

    fn copies_old_profile(&self) -> bool {
        self.support != self.legacy
            && !self.support.exists()
            && self.legacy.join("profile/home").is_dir()
    }

    fn environment(&self, programs: &Path) -> Vec<(&'static str, OsString)> {
        let resources = programs.join("../Resources");
        let profile = self.support.join("profile");
        let mut values: Vec<(&'static str, OsString)> = vec![
            ("DSH_DESKTOP_HOST", resources.join("dsh").into()),
            (
                "DSH_NODE_EXECUTABLE",
                resources.join("runtime/bin/node").into(),
            ),
            ("DSH_HOME", profile.join("home").into()),
            ("DSH_DESKTOP_INSTANCE_DIR", profile.join("instance").into()),
            (
                "DSH_DESKTOP_USER_DATA_DIR",
                profile.join("user-data").into(),
            ),
            (
                "DSH_WEB_STATE_DIR",
                self.support.join("profile-web/web-backend").into(),
            ),
        ];
        // The plugin version gate compares bundles with the version of the
        // shipped packages, not with the one compiled into the host.
        let package = resources.join("node_modules/@deepseek-ai/dsh/package.json");
        if let Some(version) = std::fs::read_to_string(package)
            .ok()
            .as_deref()
            .and_then(package_version)
        {
            values.push(("DSH_RUNTIME_VERSION", version.into()));
        }
        values.push(("DSH_RUNTIME_DIR", resources.into()));
        values
    }
}

/// The package's own version: the first `version` on the top level of a
/// `package.json` with two spaces of indentation.
fn package_version(json: &str) -> Option<&str> {
    json.lines()
        .find_map(|line| line.strip_prefix("  \"version\": \"")?.strip_suffix("\","))
        .filter(|version| !version.is_empty())
}

/// Prepares this process for the bundle whose programs lie in `programs`.
///
/// # Safety
/// Changes the environment, so no other thread may run yet.
pub unsafe fn start(programs: &Path) -> Start {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let paths = Paths::new(programs, home.as_deref());
    if paths.copies_old_profile() {
        return Start::Script;
    }
    write_to_log(&paths.logs);
    let profile = paths.support.join("profile");
    if let Err(error) = std::fs::create_dir_all(&profile) {
        eprintln!("dsh launch: {}: {error}", profile.display());
    }
    let set = |name: &str, value: OsString| unsafe { std::env::set_var(name, value) };
    for (name, value) in paths.environment(programs) {
        set(name, value);
    }
    if serves(ATTACH_PORT) {
        let Ok(cookie) = std::fs::read(profile.join("attach-3080")) else {
            eprintln!(
                "dsh-web serves this store on :3080 but profile/attach-3080 is missing; not starting a second Host"
            );
            return Start::Refused;
        };
        set(
            "DSH_NATIVE_ATTACH_URL",
            format!("http://127.0.0.1:{ATTACH_PORT}").into(),
        );
        set(
            "DSH_NATIVE_ATTACH_COOKIE_FILE",
            std::ffi::OsStr::from_bytes(cookie.trim_ascii_end()).into(),
        );
    }
    // Two hosts must not share a store: an older version's gets ten seconds to
    // finish.
    for _ in 0..20 {
        if !older_host_runs() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if std::env::var_os(LARGE_CACHE).is_some_and(|value| !value.is_empty()) {
        return Start::Ready;
    }
    set(LARGE_CACHE, "0".into());
    Start::Again
}

/// Sends this process's output to the end of the app's log.
fn write_to_log(folder: &Path) {
    let folder = match std::fs::create_dir_all(folder) {
        Ok(()) => folder.to_path_buf(),
        Err(_) => std::env::temp_dir(),
    };
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join("dsh-native.log"));
    if let Ok(log) = log {
        for output in [libc::STDOUT_FILENO, libc::STDERR_FILENO] {
            // SAFETY: both descriptors are open; the copy outlives `log`.
            unsafe { libc::dup2(log.as_raw_fd(), output) };
        }
    }
}

fn serves(port: u16) -> bool {
    TcpStream::connect_timeout(
        &SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        Duration::from_millis(300),
    )
    .is_ok()
}

/// Whether a `DSH.app` runs its host as a process of its own.
fn older_host_runs() -> bool {
    process_ids().into_iter().any(|process| {
        program_path(process).is_some_and(|path| is_bundled_host(&path))
            && runs_desktop_host(&arguments(process))
    })
}

fn is_bundled_host(program: &[u8]) -> bool {
    program.ends_with(b"DSH.app/Contents/Resources/dsh")
}

fn process_ids() -> Vec<libc::pid_t> {
    // SAFETY: with no buffer the call returns the number of processes.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    // Room for processes that start between the two calls.
    let mut ids = vec![0; usize::try_from(count).unwrap_or(0) + 64];
    let bytes = i32::try_from(size_of_val(ids.as_slice())).unwrap_or(i32::MAX);
    // SAFETY: `ids` has room for `bytes`.
    let count = unsafe { libc::proc_listallpids(ids.as_mut_ptr().cast(), bytes) };
    ids.truncate(usize::try_from(count).unwrap_or(0));
    ids
}

fn program_path(process: libc::pid_t) -> Option<Vec<u8>> {
    let mut path = vec![0; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: `path` has room for its length.
    let length =
        unsafe { libc::proc_pidpath(process, path.as_mut_ptr().cast(), path.len() as u32) };
    path.truncate(usize::try_from(length).ok().filter(|length| *length > 0)?);
    Some(path)
}

/// The kernel's copy of a process's arguments: a count, the program's path,
/// zero bytes, then each argument with a zero byte at its end.
fn arguments(process: libc::pid_t) -> Vec<u8> {
    let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, process];
    let mut size = 0;
    // SAFETY: with no buffer the call returns the size it needs.
    let sized = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            3,
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if sized != 0 {
        return Vec::new();
    }
    let mut buffer = vec![0; size];
    // SAFETY: `buffer` has room for `size`.
    let read = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            3,
            buffer.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    buffer.truncate(if read == 0 { size } else { 0 });
    buffer
}

fn runs_desktop_host(arguments: &[u8]) -> bool {
    let after_count = arguments
        .get(size_of::<libc::c_int>()..)
        .unwrap_or_default();
    let mut words = after_count
        .split(|byte| *byte == 0)
        .filter(|word| !word.is_empty());
    // The program's path, then the arguments: its own name and the command.
    words.nth(2) == Some(b"desktop-host")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle(root: &Path) -> PathBuf {
        let programs = root.join("DSH.app/Contents/MacOS");
        let package = root.join("DSH.app/Contents/Resources/node_modules/@deepseek-ai/dsh");
        std::fs::create_dir_all(&programs).unwrap();
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(
            package.join("package.json"),
            "{\n  \"name\": \"x\",\n  \"version\": \"0.3.0-rc.4\",\n  \"a\": {\n    \"version\": \"9\",\n  }\n}\n",
        )
        .unwrap();
        programs
    }

    /// Runs the shipped script with a program that prints its environment.
    fn script_environment(programs: &Path, home: &Path) -> Vec<(String, String)> {
        use std::os::unix::fs::PermissionsExt;
        let script = programs.join("launch");
        std::fs::copy(
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../dsh-gpui-web/tools/release-launch.sh"
            ),
            &script,
        )
        .unwrap();
        let program = programs.join("dsh-native");
        std::fs::write(&program, "#!/bin/sh\nenv | grep ^DSH_\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let run = std::process::Command::new("/bin/sh")
            .arg(&script)
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("HOME", home)
            .status()
            .unwrap();
        assert!(run.success());
        let log =
            std::fs::read_to_string(home.join("Library/Logs").join(NAME).join("dsh-native.log"))
                .unwrap();
        let mut values: Vec<_> = log
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(name, value)| (name.into(), value.into()))
            .collect();
        values.sort();
        values
    }

    #[test]
    fn the_environment_is_the_one_the_launch_script_sets() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let (programs, home) = (bundle(&root), root.join("home"));
        let mut own: Vec<(String, String)> = Paths::new(&programs, Some(&home))
            .environment(&programs)
            .into_iter()
            .map(|(name, value)| (name.into(), value.into_string().unwrap()))
            .collect();
        own.sort();
        assert_eq!(own, script_environment(&programs, &home));
    }

    #[test]
    fn only_an_old_profile_beside_the_app_needs_the_script() {
        let root = tempfile::tempdir().unwrap();
        let (programs, home) = (bundle(root.path()), root.path().join("home"));
        assert!(!Paths::new(&programs, Some(&home)).copies_old_profile());
        std::fs::create_dir_all(root.path().join("profile/home")).unwrap();
        assert!(Paths::new(&programs, Some(&home)).copies_old_profile());
        assert!(!Paths::new(&programs, None).copies_old_profile());
        std::fs::create_dir_all(home.join("Library/Application Support").join(NAME)).unwrap();
        assert!(!Paths::new(&programs, Some(&home)).copies_old_profile());
    }

    #[test]
    fn a_host_process_is_known_by_its_program_and_its_command() {
        let line = |words: &[&str]| {
            let mut bytes = i32::to_ne_bytes(words.len() as i32 - 1).to_vec();
            for word in words {
                bytes.extend_from_slice(word.as_bytes());
                bytes.extend_from_slice(&[0, 0]);
            }
            bytes
        };
        assert!(runs_desktop_host(&line(&[
            "/a/dsh",
            "/a/dsh",
            "desktop-host",
            "/runtime"
        ])));
        assert!(!runs_desktop_host(&line(&[
            "/a/dsh",
            "/a/dsh",
            "web",
            "desktop-host"
        ])));
        assert!(!runs_desktop_host(&[]));
        assert!(is_bundled_host(
            b"/Applications/DSH.app/Contents/Resources/dsh"
        ));
        assert!(!is_bundled_host(
            b"/Applications/Other.app/Contents/Resources/dsh"
        ));
        let own = std::process::id() as libc::pid_t;
        assert!(process_ids().contains(&own));
        assert_eq!(
            program_path(own).unwrap(),
            std::env::current_exe()
                .unwrap()
                .canonicalize()
                .unwrap()
                .as_os_str()
                .as_bytes()
        );
        assert!(!arguments(own).is_empty());
    }
}
