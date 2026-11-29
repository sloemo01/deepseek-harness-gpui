#!/usr/bin/env python3
"""Static oracle validation for fleet45 lane stop-render-oracle-residual.

Read-only: extracts exact candidate blobs with git show and reads the TypeScript
oracle checkout. Writes only inside this lane's artifact directory.
"""
from __future__ import annotations

import hashlib
import json
import os
import re
import subprocess
from datetime import datetime, timezone
from pathlib import Path

LANE = "stop-render-oracle-residual"
COMMIT = "94dca89161d346718661593dcac0d0b06be36273"
FLEET44_COMMIT = "2675a9da7b56bebc9de1c7531ad02a036ac1b2b1"
REPO = Path("/Users/devin/repos/deepseek-harness-gpui")
ORACLE_REPO = Path("/Users/devin/repos/deepseek-harness")
ART = Path("/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/stop-render-oracle-residual")
RUNTIME = Path("/Users/devin/dsh-fleet45-runtime")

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
    return (ORACLE_REPO / path).read_text()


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
candidate_subject = subprocess.check_output(
    ["git", "-C", str(REPO), "show", "-s", "--format=%H %cI %s", COMMIT], text=True
).strip()

# Focused source regions. The button interaction region includes both the shared
# circular_button constructor and the two consumer attachment sites.
circular_match = re.search(r"    fn circular_button\([\s\S]*?\n    fn render_slot\(", input_bar)
circular_body = circular_match.group(0) if circular_match else ""
button_use_match = re.search(r"        if decision\.interruptible[\s\S]*?trailing = trailing\.child\(primary\);\n        \}", input_bar)
button_use = button_use_match.group(0) if button_use_match else ""
button_region = circular_body + "\n" + button_use

exact_rect = '<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor"'
oracle_rect_count = oracle_input.count(exact_rect)
stop_fill_consumers = len(re.findall(r'icon\("stop-fill"\)', input_bar))
exact_glyph_consumers = len(re.findall(r'composer-stop-exact', input_bar))
exact_glyph_registered = 'glyph: "composer-stop-exact"' in icons and exact_rect in icons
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

candidate_tooltip_has_keys = bool(re.search(r"ComposerTooltip\([^\)]*keys|shortcut_keys|stop_keys|stopKeys", input_bar))
oracle_stop_tooltip_keys = len(re.findall(r"shortcutKeys=\{(?:primaryStops \? )?stopKeys", oracle_input)) >= 2
oracle_tooltip_impl = "shortcutKeys?.length" in oracle_tooltip and "<ShortcutKeys keys={shortcutKeys}" in oracle_tooltip

button_focus_key_terms = [".track_focus", ".on_key_down", "KeyDownEvent", "aria-label", "aria-busy", "focus_handle"]
button_region_hits = {term: (term in button_region) for term in button_focus_key_terms}
hidden_label = "button.child(div().hidden().child(label))" in input_bar

hardcoded_prompt = re.search(r"prompt_denied:\s*false", main) is not None
hardcoded_cancel = re.search(r"cancel_denied:\s*false", main) is not None
upload_access_wired = 'remote_access_state.global("fileUploads/upload")' in main
session_prompt_access_wired = '"session/prompt"' in main
session_cancel_access_wired = '"session/cancel"' in main
remote_access_resource_api = 'pub fn resource(self: &Arc<Self>, kind: &str, id: &str, action: &str)' in remote_access

fleet44_blobs = {p: git_blob(FLEET44_COMMIT, p) for p in (INPUT_BAR, ICONS, MAIN)}
candidate_blobs = {p: git_blob(COMMIT, p) for p in (INPUT_BAR, ICONS, MAIN)}
blob_same = {p: fleet44_blobs[p] == candidate_blobs[p] for p in fleet44_blobs}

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
    "runtime_lock_acquired": False,
    "reason_not_launched": "All lane checks are mechanically decidable from exact embedded source assets/branch logic; no old binary was used.",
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

checks = [
    {
        "id": "glyph-oracle-rect",
        "result": "pass" if oracle_rect_count == 2 else "fail",
        "detail": f"oracle exact rect occurrences={oracle_rect_count}; expected one in independent stop and one in primary stop",
    },
    {
        "id": "glyph-candidate-consumer",
        "result": "fail" if stop_fill_consumers == 2 and exact_glyph_consumers == 0 else "pass",
        "detail": f"candidate stop-fill consumers={stop_fill_consumers}, composer-stop-exact consumers in input_bar={exact_glyph_consumers}; stop-fill SVG={stop_fill_svg}",
    },
    {
        "id": "glyph-exact-registered-unused",
        "result": "info" if exact_glyph_registered else "fail",
        "detail": f"composer-stop-exact registered={exact_glyph_registered}; registration contains exact oracle rect but input_bar does not consume it",
    },
    {
        "id": "primary-stops-derivation",
        "result": "pass" if primary_stops_candidate and primary_stops_oracle else "fail",
        "detail": "running && no subagent && !sending && (empty || blocked) mechanically matches modulo Rust fact encoding",
    },
    {
        "id": "interruptible-derivation",
        "result": "pass" if interruptible_candidate and interruptible_oracle else "fail",
        "detail": "running && (continuable || (sending && no subagent)) mechanically matches modulo Rust fact encoding",
    },
    {
        "id": "primary-disabled-stop-action-equivalence",
        "result": "pass-with-caveat" if (
            primary_disabled_uses_cancel and oracle_stop_action_derivation and oracle_primary_disabled
            and apply_no_session_stop_absent and apply_session_stop_present
        ) else "fail",
        "detail": "Symbolic expressions differ, but oracle stopAction===undefined is cancelDenied for every visible Session-backed stop state because apply.ts always injects stop when sessionId exists and omits it only without a Session. fleet44 DEFECT-2 is therefore rejected as stated; the real access defect is the hardwired denial facts below.",
    },
    {
        "id": "access-denial-wiring",
        "result": "fail" if hardcoded_prompt and hardcoded_cancel and upload_access_wired and not session_prompt_access_wired and not session_cancel_access_wired and remote_access_resource_api else "pass",
        "detail": f"main.rs hardcodes prompt_denied=false and cancel_denied=false while wiring only fileUploads/upload; literal session/prompt present={session_prompt_access_wired}, literal session/cancel present={session_cancel_access_wired}; resource-scoped access API exists={remote_access_resource_api}",
    },
    {
        "id": "tooltip-stopkeys",
        "result": "fail" if oracle_stop_tooltip_keys and oracle_tooltip_impl and not candidate_tooltip_has_keys else "pass",
        "detail": "oracle passes stopKeys to both stop tooltips and Tooltip renders ShortcutKeys plus joined aria-label; candidate ComposerTooltip is a single label SharedString with no keys parameter",
    },
    {
        "id": "button-keyboard-aria-semantics",
        "result": "fail" if hidden_label or not any(button_region_hits.values()) else "pass",
        "detail": f"candidate circular controls are Stateful Div click targets; focus/key/aria term hits in shared+consumer region={button_region_hits}; hidden label present={hidden_label}. Oracle uses native button type=button, aria-label, aria-busy, Enter/Space semantics.",
    },
    {
        "id": "fleet44-blob-identity-input-icons",
        "result": "info",
        "detail": f"blob equality fleet44->fleet45: input_bar={blob_same[INPUT_BAR]}, icons={blob_same[ICONS]}, main={blob_same[MAIN]}; input/icon implementations are byte-identical, so visual/tooltip/semantics findings cannot have been fixed by central028",
    },
]

matrix = [
    {"check": "Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1203,1217; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789", "result": "FAIL", "fleet44_overlap": "residual (fleet44 DEFECT-1); input_bar/icons blobs byte-identical"},
    {"check": "primaryStops derivation", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:179", "result": "PASS", "fleet44_overlap": "still passing"},
    {"check": "interruptible independent-stop derivation", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:196-197", "result": "PASS", "fleet44_overlap": "still passing"},
    {"check": "Stop/Send hidden when session access excludes cancel/prompt", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/README.md:103; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445", "candidate_ref": "rust/apps/dsh-gpui/src/main.rs:11915-11918,19042-19044; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:241-245,1194", "result": "FAIL", "fleet44_overlap": "newly identified fleet45; corrects fleet44 pass and invalid DEFECT-2 framing"},
    {"check": "primaryDisabled stop availability", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:191-195,1198", "result": "PASS-WITH-CAVEAT", "fleet44_overlap": "fleet44 DEFECT-2 rejected as stated: observable stop availability is equivalent in Session-backed states; hardwired access facts are the real defect"},
    {"check": "Stop tooltip renders stopKeys keycaps and joined tooltip name", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1161-1178", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:576-591,744-794; rust/apps/dsh-gpui/src/main.rs:5976-5979,9453-9459", "result": "FAIL", "fleet44_overlap": "residual (fleet44 DEFECT-3)"},
    {"check": "Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:822-828,1163-1174", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:744-794,1194-1264", "result": "FAIL", "fleet44_overlap": "residual (fleet44 DEFECT-4)"},
    {"check": "Mouse-down editor-focus preservation and click-to-Stop event", "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:328,555,572-574", "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:725-732,1204-1212,1255-1263", "result": "PASS", "fleet44_overlap": "still passing"},
]

# Excerpt evidence. Line ranges intentionally include exact oracle/candidate references cited above.
candidate_excerpts = []
for title, text, ranges in [
    (INPUT_BAR, input_bar, [(156, 250), (576, 596), (724, 794), (1194, 1264), (1324, 1352)]),
    (ICONS, icons, [(336, 342), (784, 790)]),
    (MAIN, main, [(5976, 5979), (9453, 9459), (11915, 11918), (19018, 19045)]),
    (REMOTE_ACCESS, remote_access, [(556, 561)]),
]:
    candidate_excerpts.append(f"===== {title} @ {COMMIT} =====")
    for start, end in ranges:
        candidate_excerpts.append(f"--- lines {start}-{end} ---")
        candidate_excerpts.append(lines_extract(text, start, end))
(ART / "candidate-static-excerpts.txt").write_text("\n\n".join(candidate_excerpts) + "\n")

oracle_excerpts = []
for title, text, ranges in [
    (ORACLE_INPUT, oracle_input, [(56, 67), (366, 398), (548, 593)]),
    (ORACLE_TOOLTIP, oracle_tooltip, [(41, 45), (217, 224)]),
    (ORACLE_APPLY, oracle_apply, [(262, 267), (286, 296), (469, 480), (546, 560)]),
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

static_analysis = {
    "lane": LANE,
    "started_at": started,
    "completed_at": now(),
    "candidate_commit": COMMIT,
    "candidate_subject": candidate_subject,
    "oracle_commit": oracle_head,
    "fleet44_commit_compared": FLEET44_COMMIT,
    "checks": checks,
    "blob_hashes": {"fleet44": fleet44_blobs, "candidate": candidate_blobs, "same": blob_same},
    "raw_facts": {
        "oracle_rect_count": oracle_rect_count,
        "candidate_stop_fill_consumers": stop_fill_consumers,
        "candidate_exact_glyph_consumers": exact_glyph_consumers,
        "exact_glyph_registered": exact_glyph_registered,
        "candidate_tooltip_has_keys": candidate_tooltip_has_keys,
        "button_region_term_hits": button_region_hits,
        "hidden_label": hidden_label,
        "hardcoded_prompt_denied_false": hardcoded_prompt,
        "hardcoded_cancel_denied_false": hardcoded_cancel,
        "upload_access_wired": upload_access_wired,
        "session_prompt_access_wired": session_prompt_access_wired,
        "session_cancel_access_wired": session_cancel_access_wired,
        "remote_access_resource_api": remote_access_resource_api,
    },
}
(ART / "static-analysis.json").write_text(json.dumps(static_analysis, indent=2) + "\n")
(ART / "pass-fail-matrix.json").write_text(json.dumps(matrix, indent=2) + "\n")

defects = [
    {
        "id": "DEFECT-1-stop-glyph-geometry-inexact",
        "severity": "visual-parity",
        "classification": "residual",
        "summary": "Both composer stop seats render stop-fill artwork (an 11x11 rounded-square path spanning 2.5..13.5 with radius about 1) instead of the oracle-exact 10x10 rect x3/y3/rx3. The exact composer-stop-exact asset exists but has no input_bar consumer.",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1203,1217; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789",
        "fleet44_overlap": "residual; input_bar.rs and icons.rs blobs are byte-identical to fleet44 candidate 2675a9da",
        "reproduction": "Open a running ordinary session in dsh-gpui and inspect either square stop glyph; compare against the React oracle. Static source is decisive because the SVG asset is embedded verbatim.",
    },
    {
        "id": "DEFECT-2-session-access-denial-not-projected-to-composer",
        "severity": "behavioral-access-parity",
        "classification": "new",
        "summary": "The GPUI owner hardcodes prompt_denied=false and cancel_denied=false and refreshes only fileUploads/upload from remote access; the resource-scoped ClientAccessState API exists but main.rs contains no session/prompt or session/cancel access lookup. Therefore Stop is not withheld when session/cancel is excluded and Send is not withheld when session/prompt is excluded, contrary to the oracle contract and tests.",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/README.md:103; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445",
        "candidate_ref": "rust/apps/dsh-gpui/src/main.rs:11915-11918,19042-19044; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:241-245,1194",
        "fleet44_overlap": "newly identified at fleet45. fleet44 DEFECT-2 is rejected as stated because stopAction===undefined is equivalent to cancelDenied in visible Session-backed states; this hardwired access projection is the actual primary-state defect.",
        "reproduction": "Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides Send/Stop buttons (while keyboard still reaches the Host for refusal); candidate facts can never represent those denials, so the buttons remain visible.",
    },
    {
        "id": "DEFECT-3-stop-tooltip-missing-stopkeys",
        "severity": "behavioral-visual-parity",
        "classification": "residual",
        "summary": "Both stop tooltips omit the registered stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. Candidate ComposerTooltip accepts only one label SharedString.",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1161-1178",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:576-591,744-794; rust/apps/dsh-gpui/src/main.rs:5976-5979,9453-9459",
        "fleet44_overlap": "residual; input_bar.rs blob is byte-identical to fleet44 candidate 2675a9da",
        "reproduction": "Hover or keyboard-focus a running composer's Stop control. Oracle exposes 'Stop generating Esc Esc' with two keycaps; candidate source can render only bare 'Stop generating'.",
    },
    {
        "id": "DEFECT-4-no-button-keyboard-or-aria-semantics",
        "severity": "accessibility-keyboard-parity",
        "classification": "residual",
        "summary": "Composer stop/primary controls are click-only Stateful Divs with no focus handle, focus tracking, Enter/Space key activation, aria-label, or aria-busy analogue; the hidden label div is not an accessible-name mechanism.",
        "oracle_ref": "packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:822-828,1163-1174",
        "candidate_ref": "rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:744-794,1194-1264",
        "fleet44_overlap": "residual; input_bar.rs blob is byte-identical to fleet44 candidate 2675a9da",
        "reproduction": "Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.",
    },
]

result = {
    "lane": LANE,
    "status": "fail",
    "candidate_commit": COMMIT,
    "central_commit": COMMIT,
    "integration_central_commit": "028c2cb85b1ba5c96cf2d330b1a6189f4fbe397d",
    "oracle_commit": oracle_head,
    "validated_at": now(),
    "static_only": True,
    "binary": binary_verification,
    "defects": defects,
    "passes": [
        "primaryStops derivation mechanically matches oracle (input_bar.rs:179 vs InputBar.tsx:376)",
        "interruptible independent-stop derivation mechanically matches oracle (input_bar.rs:196-197 vs InputBar.tsx:383)",
        "show_primary boolean shape mirrors oracle, but its input facts are hardwired false in the GPUI owner",
        "fleet44 DEFECT-2 is rejected as stated: candidate primary_disabled=cancel_denied is observably equivalent to oracle stopAction===undefined in Session-backed states because apply.ts always injects stop when a Session exists; the actual defect is missing access projection",
        "mouse-down propagation stop and click-to-InputBarEvent::Stop wiring remain present",
    ],
    "fleet44_reclassifications": {
        "fleet44-DEFECT-1-stop-glyph-geometry-inexact": "residual",
        "fleet44-DEFECT-2-stop-action-availability-missing": "rejected-as-stated/stale-invalid; replaced by DEFECT-2 access-denial projection defect",
        "fleet44-DEFECT-3-stop-tooltip-missing-stopkeys": "residual",
        "fleet44-DEFECT-4-no-aria-keyboard-semantics": "residual",
        "fleet44-pass-access-render-gating": "stale/incorrect pass; owner facts hardcode denial to false",
    },
    "matrix": matrix,
    "defect_count": len(defects),
}
(ART / "result.json").write_text(json.dumps(result, indent=2) + "\n")
(ART / "lane-output.json").write_text(json.dumps({
    "lane": LANE,
    "status": "fail",
    "summary": "4 defects: exact stop glyph, access-denial primary gating, stopKeys tooltip, and keyboard/ARIA semantics remain divergent at the exact candidate; input/icon implementation is byte-identical to fleet44.",
    "artifact_dir": str(ART),
    "defect_count": len(defects),
    "central_commit": COMMIT,
    "binary_built_at": "",
}, indent=2) + "\n")

matrix_rows = "\n".join(
    f"| {row['check']} | `{row['oracle_ref']}` | `{row['candidate_ref']}` | **{row['result']}** | {row['fleet44_overlap']} |"
    for row in matrix
)
defect_sections = "\n\n".join(
    f"### {defect['id']} — {defect['classification']}\n"
    f"{defect['summary']}\n\n"
    f"- Oracle: `{defect['oracle_ref']}`\n"
    f"- Candidate: `{defect['candidate_ref']}`\n"
    f"- fleet44 overlap: {defect['fleet44_overlap']}\n"
    f"- Reproduction: {defect['reproduction']}"
    for defect in defects
)
evidence = f"""# Lane stop-render-oracle-residual — fleet45 central028 candidate evidence

- Exact candidate: `{COMMIT}` (`{candidate_subject}`)
- TypeScript oracle: `{oracle_head}` at `/Users/devin/repos/deepseek-harness` (read-only)
- Validation started: `{started}`; completed: `{now()}`
- Static source rule: candidate evidence came from `git show {COMMIT}:<path>`; the parent checkout was never switched and no product file was edited.
- fleet44 comparison: `input_bar.rs` blob identical={blob_same[INPUT_BAR]}, `icons.rs` blob identical={blob_same[ICONS]}, `main.rs` blob identical={blob_same[MAIN]}. Thus the stop glyph, tooltip, and button-semantics implementation under test is byte-identical to fleet44 candidate `{FLEET44_COMMIT}`.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet45-runtime/build-manifest.json`, candidate `{manifest.get('candidate_commit')}`, built at `{manifest.get('built_at')}`.
- `dsh` sha256 match: `{binary_verification['binaries'].get('dsh', {}).get('sha256_matches_manifest')}`; `dsh-gpui` sha256 match: `{binary_verification['binaries'].get('dsh-gpui', {}).get('sha256_matches_manifest')}`.
- Binary launch time: none. Screenshot time: none. Runtime lock: not acquired. Reason: this lane's questions are mechanically decidable from exact embedded SVG assets and branch/event source; no runtime state can transform `stop-fill` into `composer-stop-exact`, add a keys parameter to `ComposerTooltip`, or add focus/key/ARIA handling absent from the control construction. No stale binary was used.

## Pass/fail matrix

| Check | Oracle reference | Candidate reference | Result | fleet44 overlap |
|---|---|---|---|---|
{matrix_rows}

## Defects and reproduction

{defect_sections}

## Important correction to fleet44 DEFECT-2

fleet44 described a missing independent stop-action-availability fact. That formulation does not survive mechanical oracle inspection: `stopAction` is `undefined` when `cancelDenied` is true, and `apply.ts` always injects a concrete `stop` closure whenever `sessionId` exists (`apply.ts:559`); it omits `stop` only for the no-Session composer (`apply.ts:469-480`), where `running` cannot produce a visible stop-primary state. Therefore candidate `primary_disabled = cancel_denied` is observably equivalent for that narrow expression. The real primary-state defect is different and more concrete: the GPUI owner hardcodes both access-denial facts false (`main.rs:19042-19043`) and wires only upload access (`main.rs:11915-11918`), despite the resource-scoped access API (`u009a/mod.rs:556-561`). This makes the oracle-mandated hiding of Send/Stop unreachable.

## Artifact index

- `result.json` — machine-readable verdict, defects, matrix, binary verification
- `static-analysis.json` — mechanical grep/branch facts and blob hashes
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
cat /Users/devin/dsh-fleet45-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet45-runtime/dsh /Users/devin/dsh-fleet45-runtime/dsh-gpui
stat -f '%Sm %N' -t '%Y-%m-%dT%H:%M:%S%z' /Users/devin/dsh-fleet45-runtime/dsh /Users/devin/dsh-fleet45-runtime/dsh-gpui
git -C {REPO} cat-file -t {COMMIT}
git -C {REPO} show {COMMIT}:{INPUT_BAR}
git -C {REPO} show {COMMIT}:{ICONS}
git -C {REPO} show {COMMIT}:{MAIN}
git -C {REPO} show {COMMIT}:{REMOTE_ACCESS}
git -C {REPO} rev-parse {FLEET44_COMMIT}:{INPUT_BAR} {COMMIT}:{INPUT_BAR}
git -C {REPO} rev-parse {FLEET44_COMMIT}:{ICONS} {COMMIT}:{ICONS}
git -C {ORACLE_REPO} rev-parse HEAD
python3 {ART}/validate_static.py
# No dsh/dsh-gpui process was launched; therefore /tmp/dsh45-runtime-lock was not acquired.
"""
(ART / "commands.txt").write_text(commands)

print(json.dumps({"status": "fail", "defect_count": len(defects), "artifact_dir": str(ART)}, indent=2))
