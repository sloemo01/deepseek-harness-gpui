# V9 native transcript typing and markdown evidence

## Scope

Worktree: `/Users/devin/repos/dsh-vm5-visual9-worktrees/V9-native-transcript-typing-markdown`

Branch: `vm5-visual9/V9-native-transcript-typing-markdown`

Base before this lane's local commit: `630c98f2d9b3d3f8b64069ab843c2a3c3aac3fb9`

Central defect report commit: `5a64146c05`

## Defect 1: `Unknown surface event: system/message`

### Oracle determination

The unknown fallback is **not** oracle-correct for durable append `system/message`.

TypeScript oracle evidence:

- `/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/conversation-nodes/request-prompt.ts:51-89` documents and implements the system-message node Definition. Its matcher claims `system/message` before fallback handling, and its projection emits a typed `system-prompt` chat node for nonempty append text. Empty append text is claimed but hidden.
- `/Users/devin/repos/deepseek-harness/packages/client/ui-conversation/src/client/contract/system-prompt.ts:60-68` builds the system-prompt state with `extractTextContent(event.data.message.content, { separator: '\n\n', trim: true })` and marks an append as an update when a prior nonempty prompt node exists.
- `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/message.ts:344-348` shows the exact extraction semantics: retain only text blocks, trim them when requested, drop empty trimmed strings, then join with the requested separator.
- `/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/SystemPromptRow.tsx:18-43` renders the typed row under localized `message.systemPrompt` or `message.systemPromptUpdate`, with the body in the opaque system-prompt disclosure rather than as raw event JSON.

Therefore Rust was not correctly invoking an unknown-surface fallback; it was failing to type a known system row.

### Rust root cause

In this lane's base, `BrowserTranscriptAssembler::surface_rows` had no reusable-assembler node definition that claimed `system/message`. Durable append events consequently reached `ConversationNode::Unknown`; once their append-surface position was proven, the generic fallback emitted a surface row whose kind remained `system/message`, and the native projection rendered the localized unknown notice above the user message.

The fallback itself is still required for genuinely future/unclaimed merge-extended append surfaces. The fix therefore does not remove the fallback; it carves out only `system/message` before that fallback.

### Implemented narrow fix

- `rust/crates/client/ui-chat/src/browser.rs:1534-1558` recognizes durable append `system/message`, extracts only typed text content, hides empty appends, emits a typed `system-prompt` row, marks later nonempty prompts as updates, and sets `unknown_append_surface: false`.
- `rust/crates/client/ui-chat/src/browser.rs:1694-1709` implements the oracle extraction shape: text blocks only, trim, drop empty strings, join with `\n\n`.
- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:545-569` projects the typed surface with localized `message.systemPrompt` / `message.systemPromptUpdate` copy and typed text content. It does not stringify the event payload.

Raw JSON remains forbidden for system rows: only a text content block and the boolean update fact cross the browser-row boundary; the original durable payload is not rendered.

## Defect 2: literal `**` in assistant markdown

### Oracle determination

- `/Users/devin/repos/deepseek-harness/packages/client/ui-primitives/src/markdown/parse.ts:31-35` parses GFM markdown, including strong emphasis.
- `/Users/devin/repos/deepseek-harness/packages/client/ui-primitives/src/markdown/render.tsx:337-338` renders mdast `strong` as an actual `<strong>` element rather than literal delimiter characters.

Central `5a64146c05` native transcript evidence: `git show 5a64146c05:rust/crates/client/ui-chat/src/units/u115a/transcript.rs` showed assistant rows rendering `.child(text.clone())` as plain text, so the exact source `**I am a large language model.**` would necessarily show literal asterisks.

In this lane's base `630c98f2d9`, the production assistant row had already been corrected to use `markdown_document` (`rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1280-1289`). The renderer already mapped pulldown-cmark `Tag::Strong` to `FontWeight::BOLD` (`rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:73`). Thus no production markdown change was needed in this lane; the narrow implementation requirement was already satisfied by the integration branch. This lane added exact regression coverage for the reported sentence.

### Regression coverage

- `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:405-417` parses exactly `**I am a large language model.**`, asserts displayed text has no `*`, and asserts one bold highlight covering the full sentence.
- Existing nested style/link coverage remains in `inline_markdown_preserves_nested_style_and_link_ranges`, preserving emphasis/link/code behavior.

## V8 filtering preservation

The V8 behavior is unchanged. Focused regression coverage includes:

- `browser::tests::steering_inbox_splice_control_is_not_a_transcript_surface_row`
- `transcript::tests::browser_projection_hides_control_splices_and_never_renders_assistant_metadata_json`
- `transcript::tests::unknown_append_surface_is_type_only_and_turn_error_is_typed`

The unknown fallback regression now uses simulated future `extension/message`, preserving proof that unclaimed durable append surfaces still get the narrow type-only fallback without incorrectly classifying known `system/message` as unknown.

## Defect proof before editing

Before implementation, focused probes added against this worktree demonstrated:

1. A durable append `system/message` reached the fallback as a row of kind `system/message` with `unknown_append_surface == true`; no typed `system-prompt` rows existed.
2. The transcript projection consequently produced `Unknown surface event: system/message` rather than localized system-prompt copy.

For markdown, the local base already contained the corrected production path, so a pre-edit failure of the exact markdown regression was not feasible in this worktree. The defect was instead proved against central `5a64146c05` by inspecting its plain-text assistant row rendering, while the new regression guards the exact reported sentence in this branch.

## Exact validation

All required final validation passed. Exact commands, focused-test counts, finish lines, and the one transient shared-target anomaly are recorded in `validation.log` in this directory.

## Remaining gaps

- The native projection is a simplified notice row, not the oracle's interactive collapsed disclosure geometry (`SystemPromptRow.tsx`). It is nevertheless typed, localized, and does not expose raw payloads.
- The Rust implementation does not yet reproduce the oracle's full replacement/effective system-prompt state machine or exact initial anchoring; non-append system records remain hidden/control-only in this lane.
- Assistant markdown parity is covered for inline strong/emphasis/link/code paths, but this lane did not perform a broader rendered-GPUI visual snapshot audit.
