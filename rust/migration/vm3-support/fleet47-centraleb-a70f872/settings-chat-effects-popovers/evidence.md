# fleet47 settings-chat-effects-popovers evidence

- Lane: `settings-chat-effects-popovers`
- Exact candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (`devin/vm3-central6eebbc-ui-validation` / centraleb integration; commit date 2026-11-28 22:45:02 -0800)
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at clean `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Scope: Appearance/permission/settings popovers, copy/order/persistence, and chat effects.
- Validation mode: exact-candidate static/oracle comparison plus serialized manifest-verified runtime attempts. No product source was edited, no branch was switched, nothing was committed or pushed.

## Verdict

**FAIL — 13 open parity defects, all residual from fleet45.** Fresh copy/order validation passes. The centraleb wave changed `main.rs` mostly for unrelated subagent/workspace/browser-detail work and added accepted-echo synchronization for the Enter row, but the directly implicated UI crates are byte-identical to fleet45 and the scoped production transcript/filter/font/link/permission logic still has the same oracle mismatches. `/permission` popupSelect remains absent.

## Runtime provenance and serialization

- Manifest `/Users/devin/dsh-fleet47-runtime/build-manifest.json` names exact `candidate_commit` `a70f8725f89a66a9ba425bb05e98adaf4003fe28`, built at `2026-11-29T06:54:46.166035+00:00`.
- Verified before launch: `dsh` sha256 `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`, size 61322320; `dsh-gpui` sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`, size 59187744. Machine record: `runtime/binary-verification.json`.
- Attempt 1 acquired `/tmp/dsh47-runtime-lock` at `2026-11-29T07:01:49Z`, launched pid 20930, backend Ready at `07:01:50Z`, screenshots `07:02:01Z..07:02:09Z`, released the lock at `07:02:10Z`. This attempt did not open product Settings because the macOS foreground app was System Settings when Cmd+Comma was sent; it is harness-invalid for popover behavior and preserved only as `runtime/actions-attempt1-no-settings.jsonl` plus `runtime/attempt1-no-settings-screen.png`. No lock was stolen.
- A corrected driver now clicks/raises the GPUI window before sending the shortcut and records frontmost app state. Its serialized attempt is documented in `runtime/actions.jsonl` when complete; if absent or only binary verification is present, runtime popover interaction remains blocked by fleet lock contention rather than product evidence.

## Mechanical copy/order validation

Fresh extraction at exact candidate, compared mechanically with the clean oracle checkout using `cmp-ns4.py`:

- `locale-diff.json`: 65 keys × 8 locales, 0 diffs (`settings` shell/general namespace).
- `chat-settings-diff.json`: 22 keys × 8 locales, 0 diffs.
- `theme-diff.json`: 25 keys × 8 locales, 0 diffs.
- `shortcuts-diff.json`: 56 keys × 8 locales, 0 diffs.
- `actioncards-diff.json`: 5 settings keys × 8 locales, 0 diffs.
- `sessionlog-diff.json`: 4 keys × 8 locales, 0 diffs.
- `permission-diff.json`: 12 keys × 8 locales, 0 diffs.
- `enterbehavior-diff.json`: 4 keys × 8 locales, 0 diffs.
- Aggregate: `copy-diff-summary.json` PASS. Row order: `row-order.json` PASS, same oracle order Permission → Language → Appearance → Font → Transcript rows → Developer tools → Keyboard shortcut → Link opening → Enter behavior → Performance usage → Action cards → Session log → Desktop channel → Current version.

## fleet45 overlap classification

- Copy/order rows: **still fixed/pass** — re-run mechanically at exact candidate rather than copied forward.
- Permission outside dismissal, glyph/content shape, authoritative selected value, and visual risk-dialog structure: **still fixed/pass statically** — `ui-permission-presets` files are byte-identical to fleet45, where those structural fixes were already present.
- fleet45 runtime permission-catalog availability: **requires successful corrected runtime capture**; the invalid first capture cannot prove it.
- F45-SCE-D1 through D13: **residual** as F47-SCE-D1 through D13. D8 is refined, not fixed: centraleb added accepted-namespace echo synchronization for the Enter row (`main.rs:6601-6616`), but click handlers still do not publish optimistic shared values and dependent UI still reads authoritative `settings_values`.

## Exact-candidate defect anchors

F47-SCE-D1 (high, chat-effects): Transcript view setting still has no production GPUI transcript effect
  - reproduction: Set Work details to Verbose or Compact, then inspect a session with completed process rows; grouping/filtering does not change because production filtering never reads transcriptView.
  - candidate: rust/apps/dsh-gpui/src/main.rs:7480-7500 (values reach only the settings row); rust/apps/dsh-gpui/src/main.rs:19894-19950 and 20193-20228 (production filtering/open state derives only latest completed turn/manual toggles)
  - oracle: packages/client/ui-chat/src/client/transcript-view.ts:42-45; packages/client/ui-chat/src/client/presentation-policy.ts:25-53,80-85; packages/client/ui-chat/src/client/apply.ts:190-195
F47-SCE-D2 (high, chat-effects): Collapse timing setting still has no production GPUI transcript effect
  - reproduction: Set When to collapse work details to On next input, complete a turn and send another prompt; production filtering has no collapseTiming input.
  - candidate: rust/apps/dsh-gpui/src/main.rs:7485-7499 (row state only); rust/apps/dsh-gpui/src/main.rs:19894-19950,20193-20228
  - oracle: packages/client/ui-chat/src/client/transcript-view.ts:52-55; packages/client/ui-chat/src/client/presentation-policy.ts:11-14,56-85; packages/client/ui-chat/src/client/apply.ts:190-195
F47-SCE-D3 (medium, chat-effects): Folded replies setting still has no production GPUI transcript effect
  - reproduction: Set Replies after collapse to Final reply only, then collapse a multi-reply turn; production filtering has no foldedReplies input.
  - candidate: rust/apps/dsh-gpui/src/main.rs:7490-7499 (row state only); rust/apps/dsh-gpui/src/main.rs:19894-19950,20193-20228
  - oracle: packages/client/ui-chat/src/client/transcript-view.ts:62-65; packages/client/ui-chat/src/client/presentation-policy.ts:13-14,56-85
F47-SCE-D4 (medium, appearance-effects): Content font size still does not resize primary chat user/assistant Markdown rows
  - reproduction: Move Content font size between extremes and inspect ordinary user/assistant rows; their primary text remains hardcoded 14px.
  - candidate: rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1870-1880 (user bubble fixed 14/22); rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1917-1925 (assistant fixed 14/24); rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:849-870 (body/table fixed sizes)
  - oracle: packages/client/ui-layout/src/client/theme-presenter.ts:81-96; packages/client/ui-theme/src/styles/gradient-shadow-text.css:90-104; packages/client/ui-chat/src/client/chat/AssistantMarkdown.module.css:12
F47-SCE-D5 (medium, appearance-effects): Code font size and code font family still do not affect primitive Markdown code
  - reproduction: Change Code font or Code font size and inspect fenced or inline code in assistant Markdown; the primitive renderer remains hardcoded to monospace and 12/13px.
  - candidate: rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:416-432 (production adapter delegates to primitive renderer); rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:516-524,573-581,875-882 (hardcoded monospace and sizes)
  - oracle: packages/client/ui-theme/src/styles/gradient-shadow-text.css:174-182; packages/client/ui-layout/src/client/theme-presenter.ts:89-95
F47-SCE-D6 (low, appearance-effects): Comma-separated font fallback lists are collapsed to the first family
  - reproduction: Enter a comma-separated font fallback list in Appearance settings; GPUI keeps only the first family instead of the oracle complete list.
  - candidate: rust/apps/dsh-gpui/src/main.rs:7791-7804 (configured_family uses split comma then next); rust/apps/dsh-gpui/src/main.rs:7806-7823
  - oracle: packages/client/ui-layout/src/client/theme-presenter.ts:92-95 (publishes the complete font list)
F47-SCE-D7 (high, chat-effects): Link opening setting still does not control assistant Markdown links; production rows pass no click handler
  - reproduction: Set Link opening to Sidebar or New tab and click an assistant Markdown link; production assistant rows pass None, so no setting-controlled handler reaches the renderer.
  - candidate: rust/apps/dsh-gpui/src/main.rs:18319-18349 (settings row only); rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1917-1925 (markdown_document(text, None, cx)); rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:416-432
  - oracle: packages/client/ui-chat/src/client/apply.ts:300-305
F47-SCE-D8 (medium, settings-persistence): Transcript, link-opening, performance, and Enter settings still do not publish oracle-optimistic shared values when clicked
  - reproduction: Click a transcript/link/performance/Enter preference and immediately inspect dependent UI before the Host echo; dependent UI reads authoritative settings_values while click handlers only spawn persistence or row-local state.
  - candidate: rust/apps/dsh-gpui/src/main.rs:5826-5845 (transcript callback only spawns RPC); rust/apps/dsh-gpui/src/main.rs:18319-18391 (link/performance cycle persists without local settings_values update); rust/apps/dsh-gpui/src/main.rs:13623-13630 and 19195 (composer reads authoritative settings value); rust/apps/dsh-gpui/src/main.rs:6601-6616 (new echo-time row sync only; not optimistic shared publication)
  - oracle: packages/client/ui-chat/src/client/transcript-view.ts:42-65; packages/client/ui-chat/src/client/performance-usage.ts:29-32; packages/client/ui-chat/src/client/apply.ts:180-185; packages/client/ui-conversation/src/client/input/submission-policy.ts:71-73
F47-SCE-D9 (medium, settings-persistence): Transcript and Enter-behavior mutations omit expectedRevision fencing
  - reproduction: Change transcript or Enter behavior; their direct settings/mutate calls carry only ns/ops even though the wire projection and oracle support expectedRevision.
  - candidate: rust/apps/dsh-gpui/src/main.rs:5837-5844; rust/apps/dsh-gpui/src/main.rs:5857-5864; rust/apps/dsh-gpui/src/main.rs:3439-3447 (wire projection can carry expectedRevision, but these callers omit it)
  - oracle: packages/client/ui-settings/src/client/config-form.ts:129-134
F47-SCE-D10 (high, permission-popovers): Slash /permission popupSelect command surface is absent from the GPUI shell
  - reproduction: Type /permission in the composer; no popupSelect permission surface exists because exact-candidate grep finds no popupSelect/command.decorate integration.
  - candidate: rust/apps/dsh-gpui/Cargo.toml (no command UI decoration dependency added); rust/apps/dsh-gpui/src/main.rs:19180-19210 (generic composer construction; no permission popupSelect surface); static/fleet45-to-candidate-scope-diff.txt (empty exact-candidate grep)
  - oracle: packages/client/ui-permission-presets/src/client/index.ts:186-201
F47-SCE-D11 (medium, permission-popovers): Risk confirmation is modal-like but still lacks oracle modal focus semantics
  - reproduction: Open Full access confirmation and use Tab/Shift-Tab/Escape; no oracle-equivalent autofocus, focus containment, or restoration exists.
  - candidate: rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:174-220 (actions/focus shell only); rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:593-799 (mask/dialog but no autofocus/containment/restoration layer)
  - oracle: packages/client/ui-primitives/src/useModalLayer.ts:62-110; packages/client/ui-permission-presets/src/client/PermissionSelect.tsx:195-209
F47-SCE-D12 (low, permission-popovers): Compact narrow-composer permission mode is still never enabled
  - reproduction: Narrow the composer below the oracle collapse width; the GPUI permission trigger remains non-compact because compact is hardcoded false.
  - candidate: rust/apps/dsh-gpui/src/main.rs:5900-5909 and 6732 (compact: false); rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:396-432 (compact rendering exists but is unreachable)
  - oracle: packages/client/ui-permission-presets/src/client/PermissionSelect.module.css:75-91 (@container max-width 460 hides label only when a mode glyph exists); packages/client/ui-conversation/src/client/skeleton/InputBar.module.css:273-286 (row is inline-size container)
F47-SCE-D13 (low, permission-popovers): Settings permission errors are appended below the row instead of replacing the row description in-place
  - reproduction: Force a permission catalog/descriptor error; GPUI appends a separate line below the row rather than replacing the description in-place.
  - candidate: rust/apps/dsh-gpui/src/main.rs:18113-18151 (row then separate error child)
  - oracle: packages/client/ui-permission-presets/src/client/PermissionRow.tsx:58-72 (state.error ?? description inside the row)

Small exact source/oracle excerpts are under `excerpts/`; blob equality and scoped diff evidence are under `static/`; the machine-readable matrix is `pass-fail-matrix.json`.

## Artifact hygiene and temp cleanup

- No binaries, node_modules, payload caches, extraction trees, target dirs, or large runtime state were copied into artifacts.
- Static extraction temp `/tmp/f47-settings-chat-effects-static` is removed after comparison. Runtime isolated roots are removed by `runtime/validate_runtime.py` in its `finally` block.
- The parent Rust checkout was not mutated; exact candidate reads used `git show`/`git grep` only.
