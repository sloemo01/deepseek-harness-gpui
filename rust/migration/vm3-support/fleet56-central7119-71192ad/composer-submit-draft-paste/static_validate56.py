#!/usr/bin/env python3
"""Exact-commit static validation for fleet56 lane composer-submit-draft-paste.

All candidate content is read through `git show 71192adb...:path`; mutable checkout
content is never used as candidate evidence. Outputs are deliberately small source
excerpts plus JSON evidence; no binaries or runtime state are copied.
"""
import datetime
import hashlib
import json
import os
import pathlib
import subprocess

COMMIT = "71192adb8480ad4c6102f808a241edc620829e61"
FLEET55 = "973e20525b92dc7cd03d9f693c4dac30531dc9eb"
RUST = "/Users/devin/repos/deepseek-harness-gpui"
ORACLE = pathlib.Path("/Users/devin/repos/deepseek-harness")
ART = pathlib.Path("/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/composer-submit-draft-paste")
EX = ART / "excerpts"
LOG = ART / "logs"
EX.mkdir(parents=True, exist_ok=True)
LOG.mkdir(parents=True, exist_ok=True)
COMMANDS_LOG = LOG / "commands-executed.jsonl"
COMMANDS_LOG.write_text("")


def utc():
    return datetime.datetime.now(datetime.UTC).isoformat().replace("+00:00", "Z")


def record_command(cmd, cwd, returncode):
    with COMMANDS_LOG.open("a") as f:
        f.write(json.dumps({"utc": utc(), "cmd": cmd, "cwd": str(cwd) if cwd else None, "returncode": returncode}, sort_keys=True) + "\n")


def run(cmd, cwd=None, check=True):
    r = subprocess.run(cmd, cwd=cwd, text=True, capture_output=True)
    record_command(cmd, cwd, r.returncode)
    if check and r.returncode:
        raise RuntimeError(f"{cmd}: {r.stderr}")
    return r.stdout


def gitshow(path, commit=COMMIT):
    return run(["git", "show", f"{commit}:{path}"], cwd=RUST)


def sha_text(text):
    return hashlib.sha256(text.encode()).hexdigest()


def sha_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def line_no(content, needle, occurrence=1):
    count = 0
    for n, line in enumerate(content.splitlines(), 1):
        if needle in line:
            count += 1
            if count == occurrence:
                return n
    return None


def write_excerpt(name, content, ranges):
    lines = content.splitlines()
    rows, seen = [], set()
    for a, b in ranges:
        for n in range(max(1, a), min(b, len(lines)) + 1):
            if n not in seen:
                rows.append((n, lines[n - 1]))
                seen.add(n)
    text = "".join(f"{n}\t{line}\n" for n, line in rows)
    (EX / name).write_text(text)
    return text


files = {
    "main": "rust/apps/dsh-gpui/src/main.rs",
    "input_bar": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs",
    "composer_view": "rust/crates/ui-prelude/src/composer_view.rs",
    "draft_state": "rust/crates/client/ui-core/src/composer/draft_state.rs",
    "input_facade": "rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs",
    "rich_runtime": "rust/crates/client/ui-conversation/src/units/u121b/runtime.rs",
    "stores": "rust/crates/client/ui-conversation/src/units/u125a/stores.rs",
    "session": "rust/crates/api/session-controller/src/units/u003/session.rs",
}
contents = {k: gitshow(p) for k, p in files.items()}
main = contents["main"]
ib = contents["input_bar"]
cv = contents["composer_view"]
ds = contents["draft_state"]

pos = {
    "command_submit_call": line_no(main, "this.execute_command_line(line, true, cx);"),
    "execute_command_line": line_no(main, "fn execute_command_line"),
    "command_preclear": line_no(main, 'input.set_draft(Draft::new(""), cx);', 2),
    "command_remote_call": line_no(main, "session.command(line).await"),
    "ordinary_begin": line_no(main, "runtime.begin_text_submission("),
    "ordinary_exact_equality": line_no(main, "if admitted && this.composer_draft_text(cx) == draft_text"),
    "ordinary_clear": line_no(main, 'input.set_draft(Draft::new(""), cx);', 3),
    "begin_text_submission_impl": line_no(main, "fn begin_text_submission"),
    "install_session_runtime": line_no(main, "fn install_session_runtime"),
    "reset_session": line_no(main, "fn reset_session(&mut self"),
    "reset_session_with_preset": line_no(main, "fn reset_session_with_preset"),
    "select_workspace_session": line_no(main, "fn select_workspace_session"),
    "draft_rev_zero": line_no(main, "draft_rev: 0"),
    "composer_paste": line_no(cv, '"v" if shortcut'),
    "draft_insert": line_no(ds, "pub fn insert"),
    "inputbar_machine_busy": line_no(ib, "let machine_busy = matches!"),
    "inputbar_editable": line_no(ib, "let editable = live && !locked && !machine_busy;"),
    "inputbar_can_submit": line_no(ib, "input.set_can_submit"),
}

# Exact candidate excerpts, small enough to artifact.
write_excerpt("candidate-main-command-submit-routing.txt", main, [(pos["command_submit_call"] - 14, pos["command_submit_call"] + 6)])
write_excerpt("candidate-main-execute-command.txt", main, [(pos["execute_command_line"] - 1, pos["execute_command_line"] + 22)])
write_excerpt("candidate-main-ordinary-admission.txt", main, [(pos["ordinary_begin"] - 8, pos["ordinary_clear"] + 8)])
write_excerpt("candidate-main-local-echo.txt", main, [(pos["begin_text_submission_impl"], pos["begin_text_submission_impl"] + 58)])
write_excerpt("candidate-main-session-drafts.txt", main, [
    (pos["install_session_runtime"], pos["install_session_runtime"] + 66),
    (pos["reset_session"], pos["reset_session_with_preset"] + 18),
    (pos["select_workspace_session"], pos["select_workspace_session"] + 23),
])
write_excerpt("candidate-main-input-facts.txt", main, [(pos["draft_rev_zero"] - 7, pos["draft_rev_zero"] + 14)])
write_excerpt("candidate-input-bar.txt", ib, [(1, 28), (101, 125), (152, 172), (477, 500), (542, 633), (720, 735), (851, 879)])
write_excerpt("candidate-composer-view.txt", cv, [(15, 45), (60, 80), (90, 125), (155, 214), (300, 333)])
write_excerpt("candidate-draft-state.txt", ds, [(18, 34), (161, 178), (250, 294)])
write_excerpt("candidate-session-command.txt", contents["session"], [(648, 670)])
write_excerpt("candidate-rich-runtime-sanitizer.txt", contents["rich_runtime"], [(18, 28), (548, 615), (890, 898)])
write_excerpt("candidate-input-facade-paste.txt", contents["input_facade"], [(1155, 1175)])
write_excerpt("candidate-conversation-stores.txt", contents["stores"], [(1, 125)])

oracle_head = run(["git", "rev-parse", "HEAD"], cwd=ORACLE).strip()
def read_oracle(p):
    return (ORACLE / p).read_text()

oracle_specs = [
    ("oracle-machine.txt", "packages/client/ui-conversation/src/client/input/machine.ts", [(1, 15), (131, 153), (185, 216)]),
    ("oracle-inputbar-editable.txt", "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx", [(162, 171)]),
    ("oracle-contenteditable.txt", "packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx", [(34, 42)]),
    ("oracle-viewbinding-paste-gate.txt", "packages/client/ui-conversation/src/client/input/editor/view-binding.ts", [(165, 168)]),
    ("oracle-runtime-paste.txt", "packages/client/ui-conversation/src/client/input/editor/runtime.ts", [(41, 55), (245, 267)]),
    ("oracle-keymap-paste-files.txt", "packages/client/ui-conversation/src/client/input/editor/keymap.ts", [(342, 358)]),
    ("oracle-file-intake.txt", "packages/client/ui-conversation/src/client/input/file-intake.ts", [(1, 40)]),
    ("oracle-facade-submit-persistence.txt", "packages/client/ui-conversation/src/client/input/facade.ts", [(336, 349), (721, 731), (801, 814), (911, 950)]),
    ("oracle-conversation-store.txt", "packages/client/ui-conversation/src/client/contract/views.ts", [(18, 26)]),
    ("oracle-stores.txt", "packages/client/ui-conversation/src/client/stores.ts", [(18, 35)]),
    ("oracle-default-views-persistence.txt", "packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx", [(7, 32)]),
    ("oracle-input-matrix-tests.txt", "packages/client/ui-conversation/tests/input-matrix.client.spec.tsx", [(159, 170), (315, 355)]),
    ("oracle-input-bar-paste-test.txt", "packages/client/ui-conversation/tests/input-bar.client.spec.tsx", [(611, 627)]),
]
for name, p, ranges in oracle_specs:
    write_excerpt(name, read_oracle(p), ranges)

# Mechanical delta evidence against the immediate complete fleet55 baseline.
diff_names = run(["git", "diff", "--name-status", FLEET55, COMMIT, "--"] + list(files.values()), cwd=RUST)
(LOG / "fleet55-to-candidate-lane-files-name-status.txt").write_text(diff_names)
lane_diff = run(["git", "diff", FLEET55, COMMIT, "--"] + list(files.values()), cwd=RUST)
(LOG / "fleet55-to-candidate-lane-files.diff.txt").write_text(lane_diff)
terms = ["execute_command_line", "begin_text_submission", "composer_draft_text", "InputPhase", "Draft::new", "set_draft", "command_with_attachments", "draft_rev", "ComposerInput", "paste", "machine_busy", "editable", "PasteFiles", "PasteImages", "Clipboard"]
relevant_diff_lines = [l for l in lane_diff.splitlines() if l.startswith(("+", "-")) and not l.startswith(("+++", "---")) and any(t in l for t in terms)]
(LOG / "fleet55-to-candidate-relevant-diff-lines.txt").write_text("\n".join(relevant_diff_lines) + "\n")
usage_u125a = run(["git", "grep", "-n", "-E", "u125a|create_conversation_store|read_conversation_draft", COMMIT, "--", "rust/apps/dsh-gpui", "rust/crates/client/ui-conversation/src"], cwd=RUST, check=False)
(LOG / "candidate-u125a-usage.txt").write_text(usage_u125a)
usage_sanitizer = run(["git", "grep", "-n", "sanitize_external_text", COMMIT, "--", "rust/**/*.rs"], cwd=RUST, check=False)
(LOG / "candidate-sanitizer-usage.txt").write_text(usage_sanitizer)

file_hash_rows = []
for k, p in files.items():
    old = run(["git", "show", f"{FLEET55}:{p}"], cwd=RUST, check=False)
    file_hash_rows.append({
        "path": p,
        "candidate_sha256": sha_text(contents[k]),
        "fleet55_sha256": sha_text(old) if old else None,
        "byte_identical_to_fleet55": bool(old) and sha_text(old) == sha_text(contents[k]),
    })

exec_start = main.find("fn execute_command_line")
exec_end = main.find("\n    fn handle_command_menu_key", exec_start)
exec_block = main[exec_start:exec_end]
main_lines = main.splitlines()
install_body = "\n".join(main_lines[pos["install_session_runtime"] - 1:pos["install_session_runtime"] + 66])
select_body = "\n".join(main_lines[pos["select_workspace_session"] - 1:pos["select_workspace_session"] + 23])
session_switch_no_draft = all(term not in install_body for term in ["set_draft", "read_conversation_draft", "create_conversation_store", "composer_entity", "composer_draft_text"]) and all(term not in select_body for term in ["set_draft", "read_conversation_draft", "create_conversation_store", "composer_entity", "composer_draft_text"])

checks = []
def check(cid, description, positive, detail):
    checks.append({"id": cid, "description": description, "evidence_positive": bool(positive), "detail": detail})

check("machine-busy-derived", "InputBar derives machineBusy/editable for adjudicating/submitting/sending", "let editable = live && !locked && !machine_busy;" in ib, f"input_bar.rs:{pos['inputbar_machine_busy']}-{pos['inputbar_editable']}")
check("composer-input-no-editable-gate", "ComposerInput document has no editable/read-only state gate", "editable" not in cv and "readonly" not in cv.lower(), "composer_view.rs contains no editable/readonly occurrences")
check("paste-no-machine-gate", "Live paste mutation lacks machineBusy/locked refusal", '"v" if shortcut' in cv and "machineBusy" not in cv and "machine_busy" not in cv and "locked" not in cv, f"composer_view.rs:{pos['composer_paste']}")
check("paste-no-placeholder-strip", "Integrated paste/Draft.insert does not strip U+FFFC or U+E100..U+E11D", "\\u{fffc}" not in ds and "E100" not in ds and "FFFC" not in ds, f"draft_state.rs:{pos['draft_insert']}")
check("paste-text-only", "Live paste consumes only ClipboardItem.text and has no file/image intake event", "ClipboardEntry" not in cv and ".entries()" not in cv and "PasteFiles" not in ib and "PasteImages" not in ib, f"composer_view.rs:{pos['composer_paste']}-{pos['composer_paste']+3}; input_bar.rs:479-496")
check("ordinary-clear-exact-equality", "Accepted ordinary submission clears only if current mutable draft exactly equals frozen original", "this.composer_draft_text(cx) == draft_text" in main, f"main.rs:{pos['ordinary_exact_equality']}")
check("command-clears-before-await", "Recognized command draft is cleared before commands/execute settles", exec_block.find('Draft::new("")') != -1 and exec_block.find('Draft::new("")') < exec_block.find("session.command(line).await"), f"main.rs:{pos['command_preclear']} before {pos['command_remote_call']}")
check("command-no-failure-restore", "Command error arm publishes error only and cannot restore draft/claim", "runtime.error = Some(error.to_string())" in exec_block and "set_draft" not in exec_block[exec_block.find("if let Err"):], f"main.rs:{pos['execute_command_line']}-{pos['execute_command_line']+22}")
check("command-ignores-ok-false", "Command path treats Ok(false) as success because only Err is handled", "if let Err(error) = session.command(line).await" in exec_block and "Ok(false)" not in exec_block, f"main.rs:{pos['command_remote_call']}")
check("command-no-attachments-or-submitting-phase", "Command path uses command(), not command_with_attachments(), and never enters InputPhase::Submitting", "session.command(line).await" in exec_block and "command_with_attachments" not in exec_block and "InputPhase" not in exec_block, f"main.rs:{pos['execute_command_line']}-{pos['execute_command_line']+22}; session.rs:652-670")
check("draft-store-not-integrated", "GPUI shell does not use converted per-session u125a draft store", "u125a" not in main and "create_conversation_store" not in main and "read_conversation_draft" not in main, "main.rs has no u125a/create_conversation_store/read_conversation_draft occurrence")
check("draft-revision-hardcoded-zero", "Live InputBar facts hard-code draft_rev to zero", "draft_rev: 0" in main, f"main.rs:{pos['draft_rev_zero']}")
check("session-switch-no-draft-handoff", "install_session_runtime/select_workspace_session replace runtime/window but perform no composer draft save or restore", session_switch_no_draft, "excerpts/candidate-main-session-drafts.txt")
check("fleet55-main-relevant-composer-logic-unchanged", "Diff from fleet55 central973e contains no lane-relevant composer submit/paste/draft logic hunks", len([l for l in relevant_diff_lines if "write_to_clipboard(ClipboardItem::new_string(text.to_owned()))" not in l]) == 0, "logs/fleet55-to-candidate-relevant-diff-lines.txt")

manifest_path = pathlib.Path("/Users/devin/dsh-fleet56-runtime/build-manifest.json")
binary_verification = {"manifest_present": manifest_path.exists(), "verified_at": utc()}
if manifest_path.exists():
    manifest = json.loads(manifest_path.read_text())
    binary = pathlib.Path("/Users/devin/dsh-fleet56-runtime/dsh-gpui")
    binary_verification.update({
        "manifest_candidate_commit": manifest.get("candidate_commit"),
        "candidate_commit_matches": manifest.get("candidate_commit") == COMMIT,
        "binary_built_at": manifest.get("built_at"),
        "binary_path": str(binary),
        "binary_exists": binary.exists(),
    })
    if binary.exists():
        st = binary.stat()
        binary_verification.update({
            "binary_sha256": sha_file(binary),
            "manifest_sha256": manifest["files"]["dsh-gpui"]["sha256"],
            "sha256_matches": sha_file(binary) == manifest["files"]["dsh-gpui"]["sha256"],
            "binary_mtime_epoch": st.st_mtime,
            "binary_mtime_local": datetime.datetime.fromtimestamp(st.st_mtime).isoformat(),
            "manifest_mtime": manifest["files"]["dsh-gpui"]["mtime"],
        })
(ART / "binary-verification.json").write_text(json.dumps(binary_verification, indent=2, sort_keys=True) + "\n")

lock = pathlib.Path("/tmp/dsh56-runtime-lock")
lock_state = {"present": lock.exists(), "checked_at": utc()}
if lock.exists():
    lock_state["owner"] = (lock / "owner").read_text(errors="replace") if (lock / "owner").exists() else ""
    pid_text = (lock / "pid").read_text(errors="replace").strip() if (lock / "pid").exists() else ""
    lock_state["pid"] = pid_text
    if pid_text.isdigit():
        ps = subprocess.run(["ps", "-p", pid_text, "-o", "pid=,etime=,args="], text=True, capture_output=True)
        record_command(["ps", "-p", pid_text, "-o", "pid=,etime=,args="], None, ps.returncode)
        lock_state["owner_process"] = ps.stdout.strip()
        lock_state["owner_process_running"] = bool(ps.stdout.strip())
(ART / "runtime-lock-state-static-phase.json").write_text(json.dumps(lock_state, indent=2, sort_keys=True) + "\n")

analysis = {
    "generated_utc": utc(),
    "candidate_commit": COMMIT,
    "fleet55_baseline_commit": FLEET55,
    "oracle_head": oracle_head,
    "positions": pos,
    "checks": checks,
    "file_hashes": file_hash_rows,
    "lane_relevant_diff_line_count_excluding_known_question_copy": len([l for l in relevant_diff_lines if "write_to_clipboard(ClipboardItem::new_string(text.to_owned()))" not in l]),
    "known_irrelevant_clipboard_diff_lines": [l for l in relevant_diff_lines if "write_to_clipboard(ClipboardItem::new_string(text.to_owned()))" in l],
    "binary_verification": binary_verification,
    "runtime_lock_state_static_phase": lock_state,
}
(ART / "static-analysis.json").write_text(json.dumps(analysis, indent=2, sort_keys=True) + "\n")
print(json.dumps({"ok": True, "checks": len(checks), "artifact_dir": str(ART)}, sort_keys=True))
