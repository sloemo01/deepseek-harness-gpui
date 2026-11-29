#!/usr/bin/env python3
"""Exact-commit static oracle validation for fleet48 lane stop-render-oracle-residual.

Read-only for product repositories. Candidate evidence is extracted with git show
at 95f4830e7a686e3877023d3e25579d64674e42f2; writes only this lane artifact dir.
"""
from __future__ import annotations

import hashlib
import json
import re
import subprocess
from datetime import datetime, timezone
from pathlib import Path

LANE = "stop-render-oracle-residual"
COMMIT = "95f4830e7a686e3877023d3e25579d64674e42f2"
FLEET45_COMMIT = "94dca89161d346718661593dcac0d0b06be36273"
REPO = Path("/Users/devin/repos/deepseek-harness-gpui")
ORACLE_REPO = Path("/Users/devin/repos/deepseek-harness")
ART = Path("/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/stop-render-oracle-residual")
RUNTIME = Path("/Users/devin/dsh-fleet48-runtime")

INPUT_BAR = "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs"
ICONS = "rust/crates/ui-prelude/src/generated/icons.rs"
MAIN = "rust/apps/dsh-gpui/src/main.rs"
REMOTE_ACCESS = "rust/crates/api/remote-access/src/units/u009a/mod.rs"
ORACLE_INPUT = "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx"
ORACLE_TOOLTIP = "packages/client/ui-primitives/src/Tooltip.tsx"
ORACLE_APPLY = "packages/client/ui-conversation/src/client/apply.ts"
ORACLE_TEST = "packages/client/ui-conversation/tests/input-bar.client.spec.tsx"
ORACLE_README = "packages/client/ui-conversation/README.md"


def now() -> str:
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")


def git_text(commit: str, path: str) -> str:
    return subprocess.check_output(["git", "-C", str(REPO), "show", f"{commit}:{path}"], text=True)


def git_blob(commit: str, path: str) -> str:
    return subprocess.check_output(["git", "-C", str(REPO), "rev-parse", f"{commit}:{path}"], text=True).strip()


def oracle_text(path: str) -> str:
    oracle_head = subprocess.check_output(["git", "-C", str(ORACLE_REPO), "rev-parse", "HEAD"], text=True).strip()
    return subprocess.check_output(["git", "-C", str(ORACLE_REPO), "show", f"{oracle_head}:{path}"], text=True)


def lines_extract(text: str, start: int, end: int) -> str:
    lines = text.splitlines()
    return "\n".join(f"{number:6d}\t{lines[number - 1]}" for number in range(start, min(end, len(lines)) + 1))


def norm(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def line_of(text: str, needle: str, occurrence: int = 1) -> int | None:
    seen = 0
    for number, line in enumerate(text.splitlines(), 1):
        if needle in line:
            seen += 1
            if seen == occurrence:
                return number
    return None


started = now()
input_bar = git_text(COMMIT, INPUT_BAR)
icons = git_text(COMMIT, ICONS)
main = git_text(COMMIT, MAIN)
remote_access = git_text(COMMIT, REMOTE_ACCESS)
oracle_input = oracle_text(ORACLE_INPUT)
oracle_tooltip = oracle_text(ORACLE_TOOLTIP)
oracle_apply = oracle_text(ORACLE_APPLY)
oracle_test = oracle_text(ORACLE_TEST)
oracle_readme = oracle_text(ORACLE_README)
oracle_head = subprocess.check_output(["git", "-C", str(ORACLE_REPO), "rev-parse", "HEAD"], text=True).strip()
candidate_subject = subprocess.check_output(["git", "-C", str(REPO), "show", "-s", "--format=%H %cI %s", COMMIT], text=True).strip()
fleet45_subject = subprocess.check_output(["git", "-C", str(REPO), "show", "-s", "--format=%H %cI %s", FLEET45_COMMIT], text=True).strip()

circular_match = re.search(r"    fn circular_button\([\s\S]*?\n    fn render_slot\(", input_bar)
circular_body = circular_match.group(0) if circular_match else ""
button_use_match = re.search(r"        if decision\.interruptible[\s\S]*?trailing = trailing\.child\(primary\);\n        \}", input_bar)
button_use = button_use_match.group(0) if button_use_match else ""
button_region = circular_body + "\n" + button_use

oracle_rect_prefix = '<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor"'
oracle_rect_count = oracle_input.count(oracle_rect_prefix)
stop_fill_consumers = len(re.findall(r'icon\("stop-fill"\)', input_bar))
exact_glyph_consumers = len(re.findall(r'composer-stop-exact', input_bar))
exact_glyph_registered = 'glyph: "composer-stop-exact"' in icons and oracle_rect_prefix in icons
stop_fill_artwork = re.search(r'glyph: "stop-fill"[\s\S]*?regular: r##"(.*?)"##', icons)
stop_fill_svg = stop_fill_artwork.group(1) if stop_fill_artwork else ""

input_norm = norm(input_bar)
oracle_norm = norm(oracle_input)
primary_stops_candidate = "let primary_stops = facts.running && !facts.subagent && !sending && (empty || facts.blocked);" in input_norm
primary_stops_oracle = "const primaryStops = running && subagent === null && !sending && (empty || blocked !== undefined)" in oracle_norm
interruptible_candidate = "let interruptible = facts.running && (facts.continuable_subagent || (sending && !facts.subagent));" in input_norm
interruptible_oracle = "const interruptible = running && (continuable || (sending && subagent === null))" in oracle_norm
show_primary_candidate = "show_primary: !(if primary_stops { facts.cancel_denied } else { facts.prompt_denied })" in input_norm
primary_disabled_uses_cancel = "let primary_disabled = if primary_stops { facts.cancel_denied }" in input_norm
oracle_stop_action_derivation = "const stopAction = cancelDenied ? undefined : stop" in oracle_norm
oracle_primary_disabled = "const primaryDisabled = primaryStops ? stopAction === undefined" in oracle_norm
apply_no_session_stop_absent = re.search(r"if \(sessionId === undefined\) \{[\s\S]*?stop: undefined", oracle_apply) is not None
apply_session_stop_present = re.search(r"stop: \(\) => \{ stop\(sessionId\) \}", oracle_apply) is not None

candidate_tooltip_single_label = "struct ComposerTooltip(SharedString);" in input_bar
candidate_tooltip_has_keys = bool(re.search(r"ComposerTooltip\([^\)]*keys|shortcut_keys|stop_keys|stopKeys", input_bar))
oracle_stop_tooltip_keys = len(re.findall(r"shortcutKeys=\{(?:primaryStops \? )?stopKeys", oracle_input)) >= 2
oracle_tooltip_impl = "shortcutKeys?.length" in oracle_tooltip and "<ShortcutKeys keys={shortcutKeys}" in oracle_tooltip

button_focus_key_terms = [".track_focus", ".on_key_down", "KeyDownEvent", "aria-label", "aria-busy", "focus_handle"]
button_region_hits = {term: (term in button_region) for term in button_focus_key_terms}
hidden_label = "button.child(div().hidden().child(label))" in input_bar
mouse_down_stop = "cx.stop_propagation()" in button_use
click_stop = "cx.emit(InputBarEvent::Stop)" in button_use

hardcoded_prompt = re.search(r"prompt_denied:\s*false", main) is not None
hardcoded_cancel = re.search(r"cancel_denied:\s*false", main) is not None
upload_access_wired = 'remote_access_state.global("fileUploads/upload")' in main
session_prompt_access_wired = '"session/prompt"' in main
session_cancel_access_wired = '"session/cancel"' in main
resource_calls_in_main = len(re.findall(r"remote_access_state\.resource\(", main))
remote_access_resource_api = 'pub fn resource(self: &Arc<Self>, kind: &str, id: &str, action: &str)' in remote_access

paths = (INPUT_BAR, ICONS, MAIN, REMOTE_ACCESS)
fleet45_blobs = {p: git_blob(FLEET45_COMMIT, p) for p in paths}
candidate_blobs = {p: git_blob(COMMIT, p) for p in paths}
blob_same = {p: fleet45_blobs[p] == candidate_blobs[p] for p in paths}
relevant_diff = subprocess.check_output(
    ["git", "-C", str(REPO), "diff", FLEET45_COMMIT, COMMIT, "--", MAIN], text=True
)
relevant_diff_hits = [
    line for line in relevant_diff.splitlines()
    if line.startswith(("+", "-")) and not line.startswith(("+++", "---")) and re.search(
        r"prompt_denied|cancel_denied|fileUploads/upload|session/prompt|session/cancel|remote_access_state\.(?:global|resource)|stopKeys|stop-fill|composer-stop", line
    )
]

# Current line references; exact excerpts below make the references auditable.
line_refs = {
    "candidate_primary_stops": line_of(input_bar, "let primary_stops ="),
    "candidate_interruptible": line_of(input_bar, "let interruptible ="),
    "candidate_show_primary": line_of(input_bar, "show_primary: !(if primary_stops"),
    "candidate_composer_tooltip": line_of(input_bar, "struct ComposerTooltip"),
    "candidate_circular_button": line_of(input_bar, "fn circular_button"),
    "candidate_independent_stop_icon": line_of(input_bar, 'icon("stop-fill")', 1),
    "candidate_primary_stop_icon": line_of(input_bar, 'icon("stop-fill")', 2),
    "candidate_hardcoded_prompt": line_of(main, "prompt_denied: false"),
    "candidate_hardcoded_cancel": line_of(main, "cancel_denied: false"),
    "candidate_upload_access": line_of(main, 'remote_access_state.global("fileUploads/upload")'),
    "candidate_resource_api": line_of(remote_access, "pub fn resource"),
    "icons_stop_fill": line_of(icons, 'glyph: "stop-fill"'),
    "icons_exact_stop": line_of(icons, 'glyph: "composer-stop-exact"'),
    "oracle_access": line_of(oracle_input, "useAccess('session/prompt')"),
    "oracle_primary_stops": line_of(oracle_input, "const primaryStops ="),
    "oracle_interruptible": line_of(oracle_input, "const interruptible ="),
    "oracle_independent_rect": line_of(oracle_input, oracle_rect_prefix, 1),
    "oracle_primary_rect": line_of(oracle_input, oracle_rect_prefix, 2),
}

manifest_path = RUNTIME / "build-manifest.json"
manifest = json.loads(manifest_path.read_text()) if manifest_path.exists() else {}
binary_verification = {
    "checked_at": now(),
    "manifest_path": str(manifest_path),
    "manifest_present": manifest_path.exists(),
    "manifest_candidate_commit": manifest.get("candidate_commit"),
    "manifest_candidate_exact": manifest.get("candidate_commit") == COMMIT,
    "manifest_built_at": manifest.get("built_at"),
    "binaries": {},
    "launched": False,
    "launch_time": None,
    "screenshot_time": None,
    "runtime_lock_acquired": False,
    "reason_not_launched": "Static-only validation: every lane question is mechanically decidable from exact embedded SVG assets and branch/event source. Runtime cannot transform stop-fill into composer-stop-exact, add keys to a one-field ComposerTooltip, or add absent focus/key/ARIA handling. No process was launched, so the runtime lock was not needed.",
}
for name in ("dsh", "dsh-gpui"):
    path = RUNTIME / name
    entry = manifest.get("binaries", {}).get(name, {})
    if path.exists():
        actual = sha256_file(path)
        binary_verification["binaries"][name] = {
            "path": str(path),
            "exists": True,
            "size": path.stat().st_size,
            "mtime_utc": datetime.fromtimestamp(path.stat().st_mtime, timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
            "manifest_sha256": entry.get("sha256"),
            "actual_sha256": actual,
            "sha256_matches_manifest": actual == entry.get("sha256"),
            "manifest_mtime": entry.get("mtime"),
        }
    else:
        binary_verification["binaries"][name] = {"path": str(path), "exists": False}

matrix = [
    {"check": "Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1203,1217; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789", "result": "FAIL", "fleet45_overlap": "residual; input_bar.rs and icons.rs blobs byte-identical to fleet45 central028 candidate"},
    {"check": "primaryStops derivation", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:179", "result": "PASS", "fleet45_overlap": "still passing"},
    {"check": "interruptible independent-stop derivation", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:196-197", "result": "PASS", "fleet45_overlap": "still passing"},
    {"check": "Stop/Send hidden when session access excludes cancel/prompt", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/README.md:103; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445", "candidate_ref": "rust/apps/dsh-gpui/src/main.rs:12191-12194,19198-19200; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:241-245,1194", "result": "FAIL", "fleet45_overlap": "residual; main.rs changed elsewhere but relevant access wiring/hardcoded facts are unchanged"},
    {"check": "primaryDisabled stop availability", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:191-195,1198", "result": "PASS-WITH-CAVEAT", "fleet45_overlap": "same caveat as fleet45: expression is observably equivalent in Session-backed states; hardwired access facts are the defect"},
    {"check": "Stop tooltip renders stopKeys keycaps and joined tooltip name", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1161-1178", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:576-591,744-794", "result": "FAIL", "fleet45_overlap": "residual; input_bar.rs blob byte-identical"},
    {"check": "Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:822-828,1163-1174", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:744-794,1194-1264", "result": "FAIL", "fleet45_overlap": "residual; input_bar.rs blob byte-identical"},
    {"check": "Mouse-down editor-focus preservation and click-to-Stop event", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:328,555,572-574", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:725-732,1204-1212,1255-1263", "result": "PASS", "fleet45_overlap": "still passing"},
]

checks = [
    {"id": "glyph-oracle-rect", "result": "pass" if oracle_rect_count == 2 else "fail", "detail": f"oracle exact rect prefix occurrences={oracle_rect_count}; expected one in independent stop and one in primary stop"},
    {"id": "glyph-candidate-consumer", "result": "fail" if stop_fill_consumers == 2 and exact_glyph_consumers == 0 else "pass", "detail": f"candidate stop-fill consumers={stop_fill_consumers}, composer-stop-exact consumers in input_bar={exact_glyph_consumers}; stop-fill SVG={stop_fill_svg}"},
    {"id": "glyph-exact-registered-unused", "result": "info" if exact_glyph_registered else "fail", "detail": f"composer-stop-exact registered={exact_glyph_registered}; registration contains exact oracle geometry but input_bar does not consume it"},
    {"id": "primary-stops-derivation", "result": "pass" if primary_stops_candidate and primary_stops_oracle else "fail", "detail": "running && no subagent && !sending && (empty || blocked) mechanically matches modulo Rust fact encoding"},
    {"id": "interruptible-derivation", "result": "pass" if interruptible_candidate and interruptible_oracle else "fail", "detail": "running && (continuable || (sending && no subagent)) mechanically matches modulo Rust fact encoding"},
    {"id": "primary-disabled-stop-action-equivalence", "result": "pass-with-caveat" if (primary_disabled_uses_cancel and oracle_stop_action_derivation and oracle_primary_disabled and apply_no_session_stop_absent and apply_session_stop_present) else "fail", "detail": "Symbolic expressions differ, but oracle stopAction===undefined is cancelDenied for every visible Session-backed stop state because apply.ts always injects stop when sessionId exists and omits it only without a Session. The real access defect is hardwired denial facts."},
    {"id": "access-denial-wiring", "result": "fail" if hardcoded_prompt and hardcoded_cancel and upload_access_wired and not session_prompt_access_wired and not session_cancel_access_wired and resource_calls_in_main == 0 and remote_access_resource_api else "pass", "detail": f"main.rs hardcodes prompt_denied=false and cancel_denied=false while wiring only fileUploads/upload; exact session/prompt present={session_prompt_access_wired}, exact session/cancel present={session_cancel_access_wired}, remote_access_state.resource calls={resource_calls_in_main}; resource-scoped access API exists={remote_access_resource_api}"},
    {"id": "tooltip-stopkeys", "result": "fail" if oracle_stop_tooltip_keys and oracle_tooltip_impl and candidate_tooltip_single_label and not candidate_tooltip_has_keys else "pass", "detail": "oracle passes stopKeys to both stop tooltips and Tooltip renders ShortcutKeys plus joined aria-label; candidate ComposerTooltip is a single label SharedString with no keys parameter"},
    {"id": "button-keyboard-aria-semantics", "result": "fail" if hidden_label or not any(button_region_hits.values()) else "pass", "detail": f"candidate circular controls are Stateful Div click targets; focus/key/aria term hits in shared+consumer region={button_region_hits}; hidden label present={hidden_label}. Oracle uses native button type=button, aria-label, aria-busy, Enter/Space semantics."},
    {"id": "mouse-down-and-click-stop-wiring", "result": "pass" if mouse_down_stop and click_stop else "fail", "detail": f"mouse_down_stop={mouse_down_stop}; click_stop={click_stop}"},
    {"id": "fleet45-blob-identity", "result": "info", "detail": f"blob equality fleet45->fleet48: input_bar={blob_same[INPUT_BAR]}, icons={blob_same[ICONS]}, main={blob_same[MAIN]}, remote_access={blob_same[REMOTE_ACCESS]}; relevant main diff hits={relevant_diff_hits}"},
]

static_analysis = {
    "lane": LANE,
    "started_at": started,
    "completed_at": now(),
    "candidate_commit": COMMIT,
    "candidate_subject": candidate_subject,
    "fleet45_commit_compared": FLEET45_COMMIT,
    "fleet45_subject": fleet45_subject,
    "oracle_commit": oracle_head,
    "checks": checks,
    "line_refs": line_refs,
    "blob_hashes": {"fleet45": fleet45_blobs, "candidate": candidate_blobs, "same": blob_same},
    "raw_facts": {
        "oracle_rect_count": oracle_rect_count,
        "candidate_stop_fill_consumers": stop_fill_consumers,
        "candidate_exact_glyph_consumers": exact_glyph_consumers,
        "exact_glyph_registered": exact_glyph_registered,
        "candidate_tooltip_single_label": candidate_tooltip_single_label,
        "candidate_tooltip_has_keys": candidate_tooltip_has_keys,
        "button_region_term_hits": button_region_hits,
        "hidden_label": hidden_label,
        "hardcoded_prompt_denied_false": hardcoded_prompt,
        "hardcoded_cancel_denied_false": hardcoded_cancel,
        "upload_access_wired": upload_access_wired,
        "session_prompt_access_wired": session_prompt_access_wired,
        "session_cancel_access_wired": session_cancel_access_wired,
        "resource_calls_in_main": resource_calls_in_main,
        "remote_access_resource_api": remote_access_resource_api,
        "relevant_main_diff_hits_since_fleet45": relevant_diff_hits,
    },
}
(ART / "static-analysis.json").write_text(json.dumps(static_analysis, indent=2) + "\n")
(ART / "pass-fail-matrix.json").write_text(json.dumps(matrix, indent=2) + "\n")

candidate_excerpts = []
for title, text, ranges in [
    (INPUT_BAR, input_bar, [(172, 248), (576, 591), (725, 794), (1194, 1264)]),
    (ICONS, icons, [(336, 342), (784, 790)]),
    (MAIN, main, [(6118, 6125), (12191, 12194), (19195, 19201)]),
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
    (ORACLE_TOOLTIP, oracle_tooltip, [(41, 45), (217, 224)]),
    (ORACLE_APPLY, oracle_apply, [(286, 296), (469, 480), (546, 560)]),
    (ORACLE_TEST, oracle_test, [(822, 828), (1161, 1178), (1419, 1451)]),
    (ORACLE_README, oracle_readme, [(103, 103)]),
]:
    oracle_excerpts.append(f"===== {title} @ {oracle_head} =====")
    for start, end in ranges:
        oracle_excerpts.append(f"--- lines {start}-{end} ---")
        oracle_excerpts.append(lines_extract(text, start, end))
(ART / "oracle-static-excerpts.txt").write_text("\n\n".join(oracle_excerpts) + "\n")

(ART / "binary-verification.json").write_text(json.dumps(binary_verification, indent=2) + "\n")
(ART / "build-manifest-copy.json").write_text(json.dumps(manifest, indent=2) + "\n")

defects = [
    {
        "id": "DEFECT-1-stop-glyph-geometry-inexact",
        "severity": "visual-parity",
        "classification": "residual",
        "summary": "Both composer stop seats render stop-fill artwork (an 11x11 rounded-square path spanning 2.5..13.5 with radius about 1) instead of the oracle-exact 10x10 rect x3/y3/rx3. The exact composer-stop-exact asset exists but has no input_bar consumer.",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1203,1217; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789",
        "fleet45_overlap": "residual; input_bar.rs and icons.rs blobs are byte-identical to fleet45 candidate 94dca89161d346718661593dcac0d0b06be36273 despite the later central visual-parity merge",
        "reproduction": "Open a running ordinary session in dsh-gpui and inspect either square stop glyph; compare against the React oracle. Static source is decisive because the SVG asset is embedded verbatim.",
    },
    {
        "id": "DEFECT-2-session-access-denial-not-projected-to-composer",
        "severity": "behavioral-access-parity",
        "classification": "residual",
        "summary": "The GPUI owner hardcodes prompt_denied=false and cancel_denied=false and refreshes only fileUploads/upload from remote access; the resource-scoped ClientAccessState API exists but main.rs contains no session/prompt or session/cancel access lookup and no remote_access_state.resource call. Therefore Stop is not withheld when session/cancel is excluded and Send is not withheld when session/prompt is excluded, contrary to the oracle contract and tests.",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/README.md:103; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445",
        "candidate_ref": "rust/apps/dsh-gpui/src/main.rs:12191-12194,19198-19200; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:241-245,1194",
        "fleet45_overlap": "residual; main.rs blob changed since fleet45 only outside this access projection, and the relevant diff-hit scan is empty",
        "reproduction": "Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides Send/Stop buttons (while keyboard still reaches the Host for refusal); candidate facts can never represent those denials, so the buttons remain visible.",
    },
    {
        "id": "DEFECT-3-stop-tooltip-missing-stopkeys",
        "severity": "behavioral-visual-parity",
        "classification": "residual",
        "summary": "Both stop tooltips omit the registered stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. Candidate ComposerTooltip accepts only one label SharedString.",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1161-1178",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:576-591,744-794",
        "fleet45_overlap": "residual; input_bar.rs blob is byte-identical to fleet45 candidate 94dca89161d346718661593dcac0d0b06be36273",
        "reproduction": "Hover or keyboard-focus a running composer's Stop control. Oracle exposes 'Stop generating Esc Esc' with two keycaps; candidate source can render only bare 'Stop generating'.",
    },
    {
        "id": "DEFECT-4-no-button-keyboard-or-aria-semantics",
        "severity": "accessibility-keyboard-parity",
        "classification": "residual",
        "summary": "Composer stop/primary controls are click-only Stateful Divs with no focus handle, focus tracking, Enter/Space key activation, aria-label, or aria-busy analogue; the hidden label div is not an accessible-name mechanism.",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:822-828,1163-1174",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:744-794,1194-1264",
        "fleet45_overlap": "residual; input_bar.rs blob is byte-identical to fleet45 candidate 94dca89161d346718661593dcac0d0b06be36273",
        "reproduction": "Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.",
    },
]

result = {
    "lane": LANE,
    "status": "fail",
    "candidate_commit": COMMIT,
    "central_commit": COMMIT,
    "integration_central_commit": "5fbcc5e8b",
    "oracle_commit": oracle_head,
    "validated_at": now(),
    "static_only": True,
    "binary": binary_verification,
    "defects": defects,
    "passes": [
        "primaryStops derivation mechanically matches oracle (input_bar.rs:179 vs InputBar.tsx:376)",
        "interruptible independent-stop derivation mechanically matches oracle (input_bar.rs:196-197 vs InputBar.tsx:383)",
        "show_primary boolean shape mirrors oracle, but its input facts are hardwired false in the GPUI owner",
        "candidate primary_disabled=cancel_denied remains observably equivalent to oracle stopAction===undefined in Session-backed states because apply.ts always injects stop when a Session exists; the actual defect is missing access projection",
        "mouse-down propagation stop and click-to-InputBarEvent::Stop wiring remain present",
    ],
    "fleet45_reclassifications": {
        "fleet45-DEFECT-1-stop-glyph-geometry-inexact": "residual",
        "fleet45-DEFECT-2-session-access-denial-not-projected-to-composer": "residual",
        "fleet45-DEFECT-3-stop-tooltip-missing-stopkeys": "residual",
        "fleet45-DEFECT-4-no-button-keyboard-or-aria-semantics": "residual",
        "fleet45 passes for primaryStops/interruptible/mouse-click wiring": "still passing",
    },
    "matrix": matrix,
    "defect_count": len(defects),
}
(ART / "result.json").write_text(json.dumps(result, indent=2) + "\n")
(ART / "lane-output.json").write_text(json.dumps({
    "lane": LANE,
    "status": "fail",
    "summary": "4 residual defects at exact candidate: stop glyph geometry still uses stop-fill instead of the oracle rect; session prompt/cancel access denial is still hardwired false; stop tooltips still lack stopKeys/Esc Esc keycaps; stop/primary controls remain click-only Stateful Divs without button keyboard/ARIA semantics. primaryStops, interruptible derivation, and mouse click wiring still pass.",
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
    f"### {defect['id']} — {defect['classification']}\n"
    f"{defect['summary']}\n\n"
    f"- Oracle: `{defect['oracle_ref']}`\n"
    f"- Candidate: `{defect['candidate_ref']}`\n"
    f"- fleet45 overlap: {defect['fleet45_overlap']}\n"
    f"- Reproduction: {defect['reproduction']}"
    for defect in defects
)
evidence = f"""# Lane stop-render-oracle-residual — fleet48 central5fb candidate evidence

- Exact candidate: `{COMMIT}` (`{candidate_subject}`)
- fleet45 baseline candidate: `{FLEET45_COMMIT}` (`{fleet45_subject}`)
- TypeScript oracle: `{oracle_head}` at `/Users/devin/repos/deepseek-harness` (read-only)
- Validation started: `{started}`; completed: `{now()}`
- Static source rule: candidate evidence came from `git show {COMMIT}:<path>`; the parent checkout was never switched and no product file was edited.
- fleet45 comparison: `input_bar.rs` blob identical={blob_same[INPUT_BAR]}, `icons.rs` blob identical={blob_same[ICONS]}, `remote_access` blob identical={blob_same[REMOTE_ACCESS]}, `main.rs` blob identical={blob_same[MAIN]}. `main.rs` changed elsewhere, but the mechanical diff scan for access/stop/glyph terms produced no relevant hits: `{relevant_diff_hits}`.
- Consequence: the central `5fbcc5e8` visual-parity work did **not** change the stop implementation under test; the input bar and generated icon blobs are exactly the fleet45 blobs.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet48-runtime/build-manifest.json`, candidate `{manifest.get('candidate_commit')}`, exact candidate match `{manifest.get('candidate_commit') == COMMIT}`, built at `{manifest.get('built_at')}`.
- `dsh` sha256 match: `{binary_verification['binaries'].get('dsh', {}).get('sha256_matches_manifest')}`; `dsh-gpui` sha256 match: `{binary_verification['binaries'].get('dsh-gpui', {}).get('sha256_matches_manifest')}`.
- Binary launch time: none. Screenshot time: none. Runtime lock: not acquired because no dsh/dsh-gpui/app process was launched. Reason: this lane's questions are mechanically decidable from exact embedded SVG assets and branch/event source; no runtime state can transform `stop-fill` into `composer-stop-exact`, add a keys parameter to `ComposerTooltip`, or add focus/key/ARIA handling absent from control construction. No stale binary was used.

## Pass/fail matrix

| Check | Oracle reference | Candidate reference | Result | fleet45 overlap |
|---|---|---|---|---|
{matrix_rows}

## Defects and reproduction

{defect_sections}

## Primary-state caveat carried forward

The symbolic primary-disabled expressions differ, but the narrow fleet45 correction remains valid: oracle `stopAction` is `undefined` when `cancelDenied` is true, and `apply.ts` always injects a concrete `stop` closure whenever `sessionId` exists (`apply.ts:559`); it omits `stop` only for the no-Session composer (`apply.ts:469-480`), where `running` cannot produce a visible stop-primary state. Therefore candidate `primary_disabled = cancel_denied` is observably equivalent for that narrow expression. The concrete defect is access projection: the GPUI owner hardcodes both access-denial facts false (`main.rs:19198-19199`) and wires only upload access (`main.rs:12191-12194`), despite the resource-scoped access API (`u009a/mod.rs:556-561`). This makes oracle-mandated hiding of Send/Stop unreachable.

## Artifact index

- `result.json` — machine-readable verdict, defects, matrix, binary verification
- `static-analysis.json` — mechanical grep/branch facts, line refs, blob hashes, fleet45 diff scan
- `pass-fail-matrix.json` — matrix alone
- `candidate-static-excerpts.txt` / `oracle-static-excerpts.txt` — numbered exact source excerpts
- `binary-verification.json` / `build-manifest-copy.json` — runtime freshness evidence
- `commands.txt` — reproducible read-only commands
- `validate_static.py` — extraction/check generator used for this evidence
"""
(ART / "evidence.md").write_text(evidence)
(ART / "validation-run.log").write_text(
    f"started={started}\ncompleted={now()}\nstatus=fail\ndefect_count={len(defects)}\nstatic_only=true\nruntime_launched=false\nruntime_lock_acquired=false\n"
)

commands = f"""# Reproducible evidence commands for lane {LANE}
# Executed/read-only validation commands included:
mkdir -p {ART}
cat /Users/devin/dsh-fleet48-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet48-runtime/dsh /Users/devin/dsh-fleet48-runtime/dsh-gpui
stat -f '%Sm %N' -t '%Y-%m-%dT%H:%M:%S%z' /Users/devin/dsh-fleet48-runtime/dsh /Users/devin/dsh-fleet48-runtime/dsh-gpui
git -C {REPO} show -s --format='%H %cI %s' {COMMIT}
git -C {REPO} show {COMMIT}:{INPUT_BAR}
git -C {REPO} show {COMMIT}:{ICONS}
git -C {REPO} show {COMMIT}:{MAIN}
git -C {REPO} show {COMMIT}:{REMOTE_ACCESS}
git -C {REPO} rev-parse {FLEET45_COMMIT}:{INPUT_BAR} {COMMIT}:{INPUT_BAR}
git -C {REPO} rev-parse {FLEET45_COMMIT}:{ICONS} {COMMIT}:{ICONS}
git -C {REPO} diff {FLEET45_COMMIT} {COMMIT} -- {MAIN}
git -C {ORACLE_REPO} rev-parse HEAD
python3 {ART}/validate_static.py
# No dsh/dsh-gpui process was launched; therefore /tmp/dsh48-runtime-lock was not acquired.
"""
(ART / "commands.txt").write_text(commands)

print(json.dumps({"status": "fail", "defect_count": len(defects), "artifact_dir": str(ART)}, indent=2))
