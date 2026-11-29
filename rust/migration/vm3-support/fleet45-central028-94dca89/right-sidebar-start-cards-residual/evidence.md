# fleet45 lane right-sidebar-start-cards-residual — evidence

Candidate validated: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation`, central028 integration).
Prior fleet44 candidate revalidated for overlap: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`.
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Verdict

**FAIL — all four fleet44 Start-card defects remain residual at the exact candidate.** The central028/wave aftermath did not touch the guide composition or `open_dock_page` control flow. Runtime at the fresh fleet45 binary confirms the same visible card column: exactly **Workspace files → New terminal → More tools**, with **no Browser card**, and the Workspace files chip visibly shows **⌥⌘P** on macOS.

## Mechanical candidate-vs-fleet44 proof

`static-analysis.json` compares exact `git show <commit>:rust/apps/dsh-gpui/src/main.rs` slices, not the mutable checkout:

| region | fleet44 lines | candidate lines | sha256 result |
|---|---:|---:|---|
| complete guide composition | 16021-16456 | 16182-16617 | identical `001e6b7d…b1800` |
| `open_dock_page` | 13741-13774 | 13902-13935 | identical `6609c6a8…c495` |
| post-More trailing lift | 16452-16460 | 16613-16621 | identical `1af763a4…46edc` |

The whole candidate diff in this file is `1 file changed, 166 insertions(+)`; `main-rs-diff-hunks.txt` shows insertions ending before line 19164, but none inside the guide/open-dock regions. The line shift is mechanical, not behavioral.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet45-runtime/build-manifest.json`
- Manifest candidate: `94dca89161d346718661593dcac0d0b06be36273`; built at `2026-11-29T06:01:22.763363+00:00`
- `dsh-gpui` sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, size 58,362,464 — matches manifest
- `dsh` sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, size 59,586,688 — matches manifest
- Binary verification time: `2026-11-29T06:04:09Z` (`runtime/binary-verification.json`)
- Lock `/tmp/dsh45-runtime-lock`: acquired by this lane/pid 13688 at `2026-11-29T06:11:03Z`, released `2026-11-29T06:11:57Z`. Immediately before acquisition, a prior lock whose owner pid 4795 was verified dead was removed as stale; no live lane lock was stolen.
- Launch: `2026-11-29T06:11:03Z`, gpui pid 23930. Backend reached Ready (`runtime/dsh-gpui.stderr2.log`).
- command-J dock probe changed the right-dock region on attempt 1 at `2026-11-29T06:11:54Z`.
- Start screenshot: `2026-11-29T06:11:54Z`, sha256 `c2ed755780aceae0b6e6c37491917837529fbcd368326a74b4e721096a7cc70e`.
- Process tree terminated, lock released, and isolated `home`, `instance`, `user-data`, and `workspace` runtime state removed.

Runtime evidence files:

- `runtime/11-start-guide.png` — full screen.
- `runtime/11-start-guide-rightcrop540.png` — right-dock crop, sha256 `591d91a4875be1892afd97900372abea3368588611aac5375ece979fe66a2242`.
- `runtime/11-files-chip-zoom.png` and `runtime/11-cards-zoom.png` — zoomed chip/card-order evidence.
- `runtime/runtime-summary.json` — machine-readable timestamps, hashes, metrics, observation.
- `runtime/actions2.jsonl` — input/lock/launch/probe log.

The first-run Preview Notice still overlays the left part of the column, but it does not obscure the card count, vertical order, right-side shortcut chips, or the direct New-terminal→More-tools adjacency. The visible runtime column is:

1. Workspace files — visible description fragment “this session's workspace”; chip visibly `⌥ ⌘ P`.
2. New terminal — visible description fragment “in the Session workspace”; chevron plus control/backquote chips.
3. More tools — directly below New terminal.

There is no fourth described Browser card between New terminal and More tools.

## Oracle vs candidate: exact references

### Ordering and content required by oracle

- `packages/client/ui-sidebar-right/src/client/tab-registry.ts:407-412` flattens guide entries and sorts by `order`.
- `packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`: `workspace`, command `workspace.files`, order 10, Workspace files title/description.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`: terminal guide entry order 20.
- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`: Browser guide entry, command `browser.new`, order 30, title/description/artwork.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173`: visible entries render first; More tools follows them.
- English oracle copy: Browser / Browse web pages; Workspace files / Browse files in this session's workspace; New terminal / Run commands in the Session workspace (see `oracle-excerpts.txt`).

### Candidate implementation

- `rust/apps/dsh-gpui/src/main.rs:16404`: files card id.
- `rust/apps/dsh-gpui/src/main.rs:16462`: terminal card id.
- `rust/apps/dsh-gpui/src/main.rs:16494`: More-tools card id.
- No `guide-entry-browser` or equivalent Browser card exists anywhere (`static-analysis.json`: `browser_guide_card_present=false`).
- Browser copy does exist in the candidate (`rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs:46-50`), and browser pages can be opened through menu action plumbing (`main.rs:13941`, `16557`), but neither fact creates a Start guide card.
- `main.rs:16187` uses plain `.justify_center()` on the scrollable guide.
- `main.rs:16393-16397` hardcodes files keys as macOS `⌥ ⌘ P` or non-macOS `Ctrl Alt P`; `main.rs:16457` renders those hardcoded keys.
- Candidate actual ToggleFiles bindings are `secondary-shift-f` at `main.rs:21138` and `21159`.
- `main.rs:13910-13914` early-returns when a page of the same kind already exists, selecting it and returning before the guide-closing path at `13916-13933`.

## Defect matrix / fleet44 overlap classification

| id | classification at 94dca89 | severity | evidence | summary |
|---|---|---|---|---|
| D1-browser-card-missing | **residual** | high | static + runtime | Oracle order is files(10), terminal(20), Browser(30), then More. Candidate/runtime order is files, terminal, More; Browser absent. Missing described card removes about 80px (66px card + 14px gap), shifting the centered chain by about 40px versus oracle geometry. |
| D2-shortcut-chip-hardcoded-web-binding | **residual** | medium | static + runtime | Workspace files chip is hardcoded `⌥⌘P`; oracle reads the live shortcut catalog and desktop macOS default is primary+P (`⌘P`). The chip also matches neither the oracle desktop default nor the app's own `secondary-shift-f` binding. |
| D3-unsafe-overflow-centering | **residual** | medium | static control flow | Oracle CSS is `justify-content: safe center` so overflow starts at the reachable top. Candidate uses plain `.justify_center()` in a scrollable column, so a short dock can clip the top of an overflowing guide. |
| D4-existing-files-page-leaves-guide-open | **residual** | medium | static control flow | Oracle always opens/reveals the target then closes the guide. Candidate returns early for an existing Files/Browser page before the guide-close path, leaving the source guide open. |

No fleet44 defect is fixed, no defect became merely stale, and no new Start-card order/content/geometry defect was found. Geometry rows not implicated by the missing card pass.

## Passing geometry/content rows

- Card geometry matches oracle numerics: width 380, max width full, min-height 56, horizontal padding 20, vertical padding 14, gap 14, 0.5 border, radius XL, layer background, 26px icon box (`oracle GuideBody.module.css:41-84`; candidate card chains at `main.rs:16404+`, `16462+`, `16494+`).
- Hero/column geometry matches: 56px compass hero, 16px hero margin, 14px column gap, 24px horizontal/14px vertical padding, vertical scrolling, trailing collapsible 10% lift (`oracle GuideBody.module.css:4-39`; candidate `main.rs:16182-16204`, `16613-16621`).
- Workspace files and New terminal visible copy is oracle copy; Browser copy is present in the candidate locale table but unused by a card.
- More-tools menu structure remains present; the defect is its position/content set caused by the absent Browser guide card, not the menu construction itself.

## Reproduction steps at candidate

1. Use the manifest-verified `/Users/devin/dsh-fleet45-runtime/dsh-gpui` binary at commit `94dca89161d346718661593dcac0d0b06be36273` with isolated `DSH_HOME`/instance/user-data.
2. Launch the native GPUI desktop, wait for backend Ready, create/select a session, then press command-J.
3. Open/inspect the Start tab. Observed: Workspace files, New terminal, More tools only; Browser is absent and More directly follows New terminal.
4. Observe Workspace files shortcut chip on macOS: `⌥⌘P`, not live-catalog `⌘P` and not the app's own `secondary-shift-f` binding.
5. Static reproduction for D4: open Files once, keep that Files tab, return to a guide tab, click Workspace files again; `open_dock_page` hits the early return at `main.rs:13910-13914` and never executes the guide-close block.
6. Static reproduction for D3: make the right dock short enough that the guide overflows; the scrollable column is centered with plain `.justify_center()` rather than CSS safe centering.

## Artifact index

- `result.json` — machine-readable verdict and defects.
- `pass-fail-matrix.json` — row-level matrix.
- `static-analysis.json`, `mechanical-comparison.json` — exact immutable source comparisons.
- `candidate-numbered-excerpts.txt`, `candidate-locale-excerpts.txt`, `oracle-excerpts.txt` — small source excerpts with line numbers.
- `main-rs-diff-hunks.txt` — diff hunk positions versus fleet44 candidate.
- `runtime/runtime-summary.json`, `runtime/actions2.jsonl`, `runtime/binary-verification.json`, screenshots and stdout/stderr logs.
- `commands.txt` — exact command record.
