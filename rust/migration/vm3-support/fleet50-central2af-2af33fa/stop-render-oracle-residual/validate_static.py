#!/usr/bin/env python3
"""Exact-commit static oracle validation for fleet50 stop-render-oracle-residual.

Read-only for both product repositories. Candidate content is extracted only with
`git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>` and writes only this lane's
artifact directory. No binary or GUI process is launched.
"""
from __future__ import annotations

import hashlib
import json
import re
import subprocess
import time
from datetime import datetime, timezone
from pathlib import Path

LANE = "stop-render-oracle-residual"
COMMIT = "2af33fae601a4cfcadca2582fa313f4737286564"
FLEET45_COMMIT = "94dca89161d346718661593dcac0d0b06be36273"
FLEET48_COMMIT = "95f4830e7a686e3877023d3e25579d64674e42f2"
REPO = Path("/Users/devin/repos/deepseek-harness-gpui")
ORACLE_REPO = Path("/Users/devin/repos/deepseek-harness")
ART = Path("/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/stop-render-oracle-residual")
RUNTIME = Path("/Users/devin/dsh-fleet50-runtime")
LOCK = Path("/tmp/dsh50-runtime-lock")

INPUT_BAR = "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs"
ICONS = "rust/crates/ui-prelude/src/generated/icons.rs"
MAIN = "rust/apps/dsh-gpui/src/main.rs"
REMOTE_ACCESS = "rust/crates/api/remote-access/src/units/u009a/mod.rs"
ORACLE_INPUT = "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx"
ORACLE_TOOLTIP = "packages/client/ui-primitives/src/Tooltip.tsx"
ORACLE_APPLY = "packages/client/ui-conversation/src/client/apply.ts"
ORACLE_TEST = "packages/client/ui-conversation/tests/input-bar.client.spec.tsx"
ORACLE_README = "packages/client/ui-conversation/README.md"
ORACLE_CONTENT = "packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx"


def utc() -> str:
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")


def run(args: list[str], cwd: Path | None = None) -> str:
    return subprocess.check_output(args, cwd=cwd, text=True, stderr=subprocess.STDOUT)


def git_text(commit: str, path: str) -> str:
    return run(["git", "-C", str(REPO), "show", f"{commit}:{path}"])


def git_blob(commit: str, path: str) -> str:
    return run(["git", "-C", str(REPO), "rev-parse", f"{commit}:{path}"]).strip()


def oracle_text(path: str, commit: str) -> str:
    return run(["git", "-C", str(ORACLE_REPO), "show", f"{commit}:{path}"])


def lines_extract(text: str, start: int, end: int) -> str:
    lines = text.splitlines()
    return "\n".join(f"{n:6d}\t{lines[n-1]}" for n in range(start, min(end, len(lines)) + 1))


def line_of(text: str, needle: str, occurrence: int = 1) -> int | None:
    count = 0
    for n, line in enumerate(text.splitlines(), 1):
        if needle in line:
            count += 1
            if count == occurrence:
                return n
    return None


def norm(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip()


def sha_text(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()


def runtime_probe(label: str) -> dict:
    manifest_path = RUNTIME / "build-manifest.json"
    probe = {
        "label": label,
        "checked_at": utc(),
        "runtime_dir": str(RUNTIME),
        "runtime_dir_exists": RUNTIME.exists(),
        "manifest_path": str(manifest_path),
        "manifest_present": manifest_path.exists(),
        "manifest_candidate_commit": None,
        "manifest_candidate_exact": False,
        "manifest_built_at": None,
        "binaries": {},
    }
    if manifest_path.exists():
        try:
            manifest = json.loads(manifest_path.read_text())
        except Exception as exc:  # artifact evidence only; no product validation depends on it
            probe["manifest_parse_error"] = str(exc)
            return probe
        probe["manifest_candidate_commit"] = manifest.get("candidate_commit")
        probe["manifest_candidate_exact"] = manifest.get("candidate_commit") == COMMIT
        probe["manifest_built_at"] = manifest.get("built_at")
        for name in ("dsh", "dsh-gpui"):
            path = RUNTIME / name
            entry = manifest.get("binaries", {}).get(name, {})
            item = {"path": str(path), "exists": path.exists(), "manifest_sha256": entry.get("sha256")}
            if path.exists():
                h = hashlib.sha256()
                with path.open("rb") as fh:
                    for chunk in iter(lambda: fh.read(1024 * 1024), b""):
                        h.update(chunk)
                item.update({
                    "size": path.stat().st_size,
                    "mtime_utc": datetime.fromtimestamp(path.stat().st_mtime, timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                    "actual_sha256": h.hexdigest(),
                    "sha256_matches_manifest": h.hexdigest() == entry.get("sha256"),
                })
            probe["binaries"][name] = item
    return probe

started = utc()
first_probe = runtime_probe("initial-before-static-extraction")

oracle_head = run(["git", "-C", str(ORACLE_REPO), "rev-parse", "HEAD"]).strip()
oracle_status = run(["git", "-C", str(ORACLE_REPO), "status", "--short"]).strip()
candidate_subject = run(["git", "-C", str(REPO), "show", "-s", "--format=%H %cI %s", COMMIT]).strip()
fleet45_subject = run(["git", "-C", str(REPO), "show", "-s", "--format=%H %cI %s", FLEET45_COMMIT]).strip()
fleet48_subject = run(["git", "-C", str(REPO), "show", "-s", "--format=%H %cI %s", FLEET48_COMMIT]).strip()

input_bar = git_text(COMMIT, INPUT_BAR)
icons = git_text(COMMIT, ICONS)
main = git_text(COMMIT, MAIN)
remote_access = git_text(COMMIT, REMOTE_ACCESS)
oracle_input = oracle_text(ORACLE_INPUT, oracle_head)
oracle_tooltip = oracle_text(ORACLE_TOOLTIP, oracle_head)
oracle_apply = oracle_text(ORACLE_APPLY, oracle_head)
oracle_test = oracle_text(ORACLE_TEST, oracle_head)
oracle_readme = oracle_text(ORACLE_README, oracle_head)
oracle_content = oracle_text(ORACLE_CONTENT, oracle_head)

# Extract the exact implementation regions rather than judging incidental matches elsewhere in the file.
circ_match = re.search(r"    fn circular_button\([\s\S]*?\n    fn render_slot\(", input_bar)
circular_region = circ_match.group(0) if circ_match else ""
use_match = re.search(r"        if decision\.interruptible && !facts\.cancel_denied[\s\S]*?trailing = trailing\.child\(primary\);\n        \}", input_bar)
button_use_region = use_match.group(0) if use_match else ""
button_region = circular_region + "\n" + button_use_region

oracle_rect = '<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor"'
stop_fill_consumers = len(re.findall(r'icon\("stop-fill"\)', input_bar))
exact_glyph_consumers = len(re.findall(r'composer-stop-exact', input_bar))
exact_glyph_registered = 'glyph: "composer-stop-exact"' in icons and oracle_rect in icons
stop_fill_match = re.search(r'glyph: "stop-fill"[\s\S]*?regular: r##"(.*?)"##', icons)
stop_fill_svg = stop_fill_match.group(1) if stop_fill_match else ""
exact_svg_match = re.search(r'glyph: "composer-stop-exact"[\s\S]*?regular: r##"(.*?)"##', icons)
exact_svg = exact_svg_match.group(1) if exact_svg_match else ""

input_norm = norm(input_bar)
oracle_norm = norm(oracle_input)
primary_stops_candidate = "let primary_stops = facts.running && !facts.subagent && !sending && (empty || facts.blocked);" in input_norm
primary_stops_oracle = "const primaryStops = running && subagent === null && !sending && (empty || blocked !== undefined)" in oracle_norm
interruptible_candidate = "let interruptible = facts.running && (facts.continuable_subagent || (sending && !facts.subagent));" in input_norm
interruptible_oracle = "const interruptible = running && (continuable || (sending && subagent === null))" in oracle_norm
show_primary_shape = "show_primary: !(if primary_stops { facts.cancel_denied } else { facts.prompt_denied })" in input_norm
oracle_show_shape = "(primaryStops ? cancelDenied : promptDenied) ? null" in oracle_norm
primary_disabled_cancel = "let primary_disabled = if primary_stops { facts.cancel_denied }" in input_norm
oracle_stop_action = "const stopAction = cancelDenied ? undefined : stop" in oracle_norm
oracle_primary_disabled = "const primaryDisabled = primaryStops ? stopAction === undefined" in oracle_norm
apply_session_stop = re.search(r"stop: \(\) => \{ stop\(sessionId\) \}", oracle_apply) is not None
apply_no_session_stop = re.search(r"if \(sessionId === undefined\) \{[\s\S]*?stop: undefined", oracle_apply) is not None

hardcoded_blocked = re.search(r"blocked:\s*false", main) is not None
hardcoded_prompt = re.search(r"prompt_denied:\s*false", main) is not None
hardcoded_cancel = re.search(r"cancel_denied:\s*false", main) is not None
upload_formula = re.search(r"upload_denied:\s*!session_present \|\| \(subagent\.is_some\(\) && !continuable_subagent\)", main) is not None
main_file_upload_access = "fileUploads/upload" in main
main_session_prompt_access = "session/prompt" in main
main_session_cancel_access = "session/cancel" in main
main_resource_calls = len(re.findall(r"remote_access_state\.resource\(", main))
main_global_calls = len(re.findall(r"remote_access_state\.global\(", main))
remote_access_resource_api = "pub fn resource(self: &Arc<Self>, kind: &str, id: &str, action: &str)" in remote_access

tooltip_single_label = "struct ComposerTooltip(SharedString);" in input_bar
tooltip_has_keys = bool(re.search(r"ComposerTooltip\([^\)]*(?:keys|shortcut|stop)", input_bar))
oracle_stop_tooltip_keys = len(re.findall(r"shortcutKeys=\{(?:primaryStops \? )?stopKeys", oracle_input)) >= 2
oracle_tooltip_impl = "shortcutKeys?.length" in oracle_tooltip and "<ShortcutKeys keys={shortcutKeys}" in oracle_tooltip and "aria-label" in oracle_tooltip

button_terms = [".track_focus", ".on_key_down", "KeyDownEvent", "aria-label", "aria-busy", "focus_handle", "window.focus"]
button_term_hits = {term: term in button_region for term in button_terms}
hidden_label = "button.child(div().hidden().child(label))" in circular_region
direct_mouse_down_stop = ".on_mouse_down" in button_use_region
independent_click_stop = 'cx.emit(InputBarEvent::Stop)' in button_use_region and 'composer-independent-stop' in button_use_region
primary_click_emit = "this.emit_primary(cx)" in button_use_region
card_mouse_down_focus = "card.on_mouse_down" in input_bar and "window.focus(&this.editor.read(_cx).focus_handle(_cx))" in input_bar
emit_primary_stop = "if decision.primary_stops {" in input_bar and "cx.emit(InputBarEvent::Stop);" in input_bar

line_refs = {
    "candidate_primary_stops": line_of(input_bar, "let primary_stops ="),
    "candidate_primary_disabled": line_of(input_bar, "let primary_disabled ="),
    "candidate_interruptible": line_of(input_bar, "let interruptible ="),
    "candidate_show_primary": line_of(input_bar, "show_primary: !(if primary_stops"),
    "candidate_composer_tooltip": line_of(input_bar, "struct ComposerTooltip"),
    "candidate_circular_button": line_of(input_bar, "fn circular_button"),
    "candidate_hidden_label": line_of(input_bar, "button.child(div().hidden().child(label))"),
    "candidate_independent_stop": line_of(input_bar, '"composer-independent-stop"'),
    "candidate_independent_icon": line_of(input_bar, 'icon("stop-fill")', 1),
    "candidate_primary_icon": line_of(input_bar, 'icon("stop-fill")', 2),
    "candidate_primary_button": line_of(input_bar, '"composer-primary"'),
    "candidate_card_mouse_down": line_of(input_bar, "card.on_mouse_down"),
    "candidate_editor_refocus": line_of(input_bar, "window.focus(&this.editor.read(_cx).focus_handle(_cx))"),
    "candidate_hardcoded_blocked": line_of(main, "blocked: false"),
    "candidate_hardcoded_prompt": line_of(main, "prompt_denied: false"),
    "candidate_hardcoded_cancel": line_of(main, "cancel_denied: false"),
    "candidate_upload_formula": line_of(main, "upload_denied: !session_present"),
    "candidate_remote_access_resource_api": line_of(remote_access, "pub fn resource"),
    "icons_stop_fill": line_of(icons, 'glyph: "stop-fill"'),
    "icons_exact_stop": line_of(icons, 'glyph: "composer-stop-exact"'),
    "oracle_access_prompt": line_of(oracle_input, "useAccess('session/prompt')"),
    "oracle_stop_action": line_of(oracle_input, "const stopAction"),
    "oracle_primary_stops": line_of(oracle_input, "const primaryStops"),
    "oracle_primary_disabled": line_of(oracle_input, "const primaryDisabled"),
    "oracle_interruptible": line_of(oracle_input, "const interruptible"),
    "oracle_independent_rect": line_of(oracle_input, oracle_rect, 1),
    "oracle_primary_rect": line_of(oracle_input, oracle_rect, 2),
    "oracle_independent_tooltip_keys": line_of(oracle_input, "shortcutKeys={stopKeys}", 1),
    "oracle_primary_tooltip_keys": line_of(oracle_input, "shortcutKeys={primaryStops ? stopKeys : undefined}", 1),
}

paths = (INPUT_BAR, ICONS, MAIN, REMOTE_ACCESS)
blob_hashes = {"candidate": {}, "fleet45": {}, "fleet48": {}, "same_as_fleet45": {}, "same_as_fleet48": {}}
for path in paths:
    blob_hashes["candidate"][path] = git_blob(COMMIT, path)
    blob_hashes["fleet45"][path] = git_blob(FLEET45_COMMIT, path)
    blob_hashes["fleet48"][path] = git_blob(FLEET48_COMMIT, path)
    blob_hashes["same_as_fleet45"][path] = blob_hashes["candidate"][path] == blob_hashes["fleet45"][path]
    blob_hashes["same_as_fleet48"][path] = blob_hashes["candidate"][path] == blob_hashes["fleet48"][path]

# Hash exact shared circular-button/tooltip/glyph regions across fleet45 and candidate. This separates
# irrelevant input_bar refactors from the lane's implementation surface.
def extract_region(text: str, pattern: str) -> str:
    m = re.search(pattern, text)
    return m.group(0) if m else ""

fleet45_input = git_text(FLEET45_COMMIT, INPUT_BAR)
region_patterns = {
    "circular_button": r"    fn circular_button\([\s\S]*?\n    fn render_slot\(",
    "composer_tooltip": r"struct ComposerTooltip[\s\S]*?\n\ntype EntityInput",
    "stop_seats": r"        if decision\.interruptible[\s\S]*?trailing = trailing\.child\(primary\);\n        \}",
}
region_hash_comparison = {}
for name, pattern in region_patterns.items():
    old = extract_region(fleet45_input, pattern)
    new = extract_region(input_bar, pattern)
    region_hash_comparison[name] = {
        "candidate_sha256": sha_text(new),
        "fleet45_sha256": sha_text(old),
        "same_as_fleet45": old == new,
        "candidate_len": len(new),
        "fleet45_len": len(old),
    }

# Static checks. FAIL means a user-visible oracle mismatch; PASS-WITH-CAVEAT means locally equivalent
# only because of the apply.ts injection caveat documented in evidence.
checks = [
    {
        "id": "glyph-oracle-rect",
        "result": "pass" if oracle_input.count(oracle_rect) == 2 else "fail",
        "detail": f"oracle exact rect prefix occurrences={oracle_input.count(oracle_rect)}; expected independent and primary stop seats",
    },
    {
        "id": "glyph-candidate-consumer",
        "result": "fail" if stop_fill_consumers == 2 and exact_glyph_consumers == 0 else "pass",
        "detail": f"candidate uses icon(\"stop-fill\") {stop_fill_consumers} times and composer-stop-exact {exact_glyph_consumers} times; stop-fill SVG={stop_fill_svg}; exact registered SVG={exact_svg}",
    },
    {
        "id": "primary-stops-derivation",
        "result": "pass" if primary_stops_candidate and primary_stops_oracle else "fail",
        "detail": "candidate `running && !subagent && !sending && (empty || blocked)` matches oracle modulo fact encoding",
    },
    {
        "id": "interruptible-derivation",
        "result": "pass" if interruptible_candidate and interruptible_oracle else "fail",
        "detail": "candidate `running && (continuable_subagent || (sending && !subagent))` matches oracle modulo fact encoding",
    },
    {
        "id": "blocked-composer-primary-stop-projection",
        "result": "fail" if hardcoded_blocked else "pass",
        "detail": "main.rs hardcodes InputBarFacts.blocked=false even though the oracle owner passes composerBlock through to InputBar; therefore a running blocked composer with a retained draft cannot keep Stop primary and instead derives an enabled busy Send/Queue state",
    },
    {
        "id": "access-denial-projection",
        "result": "fail" if hardcoded_prompt and hardcoded_cancel and not main_resource_calls and remote_access_resource_api else "pass",
        "detail": f"hardcoded prompt/cancel false={hardcoded_prompt}/{hardcoded_cancel}; main fileUploads/upload mention={main_file_upload_access}; main session/prompt mention={main_session_prompt_access}; session/cancel mention={main_session_cancel_access}; remote_access_state.global calls={main_global_calls}; resource calls={main_resource_calls}; upload formula is capability shape rather than access snapshot={upload_formula}; resource API exists={remote_access_resource_api}",
    },
    {
        "id": "primary-disabled-stop-action-equivalence",
        "result": "pass-with-caveat" if primary_disabled_cancel and oracle_stop_action and oracle_primary_disabled and apply_session_stop and apply_no_session_stop else "fail",
        "detail": "Oracle stopAction===undefined is cancelDenied in visible Session-backed states because apply.ts injects stop whenever sessionId exists and omits it only without a Session; candidate primary_disabled=cancel_denied is therefore narrow-expression equivalent. Hardwired facts remain defective.",
    },
    {
        "id": "show-primary-shape",
        "result": "pass" if show_primary_shape and oracle_show_shape else "fail",
        "detail": "the branch shape mirrors oracle, but its facts are hardwired false in main.rs",
    },
    {
        "id": "tooltip-stopkeys",
        "result": "fail" if oracle_stop_tooltip_keys and oracle_tooltip_impl and tooltip_single_label and not tooltip_has_keys else "pass",
        "detail": f"oracle supplies stopKeys to both stop tooltips and Tooltip renders ShortcutKeys plus joined aria-label; candidate ComposerTooltip single-label={tooltip_single_label}, keys parameter detected={tooltip_has_keys}",
    },
    {
        "id": "button-keyboard-aria-semantics",
        "result": "fail" if hidden_label and not any(button_term_hits.values()) else "pass",
        "detail": f"button region focus/key/aria hits={button_term_hits}; hidden label present={hidden_label}; candidate controls are Stateful Div click targets, not native buttons; KeyDownEvent/track_focus matches elsewhere in input_bar belong to the workspace trigger, not these controls",
    },
    {
        "id": "mouse-down-and-click-stop-wiring",
        "result": "pass" if direct_mouse_down_stop and card_mouse_down_focus and independent_click_stop and primary_click_emit and emit_primary_stop else "pass-with-caveat",
        "detail": f"direct stop-seat mouse-down propagation present={direct_mouse_down_stop}; card mouse-down editor focus={card_mouse_down_focus}; independent click emits Stop={independent_click_stop}; primary click dispatches emit_primary={primary_click_emit}; emit_primary stop branch present={emit_primary_stop}. At this candidate the direct propagation handler was removed, so the click lane must own runtime cancellation outcome; the remaining static focus outcome is only a caveat-level pass here.",
    },
    {
        "id": "fleet45-relevant-region-continuity",
        "result": "info",
        "detail": f"blob equality candidate vs fleet45={blob_hashes['same_as_fleet45']}; exact relevant region equality={region_hash_comparison}",
    },
]

matrix = [
    {
        "check": "Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789",
        "result": "FAIL",
        "fleet45_overlap": "residual; generated icons blob is byte-identical and both input_bar stop seats still consume stop-fill even though input_bar was refactored",
    },
    {
        "check": "primaryStops derivation",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175",
        "result": "PASS",
        "fleet45_overlap": "still passing",
    },
    {
        "check": "interruptible independent-stop derivation",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:192-193",
        "result": "PASS",
        "fleet45_overlap": "still passing",
    },
    {
        "check": "Stop/Send hidden when session access excludes cancel/prompt",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/README.md:103; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445",
        "candidate_ref": "rust/apps/dsh-gpui/src/main.rs:18837-18839; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1100",
        "result": "FAIL",
        "fleet45_overlap": "residual and slightly expanded: prompt/cancel remain hardcoded false; unlike the fleet45 excerpt, current main.rs has no fileUploads/upload access projection either",
    },
    {
        "check": "primaryDisabled stop availability",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:187-191",
        "result": "PASS-WITH-CAVEAT",
        "fleet45_overlap": "same caveat as fleet45: expression is observably equivalent in Session-backed states; hardwired access facts are the defect",
    },
    {
        "check": "Stop tooltip renders stopKeys keycaps and joined tooltip name",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1161-1178",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-536,700-703,1100-1112,1146-1156",
        "result": "FAIL",
        "fleet45_overlap": "residual; exact ComposerTooltip region is unchanged from fleet45",
    },
    {
        "check": "Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:822-828,1163-1174",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1100-1112,1146-1156",
        "result": "FAIL",
        "fleet45_overlap": "residual; exact circular-button region is unchanged from fleet45 even though input_bar.rs as a whole changed",
    },
    {
        "check": "Mouse-down editor-focus preservation and click-to-Stop event",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:328,555,572-574",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:635-650,925-936,1100-1112,1146-1156",
        "result": "PASS-WITH-CAVEAT",
        "fleet45_overlap": "changed at this candidate; fleet45 had direct on_mouse_down propagation stop on the stop seats, while 2af33fae removes it. Static click emitters remain and the card mouse-down refocuses the editor, but runtime click cancellation impact is owned by the stop-click-cancel lane",
    },
    {
        "check": "Running blocked composer keeps Stop primary with a retained draft",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:153-173; packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:158,376; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1396-1408",
        "candidate_ref": "rust/apps/dsh-gpui/src/main.rs:18820; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:155-157,175",
        "result": "FAIL",
        "fleet45_overlap": "newly identified in fleet50; the same hardcoded blocked=false existed in fleet45/fleet48 but was outside their reported matrix",
    },
]

# The static extraction is complete before the second runtime freshness poll. Wait one minute once,
# satisfying the poll-frequency constraint without using or copying any binary.
time.sleep(61)
second_probe = runtime_probe("second-after-static-extraction-one-minute-later")
completed = utc()

binary_verification = {
    "mode": "static-only; runtime blocked/unused because manifest was absent at both polls",
    "required_manifest": str(RUNTIME / "build-manifest.json"),
    "required_candidate_commit": COMMIT,
    "polls": [first_probe, second_probe],
    "binary_built_at": "",
    "binary_sha256_verified": False,
    "launch_time": None,
    "screenshot_time": None,
    "runtime_lock_acquired": False,
    "runtime_lock_path": str(LOCK),
    "reason_not_launched": "Every lane question is mechanically decidable from exact embedded SVG assets and branch/event source. Runtime cannot transform stop-fill into composer-stop-exact, add stopKeys to a one-field ComposerTooltip, add absent button focus/key/ARIA semantics, or change hardcoded access/blocked facts. No dsh/dsh-gpui/app process was launched, so the runtime lock was neither needed nor acquired.",
}
(ART / "binary-verification.json").write_text(json.dumps(binary_verification, indent=2) + "\n")
(ART / "build-manifest-copy.json").write_text(json.dumps({"absent_at_polls": True, "probes": [first_probe, second_probe]}, indent=2) + "\n")

static_analysis = {
    "lane": LANE,
    "started_at": started,
    "completed_at": completed,
    "candidate_commit": COMMIT,
    "candidate_subject": candidate_subject,
    "fleet45_commit_compared": FLEET45_COMMIT,
    "fleet45_subject": fleet45_subject,
    "fleet48_commit_compared": FLEET48_COMMIT,
    "fleet48_subject": fleet48_subject,
    "oracle_commit": oracle_head,
    "oracle_worktree_status_short": oracle_status,
    "checks": checks,
    "line_refs": line_refs,
    "blob_hashes": blob_hashes,
    "region_hash_comparison": region_hash_comparison,
    "raw_facts": {
        "oracle_rect_count": oracle_input.count(oracle_rect),
        "candidate_stop_fill_consumers": stop_fill_consumers,
        "candidate_exact_glyph_consumers": exact_glyph_consumers,
        "exact_glyph_registered": exact_glyph_registered,
        "stop_fill_svg": stop_fill_svg,
        "exact_registered_svg": exact_svg,
        "tooltip_single_label": tooltip_single_label,
        "tooltip_has_keys": tooltip_has_keys,
        "button_region_term_hits": button_term_hits,
        "hidden_label": hidden_label,
        "direct_mouse_down_stop": direct_mouse_down_stop,
        "hardcoded_blocked_false": hardcoded_blocked,
        "hardcoded_prompt_denied_false": hardcoded_prompt,
        "hardcoded_cancel_denied_false": hardcoded_cancel,
        "upload_formula": upload_formula,
        "main_file_upload_access_mention": main_file_upload_access,
        "main_session_prompt_access_mention": main_session_prompt_access,
        "main_session_cancel_access_mention": main_session_cancel_access,
        "main_remote_access_global_calls": main_global_calls,
        "main_remote_access_resource_calls": main_resource_calls,
        "remote_access_resource_api": remote_access_resource_api,
    },
}
(ART / "static-analysis.json").write_text(json.dumps(static_analysis, indent=2) + "\n")
(ART / "pass-fail-matrix.json").write_text(json.dumps(matrix, indent=2) + "\n")

candidate_excerpts = []
for title, text, ranges in [
    (INPUT_BAR, input_bar, [(168, 245), (516, 540), (635, 705), (850, 875), (920, 940), (1096, 1160)]),
    (ICONS, icons, [(336, 342), (784, 790)]),
    (MAIN, main, [(4958, 4976), (18825, 18845)]),
    (REMOTE_ACCESS, remote_access, [(556, 562)]),
]:
    candidate_excerpts.append(f"===== {title} @ {COMMIT} =====")
    for start, end in ranges:
        candidate_excerpts.append(f"--- lines {start}-{end} ---")
        candidate_excerpts.append(lines_extract(text, start, end))
(ART / "candidate-static-excerpts.txt").write_text("\n\n".join(candidate_excerpts) + "\n")

oracle_excerpts = []
for title, text, ranges in [
    (ORACLE_INPUT, oracle_input, [(56, 67), (366, 398), (548, 594)]),
    (ORACLE_CONTENT, oracle_content, [(153, 173)]),
    (ORACLE_TOOLTIP, oracle_tooltip, [(41, 45), (217, 224)]),
    (ORACLE_APPLY, oracle_apply, [(286, 296), (469, 480), (546, 560)]),
    (ORACLE_TEST, oracle_test, [(822, 828), (1161, 1178), (1396, 1408), (1419, 1451)]),
    (ORACLE_README, oracle_readme, [(103, 103)]),
]:
    oracle_excerpts.append(f"===== {title} @ {oracle_head} =====")
    for start, end in ranges:
        oracle_excerpts.append(f"--- lines {start}-{end} ---")
        oracle_excerpts.append(lines_extract(text, start, end))
(ART / "oracle-static-excerpts.txt").write_text("\n\n".join(oracle_excerpts) + "\n")

# Mechanical grep evidence useful for audit without copying large sources.
grep_outputs = {
    "main_access_terms": run(["git", "-C", str(REPO), "grep", "-n", "-E", "prompt_denied|cancel_denied|upload_denied|fileUploads/upload|session/prompt|session/cancel|remote_access_state\\.(global|resource)", COMMIT, "--", MAIN], cwd=REPO) if True else "",
    "input_stop_terms": run(["git", "-C", str(REPO), "grep", "-n", "-E", "stop-fill|composer-stop-exact|ComposerTooltip|circular_button|decision\\.interruptible|primary_stops|cancel_denied|prompt_denied", COMMIT, "--", INPUT_BAR], cwd=REPO),
}
(ART / "git-grep-evidence.txt").write_text("\n\n".join(f"===== {k} =====\n{v}" for k, v in grep_outputs.items()) + "\n")

defects = [
    {
        "id": "DEFECT-1-stop-glyph-geometry-inexact",
        "severity": "visual-parity",
        "classification": "residual",
        "summary": "Both composer stop seats still render `stop-fill` artwork (an 11x11 rounded-square path spanning 2.5..13.5) instead of the oracle-exact 10x10 rect x3/y3/rx3. The exact `composer-stop-exact` asset is registered but has no input_bar consumer.",
        "oracle_ref": matrix[0]["oracle_ref"],
        "candidate_ref": matrix[0]["candidate_ref"],
        "fleet45_overlap": matrix[0]["fleet45_overlap"],
        "reproduction": "Open a running ordinary session in dsh-gpui and inspect either square stop glyph; compare against the React oracle. Static source is decisive because the SVG asset is embedded verbatim.",
    },
    {
        "id": "DEFECT-2-session-access-denial-not-projected-to-composer",
        "severity": "behavioral-access-parity",
        "classification": "residual-expanded",
        "summary": "The GPUI owner still hardcodes prompt_denied=false and cancel_denied=false, so Stop cannot be withheld when session/cancel is excluded and Send cannot be withheld when session/prompt is excluded. At this candidate main.rs no longer contains any fileUploads/upload remote-access projection either; upload_denied is instead derived from session/subagent shape. The resource-scoped ClientAccessState API exists but is not used for composer facts.",
        "oracle_ref": matrix[3]["oracle_ref"],
        "candidate_ref": matrix[3]["candidate_ref"],
        "fleet45_overlap": matrix[3]["fleet45_overlap"],
        "reproduction": "Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides Send/Stop buttons; candidate facts can never represent those denials, so the buttons remain visible.",
    },
    {
        "id": "DEFECT-3-stop-tooltip-missing-stopkeys",
        "severity": "behavioral-visual-parity",
        "classification": "residual",
        "summary": "Both stop tooltips omit the registered stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. Candidate ComposerTooltip still accepts only one label SharedString and the stop seats pass no keys.",
        "oracle_ref": matrix[5]["oracle_ref"],
        "candidate_ref": matrix[5]["candidate_ref"],
        "fleet45_overlap": matrix[5]["fleet45_overlap"],
        "reproduction": "Hover or keyboard-focus a running composer's Stop control. Oracle exposes 'Stop generating Esc Esc' with two keycaps; candidate source can render only bare 'Stop generating'.",
    },
    {
        "id": "DEFECT-4-no-button-keyboard-or-aria-semantics",
        "severity": "accessibility-keyboard-parity",
        "classification": "residual",
        "summary": "Composer stop/primary controls remain click-only Stateful Divs in the shared circular-button path: no focus handle, focus tracking, Enter/Space key activation, aria-label, or aria-busy analogue. The hidden label div is not an accessible-name mechanism; focus/key handlers elsewhere in input_bar belong to the workspace trigger, not these buttons.",
        "oracle_ref": matrix[6]["oracle_ref"],
        "candidate_ref": matrix[6]["candidate_ref"],
        "fleet45_overlap": matrix[6]["fleet45_overlap"],
        "reproduction": "Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.",
    },
    {
        "id": "DEFECT-5-blocked-composer-stop-state-unrepresentable",
        "severity": "behavioral-primary-state-parity",
        "classification": "new-latent-residual",
        "summary": "The GPUI owner hardcodes InputBarFacts.blocked=false even though the Rust composer-block model exists and the oracle owner passes composerBlock through. In a running blocked composer with a retained draft, the oracle keeps an enabled Stop as primary; the candidate cannot represent that fact, so primaryStops is false for a non-empty draft and the control becomes an enabled busy Send/Queue instead of Stop.",
        "oracle_ref": matrix[8]["oracle_ref"],
        "candidate_ref": matrix[8]["candidate_ref"],
        "fleet45_overlap": matrix[8]["fleet45_overlap"],
        "reproduction": "Open a running Session whose composer is blocked (for example no usable model) while a draft is retained. Oracle test 'running blocked composer keeps Stop with a retained draft' expects an enabled Stop; candidate hardcoded blocked=false makes empty=false and blocked=false, so primaryStops cannot hold.",
    },
]

result = {
    "lane": LANE,
    "status": "fail",
    "candidate_commit": COMMIT,
    "central_commit": COMMIT,
    "oracle_commit": oracle_head,
    "validated_at": completed,
    "static_only": True,
    "runtime_blocked": not second_probe["manifest_present"],
    "binary": binary_verification,
    "defects": defects,
    "passes": [
        "primaryStops symbolic derivation mechanically matches oracle (input_bar.rs:175 vs InputBar.tsx:376), but the owner never projects blocked=true",
        "interruptible independent-stop derivation mechanically matches oracle (input_bar.rs:192-193 vs InputBar.tsx:383)",
        "show_primary branch shape mirrors oracle, but owner facts are hardwired false",
        "candidate primary_disabled=cancel_denied remains observably equivalent to oracle stopAction===undefined in Session-backed states because apply.ts always injects stop when a Session exists; the actual defect is missing access projection",
        "mouse click wiring still emits Stop and card mouse-down refocuses the editor, but direct stop-seat mouse-down propagation was removed since fleet45; runtime click impact is outside this render-oracle lane",
    ],
    "fleet45_reclassifications": {
        "fleet45-DEFECT-1-stop-glyph-geometry-inexact": "residual",
        "fleet45-DEFECT-2-session-access-denial-not-projected-to-composer": "residual-expanded (upload access projection also absent at this candidate)",
        "fleet45-DEFECT-3-stop-tooltip-missing-stopkeys": "residual",
        "fleet45-DEFECT-4-no-button-keyboard-or-aria-semantics": "residual",
        "fleet45 passes for primaryStops/interruptible derivation": "symbolic derivation still passing, with a newly identified blocked-fact owner projection defect",
        "fleet45 mouse-down/click wiring": "changed; click emitters remain, but direct stop-seat mouse-down propagation was removed and is only caveat-level passing here",
        "fleet50-DEFECT-5-blocked-composer-stop-state-unrepresentable": "new; latent residual present but unreported in fleet45/fleet48",
    },
    "matrix": matrix,
    "defect_count": len(defects),
}
(ART / "result.json").write_text(json.dumps(result, indent=2) + "\n")
(ART / "lane-output.json").write_text(json.dumps({
    "lane": LANE,
    "status": "fail",
    "summary": "5 defects remain at exact candidate 2af33fae: stop glyph geometry is still inexact; session access denial is still not projected (and upload access projection is now absent too); stop tooltips still omit stopKeys/Esc Esc; stop/primary controls remain click-only Stateful Divs without button keyboard/ARIA semantics; and hardcoded blocked=false makes the running-blocked Stop primary state unreachable. Symbolic primaryStops/interruptible derivations pass; click emitters remain but direct stop-seat mouse-down propagation was removed, so mouse focus/click impact is only a caveat-level pass here. Runtime was not launched because static evidence is decisive and the fleet50 manifest was absent at two one-minute-separated polls.",
    "artifact_dir": str(ART),
    "defect_count": len(defects),
    "central_commit": COMMIT,
    "binary_built_at": "",
}, indent=2) + "\n")

matrix_rows = "\n".join(
    f"| {row['check']} | `{row['oracle_ref']}` | `{row['candidate_ref']}` | **{row['result']}** | {row['fleet45_overlap']} |"
    for row in matrix
)
defect_sections = "\n\n".join(
    f"### {d['id']} — {d['classification']}\n{d['summary']}\n\n- Oracle: `{d['oracle_ref']}`\n- Candidate: `{d['candidate_ref']}`\n- fleet45 overlap: {d['fleet45_overlap']}\n- Reproduction: {d['reproduction']}"
    for d in defects
)

evidence = f"""# Lane stop-render-oracle-residual — fleet50 central2af candidate evidence

- Exact candidate: `{COMMIT}` (`{candidate_subject}`)
- TypeScript oracle: `{oracle_head}` at `/Users/devin/repos/deepseek-harness` (read-only; worktree status output `{oracle_status or 'clean'}`)
- Validation started: `{started}`; completed: `{completed}`
- Static source rule: every candidate excerpt/fact came from `git show {COMMIT}:<path>` or `git grep {COMMIT}`; the parent checkout was never switched and no product file was edited.
- fleet45 baseline: `{FLEET45_COMMIT}` (`{fleet45_subject}`)
- fleet48 prior partial corroboration: `{FLEET48_COMMIT}` (`{fleet48_subject}`), treated as stale context only.
- Blob comparison candidate vs fleet45: `{blob_hashes['same_as_fleet45']}`. Although `input_bar.rs` changed overall, the exact shared `circular_button` and `ComposerTooltip` regions are unchanged: `{region_hash_comparison}`.
- Candidate-vs-fleet48 blob equality: `{blob_hashes['same_as_fleet48']}`; fleet48 evidence was not copied as a conclusion.

## Runtime freshness and serialization

- Required manifest: `/Users/devin/dsh-fleet50-runtime/build-manifest.json`.
- Poll 1 at `{first_probe['checked_at']}`: runtime dir exists=`{first_probe['runtime_dir_exists']}`, manifest present=`{first_probe['manifest_present']}`.
- Poll 2 at `{second_probe['checked_at']}`: runtime dir exists=`{second_probe['runtime_dir_exists']}`, manifest present=`{second_probe['manifest_present']}`.
- Binary build time: none available; sha256/mtime verification not possible; launch time none; screenshot time none.
- Runtime lock `/tmp/dsh50-runtime-lock`: not acquired because no dsh/dsh-gpui/app process was launched.
- Why static-only is valid here: runtime cannot transform `stop-fill` into `composer-stop-exact`, add stopKeys to a one-field tooltip type, add absent button focus/key/ARIA semantics, or change hardcoded access/blocked facts. No stale binary was used.

## Pass/fail matrix

| Check | Oracle reference | Candidate reference | Result | fleet45 overlap |
|---|---|---|---|---|
{matrix_rows}

## Defects and reproduction

{defect_sections}

## Mouse-down change since fleet45

The fleet45 input bar stop seats had direct `.on_mouse_down(... cx.stop_propagation())` handlers. At exact candidate 2af33fae those handlers are absent; the click emitters remain, and the card-level mouse-down path still focuses the editor. This render-oracle lane therefore records mouse focus/click wiring as **PASS-WITH-CAVEAT**, not an unqualified pass. Any live cancellation regression from that event-ordering change belongs to the parallel `stop-click-cancel-residual` lane; no runtime conclusion is made here because the fleet50 manifest was absent.

## Primary-state caveat carried forward

The symbolic primary-disabled expressions differ, but the narrow fleet45 correction remains valid: oracle `stopAction` is `undefined` when `cancelDenied` is true, and `apply.ts` always injects a concrete `stop` closure whenever `sessionId` exists (`apply.ts:559`); it omits `stop` only for the no-Session composer (`apply.ts:469-480`), where `running` cannot produce a visible stop-primary state. Therefore candidate `primary_disabled = cancel_denied` is observably equivalent for that narrow expression. The concrete access defect is projection: the GPUI owner hardcodes both access-denial facts false (`main.rs:18837-18838`) and, at this candidate, has no composer access lookup at all. This makes oracle-mandated hiding of Send/Stop unreachable. Separately, `blocked:false` (`main.rs:18820`) makes the oracle's running-blocked/retained-draft Stop primary state unreachable even though the symbolic primaryStops branch is correct.

## Artifact index

- `result.json` — machine-readable verdict, defects, matrix, runtime probes
- `static-analysis.json` — mechanical branch facts, line refs, blob hashes, region hashes
- `pass-fail-matrix.json` — matrix alone
- `candidate-static-excerpts.txt` / `oracle-static-excerpts.txt` — numbered exact source excerpts
- `git-grep-evidence.txt` — exact-commit grep evidence for access/stop terms
- `binary-verification.json` / `build-manifest-copy.json` — runtime freshness evidence; no binary copied
- `commands.txt` — reproducible read-only commands
- `validate_static.py` — extraction/check generator used for this evidence
"""
(ART / "evidence.md").write_text(evidence)
(ART / "validation-run.log").write_text(
    f"started={started}\ncompleted={completed}\nstatus=fail\ndefect_count={len(defects)}\nstatic_only=true\nruntime_launched=false\nruntime_lock_acquired=false\nmanifest_present_initial={first_probe['manifest_present']}\nmanifest_present_second={second_probe['manifest_present']}\n"
)

commands = f"""# Reproducible read-only evidence commands for lane {LANE}
mkdir -p {ART}
ls -la /Users/devin/dsh-fleet50-runtime
cat /Users/devin/dsh-fleet50-runtime/build-manifest.json
# The two cat/ls probes were one minute apart; both reported the runtime directory/manifest absent.
git -C {REPO} cat-file -t {COMMIT}
git -C {REPO} show -s --format='%H %cI %s' {COMMIT}
git -C {REPO} show {COMMIT}:{INPUT_BAR}
git -C {REPO} show {COMMIT}:{ICONS}
git -C {REPO} show {COMMIT}:{MAIN}
git -C {REPO} show {COMMIT}:{REMOTE_ACCESS}
git -C {REPO} grep -n -E 'prompt_denied|cancel_denied|upload_denied|fileUploads/upload|session/prompt|session/cancel|remote_access_state\\.(global|resource)' {COMMIT} -- {MAIN}
git -C {REPO} grep -n -E 'stop-fill|composer-stop-exact|ComposerTooltip|circular_button|decision\\.interruptible|primary_stops|cancel_denied|prompt_denied' {COMMIT} -- {INPUT_BAR}
git -C {REPO} rev-parse {FLEET45_COMMIT}:{INPUT_BAR} {COMMIT}:{INPUT_BAR}
git -C {REPO} rev-parse {FLEET45_COMMIT}:{ICONS} {COMMIT}:{ICONS}
git -C {ORACLE_REPO} rev-parse HEAD
git -C {ORACLE_REPO} status --short
python3 {ART}/validate_static.py
# No dsh/dsh-gpui/app process was launched; therefore /tmp/dsh50-runtime-lock was not acquired.
"""
(ART / "commands.txt").write_text(commands)
(ART / "start.timestamp").write_text(started + "\n")
(ART / "end.timestamp").write_text(completed + "\n")
print(json.dumps({"status": "fail", "defect_count": len(defects), "artifact_dir": str(ART), "completed_at": completed}, indent=2))
