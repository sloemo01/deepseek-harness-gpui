# fleet51 lane right-sidebar-start-cards-residual — evidence

Candidate validated: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (direct central `gpui-rust-rewrite` snapshot).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Artifact generated/updated: `2026-11-29T09:31:06Z` and finalized after runtime validation.

## Verdict

**FAIL — all four fleet45 Start-card defects remain residual at exact candidate 43a8b50.** This is not a copied fleet45 conclusion: immutable candidate source was reinspected with `git show 43a8b500...:path`, the fleet45→candidate diff was mechanically compared, and a fresh manifest-matching fleet51 binary was launched and screenshotted.

Visible/runtime and static order is:

1. **Workspace files**
2. **New terminal**
3. **More tools**

The oracle requires:

1. **Workspace files** (order 10)
2. **New terminal** (order 20)
3. **Browser** (order 30)
4. **More tools** after all visible guide cards

There is no Browser guide card in the candidate's integrated GPUI Start guide. Browser locale copy and Browser tab-strip artwork exist elsewhere, but neither creates the missing guide card.

Central 43a8b50 did alter nonbehavioral artwork plumbing (`guide_artwork`/icon assets) and added `sync_workspace_watch` to the Files click; `fleet45-to-candidate-guide-diff.txt` shows those changes. It did **not** change the card set/order, hardcoded Workspace-files shortcut chips, unsafe centering, or existing-page early return. `open_dock_page` is byte-identical to fleet45, sha256 `7741b7ac7fd5ca489a7384482894efecfd306fdb2ce048b74f43f81af571ff0c`.

## Runtime freshness and serialization

Manifest: `/Users/devin/dsh-fleet51-runtime/build-manifest.json`

- Manifest candidate commit: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`
- Manifest built at: `2026-11-29T09:24:01.185045+00:00`
- Binary verification at: `2026-11-29T09:27:30Z` (`runtime/binary-verification.json`)
- `dsh-gpui` path: `/Users/devin/dsh-fleet51-runtime/dsh-gpui`
- `dsh-gpui` sha256: `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67` — matches manifest
- `dsh-gpui` size: `59,335,840` — matches manifest
- `dsh-gpui` mtime: `2026-11-29T09:24:01.073174Z` — matches manifest
- `dsh` sha256: `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, size `58,126,752`, mtime `2026-11-29T09:24:01.009701Z` — matches manifest
- Runtime lock: `/tmp/dsh51-runtime-lock`, acquired by this lane pid `82629` at `2026-11-29T09:28:03Z`, released `2026-11-29T09:28:56Z`. The lock was acquired by normal `mkdir` only after prior owners released it; no lock was removed or stolen.
- Launch: `2026-11-29T09:28:03Z`, GPUI pid `84045`; backend reached Ready (`runtime/dsh-gpui.stderr2.log`).
- Dock probe: right-dock region changed on attempt 1 at `2026-11-29T09:28:53Z` after command-J.
- Start-guide screenshot: `2026-11-29T09:28:53Z`, sha256 `1facd664eeb86745a450db27e5f150df2281338b0d714ce85d577f731308b58d`.
- More-click screenshot: `2026-11-29T09:28:55Z`. The Preview Notice modal blocked that click, so More-menu interaction is not claimed as runtime-validated; static source covers menu construction.
- Process exited after command-Q. Isolated runtime `home`, `instance`, `user-data`, and `workspace` directories were removed. The ephemeral localhost token in `runtime/dsh-gpui.stdout2.log` was redacted in the artifact.

Runtime evidence files:

- `runtime/11-start-guide.png` — full screen.
- `runtime/11-start-guide-rightcrop540.png` — right-dock crop; sha256 `5f2bad719a13dada0a6ce892562ab54d25cac1188c48ef85f32f6a0708619de3`.
- `runtime/11-files-chip-zoom.png` — Workspace-files chip zoom; sha256 `b5011b5b31cbc2773eabeda9928ed296e7c861c64fb8f751f67a7b45144b3174`.
- `runtime/11-cards-zoom.png` — enlarged card-column crop; sha256 `eae0b7a7a675519776bc3c704d2d2e97b62ecea68349e1790173b669cd2a3c11`.
- `runtime/runtime-summary.json` — machine-readable timestamps, process/lock data, dimensions, hashes, and observations.
- `runtime/actions2.jsonl` — input/launch/probe/screenshot/lock log.

The Preview Notice modal still overlays the left part of the guide, as it did in fleet45, but it does not obscure the card count, vertical order, right-side shortcut chips, descriptions, or direct New-terminal→More-tools adjacency. In the right crop the visible evidence is:

1. Workspace files card — visible title suffix `files`, description `this session's workspace`, and trailing `⌥ ⌘ P` chips.
2. New terminal card — visible title suffix `al`, description `in the Session workspace`, shell chevron and control/backquote chips.
3. More tools card — directly below New terminal.
4. No described Browser card between New terminal and More tools.

## Oracle vs candidate: exact references

### Ordering/content required by oracle

- `packages/client/ui-sidebar-right/src/client/tab-registry.ts:407-412` flattens registered guide entries and sorts by `order`.
- `packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`: `workspace`, command `workspace.files`, order 10, Workspace files title/description/artwork.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`: terminal guide entry order 20, New terminal title/description/artwork.
- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`: Browser guide entry, command `browser.new`, order 30, title/description/artwork.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173`: visible entries render first; More tools follows them.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142`: picking a guide card opens/replaces the target then always closes the guide.
- English oracle copy is in `oracle-excerpts.txt`: Workspace files / Browse files in this session's workspace; New terminal / Run commands in the Session workspace; Browser / Browse web pages; More tools.

### Candidate implementation at immutable commit

- Guide column starts at `rust/apps/dsh-gpui/src/main.rs:16335`; plain `.justify_center()` at `16340`; scrolling `terminal-guide-scroll` at `16344`.
- Card ids/source order:
  - `guide-entry-files-workspace` at `rust/apps/dsh-gpui/src/main.rs:16553`
  - `terminal-guide-entry` at `rust/apps/dsh-gpui/src/main.rs:16612`
  - `guide-entry-more-tools` at `rust/apps/dsh-gpui/src/main.rs:16644`
- No `guide-entry-browser` or equivalent Browser card exists. `browser_copy` is absent from `main.rs`; Browser artwork at `main.rs:15753` is only tab-strip icon dispatch.
- Files shortcut chips are hardcoded: macOS `⌥/⌘/P` at `main.rs:16543`, non-macOS `Ctrl/Alt/P` at `16545`, rendered at `16607`.
- Candidate ToggleFiles key bindings are `secondary-shift-f` at `main.rs:21225` and `21282`.
- `open_dock_page` starts at `main.rs:14057`, returns an existing page at `14069`, and only later closes a guide at `14083`.
- Browser English copy does exist in `rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs:46-50`, but is unused by a Start card.

## Defect matrix / fleet45 overlap classification

| id | classification at 43a8b50 | severity | evidence | summary |
|---|---|---|---|---|
| D1-browser-card-missing | **residual** | high | exact static source + fresh runtime screenshot | Oracle order files(10), terminal(20), Browser(30), then More. Candidate/runtime order is files, terminal, More; Browser absent. Missing described card removes about 66px plus 14px gap, shifting the centered chain roughly 40px versus oracle geometry. |
| D2-shortcut-chip-hardcoded-web-binding | **residual** | medium | exact static source + fresh runtime chip evidence | Workspace files chip is hardcoded `⌥⌘P`; oracle reads the live shortcut catalog and desktop macOS default is primary+P (`⌘P`). The chip also matches neither the oracle desktop default nor the app's own `secondary-shift-f` binding. |
| D3-unsafe-overflow-centering | **residual** | medium | exact static control flow | Oracle CSS is `justify-content: safe center` so overflow starts at the reachable top. Candidate uses plain `.justify_center()` in a scrollable column, so a short dock can clip the top of an overflowing guide. |
| D4-existing-files-page-leaves-guide-open | **residual** | medium | exact static control flow | Oracle always opens/reveals the target then closes the guide. Candidate returns early for an existing Files/Browser page before the guide-close path, leaving the source guide open. |

No fleet45 defect is fixed, no relevant defect became stale, and no new Start-card order/content/geometry defect was found. Geometry/content rows not implicated by these defects pass; see `pass-fail-matrix.json`.

## Passing rows / exact geometry comparison

- Existing-card numeric geometry matches oracle: width 380, max width full, min-height 56, horizontal padding 20, vertical padding 14, gap 14, 0.5px border, XL radius, layer background, fixed 26px icon box (`oracle GuideBody.module.css:41-84`; candidate card chains at `main.rs:16553+`, `16612+`, `16644+`). Runtime crop is consistent with described cards being taller than the title-only More card and separated by uniform gaps.
- Guide column numeric geometry matches oracle: 56px compass hero, 16px hero margin, 14px column gap, 24px horizontal/14px vertical padding, vertical scrolling, collapsible 10% trailing lift (`oracle GuideBody.module.css:4-39`; candidate `main.rs:16335-16354`, trailing lift `16766`).
- Workspace files and New terminal copy is oracle copy. Browser copy exists in the candidate locale table but is not used by a card.
- Files/terminal/More artwork path data in candidate SVG assets matches oracle path data; central's artwork construction change did not introduce a new artwork-content defect.

## Reproduction steps at candidate

1. Verify `/Users/devin/dsh-fleet51-runtime/build-manifest.json` has candidate commit `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` and matching sha256/size/mtime for `dsh-gpui` (already recorded in `runtime/binary-verification.json`).
2. Acquire `/tmp/dsh51-runtime-lock`; do not remove another live lane's lock.
3. Launch `/Users/devin/dsh-fleet51-runtime/dsh-gpui` with isolated `DSH_HOME`, desktop instance, user-data, and workspace state, with `DSH_DESKTOP_HOST=/Users/devin/dsh-fleet51-runtime/dsh`.
4. Wait for backend Ready, create/select a session, then press command-J to reveal the right dock/Start tab.
5. Observed at 43a8b50: Workspace files, New terminal, More tools only; Browser is absent and More directly follows New terminal.
6. Observe Workspace files shortcut chip on macOS: `⌥⌘P`, not live-catalog `⌘P` and not the app's own `secondary-shift-f` binding.
7. Static reproduction for D4: open Files once, keep that Files tab, return to a guide tab, click Workspace files again; `open_dock_page` hits the early return at `main.rs:14069` and never executes the guide-close block at `14083`.
8. Static reproduction for D3: make the right dock short enough that the guide overflows; the scrollable column is centered with plain `.justify_center()` rather than CSS safe centering.

## Artifact index

- `result.json` — machine-readable verdict, defects, freshness, runtime summary, overlap classification.
- `pass-fail-matrix.json` — row-level pass/fail matrix.
- `static-analysis.json` — exact immutable positions, hashes, oracle references, manifest state, mechanical facts.
- `fleet45-to-candidate-guide-diff.txt` — exact guide-segment diff from fleet45 candidate to 43a8b50.
- `candidate-numbered-excerpts.txt`, `candidate-locale-excerpts.txt`, `oracle-excerpts.txt` — small line-numbered source excerpts.
- `runtime/runtime-summary.json`, `runtime/actions2.jsonl`, `runtime/binary-verification.json`, screenshots, stdout/stderr logs.
- `commands.txt` — exact material command record.
- `static_validate.py`, `runtime_validate.py`, `runtime/macgui.py` — validation helpers used; they are artifact copies and do not modify product source.
