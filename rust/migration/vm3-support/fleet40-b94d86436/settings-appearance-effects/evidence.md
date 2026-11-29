# settings-appearance-effects validation evidence

Lane: `settings-appearance-effects`  
Central Rust commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`2026-11-28T19:33:28-08:00`)  
Oracle checkout used for static oracle references: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact timestamps: see `logs/environment.txt`; manifest checks at `2026-11-29T03:40:15Z`, `2026-11-29T03:42:35Z`, and `2026-11-29T03:45:00Z`.

## Runtime freshness / availability

No runtime evidence is claimed. `/Users/devin/dsh-fleet40-runtime/build-manifest.json` did not exist at any recorded check, and `/Users/devin/dsh-fleet40-runtime` itself was absent. No GUI was launched, no UI lock was taken, and no screenshot was captured. `binary_built_at` is therefore empty in `result.json`. All conclusions below are static, commit-exact Rust source comparisons against the TypeScript/React oracle. Because several failures are proven by missing consumers and hardcoded rendering, a fresh binary is not required to establish these defects.

## Scope inventory

The oracle has these chat-affecting appearance/chat preferences:

1. `ui-theme.preference` — `light`/`dark`/`system`; oracle schema: `packages/client/ui-theme/src/theme-settings.ts:5-21`.
2. `ui-theme.fontSize` — conversation content size, integer 10..22 px, default 14; `theme-settings.ts:14-30,52-60`.
3. `ui-theme.textFontFamily` — interface/body text font list; `theme-settings.ts:71-107`.
4. `ui-theme.codeFontSize` — code-block size, integer 10..16 px, default 11; `theme-settings.ts:52-60`.
5. `ui-theme.codeFontFamily` — code font list; `theme-settings.ts:71-107`.
6. `ui-chat.transcriptView` — `compact`/`standard`/`detailed`/`verbose`, with legacy `normal`/`expanded` read as detailed; `packages/client/ui-chat/src/chat-settings.ts:35-56,73-95`.
7. `ui-chat.collapseTiming` — `completion`/`next-input`, default `completion`; `chat-settings.ts:11-21,73-95`.
8. `ui-chat.foldedReplies` — `all`/`final`, default `all`; `chat-settings.ts:23-33,73-95`.
9. `ui-chat.performanceUsage` — `compact`/`detailed`, default `detailed`; `chat-settings.ts:58-65,73-95`.
10. `ui-chat.linkOpening` — `sidebar`/`new-tab`, default `sidebar`; `chat-settings.ts:67-84`.

`terminalFontSize`/`terminalFontFamily` target the sidebar terminal, not chat, so they are outside this lane's chat-effect matrix. `ui-conversation.busyEnter` is a chat behavior preference rather than appearance/transcript presentation; it is noted under the shared immediacy defect but is not counted as a separate lane defect.

## Oracle contract references

- Theme writes are local first and then persisted: `packages/client/ui-theme/src/client/index.ts:258-280` (`setTheme`, `setFontSize`) and `index.ts:312-318` (`setFontFamily`); every accepted change publishes `theme/change` at `index.ts:435-439`.
- The oracle presenter applies the whole snapshot synchronously to the document: scheme attribute, font-size CSS variables for all roles, complete font-family fallback lists, and token overrides at `packages/client/ui-layout/src/client/theme-presenter.ts:81-103`.
- Chat transcript writes publish locally before Host persistence: `packages/client/ui-chat/src/client/transcript-view.ts:42-65`; Host accepted values are adopted at `transcript-view.ts:68-80`.
- The exact transcript-mode capabilities are tabulated in `packages/client/ui-chat/src/client/presentation-policy.ts:25-54` and composed reactively at `presentation-policy.ts:95-109`.
- Performance/usage publishes locally before persistence at `packages/client/ui-chat/src/client/performance-usage.ts:29-33`.
- Link opening is read live at click time and chooses sidebar vs new tab at `packages/client/ui-chat/src/client/apply.ts:300-305`.

## Rust implementation evidence at b94d86436aaa20a324f00ddacd43788c1bc2ffb0

Theme/appearance:

- GPUI constructs `ThemeRuntime` plus Appearance/font rows at `rust/apps/dsh-gpui/src/main.rs:4360-4371` and observes row entities at `main.rs:4417-4422`.
- Appearance clicks call `ThemeRuntime::set_theme` immediately at `rust/crates/client/ui-theme/src/units/u138b/rows.rs:142-150`.
- Font family commit and size stepping call runtime setters at `u138b/rows.rs:261-278` and `u138b/rows.rs:300-311`.
- `theme_rows_changed` persists deltas and immediately calls `apply_theme_snapshot` at `main.rs:6112-6149`; `apply_theme_snapshot` updates global preference, text/code families, content size, and code size at `main.rs:6062-6079`.
- However `configured_family` keeps only the first comma-separated family at `main.rs:6048-6058`, unlike the oracle's complete CSS fallback list.
- Primary transcript rendering still hardcodes user text at 14/22 px (`rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1744-1745`), assistant text at 14/24 px (`transcript.rs:1764-1765`), Markdown paragraphs at 14/24 (`markdown_view.rs:261-262`), and code blocks at `monospace` 13/20 (`markdown_view.rs:251-253`). Inline code is also hardcoded `monospace` at `markdown_view.rs:355-357`.

Chat presentation settings:

- The GPUI settings rows write `transcriptView`, `collapseTiming`, and `foldedReplies` through `settings/mutate` at `main.rs:4372-4393`, and read them back only to update the settings row at `main.rs:5752-5773`/`5861-5888`.
- Mechanical grep evidence (`logs/static-grep.txt`) shows no production transcript-renderer consumer of `transcriptView`, `collapseTiming`, or `foldedReplies` in `main.rs` beyond those settings-row reads/writes.
- The actual GPUI transcript path hardcodes process-row retention around `main.rs:16940-16970`: it does not read the transcript policy and keeps rows according to `latest_completed_turn_start` plus manual toggle state.
- The exact Rust policy model exists in `rust/crates/client/ui-core/src/chat/settings.rs:215-278`, but it is not wired into this production GPUI transcript path.

Performance/link settings:

- `performanceUsage` is read while rendering composer pills at `main.rs:16219-16227` and `main.rs:16381-16390`, and for per-turn usage at `main.rs:17142-17147`/`17317-17332`; after an accepted Host update reaches `settings_values`, the host listener notifies at `main.rs:4933-4940`. This part is wired.
- But the settings row only calls fire-and-forget persistence (`main.rs:15722`, `main.rs:5897-5908`); it does not publish the new mode locally before the RPC round trip as the oracle does.
- `linkOpening` occurrences in GPUI are confined to the settings row (`main.rs:15656-15689`); the helper exists in `rust/crates/client/ui-chat/src/units/u120a/mod.rs:456-471`, but the production assistant row passes no Markdown link handler: `markdown_document(text, None, cx)` at `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1766`. Therefore the persisted preference has no link-routing effect in the GPUI transcript.

## Pass/fail matrix

| Option | Oracle immediate chat effect | Static GPUI result | Status |
|---|---|---|---|
| `ui-theme.preference` | Immediate palette/scheme change; system follows OS while preference is system | Runtime setter updates snapshot; shell persists delta and updates global `Theme` immediately | PASS (static) |
| `ui-theme.textFontFamily` | Complete normalized fallback list becomes `--dsh-font-family-text` and affects chat text | Chat column inherits configured family, but only the first family is kept; fallback lists are lost | PARTIAL / FAIL |
| `ui-theme.fontSize` | Markdown/base chat text resizes through `--dsh-content-font-size` | Global typography is updated, but primary user/assistant/Markdown text hardcodes 14/13 px, so the main chat content does not follow | FAIL |
| `ui-theme.codeFontFamily` | Code blocks/inline code use configured fallback list | Markdown code blocks and inline code hardcode `monospace` | FAIL |
| `ui-theme.codeFontSize` | Code blocks use configured px size | Markdown code blocks hardcode 13 px | FAIL |
| `ui-chat.transcriptView` | Immediate compact/standard/detailed/verbose process presentation change | Setting is persisted/read back for the row but never consumed by production transcript filtering/rendering | FAIL |
| `ui-chat.collapseTiming` | Immediate choice of completion-time vs next-input folding | No production consumer; hardcoded latest-completed-turn retention logic instead | FAIL |
| `ui-chat.foldedReplies` | Immediate choice of all replies vs final reply in folded turns | No production consumer | FAIL |
| `ui-chat.performanceUsage` | Immediate compact/detailed composer statistics and per-turn usage presentation | Rendering is wired after Host readback, but not optimistic/immediate at click time | PARTIAL / FAIL |
| `ui-chat.linkOpening` | Next link click immediately uses sidebar vs new tab | Preference is never consumed; assistant Markdown has no link handler in the GPUI production row | FAIL |
| `ui-conversation.busyEnter` (adjacent, non-appearance) | Immediate Enter behavior change while busy | Render reads it after settings adoption, but write path shares the non-optimistic settings mutation defect | PARTIAL / not separately counted |

## Defects / residuals for fix lanes

### D1 — `transcriptView` has no production chat effect

Reproduction: open Settings → General, change Work details among Compact/Standard/Detailed/Verbose, then observe the existing transcript. The rows/process folding do not change because the production GPUI transcript path never reads the setting. Evidence: writes/reads only at `main.rs:4377`, `5753`, `5866`; hardcoded filter at `main.rs:16940-16970`. Fix should wire the exact `presentation_policy_for` capabilities (`ui-core/src/chat/settings.rs:235-278`) into transcript assembly/rendering, including compact/standard/detailed/verbose differences.

### D2 — `collapseTiming` has no production chat effect

Reproduction: switch Collapse timing between At completion and At next input with completed turns visible. No behavior changes; the hardcoded latest-completed-turn logic remains. Evidence: settings-only reads at `main.rs:5757-5761`/`5870-5874`; no consumer in production filter `main.rs:16940-16970`.

### D3 — `foldedReplies` has no production chat effect

Reproduction: choose All replies vs Final reply and inspect a folded completed turn with multiple assistant replies. Membership does not change in the production path. Evidence: settings-only reads at `main.rs:5762-5766`/`5875-5879`; production filtering at `main.rs:16940-16970` has no reply-policy branch.

### D4 — content font size does not resize primary chat content

Reproduction: increase/decrease Text font size. Some chrome/process rows may change through global typography, but user bubbles, assistant Markdown paragraphs, list text, and table text remain hardcoded at 14/13 px. Evidence: global update `main.rs:6077`; hardcoded rendering `transcript.rs:1744-1745`, `1764-1765`; `markdown_view.rs:199`, `261-262`, `343`, `348`.

### D5 — code font size/family do not affect Markdown code

Reproduction: open font settings, change Code font family or Code font size, then inspect an existing assistant code block or inline code. The block remains `monospace` at 13/20 px. Evidence: global update exists at `main.rs:6074,6078`, but code rendering hardcodes `markdown_view.rs:251-253` and inline code `markdown_view.rs:355-357`.

### D6 — font-family fallback lists are collapsed to their first family

Reproduction: enter `Missing First, SF Mono` or a multi-family text list. Oracle CSS preserves the normalized fallback list; GPUI keeps only the first comma-separated family in `configured_family` (`main.rs:6048-6058`), so fallback behavior is absent even when the first family is unavailable.

### D7 — `linkOpening` has no transcript link-routing effect

Reproduction: switch Chat links between Sidebar and New tab, then click an HTTP(S) link in assistant Markdown. In the production GPUI row there is no link handler at all (`transcript.rs:1766` passes `None`), and grep shows `linkOpening` is only used by the settings row in `main.rs:15656-15689`. The routing helper at `ui-chat/src/units/u120a/mod.rs:456-471` is unused by the shell.

### D8 — non-theme chat settings are not optimistic/immediate at click time

Reproduction: toggle Performance & usage (or a transcript/link setting) and compare the first click-time frame with the oracle. Oracle policies call `.set(...)` locally before queuing Host persistence (`transcript-view.ts:42-65`, `performance-usage.ts:29-33`). GPUI only sends `settings/mutate` (`main.rs:5897-5908`, row call sites `4372-4393`, `15722`) and waits for the accepted namespace/readback before changing render inputs. This affects `performanceUsage` even though its post-adoption render wiring exists, and it also affects link/transcript/collapse/folded rows and the adjacent `busyEnter` behavior preference.

## Commands run

Exact environment/extract/grep command groups are preserved in:

- `logs/environment.txt`
- `logs/static-grep.txt`
- `extracts/*.txt` (line-numbered oracle and central-commit Rust extracts)

No product source files were edited; no commits, pushes, PRs, branch switches, dependency installs, cargo builds, broad tests, or worktrees were performed.
