//! Windows desktop IPC and process ownership.

use std::{
    ffi::{OsStr, c_void},
    io,
    mem::{size_of, zeroed},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{null, null_mut},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::windows::named_pipe::{ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions},
    process::{Child, Command},
    sync::mpsc,
};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, ERROR_PIPE_BUSY, GetLastError, HANDLE, LocalFree, SetLastError},
    Security::{
        Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW},
        GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject, TerminateJobObject,
        },
        Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId},
        Threading::{CREATE_NO_WINDOW, CreateMutexW, GetCurrentProcess, OpenProcessToken},
    },
    UI::WindowsAndMessaging::AllowSetForegroundWindow,
};

const CONTROL_PIPE: &str = "DSH_DESKTOP_CONTROL_PIPE";
const CONTROL_PARENT: &str = "DSH_DESKTOP_CONTROL_PARENT";

fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain([0]).collect()
}

fn success(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

struct LocalAllocation(*mut c_void);

impl Drop for LocalAllocation {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

fn current_sid() -> io::Result<String> {
    unsafe {
        let mut token = null_mut();
        success(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token))?;
        let token = OwnedHandle::from_raw_handle(token);
        let mut bytes = 0;
        GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut bytes);
        if bytes == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut storage = vec![0usize; (bytes as usize).div_ceil(size_of::<usize>())];
        success(GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            storage.as_mut_ptr().cast(),
            bytes,
            &mut bytes,
        ))?;
        let user = &*storage.as_ptr().cast::<TOKEN_USER>();
        let mut sid = null_mut();
        success(ConvertSidToStringSidW(user.User.Sid, &mut sid))?;
        let _allocation = LocalAllocation(sid.cast());
        let length = (0..).take_while(|&index| *sid.add(index) != 0).count();
        Ok(String::from_utf16_lossy(std::slice::from_raw_parts(sid, length)))
    }
}

fn with_user_security<T>(
    sid: &str,
    create: impl FnOnce(&mut SECURITY_ATTRIBUTES) -> io::Result<T>,
) -> io::Result<T> {
    let sddl = wide(format!("D:P(A;;GA;;;{sid})"));
    let mut descriptor = null_mut();
    unsafe {
        success(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            null_mut(),
        ))?;
    }
    let _allocation = LocalAllocation(descriptor);
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    create(&mut attributes)
}

pub(crate) fn shell_control(command: &mut Command) -> io::Result<NamedPipeServer> {
    let pipe = format!(r"\\.\pipe\dsh-host-{}", uuid::Uuid::new_v4());
    let sid = current_sid()?;
    let server = listen(&pipe, &sid, true)?;
    command
        .creation_flags(CREATE_NO_WINDOW)
        .env(CONTROL_PIPE, pipe)
        .env(CONTROL_PARENT, std::process::id().to_string());
    Ok(server)
}

fn listen(pipe: &str, sid: &str, first: bool) -> io::Result<NamedPipeServer> {
    with_user_security(sid, |attributes| unsafe {
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(pipe, std::ptr::from_mut(attributes).cast())
    })
}

fn verify_peer(
    query: unsafe extern "system" fn(HANDLE, *mut u32) -> i32,
    pipe: HANDLE,
    expected: u32,
) -> io::Result<()> {
    let mut actual = 0;
    success(unsafe { query(pipe, &mut actual) })?;
    if actual != expected {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "unexpected desktop pipe peer"));
    }
    Ok(())
}

pub(crate) async fn accept_host(server: &NamedPipeServer, expected: u32) -> io::Result<()> {
    loop {
        server.connect().await?;
        match verify_peer(GetNamedPipeClientProcessId, server.as_raw_handle(), expected) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => server.disconnect()?,
            Err(error) => return Err(error),
        }
    }
}

/// Open only the pipe recorded by the shell and validate its process before
/// exchanging the desktop control protocol.
pub fn host_control() -> io::Result<NamedPipeClient> {
    let missing = || io::Error::new(io::ErrorKind::InvalidInput, "desktop Host has no launcher");
    let pipe = std::env::var_os(CONTROL_PIPE).ok_or_else(missing)?;
    let parent = std::env::var(CONTROL_PARENT)
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|pid| *pid != 0)
        .ok_or_else(missing)?;
    let stream = ClientOptions::new().open(pipe)?;
    verify_peer(GetNamedPipeServerProcessId, stream.as_raw_handle(), parent)?;
    Ok(stream)
}

pub(crate) struct HostJob(OwnedHandle);

impl HostJob {
    pub(crate) fn new() -> io::Result<Self> {
        unsafe {
            let job = CreateJobObjectW(null(), null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(job);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            success(SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ))?;
            Ok(Self(job))
        }
    }

    pub(crate) fn assign(&self, child: &Child) -> io::Result<()> {
        let child = child
            .raw_handle()
            .ok_or_else(|| io::Error::other("desktop Host exited before joining its job"))?;
        success(unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child) })
    }

    pub(crate) fn terminate(&self) -> io::Result<()> {
        success(unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) })
    }
}

pub struct ProfileOwner {
    _mutex: OwnedHandle,
    listener: tokio::task::JoinHandle<()>,
}

impl Drop for ProfileOwner {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

/// Claim this profile or notify its owner to reopen the existing window.
pub async fn claim_profile(
    profile: &Path,
) -> io::Result<Option<(ProfileOwner, mpsc::Receiver<()>)>> {
    use std::hash::{DefaultHasher, Hash, Hasher};

    let sid = current_sid()?;
    let mut hash = DefaultHasher::new();
    profile.canonicalize()?.to_string_lossy().to_lowercase().hash(&mut hash);
    let key = format!("DSH-{sid}-{:016x}", hash.finish());
    let name = wide(format!(r"Local\{key}"));
    let pipe = format!(r"\\.\pipe\{key}-activate");
    let (mutex, existing) = with_user_security(&sid, |attributes| unsafe {
        SetLastError(0);
        let mutex = CreateMutexW(attributes, 0, name.as_ptr());
        let status = GetLastError();
        if mutex.is_null() {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        Ok((OwnedHandle::from_raw_handle(mutex), status == ERROR_ALREADY_EXISTS))
    })?;
    if existing {
        // Release our observation handle so that a concurrent shutdown can
        // surrender ownership while we wait for an activation listener.
        drop(mutex);
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                match ClientOptions::new().open(&pipe) {
                    Ok(mut client) => {
                        let mut owner_pid = 0;
                        success(unsafe {
                            GetNamedPipeServerProcessId(client.as_raw_handle(), &mut owner_pid)
                        })?;
                        unsafe { AllowSetForegroundWindow(owner_pid) };
                        return client.write_u8(1).await;
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound
                        || error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) =>
                    {
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                    Err(error) => return Err(error),
                }
            }
        })
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "could not activate existing DSH window"))??;
        return Ok(None);
    }

    let mut server = listen(&pipe, &sid, true)?;
    let (activate, activations) = mpsc::channel(1);
    let listener = tokio::spawn(async move {
        loop {
            if server.connect().await.is_err() {
                break;
            }
            // Start the next listener while this instance still reserves
            // the pipe name, before waiting for the focus byte.
            match listen(&pipe, &sid, false) {
                Ok(next) => {
                    let mut client = std::mem::replace(&mut server, next);
                    if matches!(tokio::time::timeout(Duration::from_millis(250), client.read_u8()).await, Ok(Ok(1))) {
                        let _ = activate.try_send(());
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, "desktop activation listener stopped");
                    break;
                }
            }
            if activate.is_closed() {
                break;
            }
        }
    });
    Ok(Some((ProfileOwner { _mutex: mutex, listener }, activations)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn duplicate_claim_notifies_existing_profile_owner() {
        let profile = std::env::temp_dir().join(format!("dsh-profile-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&profile).unwrap();
        let (owner, mut activations) = claim_profile(&profile).await.unwrap().unwrap();
        assert!(claim_profile(&profile).await.unwrap().is_none());
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), activations.recv()).await.unwrap(),
            Some(())
        );
        drop(owner);
        std::fs::remove_dir(profile).unwrap();
    }

    #[tokio::test]
    async fn closing_job_terminates_child_and_releases_descendant_output() {
        use std::process::Stdio;

        let shell = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let mut command = Command::new(shell);
        command
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "[void][Console]::ReadLine(); & (Join-Path $env:SystemRoot 'System32/ping.exe') -n 60 127.0.0.1",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true);
        let job = HostJob::new().unwrap();
        let mut child = command.spawn().unwrap();
        job.assign(&child).unwrap();
        child.stdin.take().unwrap().write_all(b"go\r\n").await.unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let mut byte = [0];
        tokio::time::timeout(Duration::from_secs(5), stdout.read_exact(&mut byte))
            .await.unwrap().unwrap();
        drop(job);
        tokio::time::timeout(Duration::from_secs(5), async {
            child.wait().await.unwrap();
            stdout.read_to_end(&mut Vec::new()).await.unwrap();
        }).await.unwrap();
    }
}
