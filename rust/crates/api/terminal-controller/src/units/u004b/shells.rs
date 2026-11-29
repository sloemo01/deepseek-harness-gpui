//! Shell selection and executable verification against the target execution provider.

use super::signal::CancelToken;
use super::types::{SubprocessPlatform, SubprocessTerminalEnvironment, TerminalShell};
use std::collections::HashSet;
use std::error::Error;
use std::fmt::{Display, Formatter};

/// Execution-provider shell lookup surface required by terminal-controller.
#[dsh_prelude::async_trait]
pub trait TerminalShellRuntime: Send + Sync {
    async fn terminal_environment(
        &self,
        cancellation: &CancelToken,
    ) -> Result<SubprocessTerminalEnvironment, ShellResolutionError>;

    /// Resolve one executable path or PATH name. `None` means executable not found; other errors are transport failures.
    async fn resolve_executable(
        &self,
        executable: &str,
        cancellation: &CancelToken,
    ) -> Result<Option<String>, ShellResolutionError>;
}

/// Shell resolution failure, preserving the executable-not-found branch used by discovery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellResolutionError {
    Cancelled(String),
    Transport(String),
}

impl Display for ShellResolutionError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled(message) | Self::Transport(message) => formatter.write_str(message),
        }
    }
}

impl Error for ShellResolutionError {}

#[cfg(unix)]
fn account_login_shell() -> Option<String> {
    let passwd = unsafe { libc::getpwuid(libc::geteuid()) };
    if passwd.is_null() {
        return None;
    }
    let shell = unsafe { (*passwd).pw_shell };
    if shell.is_null() {
        return None;
    }
    let shell = unsafe { std::ffi::CStr::from_ptr(shell) }
        .to_string_lossy()
        .into_owned();
    (!shell.is_empty()).then_some(shell)
}

#[cfg(not(unix))]
fn account_login_shell() -> Option<String> {
    None
}

/// Resolve the configured shell or the execution environment's default shell.
pub async fn resolve_shell(
    runtime: &dyn TerminalShellRuntime,
    configured: Option<&TerminalShell>,
    cancellation: &CancelToken,
) -> Result<TerminalShell, ShellResolutionError> {
    cancellation
        .throw_if_aborted()
        .map_err(|error| ShellResolutionError::Cancelled(error.0))?;
    let shell = match configured {
        Some(shell) => shell.clone(),
        None => {
            let environment = runtime.terminal_environment(cancellation).await?;
            let login_shell = if environment.default_shell.is_none()
                && environment.platform == SubprocessPlatform::Posix
            {
                account_login_shell()
            } else {
                None
            };
            let fallback = match environment.platform {
                SubprocessPlatform::Windows => "cmd.exe",
                SubprocessPlatform::Posix => "/bin/sh",
            };
            shell_profile(
                environment
                    .default_shell
                    .as_deref()
                    .or(login_shell.as_deref())
                    .unwrap_or(fallback),
            )
        }
    };
    let resolved = runtime
        .resolve_executable(&shell.path, cancellation)
        .await?;
    let Some(path) = resolved else {
        return Err(ShellResolutionError::Transport(format!(
            "Executable not found: {}",
            shell.path
        )));
    };
    Ok(TerminalShell { path, ..shell })
}

/// The TypeScript subprocess provider uses a distinct error class. Rust providers report `Ok(None)` for the same
/// fact; this helper preserves the discovery behavior in one place.
fn is_not_found(result: &Result<TerminalShell, ShellResolutionError>) -> bool {
    matches!(result, Err(ShellResolutionError::Transport(message)) if message.starts_with("Executable not found:"))
}

/// Profile derived from an executable path: interactive POSIX shells, no-logo PowerShell, plain cmd.
pub fn shell_profile(path: &str) -> TerminalShell {
    let kind = shell_kind(path);
    let args = if kind == "cmd" {
        Vec::new()
    } else if kind == "pwsh" || kind == "powershell" {
        vec!["-NoLogo".to_owned()]
    } else {
        vec!["-i".to_owned()]
    };
    TerminalShell {
        path: path.to_owned(),
        name: executable_name(path),
        args,
    }
}

/// Find a discovered shell by executable name, ignoring letter case and `.exe`.
pub fn find_shell(shells: &[TerminalShell], name: &str) -> Option<TerminalShell> {
    let kind = shell_kind(name);
    shells
        .iter()
        .find(|shell| shell_kind(&shell.path) == kind)
        .cloned()
}

pub fn executable_name(path: &str) -> String {
    let slash = path.rfind('/').map_or(0, |index| index + 1);
    let backslash = path.rfind('\\').map_or(0, |index| index + 1);
    path[slash.max(backslash)..].to_owned()
}

pub fn shell_kind(path: &str) -> String {
    let mut name = executable_name(path).to_lowercase();
    if name.ends_with(".exe") {
        name.truncate(name.len() - 4);
    }
    name
}

/// List verified candidates after the configured or environment-default shell, one per executable name ignoring
/// case and `.exe`. PATH lookup can reach the default through another directory on merged-`/usr` systems.
pub async fn discover_shells(
    runtime: &dyn TerminalShellRuntime,
    configured: Option<&TerminalShell>,
    candidates: &[String],
    cancellation: &CancelToken,
) -> Result<Vec<TerminalShell>, ShellResolutionError> {
    let preferred = resolve_shell(runtime, configured, cancellation).await?;
    let mut seen = HashSet::from([shell_kind(&preferred.path)]);
    let mut shells = vec![preferred];
    for candidate in candidates {
        let result = resolve_shell(runtime, Some(&shell_profile(candidate)), cancellation).await;
        if is_not_found(&result) {
            continue;
        }
        let shell = result?;
        if seen.insert(shell_kind(&shell.path)) {
            shells.push(shell);
        }
    }
    Ok(shells)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct PosixShells;

    #[dsh_prelude::async_trait]
    impl TerminalShellRuntime for PosixShells {
        async fn terminal_environment(
            &self,
            _: &CancelToken,
        ) -> Result<SubprocessTerminalEnvironment, ShellResolutionError> {
            Ok(SubprocessTerminalEnvironment {
                platform: SubprocessPlatform::Posix,
                default_shell: Some("/bin/zsh".into()),
            })
        }

        async fn resolve_executable(
            &self,
            path: &str,
            _: &CancelToken,
        ) -> Result<Option<String>, ShellResolutionError> {
            Ok(Some(path.to_owned()))
        }
    }

    #[dsh_prelude::tokio::test]
    async fn discovery_keeps_the_default_first_and_candidate_order() {
        let candidates = ["/bin/fish", "/usr/bin/zsh", "/bin/bash"].map(str::to_owned);
        let token = CancelToken::new();
        let shells = discover_shells(&PosixShells, None, &candidates, &token)
            .await
            .unwrap();
        assert_eq!(
            shells
                .iter()
                .map(|shell| shell.path.as_str())
                .collect::<Vec<_>>(),
            ["/bin/zsh", "/bin/fish", "/bin/bash"]
        );
        let configured = shell_profile("/bin/bash");
        let shells = discover_shells(&PosixShells, Some(&configured), &candidates, &token)
            .await
            .unwrap();
        assert_eq!(shells.first(), Some(&configured));
    }

    #[test]
    fn profiles_match_shell_family() {
        assert_eq!(shell_profile("/bin/zsh").args, vec!["-i"]);
        assert_eq!(
            shell_profile("C:\\PowerShell\\pwsh.exe").args,
            vec!["-NoLogo"]
        );
        assert!(shell_profile("cmd.exe").args.is_empty());
    }

    #[test]
    fn shell_lookup_ignores_case_and_exe() {
        let shells = vec![
            shell_profile("/bin/zsh"),
            shell_profile("C:\\Windows\\System32\\cmd.exe"),
        ];
        assert_eq!(find_shell(&shells, "ZSH.EXE").unwrap().path, "/bin/zsh");
        assert_eq!(find_shell(&shells, "cMd").unwrap().name, "cmd.exe");
    }

    struct StaticRuntime {
        default_shell: Option<&'static str>,
    }

    #[dsh_prelude::async_trait]
    impl TerminalShellRuntime for StaticRuntime {
        async fn terminal_environment(
            &self,
            _cancellation: &CancelToken,
        ) -> Result<SubprocessTerminalEnvironment, ShellResolutionError> {
            Ok(SubprocessTerminalEnvironment {
                platform: SubprocessPlatform::Posix,
                default_shell: self.default_shell.map(str::to_owned),
            })
        }

        async fn resolve_executable(
            &self,
            executable: &str,
            _cancellation: &CancelToken,
        ) -> Result<Option<String>, ShellResolutionError> {
            Ok(Some(executable.to_owned()))
        }
    }

    #[tokio::test]
    async fn posix_default_uses_login_shell_before_sh() {
        let runtime = StaticRuntime {
            default_shell: None,
        };
        let shell = resolve_shell(&runtime, None, &CancelToken::new())
            .await
            .unwrap();
        let expected = account_login_shell().unwrap_or_else(|| "/bin/sh".to_owned());
        assert_eq!(shell.path, expected);
        assert_eq!(shell.args, vec!["-i"]);
    }

    #[tokio::test]
    async fn reported_environment_shell_wins_over_login_shell() {
        let runtime = StaticRuntime {
            default_shell: Some("/environment/shell"),
        };
        let shell = resolve_shell(&runtime, None, &CancelToken::new())
            .await
            .unwrap();
        assert_eq!(shell.path, "/environment/shell");
    }

    #[tokio::test]
    async fn discovery_preserves_oracle_insertion_order() {
        let runtime = StaticRuntime {
            default_shell: Some("/bin/zsh"),
        };
        let candidates = ["bash".to_owned(), "zsh".to_owned(), "fish".to_owned()];
        let shells = discover_shells(&runtime, None, &candidates, &CancelToken::new())
            .await
            .unwrap();
        assert_eq!(
            shells
                .iter()
                .map(|shell| shell.path.as_str())
                .collect::<Vec<_>>(),
            vec!["/bin/zsh", "bash", "fish"]
        );
    }
}
