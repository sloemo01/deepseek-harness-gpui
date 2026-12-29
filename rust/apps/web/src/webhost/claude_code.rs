//! Settings > Claude Agent: DSH together with the person's own, unmodified
//! Claude Code. Signing in runs `claude auth login`, which opens its page in
//! the browser and keeps the login; DSH learns only what `claude auth status`
//! says: whether somebody is signed in, with which account and plan, and whether
//! that account pays for API usage instead. Signing out runs `claude auth logout`, which counts for the whole computer. The switch
//! for subagents opens the door of `subagent_door` and adds it to Claude Code with
//! `claude mcp add`.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};

use dsh_host::authentication::DesktopSecret;
use dsh_host_webserver::units::u007c::{
    WebAuthPolicy, WebAuthenticationRule, WebResourceRoute, WebResponse, WebRouteKind, WebServer,
    WebServerError, owner_resource,
};
use serde_json::{Value, json};
use tokio::process::{Child, Command};
use tokio_util::sync::CancellationToken;

use super::{
    phones::{answer, from_window},
    subagent_door::SubagentDoor,
};

pub const API_PATH: &str = "/api/claude-code";
/// DSH's name in Claude Code's list of servers.
const ENTRY: &str = "dsh";
/// The first word after the program in that entry, which tells it from
/// somebody else's of the same name.
const COMMAND: &str = "mcp-server";
const SHORT: Duration = Duration::from_secs(30);
const SIGN_IN: Duration = Duration::from_secs(600);
/// What Claude Code gets of DSH's environment. Keys of model providers stay here.
const PASSED_ON: [&str; 14] = [
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LC_ALL",
    "TMPDIR",
    "CLAUDE_CONFIG_DIR",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
];

/// What is known about Claude Code; `None` until it was asked.
#[derive(Clone, Default)]
struct Known {
    installed: Option<bool>,
    signed_in: Option<bool>,
    /// The e-mail address with its name shortened, and the plan.
    account: Option<String>,
    plan: Option<String>,
    /// Claude is paid as API usage, such as with an Anthropic Console account.
    api_billed: bool,
    connected: Option<bool>,
    /// The last sign-in ended without one.
    not_signed_in: bool,
    /// Somebody is still signed in after the last sign-out.
    not_signed_out: bool,
}

#[derive(Default)]
struct State {
    known: Known,
    /// Stops the sign-in that is running.
    signing_in: Option<CancellationToken>,
}

pub struct ClaudeCode {
    door: Arc<SubagentDoor>,
    home: PathBuf,
    /// Where programs are looked for.
    folders: Vec<PathBuf>,
    state: Mutex<State>,
    /// Held while Claude Code's own settings are read or changed.
    asking: tokio::sync::Mutex<()>,
}

/// The option of `claude auth login` for the account the person chose. The window
/// names one of these and never hands over an option of its own.
fn sign_in_option(with: &Value) -> Option<&'static str> {
    match with.as_str()? {
        "subscription" => Some("--claudeai"),
        "console" => Some("--console"),
        _ => None,
    }
}

/// `n•••k@example.com`: enough to tell two accounts apart.
fn shortened(address: &str) -> Option<String> {
    let (name, domain) = address.split_once('@')?;
    let last = name.chars().skip(2).last().map(String::from);
    let first = name.chars().next()?;
    Some(format!("{first}•••{}@{domain}", last.unwrap_or_default()))
}

/// Starts `claude` in a process group of its own, which ends with the handle.
struct Running(Child);

impl Running {
    fn start(claude: &ClaudeCode, arguments: &[&str], output: Stdio) -> Option<Self> {
        let kept = PASSED_ON
            .iter()
            .filter_map(|name| Some((name, std::env::var_os(name)?)));
        Command::new(claude.program()?)
            .args(arguments)
            .env_clear()
            .envs(kept)
            .env("HOME", &claude.home)
            .env(
                "PATH",
                std::env::join_paths(&claude.folders).unwrap_or_default(),
            )
            .current_dir(&claude.home)
            // The sign-in would take an ended input for an answer.
            .stdin(Stdio::piped())
            .stdout(output)
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .ok()
            .map(Self)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // Gone once the program was waited for.
        if let Some(group) = self.0.id().and_then(|id| libc::pid_t::try_from(id).ok()) {
            // SAFETY: the group belongs to the child, which was not waited for yet.
            unsafe { libc::killpg(group, libc::SIGTERM) };
        }
    }
}

/// Where programs of the person whose home folder is `home` are looked for.
fn folders(home: &Path) -> Vec<PathBuf> {
    // The Host has taken over the `PATH` of the person's login shell.
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path: Vec<_> = std::env::split_paths(&path)
        .filter(|folder| folder.is_absolute())
        .collect();
    let own = [".local/bin", ".claude/local"].map(|folder| home.join(folder));
    let shared = ["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from);
    own.into_iter().chain(path).chain(shared).collect()
}

/// The person's own Claude Code.
pub fn program_in(home: &Path) -> Option<PathBuf> {
    find(&folders(home))
}

fn find(folders: &[PathBuf]) -> Option<PathBuf> {
    folders
        .iter()
        .map(|folder| folder.join("claude"))
        .find(|program| program.is_file())
}

impl ClaudeCode {
    pub fn new(door: Arc<SubagentDoor>) -> Arc<Self> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let folders = folders(&home);
        Self::at(door, home, folders)
    }

    fn at(door: Arc<SubagentDoor>, home: PathBuf, folders: Vec<PathBuf>) -> Arc<Self> {
        Arc::new(Self {
            door,
            home,
            folders,
            state: Mutex::default(),
            asking: tokio::sync::Mutex::default(),
        })
    }

    fn program(&self) -> Option<PathBuf> {
        find(&self.folders)
    }

    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        change(
            &mut self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }

    /// Runs `claude` to its end; what it printed, if it ended well.
    async fn run(&self, arguments: &[&str]) -> Option<String> {
        let mut running = Running::start(self, arguments, Stdio::piped())?;
        let mut output = running.0.stdout.take()?;
        let ended = async {
            let mut text = Vec::new();
            tokio::io::AsyncReadExt::read_to_end(&mut output, &mut text)
                .await
                .ok()?;
            running.0.wait().await.ok()?.success().then_some(text)
        };
        let text = tokio::time::timeout(SHORT, ended).await.ok()??;
        Some(String::from_utf8_lossy(&text).into_owned())
    }

    /// The entry named like DSH, as Claude Code prints it.
    async fn entry(&self) -> Option<String> {
        self.run(&["mcp", "get", ENTRY]).await
    }

    async fn look(&self) {
        let _asking = self.asking.lock().await;
        self.read().await;
    }

    async fn read(&self) {
        let installed = self.program().is_some();
        let (status, entry) = tokio::join!(self.run(&["auth", "status", "--json"]), self.entry());
        let status = status.and_then(|text| serde_json::from_str::<Value>(&text).ok());
        let status = status.filter(|status| status["loggedIn"] == true);
        let said = |key: &str| {
            let text = status.as_ref()?[key].as_str()?;
            (!text.is_empty()).then(|| text.to_owned())
        };
        let api_billed = match said("authMethod").as_deref() {
            Some("api_key" | "api_key_helper") => true,
            // A Console account, or the token of a plan in a variable; only the text tells.
            Some("oauth_token") => self
                .run(&["auth", "status", "--text"])
                .await
                .is_some_and(|text| text.lines().any(|line| line.starts_with("Profile:"))),
            _ => false,
        };
        let socket = self.door.entry().1.display().to_string();
        let changed = self.change(|state| {
            let account = |known: &Known| {
                let Known {
                    installed,
                    signed_in,
                    account,
                    api_billed,
                    ..
                } = known;
                (*installed, *signed_in, account.clone(), *api_billed)
            };
            let before = account(&state.known);
            state.known.installed = Some(installed);
            state.known.signed_in = installed.then_some(status.is_some());
            state.known.account = said("email").and_then(|address| shortened(&address));
            state.known.plan = said("subscriptionType");
            state.known.api_billed = api_billed;
            state.known.connected =
                installed.then(|| entry.is_some_and(|entry| entry.contains(&socket)));
            if before.0.is_some() {
                before != account(&state.known)
            } else {
                // Even the first status can invalidate figures saved by a prior launch.
                !installed || status.is_none() || api_billed
            }
        });
        if changed {
            self.door.models_changed();
        }
    }

    fn sign_in(self: &Arc<Self>, with: &'static str) {
        let stop = CancellationToken::new();
        let running = self.change(|state| {
            state.known.not_signed_in = false;
            state.known.not_signed_out = false;
            state.signing_in.replace(stop.clone())
        });
        if let Some(running) = running {
            running.cancel();
        }
        let this = self.clone();
        tokio::spawn(async move {
            let started = Running::start(&this, &["auth", "login", with], Stdio::null());
            if let Some(mut login) = started {
                tokio::select! {
                    _ = login.0.wait() => {}
                    () = stop.cancelled() => {}
                    () = tokio::time::sleep(SIGN_IN) => {}
                }
            }
            this.look().await;
            this.change(|state| {
                // After a cancel, a newer sign-in or none has the say.
                if !stop.is_cancelled() {
                    state.signing_in = None;
                    state.known.not_signed_in = state.known.signed_in != Some(true);
                }
            });
        });
    }

    async fn sign_out(&self) {
        let _asking = self.asking.lock().await;
        self.change(|state| state.known.not_signed_in = false);
        self.run(&["auth", "logout"]).await;
        self.read().await;
        // Such as with a key in the settings of Claude Code.
        self.change(|state| state.known.not_signed_out = state.known.signed_in == Some(true));
    }

    /// Opens the door and makes it known to Claude Code, or takes both back.
    async fn switch(&self, on: bool) -> std::io::Result<()> {
        let _asking = self.asking.lock().await;
        if on {
            self.door.switch(true).await?;
        }
        // An entry of an earlier DSH may lead elsewhere. Another program's entry of that name stays.
        if self
            .entry()
            .await
            .is_some_and(|entry| entry.contains(&format!(" {COMMAND} ")))
        {
            self.run(&["mcp", "remove", "--scope", "user", ENTRY]).await;
        }
        if on {
            let (program, socket) = self.door.entry();
            let (program, socket) = (program.display().to_string(), socket.display().to_string());
            self.run(&[
                "mcp", "add", "--scope", "user", ENTRY, "--", &program, COMMAND, &socket,
            ])
            .await;
        } else {
            self.door.switch(false).await?;
        }
        self.read().await;
        Ok(())
    }

    /// Serve [`API_PATH`] to the window that holds `secret`.
    pub fn mount(
        self: &Arc<Self>,
        server: &WebServer,
        secret: DesktopSecret,
    ) -> Result<(), WebServerError> {
        let this = self.clone();
        let route = WebResourceRoute {
            kind: WebRouteKind::Exact,
            path: API_PATH.to_owned(),
            resource: owner_resource(move |request| {
                let (this, secret) = (this.clone(), secret.clone());
                async move {
                    if !from_window(&request, &secret) {
                        return answer(403, &json!({ "error": "window-only" }));
                    }
                    this.asked(serde_json::from_slice(&request.body).unwrap_or_default())
                        .await
                }
            }),
            auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
        };
        std::mem::forget(server.register_handler_resource(route)?);
        Ok(())
    }

    async fn asked(self: &Arc<Self>, request: Value) -> WebResponse {
        match request["do"].as_str().unwrap_or_default() {
            "look" => self.look().await,
            "sign-in" => match sign_in_option(&request["with"]) {
                Some(option) => self.sign_in(option),
                None => return answer(400, &json!({ "error": "unknown-sign-in" })),
            },
            "sign-out" => self.sign_out().await,
            "usage" => {
                let usage = self.door.claude_usage(request["fresh"] == true, request["cachedOnly"] == true).await;
                return answer(200, &json!({ "usage": usage }));
            }
            "cancel" => {
                if let Some(running) = self.change(|state| state.signing_in.take()) {
                    running.cancel();
                }
            }
            "switch" => {
                if let Err(error) = self.switch(request["on"] == true).await {
                    tracing::warn!(
                        "the switch for tasks from other programs did not change: {error}"
                    );
                    return answer(500, &json!({ "error": error.to_string() }));
                }
            }
            _ => {}
        }
        let (known, signing_in) =
            self.change(|state| (state.known.clone(), state.signing_in.is_some()));
        let quoted =
            |path: &Path| format!("'{}'", path.display().to_string().replace('\'', r"'\''"));
        let (program, socket) = self.door.entry();
        answer(
            200,
            &json!({
                "on": self.door.is_on(),
                "installed": known.installed,
                "signedIn": known.signed_in,
                "account": known.account,
                "plan": known.plan,
                "apiBilled": known.api_billed,
                "signingIn": signing_in,
                "connected": known.connected,
                "notSignedIn": known.not_signed_in,
                "notSignedOut": known.not_signed_out,
                "entry": ENTRY,
                "command": format!("claude mcp add --scope user {ENTRY} -- {} {COMMAND} {}", quoted(&program), quoted(socket)),
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    /// Stands in for Claude Code: keeps its login and its entry as files.
    const STAND_IN: &str = r#"#!/bin/sh
echo "$*" >> "$HOME/said"; env > "$HOME/environment"
case "$1 $2" in
"auth status") if [ -f "$HOME/console" ]; then [ "$3" = --text ] && cat "$HOME/console" || echo '{"loggedIn":true,"authMethod":"oauth_token"}'; exit; fi
 [ -f "$HOME/login" ] && echo '{"loggedIn":true,"authMethod":"claude.ai","email":"somebody@b.c","subscriptionType":"max"}' || { echo '{"loggedIn":false}'; exit 1; } ;;
"auth login") echo $$ > "$HOME/pid"; while [ ! -f "$HOME/browser" ]; do sleep 0.05; done; [ "$(cat "$HOME/browser")" = yes ] && touch "$HOME/login" ;;
"auth logout") [ -f "$HOME/key" ] || rm "$HOME/login" ;;
"mcp get") [ -f "$HOME/entry" ] && echo "Args: $(cat "$HOME/entry")" ;;
"mcp add") [ -f "$HOME/entry" ] && exit 1; shift 6; echo "$*" > "$HOME/entry" ;;
"mcp remove") rm "$HOME/entry" ;;
esac
"#;

    async fn stand_in() -> (tempfile::TempDir, Arc<ClaudeCode>) {
        let home = tempfile::tempdir().unwrap();
        let door = SubagentDoor::open(home.path()).await;
        // Only these folders, so that no test finds a real Claude Code.
        let folders = [
            home.path().join(".local/bin"),
            "/usr/bin".into(),
            "/bin".into(),
        ];
        let claude = ClaudeCode::at(door, home.path().to_owned(), folders.into());
        (home, claude)
    }

    fn install(home: &Path) {
        let folder = home.join(".local/bin");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("claude"), STAND_IN).unwrap();
        std::fs::set_permissions(
            folder.join("claude"),
            std::fs::Permissions::from_mode(0o700),
        )
        .unwrap();
    }

    async fn ask(claude: &Arc<ClaudeCode>, what: &str) -> Value {
        let answer = claude
            .asked(json!({ "do": what, "with": "subscription" }))
            .await;
        serde_json::from_slice(&answer.body).unwrap()
    }

    async fn until(what: impl Fn() -> bool) {
        tokio::time::timeout(Duration::from_secs(10), async {
            while !what() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("it happens");
    }

    #[tokio::test]
    async fn signing_in_is_left_to_claude_code() {
        let (home, claude) = stand_in().await;
        install(home.path());
        assert_eq!(ask(&claude, "look").await["signedIn"], false);
        assert_eq!(ask(&claude, "sign-in").await["signingIn"], true);
        std::fs::write(home.path().join("browser"), "yes").unwrap();
        until(|| claude.change(|state| state.signing_in.is_none())).await;
        let state = ask(&claude, "").await;
        assert_eq!(
            (&state["signedIn"], &state["notSignedIn"]),
            (&json!(true), &json!(false))
        );
        assert_eq!(
            (&state["account"], &state["plan"]),
            (&json!("s•••y@b.c"), &json!("max"))
        );
        assert_eq!(state["apiBilled"], false);
        // The whole address stays with the Host.
        assert!(!state.to_string().contains("somebody"));
        let environment = std::fs::read_to_string(home.path().join("environment")).unwrap();
        assert!(!environment.contains("CARGO"), "{environment}");
    }

    #[tokio::test]
    async fn the_person_chooses_the_account_and_claude_code_gets_its_option() {
        let (home, claude) = stand_in().await;
        install(home.path());
        let logins = || {
            let said = std::fs::read_to_string(home.path().join("said")).unwrap_or_default();
            let logins = said.lines().filter(|line| line.starts_with("auth login"));
            logins.map(str::to_owned).collect::<Vec<_>>()
        };
        for unknown in [json!("--sso"), json!("sso"), Value::Null] {
            let answer = claude
                .asked(json!({ "do": "sign-in", "with": unknown }))
                .await;
            assert_eq!(answer.status, 400);
        }
        assert!(logins().is_empty() && claude.change(|state| state.signing_in.is_none()));

        std::fs::write(home.path().join("browser"), "yes").unwrap();
        for (with, option) in [("subscription", "--claudeai"), ("console", "--console")] {
            let answer = claude.asked(json!({ "do": "sign-in", "with": with })).await;
            assert_eq!(answer.status, 200);
            until(|| claude.change(|state| state.signing_in.is_none())).await;
            assert_eq!(logins().last(), Some(&format!("auth login {option}")));
        }
    }

    #[tokio::test]
    async fn a_console_account_is_told_from_the_token_of_a_plan() {
        let (home, claude) = stand_in().await;
        install(home.path());
        for (text, billed) in [
            (
                "Proxy: http://127.0.0.1:9\nProfile: credentials-file · user_oauth · profile default",
                true,
            ),
            ("Auth token: CLAUDE_CODE_OAUTH_TOKEN", false),
        ] {
            std::fs::write(home.path().join("console"), text).unwrap();
            let state = ask(&claude, "look").await;
            assert_eq!(
                (&state["signedIn"], &state["apiBilled"]),
                (&json!(true), &json!(billed))
            );
            assert_eq!(
                (&state["account"], &state["plan"]),
                (&Value::Null, &Value::Null)
            );
        }
    }

    #[tokio::test]
    async fn a_cancelled_or_refused_sign_in_ends_the_program() {
        let (home, claude) = stand_in().await;
        install(home.path());
        ask(&claude, "sign-in").await;
        until(|| home.path().join("pid").exists()).await;
        assert_eq!(ask(&claude, "cancel").await["signingIn"], false);
        let pid: libc::pid_t = std::fs::read_to_string(home.path().join("pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // SAFETY: signal 0 only asks whether the process is there.
        until(|| unsafe { libc::kill(pid, 0) } != 0).await;
        assert_eq!(ask(&claude, "").await["notSignedIn"], false);
        std::fs::write(home.path().join("browser"), "no").unwrap();
        ask(&claude, "sign-in").await;
        until(|| claude.change(|state| state.signing_in.is_none())).await;
        assert_eq!(ask(&claude, "").await["notSignedIn"], true);
    }

    #[tokio::test]
    async fn signing_out_is_left_to_claude_code() {
        let (home, claude) = stand_in().await;
        install(home.path());
        std::fs::write(home.path().join("login"), "").unwrap();
        // A key in Claude Code's own settings stays.
        std::fs::write(home.path().join("key"), "").unwrap();
        let state = ask(&claude, "sign-out").await;
        assert_eq!(
            (&state["signedIn"], &state["notSignedOut"]),
            (&json!(true), &json!(true))
        );
        std::fs::remove_file(home.path().join("key")).unwrap();
        let state = ask(&claude, "sign-out").await;
        assert_eq!(
            (&state["signedIn"], &state["notSignedOut"]),
            (&json!(false), &json!(false))
        );
        assert_eq!(state["account"], Value::Null);
        assert!(!home.path().join("login").exists());
    }

    #[tokio::test]
    async fn the_switch_adds_dsh_to_claude_code_and_takes_it_out_again() {
        let (home, claude) = stand_in().await;
        let switch = async |on: bool| {
            let answer = claude.asked(json!({ "do": "switch", "on": on })).await;
            let state: Value = serde_json::from_slice(&answer.body).unwrap();
            (state["on"].clone(), state["connected"].clone())
        };
        let entry = home.path().join("entry");
        let socket = claude.door.entry().1.to_owned();
        // Without Claude Code the door opens all the same; the command stays to be run.
        assert_eq!(switch(true).await, (json!(true), Value::Null));
        install(home.path());
        assert_eq!(switch(true).await, (json!(true), json!(true)));
        assert_eq!(switch(true).await, (json!(true), json!(true)));
        assert!(
            std::fs::read_to_string(&entry)
                .unwrap()
                .contains(" mcp-server ")
        );
        assert!(socket.exists());
        assert_eq!(switch(false).await, (json!(false), json!(false)));
        assert!(!entry.exists() && !socket.exists());

        std::fs::write(&entry, "somebody else's").unwrap();
        assert_eq!(switch(true).await, (json!(true), json!(false)));
        assert_eq!(switch(false).await, (json!(false), json!(false)));
        assert_eq!(std::fs::read_to_string(&entry).unwrap(), "somebody else's");
    }
}
