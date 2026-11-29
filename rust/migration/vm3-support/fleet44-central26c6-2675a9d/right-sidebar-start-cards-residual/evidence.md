# fleet44 lane right-sidebar-start-cards-residual — evidence

Candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (devin/vm3-central6eebbc-ui-validation, central26c6 integration)
Baseline revalidated: fleet40 lane `right-sidebar-start-cards` at central `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`
TS/React oracle: deepseek-harness `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Headline: all four fleet40 defects are byte-level RESIDUAL at the candidate

The entire guide composition region of `rust/apps/dsh-gpui/src/main.rs` —
from `let mut guide = div()` through `guide = guide.child(more_card);` (432 lines),
`fn open_dock_page` (33 lines), and the post-more trailing-lift tail (40 lines) —
is **byte-identical** between the fleet40 baseline commit and the candidate commit
(sha256 per region in `baseline-candidate-diff.json`). Neither the wave26 lanes nor
the central `26c6a216` visual-parity merge touched this surface. Static defect
conclusions therefore carry over exactly, and runtime evidence confirms the same
rendered output.

## Defect matrix (fleet40 overlap classification)

| id | fleet40 | candidate | summary |
|----|---------|-----------|---------|
| D1-browser-card-missing | confirmed | **residual** | Guide renders Workspace files, New terminal, More tools. No Browser card. Oracle composes files(order 10) → terminal(20) → browser(30) → More. |
| D2-shortcut-chip-hardcoded-web-binding | confirmed | **residual** | Files chip hardcoded ⌥⌘P (macOS) / Ctrl+Alt+P at main.rs:16232-16236; oracle reads live catalog (desktop macOS default ⌘P); rust's own actual binding is `secondary-shift-f` (main.rs:20972,20993). |
| D3-unsafe-overflow-centering | confirmed | **residual** | Plain `.justify_center()` at main.rs:16026; oracle `justify-content: safe center` (GuideBody.module.css:16). Overflowing content clips unreachable at the top. |
| D4-existing-files-page-leaves-guide-open | confirmed | **residual** | `open_dock_page` early-returns at main.rs:13749-13753 when the page exists, never closing the guide; oracle always `openTab(replaceTab)` then `close()` (GuideBody.tsx:139-141). |

No fixed, no new defects in this surface. Card geometry/hero/gap/padding/trailing-lift rows pass (unchanged, already conforming).

## Oracle references (exact)

- `packages/client/ui-sidebar-files/src/client/definition.tsx:31-38` — guide entry id `workspace`, commandId `workspace.files`, order 10.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:74` — terminal guide entry order 20.
- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25` — browser guide entry id `new`, commandId `browser.new`, order 30.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:133-141` — live shortcut lookup; open() always closes guide.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:147-173` — entries map then GuideMoreMenu.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:16` — `justify-content: safe center`.
- `packages/client/ui-sidebar-files/src/client/index.ts:133-139` — desktop shortcut `primary` KeyP vs web `primary+alt`.

## Candidate references (exact, commit 2675a9d)

- `rust/apps/dsh-gpui/src/main.rs:16021-16452` — full guide composition (hero, files card, terminal card, more card, menu).
- `rust/apps/dsh-gpui/src/main.rs:16232-16236` — hardcoded `files_shortcut_keys` ["⌥","⌘","P"] / ["Ctrl","Alt","P"].
- `rust/apps/dsh-gpui/src/main.rs:16239-16298` — files card gated only by `right_unpinned_guide_entries` "files:workspace"; no browser card exists anywhere in the guide.
- `rust/apps/dsh-gpui/src/main.rs:16026` — `.justify_center()` on `terminal-guide-scroll`.
- `rust/apps/dsh-gpui/src/main.rs:13741-13773` — `open_dock_page` early return for existing tabs.
- `rust/apps/dsh-gpui/src/main.rs:20972,20993` — actual ToggleFiles binding `secondary-shift-f`.
- `rust/apps/dsh-gpui/src/main.rs:15439` — GUIDE_BROWSER_ARTWORK_SVG used only as a tab icon, not a guide card.

## Reproduction (candidate binary, sha256 da3cb785…8f8)

1. Launch fresh native GPUI desktop with isolated DSH_HOME.
2. Create/select a session; open the right dock with command-J.
3. Start tab shows Workspace files, New terminal, More tools — no Browser card (D1).
4. Workspace files chip reads ⌥⌘P on macOS instead of live-catalog ⌘P (D2).
5. Open Files once, close the Files tab, reopen guide, click Workspace files again:
   the existing-page path selects the page without closing the guide when a Files
   tab already exists in any pane (D4, static control-flow proof at 13749-13753).

## Runtime verification

See `runtime/actions.jsonl`, `runtime/binary-verification.json`, and screenshots.
Binary hashes match `/Users/devin/dsh-fleet44-runtime/build-manifest.json`
(built_at 2026-11-29T05:19:43Z, candidate_commit 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1).

## Runtime confirmation at candidate (pass 2, screenshot 2026-11-29T05:45:35Z)

`runtime/11-start-guide-right-crop.png` (crop of the right dock of
`runtime/11-start-guide.png`) shows, behind the dimmed first-run Preview Notice
overlay which does not cover the card column:

1. Compass hero centered above the cards.
2. Workspace files card — description "this session's workspace" — shortcut chip
   visibly **⌥⌘P** on macOS (D2 confirmed at runtime; oracle desktop default is ⌘P
   and the app's own binding is `secondary-shift-f`).
3. New terminal card — "in the Session workspace" — `^` + backtick chips and shell
   chevron.
4. More tools card immediately follows. **Exactly three cards; no Browser card
   exists between New terminal and More tools** (D1 confirmed at runtime).

D3/D4 are control-flow proofs: the candidate code is byte-identical to the fleet40
baseline in every involved region (`baseline-candidate-diff.json`), so their
runtime behavior cannot differ from the fleet40-confirmed baseline.

## Incidents during validation (lane-infrastructure only, not product defects)

- First runtime pass: backend cold start ("Reconnecting") meant no session was
  created; pass 2 with patient retries succeeded. Lock acquired/released cleanly
  both times; one stale owner-file residue from a crashed first attempt was
  removed by this lane after verifying its own pid was dead.
