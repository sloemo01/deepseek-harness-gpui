//! Private shell lifecycle files; ordinary output never authorizes reclamation.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn write_private_new(path: &Path, text: &str) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(text.as_bytes())
}

/// Terminal lifecycle state produced by shell prompt hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalActivityState {
    Unknown,
    Idle,
    Busy,
}

/// Lifecycle evidence fenced by monotonically increasing local revisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalActivity {
    pub state: TerminalActivityState,
    pub revision: u64,
}

/// Opt-in startup integration and revision tracking for one interactive shell.
pub struct ShellActivity {
    directory: PathBuf,
    /// Shell launch preserving supported user startup files.
    pub argv: Vec<String>,
    /// Environment with any temporary startup redirect.
    pub env: BTreeMap<String, String>,
    revision: u64,
    observed: String,
    invalidated: Option<String>,
}

impl Drop for ShellActivity {
    fn drop(&mut self) {
        // The directory is private to one shell and bounded to three small files;
        // removal is idempotent because `dispose` and RAII drop can both run.
        let _ = fs::remove_dir_all(&self.directory);
    }
}

impl ShellActivity {
    pub fn new(directory: PathBuf, argv: Vec<String>, env: BTreeMap<String, String>) -> Self {
        Self {
            directory,
            argv,
            env,
            revision: 0,
            observed: String::new(),
            invalidated: None,
        }
    }

    /// Invalidate prompt evidence before delivering input or a foreground signal.
    pub fn invalidate(&mut self) {
        self.invalidated = Some(self.read());
        self.revision += 1;
    }

    /// Read the latest top-level shell transition, fenced against input since
    /// that transition. Process ownership must still be checked separately.
    pub fn inspect(&mut self, pid: u32) -> TerminalActivity {
        let record = self.read();
        if record != self.observed {
            self.observed = record.clone();
            self.revision += 1;
        }
        let state = parse_activity_record(&record)
            .filter(|(record_pid, _, _)| {
                *record_pid == pid && Some(record.as_str()) != self.invalidated.as_deref()
            })
            .map(|(_, _, state)| state)
            .unwrap_or(TerminalActivityState::Unknown);
        TerminalActivity {
            state,
            revision: self.revision,
        }
    }

    /// Remove private startup and status files after process quiescence.
    /// RAII drop is the same bounded cleanup path, so premature publication or
    /// spawn failure cannot leak the private directory.
    pub fn dispose(self) {}

    fn read(&self) -> String {
        fs::read_to_string(self.directory.join("state")).unwrap_or_default()
    }
}

/// Parse exactly `<pid>:<sequence>:<idle|busy>\n?`.
pub fn parse_activity_record(record: &str) -> Option<(u32, u64, TerminalActivityState)> {
    let text = record.strip_suffix('\n').unwrap_or(record);
    let mut fields = text.split(':');
    let pid = fields.next()?.parse().ok()?;
    let sequence = fields.next()?.parse().ok()?;
    let state = match fields.next()? {
        "idle" => TerminalActivityState::Idle,
        "busy" => TerminalActivityState::Busy,
        _ => return None,
    };
    fields.next().is_none().then_some((pid, sequence, state))
}

/// Minimal terminal spawn shape consumed by shell integration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellLaunchSpec {
    pub argv: Vec<String>,
    pub shell_activity: bool,
}

fn private_shell_dir() -> io::Result<PathBuf> {
    let directory = std::env::temp_dir().join(format!(
        "dsh-shell-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    fs::create_dir(&directory)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
    }
    Ok(directory)
}

/// Bash startup integration preserving `~/.bashrc`, prompt command arrays,
/// readonly-hook refusal, busy evidence through PS0, and trap invalidation.
pub fn bash_integration_script(state: &str, guards: &str) -> String {
    let state = quote(state);
    let guards = quote(guards);
    let busy = quote(&format!(
        "$(builtin printf '%s:%s:busy' \"$__dsh_shell_pid\" \"$__dsh_shell_sequence\" >| {state})"
    ));
    format!(
        concat!(
            "[[ ! -r ~/.bashrc ]] || builtin source ~/.bashrc\n",
            "if (( BASH_VERSINFO[0] > 4 || (BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] >= 4) )) && [[ ! $(declare -p PROMPT_COMMAND PS0 2>/dev/null) =~ declare\\ -[^[:space:]]*r ]]; then\n",
            "  __dsh_shell_pid=$BASHPID; __dsh_shell_sequence=0\n",
            "  __dsh_shell_idle() {{\n",
            "    local result=$?\n",
            "    if [[ $BASHPID == \"$__dsh_shell_pid\" ]]; then\n",
            "      (( ++__dsh_shell_sequence ))\n",
            "      local activity=idle\n",
            "      builtin trap -p >| {guards}\n",
            "      [[ ! -s {guards} ]] || activity=unknown\n",
            "      builtin printf '%s:%s:%s\\n' \"$BASHPID\" \"$__dsh_shell_sequence\" \"$activity\" >| {state}\n",
            "    fi\n",
            "    return \"$result\"\n",
            "  }}\n",
            "  if [[ $(declare -p PROMPT_COMMAND 2>/dev/null) == \"declare -a \"* ]]; then\n",
            "    PROMPT_COMMAND+=(__dsh_shell_idle)\n",
            "  else\n",
            "    PROMPT_COMMAND=\"${{PROMPT_COMMAND}}\"$'\\n'\"__dsh_shell_idle\"\n",
            "  fi\n",
            "  PS0+={busy}\n",
            "fi\n"
        ),
        state = state,
        guards = guards,
        busy = busy
    )
}

/// Zsh startup integration preserving the caller's ZDOTDIR startup chain while
/// temporarily redirecting top-level startup to the private directory.
pub fn zsh_integration_script(state: &str, guards: &str, original_zdotdir: Option<&str>) -> String {
    let state = quote(state);
    let guards = quote(guards);
    let zdotdir = original_zdotdir.map_or_else(
        || "unset ZDOTDIR".to_owned(),
        |value| format!("ZDOTDIR={}", quote(value)),
    );
    format!(
        concat!(
            "{zdotdir}\n",
            "[[ ! -r ${{ZDOTDIR:-$HOME}}/.zshenv ]] || builtin source \"${{ZDOTDIR:-$HOME}}/.zshenv\"\n",
            "typeset -g __dsh_shell_pid=$$ __dsh_shell_sequence=0\n",
            "__dsh_shell_activity() {{\n",
            "  (( ZSH_SUBSHELL == 0 && $$ == __dsh_shell_pid )) || return\n",
            "  (( ++__dsh_shell_sequence ))\n",
            "  builtin printf '%s:%s:%s\\n' \"$$\" \"$__dsh_shell_sequence\" \"$1\" >| {state}\n",
            "  return 0\n",
            "}}\n",
            "__dsh_shell_idle() {{\n",
            "  {{ builtin trap; zle -F; }} >| {guards}\n",
            "  if [[ $CONTEXT != start || -n $BUFFER ]]; then __dsh_shell_activity busy\n",
            "  elif [[ -s {guards} || -n ${{(k)functions[(I)TRAP*]}} ]]; then __dsh_shell_activity unknown\n",
            "  else __dsh_shell_activity idle; fi\n",
            "}}\n",
            "__dsh_shell_busy() {{ __dsh_shell_activity busy }}\n",
            "__dsh_shell_init() {{\n",
            "  autoload -Uz add-zle-hook-widget add-zsh-hook\n",
            "  add-zle-hook-widget line-init __dsh_shell_idle\n",
            "  add-zle-hook-widget line-finish __dsh_shell_busy\n",
            "  add-zsh-hook preexec __dsh_shell_busy\n",
            "  precmd_functions=(${{precmd_functions:#__dsh_shell_init}})\n",
            "}}\n",
            "typeset -ga precmd_functions\n",
            "precmd_functions+=(__dsh_shell_init)\n"
        ),
        zdotdir = zdotdir,
        state = state,
        guards = guards
    )
}

/// Prepare optional Bash or Zsh integration for a plain, non-login interactive
/// launch. Custom arguments and wrapped executables remain unmodified.
pub fn prepare_shell_activity(
    spec: &ShellLaunchSpec,
    env: &BTreeMap<String, String>,
    windows: bool,
) -> io::Result<Option<ShellActivity>> {
    if !spec.shell_activity || windows || spec.argv.len() != 2 || spec.argv[1] != "-i" {
        return Ok(None);
    }
    let shell = Path::new(&spec.argv[0])
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    if shell != "bash" && shell != "zsh" {
        return Ok(None);
    }
    let directory = private_shell_dir()?;
    // The oracle removes the private startup directory when integration
    // preparation fails; a half-written redirect must never leak or be reused.
    let prepared = prepare_integration(&directory, shell, spec, env);
    match prepared {
        Ok(activity) => Ok(Some(activity)),
        Err(error) => {
            let _ = fs::remove_dir_all(&directory);
            Err(error)
        }
    }
}

fn prepare_integration(
    directory: &Path,
    shell: &str,
    spec: &ShellLaunchSpec,
    env: &BTreeMap<String, String>,
) -> io::Result<ShellActivity> {
    let state = directory.join("state");
    let guards = directory.join("guards");
    if shell == "bash" {
        let rc = directory.join("bashrc");
        write_private_new(
            &rc,
            &bash_integration_script(state.to_str().unwrap_or(""), guards.to_str().unwrap_or("")),
        )?;
        return Ok(ShellActivity::new(
            directory.to_path_buf(),
            vec![
                spec.argv[0].clone(),
                "--rcfile".into(),
                rc.to_string_lossy().into_owned(),
                "-i".into(),
            ],
            env.clone(),
        ));
    }
    write_private_new(
        &directory.join(".zshenv"),
        &zsh_integration_script(
            state.to_str().unwrap_or(""),
            guards.to_str().unwrap_or(""),
            env.get("ZDOTDIR").map(String::as_str),
        ),
    )?;
    let mut env = env.clone();
    env.insert("ZDOTDIR".into(), directory.to_string_lossy().into_owned());
    Ok(ShellActivity::new(
        directory.to_path_buf(),
        spec.argv.clone(),
        env,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn activity_record_shape_is_strict() {
        assert_eq!(
            parse_activity_record("12:3:idle\n"),
            Some((12, 3, TerminalActivityState::Idle))
        );
        assert_eq!(
            parse_activity_record("12:3:busy"),
            Some((12, 3, TerminalActivityState::Busy))
        );
        assert_eq!(parse_activity_record("12:3:unknown"), None);
        assert_eq!(parse_activity_record("12:3:idle:x"), None);
    }

    #[test]
    fn zsh_startup_restores_a_quoted_original_zdotdir_before_user_startup_files() {
        let script = zsh_integration_script(
            "/private/state",
            "/private/guards",
            Some("/shell config/user's $settings"),
        );
        assert_eq!(
            script.lines().take(2).collect::<Vec<_>>(),
            vec![
                "ZDOTDIR='/shell config/user'\\''s $settings'",
                "[[ ! -r ${ZDOTDIR:-$HOME}/.zshenv ]] || builtin source \"${ZDOTDIR:-$HOME}/.zshenv\"",
            ]
        );
    }

    #[test]
    fn zsh_preparation_preserves_user_startup_chain_and_explicit_environment() {
        let original = "/shell config/user's $settings";
        let activity = prepare_shell_activity(
            &ShellLaunchSpec {
                argv: vec!["/bin/zsh".into(), "-i".into()],
                shell_activity: true,
            },
            &BTreeMap::from([
                ("ZDOTDIR".to_owned(), original.to_owned()),
                ("OTHER".to_owned(), "preserved".to_owned()),
            ]),
            false,
        )
        .unwrap()
        .expect("plain interactive zsh integrates");
        let directory = activity
            .env
            .get("ZDOTDIR")
            .expect("private ZDOTDIR")
            .clone();
        assert_ne!(directory, original);
        assert_eq!(activity.argv, vec!["/bin/zsh", "-i"]);
        assert_eq!(
            activity.env.get("OTHER").map(String::as_str),
            Some("preserved")
        );
        let script = fs::read_to_string(Path::new(&directory).join(".zshenv")).unwrap();
        assert_eq!(
            script.lines().take(2).collect::<Vec<_>>(),
            vec![
                "ZDOTDIR='/shell config/user'\\''s $settings'",
                "[[ ! -r ${ZDOTDIR:-$HOME}/.zshenv ]] || builtin source \"${ZDOTDIR:-$HOME}/.zshenv\"",
            ]
        );
        activity.dispose();
        assert!(!Path::new(&directory).exists());
    }

    #[test]
    fn inspection_fences_pid_and_invalidated_records() {
        let directory =
            std::env::temp_dir().join(format!("dsh-shell-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).unwrap();
        let mut activity = ShellActivity::new(directory.clone(), vec![], BTreeMap::new());
        let mut file = fs::File::create(directory.join("state")).unwrap();
        writeln!(file, "12:1:idle").unwrap();
        drop(file);
        assert_eq!(activity.inspect(12).state, TerminalActivityState::Idle);
        activity.invalidate();
        assert_eq!(activity.inspect(12).state, TerminalActivityState::Unknown);
        assert_eq!(activity.inspect(13).state, TerminalActivityState::Unknown);
        activity.dispose();
    }

    #[test]
    fn zsh_zdotdir_line_is_a_valid_assignment_or_unset() {
        let with_dir = zsh_integration_script("/tmp/s/state", "/tmp/s/guards", Some("/tmp/orig zdot'dir"));
        assert!(with_dir.starts_with("ZDOTDIR='/tmp/orig zdot'\\''dir'\n"), "first line must restore the original ZDOTDIR assignment, got: {:?}", &with_dir[..80]);
        let without = zsh_integration_script("/tmp/s/state", "/tmp/s/guards", None);
        assert!(without.starts_with("unset ZDOTDIR\n"));
    }

    #[test]
    fn integration_scripts_match_oracle_bytes() {
        let bash = bash_integration_script("/tmp/dsh-shell-TEST/state", "/tmp/dsh-shell-TEST/guards");
        assert_eq!(bash, BASH_ORACLE);
        let zsh = zsh_integration_script("/tmp/dsh-shell-TEST/state", "/tmp/dsh-shell-TEST/guards", Some("/tmp/orig zdot'dir"));
        assert_eq!(zsh, ZSH_ORACLE);
        // Exactly one trailing newline each, matching the oracle join.
        assert!(bash.ends_with("fi\n") && !bash.ends_with("fi\n\n"));
        assert!(zsh.ends_with("__dsh_shell_init)\n") && !zsh.ends_with("__dsh_shell_init)\n\n"));
    }

    const BASH_ORACLE: &str = r#"[[ ! -r ~/.bashrc ]] || builtin source ~/.bashrc
if (( BASH_VERSINFO[0] > 4 || (BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] >= 4) )) && [[ ! $(declare -p PROMPT_COMMAND PS0 2>/dev/null) =~ declare\ -[^[:space:]]*r ]]; then
  __dsh_shell_pid=$BASHPID; __dsh_shell_sequence=0
  __dsh_shell_idle() {
    local result=$?
    if [[ $BASHPID == "$__dsh_shell_pid" ]]; then
      (( ++__dsh_shell_sequence ))
      local activity=idle
      builtin trap -p >| '/tmp/dsh-shell-TEST/guards'
      [[ ! -s '/tmp/dsh-shell-TEST/guards' ]] || activity=unknown
      builtin printf '%s:%s:%s\n' "$BASHPID" "$__dsh_shell_sequence" "$activity" >| '/tmp/dsh-shell-TEST/state'
    fi
    return "$result"
  }
  if [[ $(declare -p PROMPT_COMMAND 2>/dev/null) == "declare -a "* ]]; then
    PROMPT_COMMAND+=(__dsh_shell_idle)
  else
    PROMPT_COMMAND="${PROMPT_COMMAND}"$'\n'"__dsh_shell_idle"
  fi
  PS0+='$(builtin printf '\''%s:%s:busy'\'' "$__dsh_shell_pid" "$__dsh_shell_sequence" >| '\''/tmp/dsh-shell-TEST/state'\'')'
fi
"#;

    const ZSH_ORACLE: &str = r#"ZDOTDIR='/tmp/orig zdot'\''dir'
[[ ! -r ${ZDOTDIR:-$HOME}/.zshenv ]] || builtin source "${ZDOTDIR:-$HOME}/.zshenv"
typeset -g __dsh_shell_pid=$$ __dsh_shell_sequence=0
__dsh_shell_activity() {
  (( ZSH_SUBSHELL == 0 && $$ == __dsh_shell_pid )) || return
  (( ++__dsh_shell_sequence ))
  builtin printf '%s:%s:%s\n' "$$" "$__dsh_shell_sequence" "$1" >| '/tmp/dsh-shell-TEST/state'
  return 0
}
__dsh_shell_idle() {
  { builtin trap; zle -F; } >| '/tmp/dsh-shell-TEST/guards'
  if [[ $CONTEXT != start || -n $BUFFER ]]; then __dsh_shell_activity busy
  elif [[ -s '/tmp/dsh-shell-TEST/guards' || -n ${(k)functions[(I)TRAP*]} ]]; then __dsh_shell_activity unknown
  else __dsh_shell_activity idle; fi
}
__dsh_shell_busy() { __dsh_shell_activity busy }
__dsh_shell_init() {
  autoload -Uz add-zle-hook-widget add-zsh-hook
  add-zle-hook-widget line-init __dsh_shell_idle
  add-zle-hook-widget line-finish __dsh_shell_busy
  add-zsh-hook preexec __dsh_shell_busy
  precmd_functions=(${precmd_functions:#__dsh_shell_init})
}
typeset -ga precmd_functions
precmd_functions+=(__dsh_shell_init)
"#;
}
