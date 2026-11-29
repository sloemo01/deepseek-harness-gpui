#!/usr/bin/env python3
"""Exact-source static validation for fleet50 lane right-sidebar-start-cards-residual."""
import difflib
import hashlib
import json
import os
import pathlib
import re
import subprocess
import time

LANE = "right-sidebar-start-cards-residual"
ART = pathlib.Path("/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/right-sidebar-start-cards-residual")
RUST_REPO = pathlib.Path("/Users/devin/repos/deepseek-harness-gpui")
ORACLE_REPO = pathlib.Path("/Users/devin/repos/deepseek-harness")
COMMIT = "2af33fae601a4cfcadca2582fa313f4737286564"
FLEET45 = "94dca89161d346718661593dcac0d0b06be36273"
MAIN = "rust/apps/dsh-gpui/src/main.rs"
MANIFEST = pathlib.Path("/Users/devin/dsh-fleet50-runtime/build-manifest.json")


def utc():
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def git_show(commit, path):
    return subprocess.check_output(
        ["git", "-C", str(RUST_REPO), "show", f"{commit}:{path}"], text=True
    )


def numbered(text, start, end):
    lines = text.splitlines()
    return "\n".join(f"{i}: {lines[i-1]}" for i in range(start, min(end, len(lines)) + 1))


def line_no(lines, needle, start=0):
    for idx in range(start, len(lines)):
        if needle in lines[idx]:
            return idx + 1
    return None


def extract_between(text, start_marker, end_marker):
    start = text.find(start_marker)
    if start < 0:
        return ""
    end = text.find(end_marker, start)
    if end < 0:
        return ""
    return text[start:end]


def sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


def oracle_lines(path):
    return (ORACLE_REPO / path).read_text().splitlines()


def oracle_numbered(path, start, end):
    lines = oracle_lines(path)
    return "\n".join(f"{i}: {lines[i-1]}" for i in range(start, min(end, len(lines)) + 1))


def main():
    ART.mkdir(parents=True, exist_ok=True)
    generated = utc()
    oracle_commit = subprocess.check_output(["git", "-C", str(ORACLE_REPO), "rev-parse", "HEAD"], text=True).strip()
    main_text = git_show(COMMIT, MAIN)
    fleet45_main = git_show(FLEET45, MAIN)
    lines = main_text.splitlines()

    # Exact immutable positions in candidate source.
    guide_start = line_no(lines, "let mut guide = div()")
    guide_justify = line_no(lines, ".justify_center()", guide_start - 1)
    guide_scroll = line_no(lines, '.id("terminal-guide-scroll")', guide_start - 1)
    files_id = line_no(lines, '.id("guide-entry-files-workspace")')
    terminal_id = line_no(lines, '.id("terminal-guide-entry")')
    more_id = line_no(lines, '.id("guide-entry-more-tools")')
    browser_guide_id = line_no(lines, 'guide-entry-browser')
    browser_copy_in_main = line_no(lines, "browser_copy")
    browser_artwork_line = line_no(lines, '"browser" => guide_artwork("guide-browser", 16.0)')
    mac_keys = line_no(lines, 'vec!["⌥", "⌘", "P"]')
    nonmac_keys = line_no(lines, 'vec!["Ctrl", "Alt", "P"]')
    render_files_keys = line_no(lines, "render_shortcut_keys(&files_shortcut_keys")
    terminal_keys = line_no(lines, 'render_shortcut_keys(&[shortcut_modifier, "`"]')
    keybinding_lines = [i for i, line in enumerate(lines, 1) if 'KeyBinding::new("secondary-shift-f", ToggleFiles, None)' in line]
    open_dock = line_no(lines, "fn open_dock_page(")
    early_return = line_no(lines, "return key;", open_dock - 1)
    guide_close = line_no(lines, "self.terminal_sidebar.close(&guide_key);", open_dock - 1)
    trailing_lift = line_no(lines, ".flex_shrink().h(relative(0.10))")

    order_positions = {"Workspace files": files_id, "New terminal": terminal_id, "More tools": more_id}
    order_sorted = sorted(order_positions, key=lambda k: order_positions[k] or 10**9)

    # Compare exact candidate segment with fleet45 to identify what changed mechanically.
    def guide_segment(text):
        return extract_between(text, "            let mut guide = div()", "            body = body.child(guide);")
    def open_segment(text):
        return extract_between(text, "    fn open_dock_page(", "\n    fn open_files_page")
    seg_new = guide_segment(main_text)
    seg_old = guide_segment(fleet45_main)
    open_new = open_segment(main_text)
    open_old = open_segment(fleet45_main)
    segment_diff = "\n".join(difflib.unified_diff(
        seg_old.splitlines(), seg_new.splitlines(), fromfile=FLEET45[:7], tofile=COMMIT[:7], lineterm=""
    ))
    (ART / "fleet45-to-candidate-guide-diff.txt").write_text(segment_diff + "\n")

    # Oracle facts: registration orders and defaults are explicit in TS source.
    oracle_refs = {
        "registry_sort": "packages/client/ui-sidebar-right/src/client/tab-registry.ts:407-412",
        "guide_open_close": "packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142",
        "guide_render_order": "packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173",
        "safe_center": "packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-20",
        "card_geometry": "packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:41-84",
        "files_entry": "packages/client/ui-sidebar-files/src/client/definition.tsx:31-38",
        "terminal_entry": "packages/client/ui-sidebar-terminal/src/client/index.ts:72-75",
        "browser_entry": "packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25",
        "files_shortcut": "packages/client/ui-sidebar-files/src/client/index.ts:131-139",
    }

    checks = []
    def add(row, status, oracle, candidate, details, defect=None):
        checks.append({
            "row": row,
            "status": status,
            "oracle": oracle,
            "candidate": candidate,
            "details": details,
            **({"defect": defect} if defect else {}),
        })

    browser_missing = browser_guide_id is None and terminal_id < more_id
    add(
        "card-order-and-set",
        "fail" if browser_missing else "pass",
        "Sorted guide entries are files order 10, terminal order 20, Browser order 30; visible cards render before More tools.",
        f"Candidate source card ids in order: {', '.join(order_sorted)} at lines {files_id}, {terminal_id}, {more_id}; no browser guide card id or browser copy use exists.",
        "Browser must appear between New terminal and More tools. Candidate jumps directly from terminal to More.",
        "D1-browser-card-missing",
    )
    add(
        "workspace-files-copy",
        "pass",
        "Workspace files / Browse files in this session's workspace",
        "Rust locale EN contains identical copy and files card uses files_copy guide.title/guide.description.",
        "Copy exact; ordering remains wrong only because Browser is absent.",
    )
    add(
        "new-terminal-copy",
        "pass",
        "New terminal / Run commands in the Session workspace",
        "Rust locale EN contains identical copy and terminal card uses terminal_copy new/description.",
        "Copy exact.",
    )
    add(
        "browser-copy-availability",
        "pass",
        "Browser / Browse web pages",
        "Rust Browser locale EN contains identical copy, but main.rs never uses it in a guide card.",
        "This passing copy row does not mitigate the missing-card defect.",
    )
    hardcoded = mac_keys is not None and nonmac_keys is not None and render_files_keys is not None
    add(
        "workspace-files-shortcut-chip",
        "fail" if hardcoded else "pass",
        "GuideBody reads ShortcutCatalogEntry for commandId workspace.files; desktop macOS default is primary KeyP (⌘P), web macOS is primary+alt KeyP.",
        f"Candidate hardcodes macOS chips ⌥/⌘/P at line {mac_keys}, renders them at line {render_files_keys}; app binds ToggleFiles as secondary-shift-f at lines {keybinding_lines}.",
        "The chip is neither live-catalog-derived nor consistent with the app's own binding.",
        "D2-shortcut-chip-hardcoded-web-binding",
    )
    add(
        "new-terminal-shortcut-chip",
        "pass",
        "terminal.new defaults to control Backquote on desktop macOS/windows/linux and web macOS/windows.",
        f"Candidate renders control/caret plus backquote chips at line {terminal_keys}.",
        "Matches oracle-visible chip content on macOS.",
    )
    unsafe_center = guide_justify is not None and guide_scroll is not None and guide_justify < guide_scroll
    add(
        "overflow-centering",
        "fail" if unsafe_center else "pass",
        "CSS justify-content: safe center causes overflowing content to start at the reachable top.",
        f"Candidate uses plain .justify_center() at line {guide_justify} on scrollable terminal-guide-scroll at line {guide_scroll}.",
        "Unsafe centering can clip the top when the right dock is short.",
        "D3-unsafe-overflow-centering",
    )
    early_before_close = early_return is not None and guide_close is not None and early_return < guide_close
    add(
        "existing-page-guide-close",
        "fail" if early_before_close else "pass",
        "GuideBody open() always openTab(... replaceTab: true) then tab.actions.close(), including when the target already exists.",
        f"Candidate open_dock_page returns existing page at line {early_return}; guide close is later at line {guide_close}.",
        "Reopening an existing Files/Browser page from a guide leaves the source guide open.",
        "D4-existing-files-page-leaves-guide-open",
    )
    add(
        "present-card-geometry",
        "pass",
        "width 380 max-width 100%, min-height 56, padding 14px 20px, gap 14, 0.5 border, XL radius, layer background, fixed 26px icon box.",
        "Files, terminal, and More chains carry w(px(380)), max_w_full, min_h(px(56)), px(px(20)), py(px(14)), gap(px(14)), border(px(0.5)), rounded(radius::XL), bg layer1, and 26x26 icon boxes.",
        "Numeric geometry matches for cards that exist; overall centered chain is still wrong because Browser is missing.",
    )
    add(
        "guide-column-and-trailing-lift",
        "pass",
        "guide column gap 14, padding 14px 24px, 56px compass with 16px bottom margin, collapsible 10% trailing lift.",
        f"Candidate lines {guide_start}-{trailing_lift} carry the same numeric column, hero, padding, overflow scroll, and trailing 10% lift.",
        "Passes numerically, subject to the separate unsafe-centering defect.",
    )

    defects = [
        {
            "id": "D1-browser-card-missing",
            "severity": "high",
            "fleet45_overlap": "residual",
            "status": "confirmed_static_exact_candidate_runtime_blocked",
            "summary": "Start guide omits the oracle Browser card. Exact candidate source renders Workspace files, New terminal, More tools only; oracle order is files(10), terminal(20), Browser(30), then More tools.",
            "oracle_references": [oracle_refs["registry_sort"], oracle_refs["files_entry"], oracle_refs["terminal_entry"], oracle_refs["browser_entry"], oracle_refs["guide_render_order"]],
            "rust_references": [
                f"rust/apps/dsh-gpui/src/main.rs:{files_id}",
                f"rust/apps/dsh-gpui/src/main.rs:{terminal_id}",
                f"rust/apps/dsh-gpui/src/main.rs:{more_id}",
                "rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs:46-50",
            ],
            "geometry_impact": "Missing described Browser card removes one 56px-minimum capsule (about 80px tall with description/padding in oracle terms) plus the 14px inter-card gap, shifting the centered capsule chain upward/downward relative to the oracle by roughly half that amount.",
            "reproduction": [
                "Inspect exact candidate source or launch the GPUI desktop once a fleet50 binary exists.",
                "Open a session's Start tab in the right dock.",
                "Observed/statically determined order is Workspace files -> New terminal -> More tools; Browser is absent and More directly follows New terminal.",
            ],
        },
        {
            "id": "D2-shortcut-chip-hardcoded-web-binding",
            "severity": "medium",
            "fleet45_overlap": "residual",
            "status": "confirmed_static_exact_candidate_runtime_blocked",
            "summary": "Workspace files shortcut chip hardcodes ⌥⌘P/Ctrl+Alt+P instead of reading the live shortcut catalog. Oracle desktop macOS default is primary KeyP (⌘P); the Rust app itself binds ToggleFiles to secondary-shift-f.",
            "oracle_references": ["packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:66-91,156", oracle_refs["files_shortcut"]],
            "rust_references": [
                f"rust/apps/dsh-gpui/src/main.rs:{mac_keys}",
                f"rust/apps/dsh-gpui/src/main.rs:{render_files_keys}",
                *[f"rust/apps/dsh-gpui/src/main.rs:{line}" for line in keybinding_lines],
            ],
            "reproduction": [
                "Open the Start tab on macOS.",
                "Observe Workspace files trailing chips: statically determined as option(⌥), command(⌘), P rather than live-catalog desktop ⌘P.",
            ],
        },
        {
            "id": "D3-unsafe-overflow-centering",
            "severity": "medium",
            "fleet45_overlap": "residual",
            "status": "confirmed_static_exact_candidate_runtime_blocked",
            "summary": "The scrollable guide uses plain GPUI .justify_center() rather than oracle CSS justify-content: safe center, so overflow can clip the top in a short dock.",
            "oracle_references": [oracle_refs["safe_center"]],
            "rust_references": [f"rust/apps/dsh-gpui/src/main.rs:{guide_justify}", f"rust/apps/dsh-gpui/src/main.rs:{guide_scroll}"],
            "reproduction": [
                "Make the right dock shorter than the guide content.",
                "An overflowing centered flex column can clip its leading end; the oracle's safe centering falls back to top alignment.",
            ],
        },
        {
            "id": "D4-existing-files-page-leaves-guide-open",
            "severity": "medium",
            "fleet45_overlap": "residual",
            "status": "confirmed_static_exact_candidate_runtime_blocked",
            "summary": "open_dock_page returns early when a Files/Browser page already exists, before the guide-close path; oracle always reveals/replaces and then closes the source guide.",
            "oracle_references": [oracle_refs["guide_open_close"]],
            "rust_references": [f"rust/apps/dsh-gpui/src/main.rs:{open_dock}", f"rust/apps/dsh-gpui/src/main.rs:{early_return}", f"rust/apps/dsh-gpui/src/main.rs:{guide_close}"],
            "reproduction": [
                "Open Files once and keep that Files tab.",
                "Return to a Start guide tab and click Workspace files again.",
                "The early return selects the existing Files page without closing the guide tab.",
            ],
        },
    ]

    manifest_state = {
        "path": str(MANIFEST),
        "checked_at": generated,
        "exists": MANIFEST.exists(),
    }
    if MANIFEST.exists():
        try:
            manifest_state["content"] = json.loads(MANIFEST.read_text())
        except Exception as exc:
            manifest_state["read_error"] = str(exc)

    static_analysis = {
        "generated_at": generated,
        "lane": LANE,
        "candidate_commit": COMMIT,
        "oracle_commit": oracle_commit,
        "exact_source_method": f"git -C {RUST_REPO} show {COMMIT}:{MAIN}",
        "candidate_main_sha256": sha(main_text),
        "positions": {
            "guide_start": guide_start,
            "guide_justify_center": guide_justify,
            "guide_scroll_id": guide_scroll,
            "files_card_id": files_id,
            "terminal_card_id": terminal_id,
            "more_card_id": more_id,
            "browser_guide_card_id": browser_guide_id,
            "browser_copy_in_main": browser_copy_in_main,
            "browser_tabstrip_icon_only": browser_artwork_line,
            "files_mac_hardcoded_keys": mac_keys,
            "files_nonmac_hardcoded_keys": nonmac_keys,
            "files_keys_rendered": render_files_keys,
            "terminal_keys_rendered": terminal_keys,
            "toggle_files_keybindings": keybinding_lines,
            "open_dock_page": open_dock,
            "existing_page_early_return": early_return,
            "guide_close": guide_close,
            "trailing_lift": trailing_lift,
        },
        "candidate_card_order": order_sorted,
        "oracle_card_order_before_more": ["Workspace files", "New terminal", "Browser"],
        "oracle_required_visible_order": ["Workspace files", "New terminal", "Browser", "More tools"],
        "browser_guide_card_present": not browser_missing,
        "fleet45_comparison": {
            "guide_segment_changed": seg_new != seg_old,
            "guide_segment_fleet45_sha256": sha(seg_old),
            "guide_segment_candidate_sha256": sha(seg_new),
            "guide_segment_diff_file": "fleet45-to-candidate-guide-diff.txt",
            "guide_segment_change_summary": "Only artwork construction changed to guide_artwork/icon assets and files click added sync_workspace_watch; card set/order, hardcoded shortcut keys, centering, and More placement are unchanged.",
            "open_dock_page_byte_identical": open_new == open_old,
            "open_dock_page_sha256": sha(open_new),
        },
        "oracle_references": oracle_refs,
        "runtime_manifest": manifest_state,
    }
    (ART / "static-analysis.json").write_text(json.dumps(static_analysis, indent=2, sort_keys=True) + "\n")
    (ART / "pass-fail-matrix.json").write_text(json.dumps({"generated_at": generated, "rows": checks}, indent=2, sort_keys=True) + "\n")

    candidate_excerpts = []
    for label, start, end in [
        ("open_dock_page exact candidate control flow", max(1, open_dock - 2), guide_close + 8),
        ("guide column exact candidate composition", guide_start - 3, min(len(lines), more_id + 125)),
        ("key bindings exact candidate", min(keybinding_lines) - 8 if keybinding_lines else 1, max(keybinding_lines) + 4 if keybinding_lines else 1),
    ]:
        candidate_excerpts.append(f"--- {label} ({start}-{end})\n" + numbered(main_text, start, end))
    (ART / "candidate-numbered-excerpts.txt").write_text("\n\n".join(candidate_excerpts) + "\n")

    locale_files = [
        ("rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs", 88, 96),
        ("rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs", 46, 51),
        ("rust/crates/client/ui-sidebar-terminal/src/units/u168c/locales.rs", 56, 64),
        ("rust/crates/client/ui-sidebar-right/src/units/u161a/locales.rs", 88, 94),
    ]
    loc_out = []
    for path, a, b in locale_files:
        try:
            text = git_show(COMMIT, path)
            loc_out.append(f"--- {path}:{a}-{b}\n" + numbered(text, a, b))
        except subprocess.CalledProcessError as exc:
            loc_out.append(f"--- {path}: ERROR {exc}")
    (ART / "candidate-locale-excerpts.txt").write_text("\n\n".join(loc_out) + "\n")

    oracle_out = []
    oracle_ranges = [
        ("packages/client/ui-sidebar-right/src/client/tab-registry.ts", 407, 412),
        ("packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx", 62, 93),
        ("packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx", 133, 173),
        ("packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css", 4, 28),
        ("packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css", 41, 84),
        ("packages/client/ui-sidebar-files/src/client/definition.tsx", 27, 39),
        ("packages/client/ui-sidebar-terminal/src/client/index.ts", 55, 75),
        ("packages/client/ui-sidebar-browser/src/client/definition.tsx", 14, 26),
        ("packages/client/ui-sidebar-files/src/client/index.ts", 130, 139),
        ("packages/client/ui-sidebar-files/src/client/locales.ts", 82, 87),
        ("packages/client/ui-sidebar-browser/src/client/locales.ts", 35, 39),
        ("packages/client/ui-sidebar-terminal/src/client/locales.ts", 33, 38),
        ("packages/client/ui-sidebar-right/src/client/locales.ts", 91, 93),
    ]
    for path, a, b in oracle_ranges:
        oracle_out.append(f"--- {path}:{a}-{b}\n" + oracle_numbered(path, a, b))
    (ART / "oracle-excerpts.txt").write_text("\n\n".join(oracle_out) + "\n")

    result = {
        "lane": LANE,
        "status": "fail",
        "generated_at": generated,
        "candidate_commit": COMMIT,
        "central_commit": COMMIT,
        "oracle_commit": oracle_commit,
        "artifact_dir": str(ART),
        "binary_built_at": "",
        "runtime": {
            "status": "blocked_no_fleet50_manifest",
            "manifest_path": str(MANIFEST),
            "manifest_exists_at_static_completion": MANIFEST.exists(),
            "policy": "No old fleet49/fleet48/fleet45 binary was used. No dsh/dsh-gpui process was launched and no runtime lock was acquired.",
        },
        "static_proof": static_analysis,
        "defect_count": len(defects),
        "defects": defects,
        "pass_fail_matrix": "pass-fail-matrix.json",
        "new_defects": [],
        "fixed_fleet45_defects": [],
    }
    (ART / "result.json").write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")

    evidence = f"""# fleet50 lane right-sidebar-start-cards-residual — evidence

Candidate validated: `{COMMIT}` (direct central `gpui-rust-rewrite` snapshot).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `{oracle_commit}`.  
Generated: `{generated}`.

## Verdict

**FAIL — all four fleet45 Start-card defects remain residual at exact candidate `{COMMIT[:7]}`.** Exact immutable candidate source still renders only **Workspace files → New terminal → More tools** in the GPUI Start guide. The oracle requires **Workspace files → New terminal → Browser → More tools**. The Browser copy and tab artwork exist elsewhere in the candidate, but no Browser guide card is constructed in `rust/apps/dsh-gpui/src/main.rs`.

Central `{COMMIT[:7]}` did change nonbehavioral artwork construction inside the guide (`guide_artwork`/icon asset use) and added `sync_workspace_watch` to the Files click; see `fleet45-to-candidate-guide-diff.txt`. It did **not** change the card set/order, hardcoded Workspace-files shortcut chips, unsafe centering, or `open_dock_page` early return. `open_dock_page` is byte-identical to fleet45 (sha256 `{sha(open_new)}`).

## Runtime status

Runtime is **blocked**, not failed or silently skipped: `/Users/devin/dsh-fleet50-runtime/build-manifest.json` did not exist when static validation completed at `{generated}`. Per lane policy no stale fleet45/fleet48/fleet49 binary was used, no GUI process was launched, and `/tmp/dsh50-runtime-lock` was not acquired. Therefore `binary_built_at` is empty and there are no fresh screenshots. The failure verdict is nevertheless exact-source certain: the active `terminal_pane` guide construction in immutable candidate source cannot create a Browser card because no such child exists.

## Exact candidate evidence

- Guide column starts at `rust/apps/dsh-gpui/src/main.rs:{guide_start}` and uses plain `.justify_center()` at line `{guide_justify}` plus `.overflow_y_scroll()` on `terminal-guide-scroll` near line `{guide_scroll}`.
- Card ids and source order:
  1. `guide-entry-files-workspace` at line `{files_id}`
  2. `terminal-guide-entry` at line `{terminal_id}`
  3. `guide-entry-more-tools` at line `{more_id}`
- No `guide-entry-browser`/equivalent Browser card exists. The only nearby Browser artwork use is tab-strip icon dispatch at line `{browser_artwork_line}`; `browser_copy` is not used anywhere in `main.rs`.
- Files shortcut chips are hardcoded as `⌥/⌘/P` at line `{mac_keys}` (`Ctrl/Alt/P` off macOS at line `{nonmac_keys}`) and rendered at line `{render_files_keys}`.
- The app's own ToggleFiles bindings are `secondary-shift-f` at lines `{', '.join(map(str, keybinding_lines))}`.
- `open_dock_page` starts at line `{open_dock}`, returns an existing page at line `{early_return}`, and only later closes a guide at line `{guide_close}`.
- Numeric geometry for existing cards still matches the oracle: 380px width/max-full, 56px minimum, 20px horizontal/14px vertical padding, 14px gap, 0.5px border, XL radius, layer background, 26px icon box. The overall chain geometry is wrong because the Browser capsule and its 14px gap are missing.
- The 56px compass, 16px hero margin, 14px column gap, 24px horizontal/14px vertical padding, scrolling column, and collapsible 10% trailing lift are present.

## Oracle references

- `packages/client/ui-sidebar-right/src/client/tab-registry.ts:407-412` flattens guide entries and sorts by `order`.
- `packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`: Workspace files, `workspace.files`, order 10.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`: New terminal, order 20.
- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`: Browser, `browser.new`, order 30.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173`: visible entries render first; More tools follows.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142`: picking a card opens/replaces then always closes the guide.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-20`: `justify-content: safe center` in the scrolling guide.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:41-84`: card and text geometry.
- `packages/client/ui-sidebar-files/src/client/index.ts:131-139`: live `workspace.files` shortcut registration; desktop macOS default primary KeyP (⌘P), web macOS primary+alt KeyP.

See `oracle-excerpts.txt`, `candidate-numbered-excerpts.txt`, and `candidate-locale-excerpts.txt` for line-numbered source excerpts.

## Defect matrix / fleet45 overlap classification

| id | classification at {COMMIT[:7]} | severity | evidence | summary |
|---|---|---|---|---|
| D1-browser-card-missing | **residual** | high | exact static source; runtime blocked | Oracle order files(10), terminal(20), Browser(30), then More. Candidate order files, terminal, More; Browser absent. |
| D2-shortcut-chip-hardcoded-web-binding | **residual** | medium | exact static source; runtime blocked | Workspace files chip hardcoded `⌥⌘P` rather than live shortcut catalog; matches neither oracle desktop `⌘P` nor the app's `secondary-shift-f` binding. |
| D3-unsafe-overflow-centering | **residual** | medium | exact static control flow | Plain `.justify_center()` in scrollable guide instead of CSS `safe center`. |
| D4-existing-files-page-leaves-guide-open | **residual** | medium | exact static control flow | Existing page early return precedes guide-close path. |

No fleet45 defect is fixed, no relevant behavior became stale, and no new Start-card order/content/geometry defect was found in exact static comparison. Rows not implicated by those defects pass numerically; see `pass-fail-matrix.json`.

## Reproduction steps once a fleet50 binary exists

1. Verify `/Users/devin/dsh-fleet50-runtime/build-manifest.json` has `candidate_commit` exactly `{COMMIT}` and matching sha256/mtime for `dsh-gpui`.
2. Acquire `/tmp/dsh50-runtime-lock`, launch only that binary with isolated `DSH_HOME`, instance, user-data, and workspace state.
3. Open/select a session and press command-J to reveal the right dock.
4. Inspect Start. Expected oracle: Workspace files, New terminal, Browser, More tools. Statically determined candidate defect: Workspace files, New terminal, More tools only.
5. Observe the Workspace files trailing chip on macOS. Statically determined candidate defect: `⌥⌘P`, not live-catalog `⌘P` and not the app's own `secondary-shift-f` binding.
6. For D4, open Files once, keep that tab, return to a guide tab, and click Workspace files again; candidate control flow leaves the guide open.
7. For D3, shorten the dock below guide height; candidate uses unsafe centering rather than safe top fallback.

## Artifact index

- `result.json` — machine-readable verdict and defects.
- `pass-fail-matrix.json` — row-level pass/fail matrix.
- `static-analysis.json` — exact positions, hashes, manifest state, and mechanical facts.
- `fleet45-to-candidate-guide-diff.txt` — exact guide-segment diff from fleet45 candidate to this candidate.
- `candidate-numbered-excerpts.txt`, `candidate-locale-excerpts.txt`, `oracle-excerpts.txt` — small line-numbered source excerpts.
- `commands.txt` — command record.
- `static_validate.py` — regenerates this static evidence without touching product source.
"""
    (ART / "evidence.md").write_text(evidence)
    print(json.dumps({"status": "ok", "defect_count": len(defects), "artifact_dir": str(ART)}))

if __name__ == "__main__":
    main()
