# Fleet52 right-sidebar panels residual validation

Lane: `right-sidebar-panels-residual`  
Candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (direct central `gpui-rust-rewrite` snapshot)  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — all eight fleet45 lane-relevant defects remain residual at the exact candidate; several are changed in shape but none is fixed.**

## Runtime freshness and serialization

`/Users/devin/dsh-fleet52-runtime/build-manifest.json` names the exact candidate and records build time `2026-11-29T09:59:45.796335+00:00`.

Verified before launch (`runtime-summary.json` when the lane-owned run finishes; pre-verified copy in `logs/binary-verification-crosslane.json`):

- `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size `59335840`, manifest mtime `2026-11-29T09:59:45.675407+00:00`
- `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size `58411904`, manifest mtime `2026-11-29T09:59:45.547286+00:00`

Exact-candidate crosslane runtime evidence is copied with provenance from serialized sibling lane `right-sidebar-start-cards-residual`:

- binary verified at `2026-11-29T10:01:17Z` (`logs/binary-verification-crosslane.json`)
- lock acquired `2026-11-29T10:02:05Z`, launched `10:02:05Z`, start-guide screenshot `10:02:55Z`, lock released `10:02:58Z` (`logs/crosslane-start-cards-actions.jsonl`)
- `screenshots/crosslane-11-start-guide.png` sha256 `b741bc5268ea03cd2eb8ae74692692d0365976a8d7fe50840f77017c30187c5a`
- right crop `screenshots/crosslane-11-start-guide-rightcrop.png` sha256 `4934a013ffdedead603e58c692c36bfbe2ef91ff6c0bfbad4a3aad3efc9370a8`

The crosslane capture shows only **Workspace files**, **New terminal**, and **More tools**; no Browser card exists. A Preview Notice and unrelated OS windows obscure parts of the full-screen capture, but the right-side card sequence and Workspace-files shortcut chip remain visible in the crop.

This lane also completed its own serialized runtime measurement. It acquired `/tmp/dsh52-runtime-lock` at `2026-11-29T10:11:28.100761Z` after a 17.681s wait, launched verified `dsh-gpui` pid 43047 at `10:11:28.104353Z`, observed backend `Ready`, and released the lock at `10:12:15.508544Z` after quitting the process; runtime state was removed (`runtime-summary.json`, `logs/runtime-actions.jsonl`). Window metrics were `(x=160,y=190,width=1280,height=820)` at `10:11:50.887952Z` and again at `10:12:01/10:12:09`.

Lane-owned screenshots:

- `screenshots/02-start-guide.png` at `10:12:00.796782Z`, sha256 `e639c1436610a0ecc3d497a194b24f2a605d2edddf4670d6e695082576adf255`; crop sha256 `96993767cce8a916b05578542960608ecfc72d0c3a2cc35e6ecc63885079f701`. It shows exactly **Workspace files**, **New terminal**, **More tools** and no Browser card.
- `screenshots/03-shell-menu.png` at `10:12:02.982445Z`, sha256 `134321cf8fce6633b69ce6ae726c4b9f85cdf1335013fff77c811b1633fc6200`. It shows discovered `bash` selected and `zsh`, with compact aligned rows.
- `screenshots/04-terminal-after-owner-wait.png` at `10:12:08.525008Z`, sha256 `fa0908fe8f717741fe89a9d77c9790cb8fd22669a8ea98e2116d6c33265f5813`; crop sha256 `89f5a500038569e026f3fdcd079d44aaebc3fc408c77085bc6f69bca8b203ef1`. It shows a fresh bash prompt plus **“This view is read-only. Take control”** five seconds after terminal creation.
- `screenshots/05-shell-prompt-echo.png` at `10:12:11.268588Z`, sha256 `c9b42ba66b1c55a122898a8d1fe8a0eb2cecbaab811c24895d5018f5dbf3edd8`; crop sha256 `2e481f544586760412c28fa4f63c0111a2311e55d10eb242bcdb9c1fa6022c32`. Typed `echo RSP52_SHELL_OK` did not appear or execute because the fresh view remained read-only.

The terminal screenshots also measure the open right panel as x≈704 through the 1280px window edge, i.e. 576px wide, exactly `1280 * 0.45`; this corroborates the static width-solver pass.

The first acquired run (`10:10:06Z`-`10:10:49Z`) is preserved under `logs/invalid-backend-attempt/` and `screenshots/invalid-backend-attempt/`; that attempt used an invalid lane-local empty runtime package shape, so the Host exited before session creation and it is **not** product evidence. The corrected valid run above is the only lane-owned runtime evidence used for conclusions.

## Mechanical source comparison

Candidate facts were read with `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>` or `git grep <commit>`, never from the mutable parent branch. Machine-readable positions and negative grep results are in `static-analysis.json` and `logs/static-mechanical-checks.log`; small exact excerpts are under `excerpts/`.

Relevant fleet45→candidate drift:

- `logs/fleet45-to-candidate-guide-diff.txt`: artwork construction changed and Files click now syncs workspace watch; card set/order, hardcoded shortcut keys, unsafe centering, More placement, and `open_dock_page` early return are unchanged.
- `logs/fleet45-to-candidate-terminal-model-diff.txt`: only close ordering changed in `u004c/model.rs` (4 lines); startup refresh/mount coalescing did not change.
- `logs/fleet45-to-candidate-browser-view-diff.txt` plus integrated `main.rs`: Browser tab/body support is now partially integrated, but no fresh production access path or real web carrier exists.

## Defects

### RSP-001 — residual/changed, critical — Browser remains absent from fresh access paths

Oracle:

- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25` declares the Browser guide entry, order 30, command `browser.new`.
- `packages/client/ui-sidebar-browser/src/client/index.ts:47-63` registers desktop primary-`T` and web primary-alt-`T`, then opens Browser through `sidebarRight.openTabFromTarget`.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173` renders all entries in order before More tools.

Candidate:

- `rust/apps/dsh-gpui/src/main.rs:14096-14098` defines `open_browser_page`, and `main.rs:16320-16330` can render a Browser tab kind once one exists.
- But `open_browser_page` has only one call, `main.rs:16707`, inside the More-tools menu action.
- `main.rs:16696` still constructs `let menu_entries: [SidebarMenuEntry<'_>; 0] = []`, so that action is unreachable in the shipped fresh shell.
- `main.rs:16551-16767` renders Workspace files, New terminal, More tools only. There is no `guide-entry-browser` production element.
- `main.rs:21209-21230,21269-21286` has no `browser.new`/`NewBrowser` binding; `secondary-t` remains NewTerminal.

Runtime: exact-candidate crosslane screenshot confirms three cards and no Browser card.

Reproduction: launch candidate GPUI, create/open a session, open the right-sidebar Start guide. Observe no Browser card; open More tools and observe no Browser entry; press the oracle Browser shortcut. No Browser tab opens.

### RSP-002 — residual, critical — Browser panel still has no real web carrier/load completion

Oracle:

- `packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129` mounts the carrier viewport and only overlays start/loading/restore states.
- `IframeImpl.ts:84-98` and `ElectronWebViewImpl.ts:52-85` supply real carriers and report loaded/failed events.

Candidate:

- `rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:64-69` says the memory implementation deliberately does not render web content and native carrier integrations must consume/report generations.
- `frame.rs:214-222` only appends generation-tagged `BrowserRenderRequest` values.
- `rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs:280-303` renders a native empty/loading viewport, not a web view.
- `logs/static-mechanical-checks.log` shows `pending_requests` only in the memory frame and tests, and `handle_loaded` only as controller/frame forwarding. No production GPUI WebView/wry/iframe carrier exists.

Result: even if a Browser tab is restored or constructed programmatically, submitted pages remain blank/loading rather than rendering web content or completing load state.

### RSP-003 — residual, major — integrated missing-terminal recovery state absent

Oracle `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45` returns a centered missing-terminal recovery section with artwork, `role=alert` copy, and primary New terminal action before normal screen rendering.

Candidate:

- `rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-338` contains an oracle-like `TerminalBodyView` missing state.
- Exact integrated `rust/apps/dsh-gpui/src/main.rs` has no `TerminalBodyView` or `terminal-new-missing` reference (`logs/static-mechanical-checks.log`).
- `main.rs:15955-16061` can show read-only/reconnect/ended status rows, and `main.rs:16159-16172` maps issue/error into a generic bottom failure row; the missing state is not substituted for the screen.

A terminal whose backing process is no longer retained therefore falls into normal/blank screen plus footer error, without centered recovery artwork/button or the oracle in-place replacement semantics.

### RSP-004 — residual, major — unknown tab kind still falls through to Start guide

Oracle `packages/client/ui-sidebar-right/src/client/shell/SidebarRight.tsx:231-248` dispatches through `TabSlot` with localized `tab.unavailable` fallback at line 247.

Candidate:

- `main.rs:16288-16319` handles `text` and supplies unavailable only for an invalid text resource.
- `main.rs:16320-16330` handles `browser` and supplies unavailable only for a missing browser key.
- Every other `active_tab_kind` reaches the `else` at `main.rs:16332`, which constructs the Start-guide UI.

The correct empty-collapsed seed behavior remains non-defective; the residual defect is the unknown-kind fallback.

### GEO-002 — residual, medium — Workspace files shortcut mismatch

Oracle `packages/client/ui-sidebar-files/src/client/index.ts:130-139` defines desktop primary-`P` and web primary-alt-`P`; `GuideBody.tsx:133,156` displays live accelerator metadata.

Candidate:

- `main.rs:16542-16546` hardcodes macOS chips `⌥`, `⌘`, `P` and non-mac `Ctrl`, `Alt`, `P`.
- `main.rs:21225,21282` binds Files as `secondary-shift-f`, matching neither the displayed chip nor oracle desktop primary-`P`.

The exact crosslane runtime crop visibly shows the incorrect multi-modifier Workspace-files chip.

### GEO-003 — residual, medium — overflow uses unsafe plain centering

Oracle `GuideBody.module.css:14-28` uses `justify-content: safe center` plus a collapsible 10% trailing basis.

Candidate `main.rs:16335-16345` uses `.justify_center()` in the scrollable guide column; `main.rs:16764-16766` has the trailing tenth-height spacer. The spacer does not provide safe-center overflow fallback, so a short dock can clip leading capsules.

### GEO-004 — residual, medium — existing Files reveal does not close source guide

Oracle `GuideBody.tsx:138-142` calls `openTab(kind,{replaceTab:true})` and then `tab.actions.close()` unconditionally.

Candidate `main.rs:14057-14070` finds an existing tab, selects/expands it, and returns before the guide-close path at `main.rs:14071-14087`.

Reproduction: keep Files open, return to a Start guide, click Workspace files. The candidate leaves the guide open; oracle closes it.

### TERM-001 — residual, major — fresh terminal startup remains uncoalesced; read-only race remains possible

Oracle:

- `packages/api/terminal-controller/src/client/model.ts:124-134` returns an existing creation/loading promise before starting refresh.
- `packages/api/terminal-controller/src/terminal.ts:93-121` gives each new attachment input control and broadcasts control state.

Candidate:

- `rust/crates/api/terminal-controller/src/units/u004c/client.rs:144-160` still spawns `refresh()` before returning the view.
- `u004c/model.rs:164-186` mount can start refresh again when state is still idle.
- `u004c/model.rs:189-264` serializes individual refresh calls behind `operation_lock` but does not implement the oracle's promise-join behavior; a second call still performs a later recovery/adopt pass instead of joining the first creation operation.
- `u004c/model.rs:303-370` adopt/connect remains generation-based. The only fleet45→candidate model change is close joining the operation lock (`logs/fleet45-to-candidate-terminal-model-diff.txt`), not creation coalescing.

Thus the fleet44/fleet45 read-only race mechanism remains present. The valid lane-owned runtime run reproduced the symptom exactly: five seconds after opening a fresh bash terminal, `screenshots/04-terminal-after-owner-wait.png` shows **“This view is read-only. Take control”** above `bash-5.3$`; after typing `echo RSP52_SHELL_OK` and pressing Enter, `screenshots/05-shell-prompt-echo.png` still shows only the bare prompt and the read-only row, with no typed text or command output.

## Positive/pass checks

- Shell chooser states and geometry are materially aligned: `main.rs:16356-16499` implements loading, error+retry, empty state, selected rows, a 20px trigger, and exact 34px rows; oracle is `TerminalGuide.tsx:50-76` and `TerminalGuide.module.css:1-12`.
- Right-sidebar width solver is oracle-aligned: candidate `ui-core/src/layout/mod.rs:12-21,36-65` matches oracle `columns.ts:27-33,55-63`; `main.rs:20616-20628` requests `viewport * 0.45` clamped to 300 before solving. In the measured 1280px window the requested width is 576px.
- Basic guide card geometry matches oracle: 380px width, max full width, 56px minimum height, 14px gap, 20px horizontal/14px vertical padding, and 26px icon boxes (`main.rs:16551-16641`; oracle `GuideBody.module.css:41-80`).
- Empty collapsed-sidebar seed behavior remains correct and is not counted as a defect.

## Runtime-owned measurement status

The corrected lane-owned run completed successfully with backend `Ready`; see `runtime-summary.json` and `logs/runtime-actions.jsonl`. It definitively reproduced the fresh-terminal read-only shell-input defect. Screenshots from the invalid backend attempt are quarantined under `screenshots/invalid-backend-attempt/` and are not used as product evidence.

## Artifact/constraint compliance

No product source was edited. No commits, pushes, PRs, branch switches, worktrees, cargo builds, broad test suites, dependency installs, lock theft, or deletion outside this artifact directory and `/tmp/dsh52-right-sidebar-panels-runtime` occurred. Runtime mutable state is removed by the driver. Artifacts are screenshots, logs, JSON, small scripts, and small numbered source excerpts only.
