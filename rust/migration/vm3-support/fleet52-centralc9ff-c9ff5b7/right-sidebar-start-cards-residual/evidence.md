# fleet52 lane right-sidebar-start-cards-residual — evidence

Candidate validated: `c9ff5b7565c004d124b2c523119c712b01256938` (direct central `gpui-rust-rewrite` snapshot).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Finalized: `2026-11-29T10:06:15Z`.

## Verdict

**FAIL — all four fleet45 Start-card defects remain residual at exact candidate c9ff5b75.** This is not copied fleet45/fleet51 evidence: immutable candidate source was reinspected with `git show c9ff5b7565c004d124b2c523119c712b01256938:path`, mechanically compared with both the fleet45 candidate and the immediate fleet51 candidate, and a fresh manifest-matching fleet52 binary was launched and screenshotted.

Runtime-visible order is:

1. **Workspace files**
2. **New terminal**
3. **More tools**

The oracle requires:

1. **Workspace files** (order 10)
2. **New terminal** (order 20)
3. **Browser** (order 30)
4. **More tools** after all visible guide cards

There is no Browser guide card in the integrated GPUI Start guide. Browser locale copy and Browser tab-strip/menu capability exist elsewhere, but neither creates the missing guide card.

Central c9ff5b75's relevant guide composition and `open_dock_page` control flow are byte-identical to immediate fleet51 candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (guide sha256 `359d5b802778680a52676b824823d3a77fece67c7f920a92a434a10562d256f4`; open-dock sha256 `7741b7ac7fd5ca489a7384482894efecfd306fdb2ce048b74f43f81af571ff0c`). Versus fleet45, the only guide-segment diff is nonbehavioral artwork construction plus `sync_workspace_watch` in the Files click (`fleet45-to-candidate-guide-diff.txt`); it does not affect card set/order, shortcut chips, centering, or the early return.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`
- Manifest candidate: `c9ff5b7565c004d124b2c523119c712b01256938`; built at `2026-11-29T09:59:45.796335+00:00`
- Binary verification time: `2026-11-29T10:01:17Z` (`runtime/binary-verification.json`)
- `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size 59,335,840, manifest match
- `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size 58,411,904, manifest match
- `/tmp/dsh52-runtime-lock` was initially occupied by `slash-catalog-residual` owner pid 16669. That pid was verified dead before the stale directory was removed; no live lane lock was stolen. This lane then acquired the lock at `2026-11-29T10:02:05Z` as pid 23766 and released it at `2026-11-29T10:02:58Z`.
- Launch: `2026-11-29T10:02:05Z`, gpui pid 31395, isolated `DSH_HOME`, instance, user-data, and workspace. Backend reached Ready (`runtime/dsh-gpui.stderr2.log`).
- command-J dock probe changed the right-dock region on attempt 1 at `2026-11-29T10:02:55Z`.
- Start screenshot: `2026-11-29T10:02:55Z`, sha256 `b741bc5268ea03cd2eb8ae74692692d0365976a8d7fe50840f77017c30187c5a`.
- Process tree terminated, lock released, and isolated runtime state removed. The next lane acquired the lock only after release.

Runtime evidence files:

- `runtime/11-start-guide.png` — full screen.
- `runtime/11-start-guide-rightcrop540.png` — right-dock crop, sha256 `5f2bad719a13dada0a6ce892562ab54d25cac1188c48ef85f32f6a0708619de3`.
- `runtime/11-files-chip-zoom.png` — zoomed Workspace-files chip evidence, sha256 `b5011b5b31cbc2773eabeda9928ed296e7c861c64fb8f751f67a7b45144b3174`.
- `runtime/11-cards-zoom.png` — zoomed card order/adjacency evidence.
- `runtime/runtime-summary.json` — machine-readable timestamps, hashes, metrics, lock record, and observation.
- `runtime/actions2.jsonl` — input/lock/launch/probe log.

The first-run Preview Notice overlays the left part of the capsule titles, but it does not obscure the card count, vertical order, right-side shortcut chips, right-edge geometry, or direct New-terminal→More-tools adjacency. The visible runtime column is:

1. Workspace files — description fragment “this session's workspace”; chip visibly `⌥ ⌘ P`.
2. New terminal — description fragment “in the Session workspace”; chevron plus control/backquote chips.
3. More tools — directly below New terminal.

No fourth described Browser card appears between New terminal and More tools or anywhere below; the lower guide area is empty. In the right crop the three visible capsules share the same 380px width/right edge; the two described cards are followed by the title-only More capsule after the same approximately 14px gap. Runtime raster bounds are approximate because of antialiasing and modal dimming, but they corroborate the exact static numeric geometry.

## Oracle vs candidate: exact references

### Ordering and content required by oracle

- `packages/client/ui-sidebar-right/src/client/tab-registry.ts:407-412` flattens guide entries and sorts by `order`.
- `packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`: Workspace files, command `workspace.files`, order 10.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`: New terminal guide entry, order 20.
- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`: Browser guide entry, command `browser.new`, order 30.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173`: visible entries render first; More tools follows them.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/guide-pins.ts:35-42`: the default unpinned list is empty, so the registered Browser card is visible by default.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142`: picking a card opens/replaces then always closes the guide.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-20`: `justify-content: safe center` in the scrolling guide.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:41-84`: card and text geometry.
- `packages/client/ui-sidebar-files/src/client/index.ts:131-139`: live `workspace.files` shortcut registration; desktop macOS default primary KeyP (`⌘P`), web macOS primary+alt KeyP.

### Candidate implementation at exact c9ff5b75

- `rust/apps/dsh-gpui/src/main.rs:16553`: files card id.
- `rust/apps/dsh-gpui/src/main.rs:16612`: terminal card id.
- `rust/apps/dsh-gpui/src/main.rs:16644`: More-tools card id.
- No `guide-entry-browser` or equivalent Browser guide card exists anywhere (`static-analysis.json`: `browser_guide_card_present=false`; `browser_copy_in_main=null`).
- Browser copy exists at `rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs:46-50`, but `main.rs` never uses it as a guide card. Browser artwork dispatch at `main.rs:15753` is tab-strip/menu capability, not a Start card.
- `main.rs:16340` uses plain `.justify_center()` on the scrollable `terminal-guide-scroll` column at `main.rs:16344`.
- `main.rs:16542-16545` hardcodes files keys as macOS `⌥ ⌘ P` or non-macOS `Ctrl Alt P`; `main.rs:16607` renders those hardcoded keys.
- Candidate actual ToggleFiles bindings are `secondary-shift-f` at `main.rs:21225` and `main.rs:21282`.
- `main.rs:14057-14069` returns early when a page of the same kind already exists, selecting it and returning before the guide-closing path at `main.rs:14082-14087`.

## Defect matrix / fleet45 overlap classification

| id | classification at c9ff5b75 | severity | evidence | summary |
|---|---|---|---|---|
| D1-browser-card-missing | **residual** | high | exact static + fresh runtime | Oracle order files(10), terminal(20), Browser(30), then More. Candidate/runtime order is files, terminal, More; Browser absent. Missing described card removes about 80-82px including gap, shifting centered geometry by roughly half that amount. |
| D2-shortcut-chip-hardcoded-web-binding | **residual** | medium | exact static + fresh runtime | Workspace files chip is hardcoded `⌥⌘P`; oracle reads the live shortcut catalog and desktop macOS default is `⌘P`. It also does not match the app's own `secondary-shift-f` binding. |
| D3-unsafe-overflow-centering | **residual** | medium | exact static control flow | Oracle CSS is `justify-content: safe center` so overflow starts at the reachable top. Candidate uses plain `.justify_center()` in a scrollable column, so a short dock can clip the top. |
| D4-existing-files-page-leaves-guide-open | **residual** | medium | exact static control flow | Oracle always opens/reveals the target then closes the guide. Candidate returns early for an existing Files/Browser page before the guide-close path, leaving the source guide open. |

No fleet45 defect is fixed, no defect became merely stale, and no new Start-card order/content/geometry defect was found. Rows not implicated by these defects pass; see `pass-fail-matrix.json`.

## Passing geometry/content rows

- Existing-card geometry matches oracle numerics in exact source: width 380, max width full, min-height 56, horizontal padding 20, vertical padding 14, internal gap 14, 0.5 border, XL radius, layer background, fixed 26px icon box (`oracle GuideBody.module.css:41-84`; candidate `main.rs:16553-16607`, `16612-16641`, `16644-16694`).
- Guide column geometry matches: 56px compass hero, 16px hero margin, 14px column gap, 24px horizontal/14px vertical padding, vertical scrolling, collapsible 10% trailing lift (`oracle GuideBody.module.css:4-39`; candidate `main.rs:16335-16353`, `16763-16766`).
- Workspace files and New terminal copy match oracle English copy exactly (`candidate-locale-excerpts.txt` and `oracle-excerpts.txt`).
- Browser copy is present in the candidate Browser locale table but unused by a card.
- More tools title copy is present and its card geometry matches; its incorrect position/content set is caused by the absent Browser guide card.

## Reproduction steps at candidate

1. Verify `/Users/devin/dsh-fleet52-runtime/build-manifest.json` has `candidate_commit` exactly `c9ff5b7565c004d124b2c523119c712b01256938` and matching sha256/size/mtime for `dsh-gpui` and `dsh`.
2. Acquire `/tmp/dsh52-runtime-lock`, launch only `/Users/devin/dsh-fleet52-runtime/dsh-gpui` with isolated `DSH_HOME`, instance, user-data, and workspace state, with `DSH_DESKTOP_HOST=/Users/devin/dsh-fleet52-runtime/dsh`.
3. Open/select a session and press command-J to reveal the right dock.
4. Inspect Start. Observed at c9ff5b75: Workspace files, New terminal, More tools only; Browser absent and More directly follows New terminal.
5. Observe the Workspace files trailing chip on macOS: `⌥⌘P`, not live-catalog `⌘P` and not the app's own `secondary-shift-f` binding.
6. Static reproduction for D4: open Files once, keep that Files tab, return to a guide tab, click Workspace files again; `open_dock_page` hits the early return at `main.rs:14065-14069` and never executes the guide-close block at `main.rs:14082-14087`.
7. Static reproduction for D3: make the right dock shorter than guide height; the scrollable column is centered with plain `.justify_center()` rather than CSS safe centering.

## Artifact index

- `result.json` — machine-readable verdict and defects.
- `pass-fail-matrix.json` — row-level pass/fail matrix.
- `static-analysis.json` — exact immutable positions, hashes, manifest state, oracle references, and mechanical facts.
- `fleet45-to-candidate-guide-diff.txt` — exact guide-segment diff from fleet45 candidate to c9ff5b75.
- `fleet51-comparison.json` — byte-identity proof for relevant guide/open-dock regions versus immediate fleet51 candidate.
- `candidate-numbered-excerpts.txt`, `candidate-locale-excerpts.txt`, `oracle-excerpts.txt` — small line-numbered source excerpts.
- `runtime/runtime-summary.json`, `runtime/binary-verification.json`, `runtime/actions2.jsonl`, screenshots, stdout/stderr logs (the ephemeral local web URL token in stdout is redacted).
- `commands.txt` — exact material command record.
- `static_validate.py`, `runtime_validate.py`, `runtime/macgui.py` — validation-only automation used for this artifact; no product source was edited.
