use super::*;
use std::fs;

fn repository() -> (tempfile::TempDir, String) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().canonicalize().unwrap().to_str().unwrap().to_owned();
    (root, path)
}
fn setup(cwd: &str, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}
fn fixture(name: &str) -> Value {
    let file = format!("{}/tests/fixtures/phone-git/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
}
fn request(source: &str, contents: &str, reference: &str, required: &str) -> Value {
    let mut command = fixture("diff")["command"].as_array().unwrap()[..11].to_vec();
    command.extend([reference, source, required, "false", contents, "1500", "9000"].map(|part| json!(part)));
    json!({ "command": command })
}
fn fields(value: &Value) -> Vec<String> {
    value["stdout"].as_str().unwrap().split('\0').map(str::to_owned).collect()
}
fn decoded(value: &Value, label: &str) -> String {
    let parts = fields(value);
    let at = parts.iter().position(|part| part == label);
    at.map_or(String::new(), |at| String::from_utf8(STANDARD.decode(&parts[at + 1]).unwrap()).unwrap())
}
async fn ask(mut params: Value, cwd: &str, folders: &[&str]) -> Result<Value, Fault> {
    params["cwd"] = json!(cwd);
    let folders: Vec<String> = folders.iter().map(|folder| (*folder).to_owned()).collect();
    answer(&params, &folders).await.map(|(value, _)| value)
}

#[test]
fn only_reading_subcommands_run() {
    for good in [
        &["git", "status", "--porcelain=v1"][..],
        &["git", "diff", "--numstat", "HEAD"],
        &["git", "--no-pager", "diff", "--", "a b.txt"],
        &["git", "branch", "--show-current"],
        &["git", "remote", "-v"],
        &["/usr/bin/git", "log", "-1"],
        &["git", "symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    ] {
        assert!(arguments(good).is_ok(), "{good:?}");
    }
    for bad in [
        &["git", "push"][..],
        &["git", "checkout", "x"],
        &["git", "branch", "new"],
        &["git", "branch", "-D", "x"],
        &["git", "remote", "add", "x", "y"],
        &["git", "diff", "--output=x"],
        &["git", "diff", "--output", "x"],
        &["git", "diff", "--ext-diff"],
        &["git", "-c", "core.pager=sh", "status"],
        &["git", "show", "--exec=sh"],
        &["git", "config", "user.name", "x"],
        &["git", "symbolic-ref", "HEAD", "refs/heads/x"],
        &["rm", "-rf", "/"],
        &["bash", "-c", "git status"],
        &["git"],
        &[],
        &["git", "status\0"],
    ] {
        assert!(arguments(bad).is_err(), "{bad:?}");
    }
    let argv = arguments(&["git", "diff", "HEAD"]).unwrap();
    assert!(argv.iter().any(|arg| arg == "core.fsmonitor=false") && argv.iter().any(|arg| arg == "--no-ext-diff"));
}

#[tokio::test]
async fn git_runs_only_inside_a_conversation_folder() {
    let (_root, path) = repository();
    setup(&path, &["init", "-q"]);
    fs::write(format!("{path}/a.txt"), "one\n").unwrap();
    setup(&path, &["add", "."]);
    setup(&path, &["commit", "-qm", "one"]);
    fs::write(format!("{path}/a.txt"), "two\n").unwrap();
    fs::create_dir(format!("{path}/sub")).unwrap();
    let folders = [path.clone()];
    let run = |command: Value, cwd: String| {
        let folders = folders.clone();
        async move { git(&json!({ "command": command, "cwd": cwd }), &folders).await }
    };
    let status = run(json!(["git", "status", "--porcelain=v1"]), path.clone()).await.unwrap();
    assert_eq!((&status["exitCode"], status["stdout"].as_str().unwrap().trim()), (&json!(0), "M a.txt"));
    assert!(run(json!(["git", "diff"]), format!("{path}/sub")).await.unwrap()["stdout"].as_str().unwrap().contains("-one\n+two"));
    assert_eq!(run(json!(["git", "rev-parse", "--verify", "--quiet", "nothing"]), path.clone()).await.unwrap()["exitCode"], 1);
    for cwd in ["/", "/Documents/made-up", "relative", ""] {
        let error = run(json!(["git", "status"]), cwd.into()).await.unwrap_err();
        assert!(error.message().contains("conversation folder"), "{cwd}");
    }
    let tty = json!({ "command": ["git", "status"], "cwd": path, "tty": true });
    assert!(git(&tty, &folders).await.unwrap_err().message().contains("streaming"));
    let small = json!({ "command": ["git", "diff"], "cwd": path, "outputBytesCap": 5 });
    assert_eq!(git(&small, &folders).await.unwrap()["exitCode"], 1);
}

#[test]
fn the_home_question_is_answered_without_running_anything() {
    let line = ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", "(Resolve-Path -LiteralPath $HOME).Path"];
    assert_eq!(home_answer(&json!(line), "/Users/me").unwrap()["stdout"], "/Users/me\r\n");
    for at in 0..5 {
        let mut other = line.map(str::to_owned);
        other[at].push_str("; calc");
        assert!(home_answer(&json!(other), "/Users/me").is_none());
        assert!(home_answer(&json!(line[..at]), "/Users/me").is_none());
    }
    assert!(home_answer(&Value::Null, "/Users/me").is_none());
}

#[test]
fn only_the_captured_scripts_are_recognised() {
    let (branches, diff) = (fixture("branches")["command"].clone(), fixture("diff")["command"].clone());
    assert_eq!(probe(&branches), Some(Probe::Branches));
    assert!(matches!(probe(&diff), Some(Probe::Diff { .. })));
    let changed = |command: &Value, at: usize, text: &str| {
        let mut command = command.clone();
        command[at] = json!(text);
        command
    };
    let script = format!("{}\ncalc", branches[2].as_str().unwrap());
    let pushes = diff[9].as_str().unwrap().replace("git diff", "git push");
    for command in [
        changed(&branches, 2, &script),
        changed(&diff, 9, &pushes),
        changed(&diff, 5, "exec \"$@\""),
        request("unstaged", "true", "--output=oops", "false")["command"].clone(),
        request("unknown", "true", "", "false")["command"].clone(),
        request("staged", "yes", "", "false")["command"].clone(),
        json!(["bash", "-c", "git status"]),
        Value::Null,
    ] {
        assert_eq!(probe(&command), None, "{command}");
    }
}

#[tokio::test]
async fn the_scripts_report_every_view_and_change_nothing() {
    let (_root, path) = repository();
    let write = |name: &str, text: &str| fs::write(format!("{path}/{name}"), text).unwrap();
    setup(&path, &["init", "-q", "-b", "main"]);
    write("tracked.txt", "base\n");
    setup(&path, &["add", "."]);
    setup(&path, &["commit", "-qm", "base"]);
    setup(&path, &["checkout", "-qb", "feature"]);
    write("committed.txt", "committed\n");
    setup(&path, &["add", "."]);
    setup(&path, &["commit", "-qm", "feature"]);
    write("staged.txt", "staged\n");
    setup(&path, &["add", "."]);
    write("tracked.txt", "working\n");
    write("新 file.txt", "new\n");
    let before = setup(&path, &["status", "--porcelain=v1", "-z"]);
    let index = fs::read(format!("{path}/.git/index")).unwrap();
    let run = |params: Value| ask(params, &path, std::slice::from_ref(&path).iter().map(String::as_str).collect::<Vec<_>>().leak());

    let branches = run(fixture("branches")).await.unwrap();
    assert_eq!(branches["stdout"], "CURRENT\tfeature\nDEFAULT\tmain\nBRANCH\tmain\nBRANCH\tfeature\n");
    let unstaged = run(request("unstaged", "true", "", "false")).await.unwrap();
    let (stats, diff) = (decoded(&unstaged, "trackedNumstat"), decoded(&unstaged, "trackedDiff"));
    assert!(stats.contains("1\t1\ttracked.txt\0") && stats.contains("1\t0\t新 file.txt\0") && !stats.contains("staged.txt"), "{stats:?}");
    assert!(diff.contains("-base\n+working") && diff.contains("+new"));
    let staged = decoded(&run(request("staged", "true", "", "false")).await.unwrap(), "trackedDiff");
    assert!(staged.contains("+staged") && !staged.contains("working") && !staged.contains("新 file"));
    let branch = run(request("branch", "true", "main", "true")).await.unwrap();
    let diff = decoded(&branch, "trackedDiff");
    assert!(fields(&branch).contains(&"main".into()) && ["+committed", "+staged", "+new"].iter().all(|line| diff.contains(line)));
    let missing = run(request("branch", "true", "missing", "true")).await.unwrap();
    assert_eq!(decoded(&missing, "commandFailed"), "comparisonBranchUnavailable");

    let mut streamed = request("unstaged", "true", "", "false");
    streamed["cwd"] = json!(path);
    streamed["streamStdoutStderr"] = json!(true);
    assert!(answer(&streamed, &[path.clone()]).await.is_err());
    streamed["processId"] = json!("ios-probe");
    let (value, delta) = answer(&streamed, &[path.clone()]).await.unwrap();
    let delta = delta.unwrap();
    assert_eq!((&value["stdout"], &delta["processId"]), (&json!(""), &json!("ios-probe")));
    assert_eq!(STANDARD.decode(delta["deltaBase64"].as_str().unwrap()).unwrap(), unstaged["stdout"].as_str().unwrap().as_bytes());

    assert_eq!(setup(&path, &["status", "--porcelain=v1", "-z"]), before);
    assert_eq!(fs::read(format!("{path}/.git/index")).unwrap(), index);
    let mut small = request("unstaged", "true", "", "false");
    small["outputBytesCap"] = json!(1);
    assert!(run(small).await.is_err());
}

#[tokio::test]
async fn a_folder_without_git_and_folders_outside_are_told_apart() {
    let (_base, base) = repository();
    let [root, alias, outside] = ["repository", "alias", "outside"].map(|name| format!("{base}/{name}"));
    let diff = || request("unstaged", "true", "", "false");
    for folder in [&root, &outside, &format!("{root}/sub")] {
        fs::create_dir(folder).unwrap();
    }
    assert_eq!(ask(diff(), &outside, &[&outside]).await.unwrap()["stdout"], "\0notGitRepository\0");
    std::os::unix::fs::symlink(&root, &alias).unwrap();
    std::os::unix::fs::symlink(&outside, format!("{root}/escape")).unwrap();
    setup(&root, &["init", "-q", "-b", "main"]);
    fs::write(format!("{root}/new.txt"), "new\n").unwrap();
    for (cwd, allowed) in [(&alias, &alias), (&root, &alias), (&alias, &root)] {
        assert!(decoded(&ask(diff(), cwd, &[allowed]).await.unwrap(), "trackedDiff").contains("+new"));
    }
    let (escape, sub, missing) = (format!("{root}/escape"), format!("{root}/sub"), format!("{base}/missing"));
    for (cwd, allowed) in [(&outside, &root), (&escape, &root), (&sub, &sub), (&root, &missing)] {
        let error = ask(diff(), cwd, &[allowed]).await.unwrap_err();
        assert!(error.message().contains("conversation folder"), "{cwd}");
    }
}
