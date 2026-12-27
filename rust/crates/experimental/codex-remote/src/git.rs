//! Read-only git for the phone's changes view. The phone names a git command
//! and a conversation folder; only a short list of reading subcommands runs,
//! with every way a repository could start a program of its own turned off.
use crate::{paths::local_folder, rpc::{Fault, REFUSED, digest}};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command, time::Instant};

const READING: &[&str] = &[
    "status", "diff", "rev-parse", "ls-files", "show", "log", "rev-list", "merge-base", "diff-tree", "ls-tree",
    "cat-file", "describe", "shortlog", "blame", "diff-files", "diff-index", "for-each-ref", "count-objects",
];
/// Subcommands that can also write, in the forms that only read.
const EXACT: &[&[&str]] = &[
    &["branch", "--show-current"],
    &["remote"],
    &["remote", "-v"],
    &["symbolic-ref", "HEAD"],
    &["symbolic-ref", "--short", "HEAD"],
    &["symbolic-ref", "-q", "HEAD"],
];
/// Options that write a file, start a program or reach out.
const FORBIDDEN: &[&str] = &[
    "--ext-diff", "--textconv", "--exec", "--upload-pack", "--receive-pack", "--git-dir", "--work-tree", "--namespace",
    "--super-prefix", "--open-files-in-pager", "-O", "--paginate", "--config", "--output=",
];
const TEXTUAL: &[&str] = &["diff", "show", "log", "blame", "diff-tree", "diff-files", "diff-index"];

fn denied(reason: impl std::fmt::Display) -> Fault {
    Fault::rpc(REFUSED, format!("Not available on a DSH host: {reason}"))
}
fn failed() -> Fault {
    Fault::rpc(REFUSED, "Could not run the command")
}
fn program(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
fn words(command: &Value) -> Option<Vec<&str>> {
    command.as_array()?.iter().map(Value::as_str).collect()
}

/// The folder picker first asks for the home folder with one fixed PowerShell
/// line. Nothing runs for it: exactly that line is answered with `home`.
pub fn home_answer(command: &Value, home: &str) -> Option<Value> {
    let words = words(command)?;
    let name = program(words.first()?).to_lowercase();
    let line = ["-NoProfile", "-NonInteractive", "-Command", "(Resolve-Path -LiteralPath $HOME).Path"];
    (matches!(name.strip_suffix(".exe").unwrap_or(&name), "powershell" | "pwsh") && words[1..] == line)
        .then(|| json!({ "exitCode": 0, "stdout": format!("{home}\r\n"), "stderr": "" }))
}

/// The arguments git gets for a phone's command, or why it is refused.
pub fn arguments(command: &[&str]) -> Result<Vec<String>, String> {
    if command.len() < 2 || command.iter().any(|part| part.len() > 4096 || part.contains('\0')) {
        return Err("not a git command".into());
    }
    if !matches!(program(command[0]).to_lowercase().as_str(), "git" | "git.exe") {
        return Err("only git is available".into());
    }
    let rest = command[1..].strip_prefix(&["--no-pager"]).unwrap_or(&command[1..]);
    let Some((name, args)) = rest.split_first() else { return Err("no git subcommand".into()) };
    let bad = |arg: &&str| {
        matches!(*arg, "-o" | "--output" | "-c" | "-C") || FORBIDDEN.iter().any(|option| arg.starts_with(option))
    };
    if args.iter().any(bad) {
        return Err(format!("option not allowed with git {name}"));
    }
    let remote_head = |name: &str| {
        name.strip_prefix("refs/remotes/")
            .and_then(|rest| rest.strip_suffix("/HEAD"))
            .is_some_and(|remote| !remote.is_empty() && !remote.contains(['\r', '\n']))
    };
    let exact = EXACT.contains(&rest) || matches!(rest, ["symbolic-ref", "--short", name] if remote_head(name));
    if !READING.contains(name) && !exact {
        return Err(format!("git {name} is not available"));
    }
    let safe: &[&str] = if TEXTUAL.contains(name) { &["--no-ext-diff", "--no-textconv"] } else { &[] };
    let fixed = ["-c", "core.fsmonitor=false", "-c", "core.pager=cat", "-c", "diff.external=", "--no-pager", name];
    Ok(fixed.iter().chain(safe).chain(args).map(|part| (*part).to_owned()).collect())
}

pub struct Output {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}
impl Output {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
    fn json(&self) -> Value {
        json!({ "exitCode": self.code, "stdout": self.text(), "stderr": String::from_utf8_lossy(&self.stderr) })
    }
}

/// The limits a request sets, inside DSH's own.
fn limits(params: &Value) -> (Duration, usize) {
    let asked = params["timeoutMs"].as_f64().filter(|ms| *ms > 0.0).unwrap_or(15_000.0);
    let cap = params["outputBytesCap"].as_u64().filter(|cap| *cap > 0).unwrap_or(1024 * 1024);
    (Duration::from_millis(asked.min(30_000.0) as u64), cap.min(4 * 1024 * 1024) as usize)
}

async fn run(command: &[&str], cwd: &str, folders: &[String], timeout: Duration, cap: usize) -> Result<Output, Fault> {
    let argv = arguments(command).map_err(denied)?;
    // Git reports real paths, so both sides are resolved and git runs at the
    // folder that was checked.
    let cwd = local_folder(cwd)
        .and_then(|folder| folder.canonicalize().ok())
        .filter(|folder| folders.iter().any(|root| Path::new(root).canonicalize().is_ok_and(|root| folder.starts_with(root))))
        .ok_or_else(|| denied("git only runs in a DSH conversation folder"))?;
    let failure = |message: &str| Ok(Output { code: 1, stdout: vec![], stderr: message.into() });
    let spawned = Command::new("git")
        .args(&argv)
        .current_dir(cwd)
        .envs([
            ("GIT_LITERAL_PATHSPECS", "1"),
            ("GIT_OPTIONAL_LOCKS", "0"),
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GIT_PAGER", "cat"),
            ("GIT_EXTERNAL_DIFF", ""),
            ("GIT_ASKPASS", ""),
            ("GCM_INTERACTIVE", "never"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn();
    let Ok(mut child) = spawned else { return failure("git could not be started") };
    let (out, err) = (child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let work = async {
        let limit = cap as u64 + 1;
        let (mut out, mut err) = (out.take(limit), err.take(limit));
        let read = tokio::try_join!(out.read_to_end(&mut stdout), err.read_to_end(&mut stderr));
        read.ok().filter(|(out, err)| *out <= cap && *err <= cap)?;
        child.wait().await.ok()
    };
    match tokio::time::timeout(timeout, work).await {
        Ok(Some(status)) => Ok(Output { code: status.code().unwrap_or(1), stdout, stderr }),
        Ok(None) => failure("git answered with more than the output limit"),
        Err(_) => failure("git did not finish in time"),
    }
}

/// Run one phone command in a conversation folder.
pub async fn git(params: &Value, folders: &[String]) -> Result<Value, Fault> {
    let command = words(&params["command"]).ok_or_else(|| denied("not a git command"))?;
    arguments(&command).map_err(denied)?;
    if ["tty", "streamStdin", "streamStdoutStderr"].iter().any(|key| params[key] == true) {
        return Err(denied("streaming is not available"));
    }
    let (timeout, cap) = limits(params);
    Ok(run(&command, params["cwd"].as_str().unwrap_or(""), folders, timeout, cap).await?.json())
}

// The phone sends two fixed shell scripts, whatever the host. Their exact text
// is recognised and answered with reading git calls; the shell never runs.
const BRANCHES: &str = "14c4c9e1481287733dd399473326c75c648339069226c3cfecdbabe7d7d87934";
const DIFF: &str = "ae570abfe66a30a882028df76ef000b1ed543cbf5e4c9d24e49a4d434a58cbe6";
const WRAPPER: &[&str] = &[
    "/bin/bash", "--noprofile", "--norc", "-p", "-c", "printf '\\0'; exec \"$@\"", "codex-workspace-diff", "/bin/bash", "-lc",
];
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

#[derive(Debug, PartialEq)]
pub enum Probe {
    Branches,
    Diff { reference: String, source: String, required: bool, contents: bool, per_file: u64, total: u64 },
}
pub fn probe(command: &Value) -> Option<Probe> {
    let words = words(command)?;
    if let ["/bin/sh", "-lc", script] = words[..] {
        return (digest(script) == BRANCHES).then_some(Probe::Branches);
    }
    if words.len() != 18 || words[..9] != *WRAPPER || digest(words[9]) != DIFF || words[10] != "codex-workspace-diff" {
        return None;
    }
    let [reference, source, required, remote, contents, per_file, total] = words[11..] else { return None };
    let flag = |text: &str| matches!(text, "true" | "false").then_some(text == "true");
    let number = |text: &str| {
        (text.len() <= 7 && text.bytes().all(|byte| byte.is_ascii_digit())).then(|| text.parse().ok()).flatten()
    };
    if reference.len() > 1024 || reference.starts_with('-') || reference.contains(['\0', '\r', '\n']) {
        return None;
    }
    flag(remote)?;
    matches!(source, "branch" | "staged" | "unstaged").then_some(Probe::Diff {
        reference: reference.into(),
        source: source.into(),
        required: flag(required)?,
        contents: flag(contents)?,
        per_file: number(per_file)?,
        total: number(total)?,
    })
}

struct Reader<'a> {
    cwd: String,
    folders: &'a [String],
    ends: Instant,
    cap: usize,
}
impl Reader<'_> {
    async fn git(&self, args: &[&str]) -> Result<Output, Fault> {
        let left = self.ends.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(failed());
        }
        run(&[&["git"], args].concat(), &self.cwd, self.folders, left, self.cap).await
    }
    async fn read(&self, args: &[&str]) -> Result<String, Fault> {
        let output = self.git(args).await?;
        if output.code == 0 { Ok(output.text()) } else { Err(failed()) }
    }
    async fn exists(&self, name: &str) -> Result<bool, Fault> {
        Ok(self.git(&["rev-parse", "--verify", "--quiet", name]).await?.code == 0)
    }
    async fn short(&self, name: &str) -> Result<Option<String>, Fault> {
        let output = self.git(&["symbolic-ref", "--short", name]).await?;
        Ok((output.code == 0).then(|| output.text().trim().to_owned()))
    }
    async fn local_default(&self) -> Result<&'static str, Fault> {
        for name in ["main", "master"] {
            if self.exists(&format!("refs/heads/{name}")).await? {
                return Ok(name);
            }
        }
        Ok("")
    }
    async fn branches(&self, env: &Value) -> Result<String, Fault> {
        let current = self.read(&["branch", "--show-current"]).await?;
        let reference = match self.short("refs/remotes/origin/HEAD").await? {
            Some(name) => name,
            None => self.local_default().await?.into(),
        };
        let preferred = reference.strip_prefix("origin/").unwrap_or(&reference);
        let first = if !preferred.is_empty() && self.exists(&format!("refs/heads/{preferred}")).await? {
            preferred
        } else {
            self.local_default().await?
        };
        let recent = self
            .read(&["for-each-ref", "--sort=-committerdate", "--format=%(refname:short)", "refs/heads"])
            .await?;
        let label = |name: &str| {
            env[format!("CODEX_DRAFT_OUTPUT_{name}")]
                .as_str()
                .filter(|text| text.len() <= 100 && !text.contains(['\0', '\r', '\n', '\t']))
                .ok_or_else(|| denied("invalid branch output label"))
        };
        let mut text = format!("{}\t{}\n{}\t{reference}\n", label("CURRENT")?, current.trim(), label("DEFAULT")?);
        let names = std::iter::once(first).chain(recent.lines().filter(|branch| *branch != first));
        for branch in names.filter(|branch| !branch.is_empty()).take(8) {
            text.push_str(&format!("{}\t{branch}\n", label("BRANCH")?));
        }
        Ok(text)
    }
    /// What a branch's changes are measured against: the ref shown, the base
    /// git compares with, or why there is none.
    async fn comparison(&self, reference: &str, required: bool) -> Result<(String, String, &'static str), Fault> {
        if !self.exists("HEAD").await? {
            return Ok((String::new(), EMPTY_TREE.into(), ""));
        }
        let commit = format!("{reference}^{{commit}}");
        let named = !reference.is_empty() && self.exists(&commit).await?;
        let mut shown = String::new();
        if !required {
            let remotes = self.read(&["remote"]).await?;
            let mut remotes: Vec<&str> = remotes.lines().filter(|name| !name.is_empty()).collect();
            remotes.sort_by_key(|name| *name != "origin");
            'remotes: for remote in remotes {
                let head = self.short(&format!("refs/remotes/{remote}/HEAD")).await?.unwrap_or_default();
                let own = if reference.starts_with(&format!("{remote}/")) { reference } else { "" };
                for name in [head, own.into(), format!("{remote}/main"), format!("{remote}/master")] {
                    if !name.is_empty() && self.exists(&format!("refs/remotes/{name}")).await? {
                        shown = name;
                        break 'remotes;
                    }
                }
            }
        }
        if shown.is_empty() && named {
            shown = reference.into();
        }
        let merge = if shown.is_empty() { None } else { Some(self.git(&["merge-base", "HEAD", &shown]).await?) };
        let base = merge.filter(|merge| merge.code == 0).map(|merge| merge.text().trim().to_owned());
        let failure = match (required, shown.is_empty(), &base) {
            (true, true, _) => "comparisonBranchUnavailable",
            (true, false, None) => "comparisonBranchDoesNotShareHistory",
            _ => "",
        };
        Ok((shown, base.unwrap_or_else(|| "HEAD".into()), failure))
    }
    async fn diff(&mut self, probe: Probe) -> Result<String, Fault> {
        let Probe::Diff { reference, source, required, contents, per_file, total } = probe else {
            return Err(failed());
        };
        let root = self.git(&["rev-parse", "--show-toplevel"]).await?;
        if root.code != 0 {
            return Ok("\0notGitRepository\0".into());
        }
        // Paths are relative to the repository, whose root may lie above the
        // conversation folder; the next call refuses that.
        self.cwd = root.text().trim().into();
        self.git(&["rev-parse", "--show-toplevel"]).await?;
        let mut text = format!("\0git\0{}\0", self.cwd);
        let mut base: Vec<String> = vec![];
        if source == "branch" {
            let (shown, from, failure) = self.comparison(&reference, required).await?;
            if !failure.is_empty() {
                return Ok(format!("\0{}", field("commandFailed", failure)));
            }
            base = vec![from];
            text += &format!("currentBranch\0{}\0", self.short("HEAD").await?.unwrap_or_default());
            let recent = ["for-each-ref", "--count=8", "--sort=-committerdate", "--format=%(refname:short)", "refs/heads"];
            for branch in self.read(&recent).await?.lines().filter(|branch| !branch.is_empty()) {
                text += &format!("recentBranch\0{branch}\0");
            }
            if !shown.is_empty() {
                text += &format!("comparisonRef\0{shown}\0");
            }
        } else if source == "staged" {
            base = vec!["--cached".into()];
        }
        let against: Vec<&str> = base.iter().map(String::as_str).collect();
        let tracked = [&["diff", "--find-renames", "--numstat", "-z"], &against[..], &["--"]].concat();
        // Each part is one numstat listing, and the untracked file it is for.
        let mut parts = vec![(self.read(&tracked).await?, None)];
        if source != "staged" {
            for file in self.read(&["ls-files", "--others", "--exclude-standard", "-z"]).await?.split('\0') {
                let plain = || Path::new(&self.cwd).join(file).symlink_metadata().is_ok_and(|found| found.is_file());
                if file.is_empty() || !plain() {
                    continue;
                }
                let new = self.git(&["diff", "--no-index", "--numstat", "-z", "--", "/dev/null", file]).await?;
                if new.code > 1 {
                    return Err(failed());
                }
                parts.push((new.text().replace("\t\0/dev/null\0", "\t"), Some(file.to_owned())));
            }
        }
        text += &field("trackedNumstat", &parts.iter().map(|(stats, _)| stats.as_str()).collect::<String>());
        if !contents {
            return Ok(text);
        }
        let mut changed = 0;
        let chosen: Vec<_> = parts
            .iter()
            .map(|(stats, file)| {
                let (lines, paths) = small(stats, per_file);
                changed += lines;
                (paths, file)
            })
            .collect();
        let mut diff = String::new();
        for (paths, file) in chosen.iter().filter(|(paths, _)| changed <= total && !paths.is_empty()) {
            let mut args = vec!["diff", "--find-renames", "--src-prefix=a/", "--dst-prefix=b/", "--unified=2"];
            match file {
                Some(file) => args.extend(["--no-index", "--", "/dev/null", file]),
                None => {
                    args.extend(&against);
                    args.push("--");
                    args.extend(paths);
                }
            }
            let part = self.git(&args).await?;
            if part.code > i32::from(file.is_some()) {
                return Err(failed());
            }
            diff += &part.text();
        }
        if !diff.is_empty() {
            text += &field("trackedDiff", &diff);
        }
        Ok(text)
    }
}
fn field(label: &str, value: &str) -> String {
    format!("{label}\0{}\0", STANDARD.encode(value))
}
/// The files of a numstat listing with at most `per_file` changed lines, and
/// how many lines they change together.
fn small(stats: &str, per_file: u64) -> (u64, Vec<&str>) {
    let (mut changed, mut paths, mut entries) = (0, Vec::new(), stats.split('\0'));
    while let Some(entry) = entries.next() {
        let mut fields = entry.splitn(3, '\t');
        let (Some(added), Some(removed), Some(name)) = (fields.next(), fields.next(), fields.next()) else { continue };
        // A rename names no path here; its old and new ones follow.
        let names = if name.is_empty() { vec![entries.next(), entries.next()] } else { vec![Some(name)] };
        let count = added.parse::<u64>().unwrap_or(0) + removed.parse::<u64>().unwrap_or(0);
        if (1..=per_file).contains(&count) {
            changed += count;
            paths.extend(names.into_iter().flatten().filter(|name| !name.is_empty()));
        }
    }
    (changed, paths)
}

/// Answer one of the phone's two scripts. With streaming asked for, the second
/// value is the output to send ahead of the answer.
pub async fn answer(params: &Value, folders: &[String]) -> Result<(Value, Option<Value>), Fault> {
    let found = probe(&params["command"]).ok_or_else(|| denied("unknown phone git probe"))?;
    let streams = params["streamStdoutStderr"] == true;
    let process = params["processId"].as_str().filter(|id| !id.is_empty());
    if params["tty"] == true || params["streamStdin"] == true || streams && process.is_none() {
        return Err(denied("unsupported phone git stream"));
    }
    let (timeout, cap) = limits(params);
    let cwd = params["cwd"].as_str().unwrap_or("").to_owned();
    let mut reader = Reader { cwd, folders, ends: Instant::now() + timeout, cap };
    let text = match found {
        Probe::Branches => reader.branches(&params["env"]).await?,
        diff => reader.diff(diff).await?,
    };
    if text.len() > cap {
        return Err(failed());
    }
    if streams {
        let delta = json!({ "processId": process, "stream": "stdout", "deltaBase64": STANDARD.encode(text), "capReached": false });
        return Ok((json!({ "exitCode": 0, "stdout": "", "stderr": "" }), Some(delta)));
    }
    Ok((json!({ "exitCode": 0, "stdout": text, "stderr": "" }), None))
}

#[cfg(test)]
#[path = "git_tests.rs"]
mod tests;
