# Fleet51 right-sidebar panels residual validation

Lane: `right-sidebar-panels-residual`  
Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 7 lane-relevant defects remain residual. fleet45 TERM-001 is fixed at this candidate.**

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet51-runtime/build-manifest.json` names exact candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` and build time `2026-11-29T09:24:01.185045+00:00`. `logs/binary-verification.json` verifies:

- `dsh-gpui` sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, size `59335840`, mtime `2026-11-29T09:24:01.073174Z`
- `dsh` sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, size `58126752`, mtime `2026-11-29T09:24:01.009701Z`

The lane acquired `/tmp/dsh51-runtime-lock` at `2026-11-29T09:35:47.974953Z` after a fair 51.291s mkdir-lock wait, launched pid 86476 at `09:35:47.975304Z`, saw backend ready at `09:35:50.080896Z`, released the lock at `09:36:13.789985Z`, killed the process tree, and removed `/tmp/dsh51-right-sidebar-panels-runtime`. No live lock was stolen.

Runtime screenshots:

- Start guide `09:36:00.230095Z`: `screenshots/01-start-guide-rightcrop600.png` — exactly **Workspace files → New terminal → More tools**, no Browser; Workspace chip visibly `⌥ ⌘ P`.
- More menu `09:36:01.818789Z`: `screenshots/02-more-menu-rightcrop620.png` — only Browse other plugins / Create your plugin, no Browser entry.
- Shell chooser `09:36:04.179273Z`: `screenshots/03-shell-menu-rightcrop620.png` — bash/zsh rows render; bash selected.
- Terminal echo `09:36:11.397387Z`: `screenshots/05-terminal-echo-rightcrop620.png` — `RSP51_WRITABLE_OK` output and `bash-5.3$` prompt, no read-only/Take-control row.
- Window metrics: x=160, y=190, width=1280, height=820. The right crop boundary implies a 576px dock at 1280px width, exactly `0.45 * 1280`.

Input was sent before the first shell prompt had painted; the runtime therefore proves writability/execution and final prompt visibility, not typed-echo presentation.

## Defect conclusions

### RSP-001 — residual critical — Browser absent from fresh access paths

Oracle Browser is guide order 30 with `browser.new` and desktop primary-T (`packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`, `index.ts:48-55,62`). Candidate `rust/apps/dsh-gpui/src/main.rs:16542-16696` renders Workspace files, New terminal, More tools only; `main.rs:16696` is still a zero-length `menu_entries`; `main.rs:21224` binds `secondary-t` to `NewTerminal`. `open_browser_page` exists at `main.rs:14096-14098` only behind dead `browser:` menu handling. Fresh runtime confirms the missing Browser card and menu entry.

### RSP-002 — residual critical — Browser has no real carrier/load-completion consumer

`rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:64-79` explicitly says the memory frame does not render web content. `view.rs:280-303` renders `browser-native-viewport` as a blank/loading placeholder. `logs/carrier-consumer-grep.txt` finds `pending_requests`, `handle_loaded`, and `handle_load_failed` only in declarations, controller forwarding, and unit tests. Oracle mounts real iframe/webview carriers.

### RSP-003 — residual major — missing-terminal recovery absent in integrated shell

Oracle `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:36-45` returns centered artwork, role=alert missing-terminal copy, and a primary New terminal replacement before rendering a screen. Candidate has an oracle-like `TerminalBodyView`, but integrated `main.rs` does not use it. `main.rs:15929-16174` still renders normal rows/blank screen and appends only the generic footer at `16159-16172`. The integrated terminal body region is byte-identical to fleet45.

### RSP-004 — residual major — unknown tab kind falls through to Start guide

Oracle `SidebarRight.tsx:241-248` renders `tab.unavailable` for an unregistered kind. Candidate `main.rs:16320-16345` special-cases browser and then sends every other non-files/text kind into the Start-guide `else`. The two `tab.unavailable` uses at `16317`/`16329` are nested invalid-resource/browser-key cases, not unknown-kind fallback. Empty collapsed seed behavior is correct and is not counted as a defect.

### GEO-002 — residual medium — Workspace files shortcut mismatch

Oracle desktop is primary-P (`packages/client/ui-sidebar-files/src/client/index.ts:133-138`). Candidate hardcodes `⌥⌘P` at `main.rs:16542-16546` and binds ToggleFiles to `secondary-shift-f` at `21225`/`21282`. Runtime crop visibly shows `⌥ ⌘ P`.

### GEO-003 — residual medium — unsafe overflow centering

Oracle `GuideBody.module.css:9-28` uses `justify-content: safe center` and a collapsible 10% trailing basis. Candidate implements the trailing spacer at `main.rs:16764-16766` but still uses plain `.justify_center()` with `.overflow_y_scroll()` at `16335-16345`, so overflowing content can clip leading capsules.

### GEO-004 — residual medium — existing page reveal does not close guide

Oracle `GuideBody.tsx:138-142` opens/replaces then closes the guide unconditionally. Candidate `open_dock_page` returns early for an existing page at `main.rs:14065-14069`, before guide closing at `14082-14087`. This region is byte-identical to fleet45.

## Fixed fleet45 item

### TERM-001 — fixed — fresh terminal default writability

Fresh exact-candidate runtime accepted the injected command, printed `RSP51_WRITABLE_OK`, and returned a `bash-5.3$` prompt without a read-only/Take-control row. Static candidate evidence is consistent: refresh is serialized by `operation_lock` (`u004c/model.rs:189-264`), inventory joins a single in-flight discovery, close joins creation (`model.rs:706-710`), and Host attach assigns the newest attachment control before producing its writable snapshot (`u004b/terminal.rs:225-259`). This item is therefore classified **fixed**, while typed-echo presentation remains unvalidated for the reason above.

## Passing checks

- Shell chooser structure: exact source implements loading, error+retry, empty state, selected rows, and 34px rows; runtime shows bash/zsh rows correctly.
- Basic guide geometry: 380px width, 56px min height, 14px gap, 20/14 padding, 26px icon boxes.
- Default right-sidebar width: 300px minimum, 0.7 maximum ratio, 0.45 default ratio match oracle; runtime geometry at 1280px is consistent with 576px.
- Collapsed-empty sidebar guide seeding is correct oracle behavior, not a defect.

## Machine-readable evidence

- `result.json` — complete defect detail and timing
- `pass-fail-matrix.json` — row-level matrix
- `static-analysis.json` — exact mechanical checks and line markers
- `logs/carrier-consumer-grep.txt` — exact carrier consumer grep
- `logs/runtime-actions.jsonl` — serialized runtime action timestamps
- `runtime/runtime-summary.json` — screenshot hashes/timing
- `excerpts/` — exact candidate and oracle numbered excerpts

No product source was edited. No commits, pushes, PRs, branch switches, worktrees, cargo builds, dependency installs, or broad test suites occurred.
