# UI composer/markdown contract extraction

Lane: `ui-composer-markdown-contract`. This directory is analysis-only support output for the Rust/GPUI rewrite. It does not modify production TypeScript, Rust implementation units, manifests, tests, lockfiles, or workspace files.

## Evidence rule

- **Verified oracle fact** means the behavior is directly present in the inspected TypeScript source or tests under `/Users/devin/repos/deepseek-harness`; citations use paths relative to that checkout.
- **Verified GPUI fact** means the behavior is directly present in the inspected Rust source under `/Users/devin/repos/deepseek-harness-gpui`; citations use paths relative to that checkout.
- **Missing** in the matrix means no supporting implementation was found by the documented source inspection/static scan. It is scoped evidence, not a proof that no future or generated code can add the behavior.
- No behavioral claim here is based on guessing. Where the oracle deliberately documents a deviation or where current Rust behavior differs, the matrix says so explicitly.

## Artifact inventory

- `validation-matrix.csv` — 53-row parity matrix: 25 composer rows and 28 markdown rows. Baseline status counts: 8 `implemented-primitive`, 9 `partial-primitive`, 13 `missing-integration`, 18 `missing`, 4 `divergent`, 1 `unverified`.
- `fixtures.json` — machine-readable composer gesture/state/paste/drop fixtures, oracle DOM corpus inputs, streaming append cases, file-link cases, and Windows-path cases.
- `validate_contract.py` — self-contained stdlib-only artifact consistency checker and read-only static evidence scanner.
- `static-validation-baseline.json` — generated baseline report from the current GPUI checkout.

## Current GPUI implementation surface

Verified Rust primitives are concentrated in `rust/crates/ui-prelude/src/`:

1. `composer.rs` implements a plain-text `Draft` with UTF-8 byte offsets internally, UTF-16 conversion for platform input, grapheme-aware movement, selection direction, line-ending normalization, a 100-entry undo stack, redo, and IME marked-text state (`composer.rs:L30-L38,L78-L101,L158-L222,L271-L278`).
2. `composer.rs` also implements pure Enter arbitration (`EnterGesture`/`EnterAction`) for Shift, Alt, Ctrl, Command, IME composition, repeat, overlay claims, and submit availability (`composer.rs:L296-L335`).
3. `composer_view.rs` implements a focusable GPUI input, mouse selection, platform editing shortcuts, clipboard copy/cut/text paste, placeholder rendering, marked-text underline, caret/selection painting, and the `EntityInputHandler` IME interface (`composer_view.rs:L23-L34,L86-L238,L248-L367,L468-L641`).
4. `markdown.rs` implements a `pulldown-cmark` parse tree with source ranges and a `StreamingMarkdown` struct that freezes all but a two-block tail, retains absolute offsets, invalidates generations on non-append input, and reparses fully at `settle()` (`markdown.rs:L1-L27,L29-L97,L99-L170`).

The generated static baseline found no references to `ComposerInput` or `StreamingMarkdown` outside `rust/crates/ui-prelude/src/` in the current GPUI checkout (`static-validation-baseline.json`, `static_scan.integration_references`). Therefore these are currently primitives, not integrated product composer/transcript behavior.

## Composer contract summary

### Verified oracle behavior

- The composer is one resident contenteditable surface; no-session states render the same DOM inert rather than a parallel tree (`packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:L9-L13`; `packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx:L1-L8`).
- The rich oracle draft is not plain text: it is a Lexical document with `ReferenceChipNode`, `CommandChipNode`, `TextRefNode`, and `QuoteNode`, plus a clipboard/detect projection (`packages/client/ui-conversation/src/client/input/editor/runtime.ts:L70-L93`).
- Input phases are `plain`, `adjudicating`, `claimed`, `submitting`, and `sending`; the editor and attachments are read-only in the three busy phases (`packages/client/ui-conversation/src/client/contract/input.ts:L318-L339`).
- Enter behavior is exact: application chords pass; plain Shift+Enter falls through to a line break; composition-closing Enter neither submits nor breaks; menu arbitration runs before submit; repeat Enter is consumed; Ctrl/Cmd+Enter is the accelerated gesture (`packages/client/ui-conversation/src/client/input/editor/keymap.ts:L318-L341`).
- The busy submission policy is exact: if not running or steering is unavailable, mode is `queue`; plain Enter uses the busy-enter preference when running and steer-capable; accelerated Enter selects the opposite preference (`packages/client/ui-conversation/src/client/input/submission-policy.ts:L18-L39`). Empty-draft accelerated Enter steers the whole pending queue (`packages/client/ui-conversation/src/client/input/editor/view-binding.ts:L144-L163`).
- Prompt recall uses unmodified Up/Down only after menu arbitration passes and the caret is at draft end; typed text is not displaced, and recall survives reload because it reads session history (`packages/client/ui-conversation/src/client/input/editor/keymap.ts:L251-L261`; `apps/web/tests/composer-history.e2e.ts:L48-L116`).
- Pasted plain text strips U+E100-U+E11D and U+FFFC before insertion and paste forms an independent history boundary (`packages/client/ui-conversation/src/client/input/editor/runtime.ts:L41-L48,L245-L267`).
- Mixed file+text paste both intakes files and inserts text; clipboard directory identity comes from `webkitGetAsEntry` when available (`packages/client/ui-conversation/src/client/input/editor/keymap.ts:L342-L358`; `packages/client/ui-conversation/tests/input-bar.client.spec.tsx:L611-L650`).
- Unfocused file paste is document-routed to at most one composer: most recently focused accepting composer, otherwise the main composer; hidden, inert, and modal-covered composers are excluded (`packages/client/ui-conversation/src/client/input/file-intake.ts:L1-L99`; `apps/web/tests/composer-paste-routing.e2e.ts:L118-L168`).
- Drop behavior uses document dragenter/dragover/dragleave/drop listeners, nested drag depth, copy/none `dropEffect`, viewport-exit and dragend reset, directory detection, and special handling for app-internal image drags (`packages/client/ui-attachment/src/client/drop-events.ts:L1-L94`).
- Placeholder visibility is exact-empty based: one or more typed or pasted spaces hide it and deletion restores it (`apps/web/tests/composer-placeholder.e2e.ts:L8-L53`; `packages/client/ui-conversation/tests/input-bar.client.spec.tsx:L539-L548`).

### GPUI parity observations

- The Enter primitive is the strongest parity area. Plain enabled Enter submits, Shift inserts newline, composition passes, repeat/overlay/unavailable consume, Alt/Ctrl+Cmd/Shift+modified application chords pass, and Ctrl/Cmd mark the submit modified (`rust/crates/ui-prelude/src/composer.rs:L317-L334`; `rust/crates/ui-prelude/src/composer_view.rs:L86-L115`).
- IME handling is also strong in the primitive: UTF-16 range conversion, explicit-range/marked/selection replacement precedence, marked-text underline, and one undo step for a composition are implemented (`rust/crates/ui-prelude/src/composer.rs:L165-L222`; `rust/crates/ui-prelude/src/composer_view.rs:L276-L367,L539-L561`).
- Rust paste is only text paste. It normalizes CRLF/CR to LF (`rust/crates/ui-prelude/src/composer.rs:L158-L163`; `rust/crates/ui-prelude/src/composer_view.rs:L203-L207`) but does not implement oracle placeholder stripping, file intake, multi-composer routing, or undo-boundary semantics.
- No Rust evidence was found for prompt history recall, busy-enter queue/steer policy, rich command/reference/quote nodes, attachment upload gates, document drag/drop, or input phase integration. These are matrix rows C-011, C-012, C-018 through C-022, and C-025.
- Undo is a verified divergence: oracle typing uses a 1000 ms merge window and paste/asynchronous insertion boundaries (`packages/client/ui-conversation/src/client/input/editor/runtime.ts:L64-L65,L245-L267,L295-L305`), while Rust uses snapshot replacement history capped at 100 entries (`rust/crates/ui-prelude/src/composer.rs:L215-L242,L271-L278`).

## Markdown contract summary

### Verified oracle behavior

- Streaming parse grammar is GFM without math; settled parse grammar is GFM plus math. GFM single tilde is disabled, so only `~~` strikes (`packages/client/ui-primitives/src/markdown/parse.ts:L1-L49`).
- The oracle adds a custom CJK-friendly strong-attention extension (`packages/client/ui-primitives/src/markdown/cjkFriendlyStrong.ts:L1-L90`), Windows-path destination recovery (`packages/client/ui-primitives/src/markdown/windows-path-destinations.ts:L1-L34`), and unambiguous bare-space local-image recovery (`packages/client/ui-primitives/src/markdown/local-image-syntax.ts:L1-L29`).
- Raw HTML never becomes markup. By default it renders as literal text; `omitHtml` drops it (`packages/client/ui-primitives/src/markdown/render.tsx:L7-L12,L376-L379`).
- External links reject executable/embedded/relative destinations. HTTP(S) anchors receive `target="_blank"` and `rel="noopener noreferrer"`; unmodified primary clicks can delegate to `openExternalLink` (`packages/client/ui-primitives/src/markdown/render.tsx:L55-L72,L595-L635`).
- Local file links recognize explicit relative/rooted/Windows paths, percent decoding, `#L24`/`#L24-L30`, and `:24`/`:24-30`/`:24:5`; invalid line locations open only the file, columns are ignored, and streaming leaves file links inert (`packages/client/ui-primitives/src/markdown/file-link.ts:L1-L45`; `packages/client/ui-primitives/tests/markdown-file-links.client.spec.tsx:L12-L64,L192-L227`).
- Inline code replaces line endings with spaces. An inline-code token exactly equal to an absolute HTTP(S) URL becomes a safe link inside code chrome; owner-resolved file mentions become buttons but stay inert inside anchors (`packages/client/ui-primitives/src/markdown/render.tsx:L343-L374,L669-L682`).
- Footnote references are plain numbered superscripts in first-reference order, not in-page links; a trailing section lists referenced definitions and back-reference markers (`packages/client/ui-primitives/src/markdown/render.tsx:L773-L834`). No separate dedicated citation renderer was verified in the inspected oracle pipeline; matrix row M-028 is therefore `unverified` rather than a guessed requirement.
- Code fences preserve trailing blank lines, extract a word/hyphen language prefix, support meta and delegates, render empty fences through stock `pre/code`, use `math` fences as display TeX only after settlement, provide copy chrome, optional line numbers, wrap toolbar state, syntax highlighting, viewport gating, and diff rows (`packages/client/ui-primitives/src/markdown/render.tsx:L418-L466`; `packages/client/ui-primitives/src/markdown/FenceBlocks.tsx:L26-L51`; `packages/client/ui-primitives/src/markdown/CodeBlock.tsx:L17-L54,L111-L267`).
- Streaming freezes all but two trailing blocks and keys blocks by absolute source start. It has a specialized unclosed-fence frontier so completed lines are not reparsed. Non-append input increments the generation. Prefix-equivalence is tested for chunk sizes 1/3/7/16 and multibyte splits (`packages/client/ui-primitives/src/markdown/incremental.ts:L1-L29,L303-L359`; `packages/client/ui-primitives/tests/markdown-incremental.client.spec.tsx:L59-L95,L350-L393`).
- Oracle streaming has a documented reference-definition deviation: references whose definitions are on the other side of a freeze boundary may remain literal until the settled full parse heals them (`packages/client/ui-primitives/src/markdown/incremental.ts:L25-L29`; `packages/client/ui-primitives/tests/markdown-incremental.client.spec.tsx:L177-L204`).

### GPUI parity observations

- Rust enables pulldown-cmark tables, strikethrough, tasklists, footnotes, and GFM (`rust/crates/ui-prelude/src/markdown.rs:L34-L40`). That is only the base parse substrate.
- Rust drops raw HTML events unconditionally (`rust/crates/ui-prelude/src/markdown.rs:L49-L54`). This matches the oracle's `omitHtml=true` arm but diverges from default assistant markdown, where raw HTML is literal text.
- Rust explicitly skips inline and display math events and has no settled math grammar arm (`rust/crates/ui-prelude/src/markdown.rs:L88-L88`). Math parity is missing.
- Rust streaming implements the same broad two-block freeze concept and generation invalidation (`rust/crates/ui-prelude/src/markdown.rs:L99-L170`), but it lacks the oracle's specialized open-fence incremental content frontier.
- Rust intentionally handles possible reference links differently: once an appended chunk contains `[`, `document_links` clears frozen blocks and reparses the whole document (`rust/crates/ui-prelude/src/markdown.rs:L138-L149`). That avoids the oracle's documented frozen-reference deviation but changes both streaming semantics and cost; matrix row M-025 is `divergent`.
- No renderer/link sanitizer/file opener/image pipeline/code chrome/highlighting/diff/footnote section/table layout/compact variant was found beyond parse data. Those rows are `missing` or `missing-integration`, not assessed as visual parity.

## Validation use

Run the artifact validator without compiling anything:

```sh
python3 rust/migration/vm3-support/ui-composer-markdown-contract/validate_contract.py \
  --lane-dir rust/migration/vm3-support/ui-composer-markdown-contract \
  --gpui-root /Users/devin/repos/deepseek-harness-gpui \
  --output rust/migration/vm3-support/ui-composer-markdown-contract/static-validation-baseline.json
```

The script validates:

- matrix schema, unique row ids, controlled status vocabulary;
- every matrix fixture reference resolves to a fixture id;
- fixture ids are not orphaned;
- expected current primitive markers still exist;
- absent oracle-feature markers remain absent or are flagged for review;
- integration references to `ComposerInput`/`StreamingMarkdown` across `rust/crates` are reported.

Current baseline result: exit 0, `artifact_errors` empty, no missing fixture ids, no missing expected primitive markers, no unexpected absent-marker hits, and no integration references outside `ui-prelude`.

The fixture JSON is deliberately implementation-neutral. A future Rust validator can consume it in three layers:

1. pure draft/gesture state tests for `FX-ENTER-GESTURES`, `FX-TEXT-EDITING`, `FX-IME-COMPOSITION`, `FX-UNDO-HISTORY`, and `FX-SUBMISSION-POLICY`;
2. platform integration tests for clipboard, drag/drop, focus, scroll, attachment, and modal routing fixtures;
3. markdown parser/renderer snapshots for the `FX-MD-*` corpus, with oracle snapshot paths included for DOM comparison where a DOM-equivalent or serialized GPUI tree exists.

## Commands run for this lane

- `python3 -m py_compile validate_contract.py` — passed.
- `python3 -m json.tool fixtures.json` — passed.
- `python3 validate_contract.py ... --output static-validation-baseline.json` — passed with exit 0.
- No cargo build, cargo check, workspace build, or git mutation was run.
