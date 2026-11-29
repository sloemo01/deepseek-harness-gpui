# fleet56 slash-catalog-residual evidence

Lane: `slash-catalog-residual`  
Candidate: `71192adb8480ad4c6102f808a241edc620829e61`  
TypeScript oracle HEAD inspected: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Static validation generated: see `static-checks.json` `generated_at`  
Verdict: **fail — 10 residual product defects; no new slash-catalog defect identified**.

## Freshness and runtime serialization

- `/Users/devin/dsh-fleet56-runtime/build-manifest.json` declares candidate `71192adb8480ad4c6102f808a241edc620829e61`, built at `2026-11-29T13:05:31.842708+00:00` (`build-manifest-copy.json`).
- `binary-verification.json` records exact sha256/size matches for both `/Users/devin/dsh-fleet56-runtime/dsh` and `/Users/devin/dsh-fleet56-runtime/dsh-gpui` before any launch consideration.
- `/Users/devin/dsh-central-baea` was at exact commit `71192adb8480ad4c6102f808a241edc620829e61` with a clean status when checked.
- Runtime lock: `wait_and_run_runtime.py` acquired `/tmp/dsh56-runtime-lock` by `mkdir` at `2026-11-29T13:19:28.044075Z` after 2,775 non-stealing attempts (`runtime-lock-acquired.json`), wrote owner/pid, and released it after clean shutdown. While held, the exact `/Users/devin/dsh-fleet56-runtime/dsh` binary launched in production `desktop-host` mode at `2026-11-29T13:19:28.469730Z`, became ready at `13:19:30.465943Z`, and exited with status 0 at `13:19:30.628460Z` (`runtime-summary.json`, `runtime-evidence.jsonl`). No screenshot was taken because this probe is backend/JSON only; screenshot time is therefore null.
- Runtime backend result: `session/create` returned HTTP 200/ok, then `commands/list` returned HTTP 200/ok at `2026-11-29T13:19:30.521090Z`. The actual host rows were only `export`, `feedback`, and `permission`; oracle host expectation was `compact`, `export`, `feedback`, `goal`, `permission`, `plan` (`commands-list-comparison.json`). That mismatch is adjacent `commands-catalog-residual` scope and is recorded here as corroborating overlap, not counted among this lane's ten GPUI client slash-integration defects. `host.stderr.log` also contains legacy-payload/client-bundle and plugin-mount warnings, so interpretation of which backend registration failure owns the missing host rows belongs to the commands-catalog lane; this lane uses the runtime only as fresh corroboration, not as evidence for or against the GPUI popup defects.
- Independent of runtime, the GPUI product behavior is structurally decided by exact immutable source: the production slash functions are byte-identical to the immediate fleet55 candidate and fleet54, while popup/contribution integration remains absent. A visual run cannot show oracle popup behavior that no code path can construct.

## Exact-source mechanical comparison

`static-checks.json` is the primary machine-readable evidence. It records blob hashes and exact function-body hashes. All five production GPUI slash functions are byte-identical among fleet54 `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`, immediate fleet55 candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`, and exact fleet56 candidate `71192adb8480ad4c6102f808a241edc620829e61`:

- `ensure_command_catalog` sha256 `a9c40ede4d73c4d304d1e909bef2c62ebc8a1f3c3d08866ee8800085eb079299`
- `ensure_skill_catalog` sha256 `bfd3141d031ca74c70f57a85638e141061675a051598a92e81af2f87e6dcf423`
- `pick_command_candidate` sha256 `2a4f8a530eecbb8ccc6e9fe5e0e4bf7c9a64c131a0700315a03526835d9ac210`
- `command_menu_overlay` sha256 `a3e2e01eea8080b65b19b1ce8d18b2e1aa19252fb917ad754fd5e10a8c8a847e`
- `toggle_composer_command_menu` sha256 `c5342f80bc847c000c942c2528c95880c86455df597f445bbd2445cb562fdc8b`

The ported but unwired `rust/crates/client/ui-commands/src/units/u144b/*`, `u078a` text search, and `u141b` input-trigger files are byte-identical to fleet55 (`unit-hashes.json`). `main-diff-focused.txt` shows the post-fleet55 `main.rs` edits are question-reply copy feedback, settings test rows, and layout test plumbing — none touches slash catalog/menu code. `rust/apps/web/src/backend.rs` changed elsewhere, but the exact `commands/list` registration block remains byte-identical to fleet55 (`cceb1902ac182a48b1dbbcd16cf0a3b45911e4d10d3b311993cf25981d4a2529`).

## Exact candidate evidence anchors

Small exact excerpts are in `candidate-main-excerpts.txt`, `candidate-supplemental-excerpts.txt`, and `candidate-u144b-unwired-excerpts.txt`; oracle excerpts are in `oracle-excerpts.txt`.

- `rust/apps/dsh-gpui/src/main.rs:1338-1342` — `NativeCommandDescriptor` contains only `name`, `description`, `input`; no `definitionId`.
- `rust/apps/dsh-gpui/src/main.rs:12039-12075` — command catalog fetch-once cache; error inserts `Vec::new()`.
- `rust/apps/dsh-gpui/src/main.rs:12079-12105` — skill catalog fetch-once cache; failure becomes `unwrap_or_default()`.
- `rust/apps/dsh-gpui/src/main.rs:12227-12247` — picking a row inserts `/name ` for input commands or immediately executes bare commands; no popup decision path.
- `rust/apps/dsh-gpui/src/main.rs:12750-12889` and continuing overlay body — hand-rolled menu overlay: exact-name localization/order/icons, merged rows, aggregate skeletons.
- `rust/apps/dsh-gpui/src/main.rs:13552-13576` — plus/command-menu launcher mutates the draft by inserting `/`.
- `rust/apps/dsh-gpui/src/main.rs:18694-18699` — slash detection always uses `GuardTier::Plain`.
- `rust/apps/dsh-gpui/src/main.rs:18885-18902` — `InputBarFacts` computes a phase but hard-codes `blocked: false`.
- `rust/apps/dsh-gpui/src/main.rs:18954-18983` — loading flags are ORed, skills are merged into command rows, same-name skills are skipped, synthetic skill rows get `input: Some(empty)`.
- `rust/apps/dsh-gpui/src/main.rs:5030-5068` and `18855-18879` — submit/claim behavior keys off exact built-in spellings.
- `rust/apps/dsh-gpui/src/main.rs:3404` and `7125-7126` — `connection/reset` is forwarded but only resets goal activation state; no catalog invalidation.
- `rust/crates/interaction/commands/src/units/u007c/types.rs:179-183` — backend wire descriptor does carry optional camelCase `definitionId`.
- `rust/apps/web/src/backend.rs:5685-5697` — backend `commands/list` reads the live registry with preset scoping.

Exact grep facts (`exact-source-grep.txt`, `gpui-popup-grep.txt`):

- zero GPUI matches for `u144b`, `InputTriggerController`, `popupSelect`, `popup_select`, `dsh_client_ui_commands`, or `dsh-client-ui-commands`;
- zero GPUI matches for `definition_id`/`definitionId`;
- zero GPUI synthesis of `name:"file"`/`name:"model"` or paperclip/data slash glyphs;
- zero GPUI matches for `commands/change` or `agent-preset/selected`;
- two GPUI matches for `connection/reset`, with no catalog invalidation.

## Oracle anchors

- `packages/client/ui-commands/src/client/service.ts:127-132` — invalidates command directories on `commands/change`, `agent-preset/selected`, and `connection/reset`.
- `packages/client/ui-commands/src/client/service.ts:238-248` — appends available client contributions with labels/descriptions/icons.
- `packages/client/ui-commands/src/client/service.ts:250-251` — position filtering and shared TextSearchIndex over name/label.
- `packages/client/ui-conversation/src/client/apply.ts:304-310` — `/file` contribution with paperclip icon.
- `packages/client/ui-model-selection/src/client/index.ts:124-164` — `/model` popupSelect contribution with data icon.
- `packages/client/ui-permission-presets/src/client/index.ts:186-201` — `/permission` popupSelect decoration.
- `packages/client/ui-commands/src/client/presentation.ts:40-48` — canonical built-in faces; permission uses `PermissionIconFullAccessRegular`.
- `packages/client/ui-skill/src/client/index.ts:143-146` — failed skill fetches are evicted; `167-177` independent skill source order 2.
- `packages/client/ui-conversation/src/client/input/facade.ts:97-108` and `498-500` — submitting/sending/adjudicating freeze input-trigger tracking.
- `packages/client/ui-input-trigger/src/core/menu.ts:1-150` — independent generation-gated source groups and stale-while-revalidate.
- `packages/util/text-search/src/index.ts:179-230` — fuzzysort-backed fuzzy scoring.

## Filtering comparison

`compare-textsearch.mjs` mechanically compares oracle fuzzysort-backed scoring against the Rust u078a dynamic-programming approximation for an ASCII corpus. Fresh output at exact candidate 71192adb is in `textsearch-comparison.json`: `mismatchCount=1`; for query `mdl`, oracle order is `[model,big-model,model-list,mxoxdxexl]`, while Rust u078a yields `[model-list,model,big-model,mxoxdxexl]`.

## Defect disposition

All ten fleet54/fleet55 slash-catalog defects remain **residual** at exact candidate 71192adb. See `defects.json` for reproduction steps and per-defect evidence. `SLASH-CATALOG-011` remains structurally fixed only inside the unwired u144b port; it is not counted as a product defect and does not change the fail verdict. No additional new GPUI slash-catalog defect was identified by this lane.

## Artifact/constraint note

No product source was edited; no commit/push/PR/branch switch occurred; no cargo build, broad test suite, dependency install, or extra worktree was used. Artifact files are small text/JSON/diff evidence only. Temporary runtime state is deleted by the probe after copying small logs/JSON; the one runtime-generated web URL token in `host.stdout.log` is redacted.
