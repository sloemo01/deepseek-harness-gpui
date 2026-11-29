# fleet55 slash-catalog-residual evidence

Lane: `slash-catalog-residual`  
Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
TypeScript oracle HEAD inspected: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Static validation generated: `2026-11-29T12:24:04Z`  
Verdict: **fail — 10 residual product defects; no new slash-catalog defect identified**.

## Freshness and runtime serialization

- `/Users/devin/dsh-fleet55-runtime/build-manifest.json` declares candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`, built at `2026-11-29T12:16:25.255056+00:00`.
- `binary-verification.json` records exact sha256/size matches for both `/Users/devin/dsh-fleet55-runtime/dsh` and `/Users/devin/dsh-fleet55-runtime/dsh-gpui`.
- `/Users/devin/dsh-central-baea` was at exact commit `973e20525b92dc7cd03d9f693c4dac30531dc9eb` with a clean status when inspected.
- Runtime attempt: `validate_runtime.py` first attempts `mkdir /tmp/dsh55-runtime-lock`. At `2026-11-29T12:31:29.148352Z` the lock was owned by `right-sidebar-panels-residual`, so this lane launched no `dsh`/`dsh-gpui` process and did not steal the lock (`runtime-summary.json`, `runtime-lock-acquired.json`). There is therefore no launch time or screenshot time for this lane.
- Runtime evidence is not needed to rescue any row/popup/filtering behavior: the production slash functions are byte-identical to fleet54 and exact-source greps show the popup/contribution integration is absent. Conversely, the candidate backend command registry changed and is called out below as context, not as a fix for the GPUI defects.

## Exact-source mechanical comparison

`static-checks.json` is the primary machine-readable evidence. It records blob hashes and exact function-body hashes. All five production GPUI slash functions are byte-identical between fleet54 `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` and candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`:

- `ensure_command_catalog` sha256 `a9c40ede4d73c4d304d1e909bef2c62ebc8a1f3c3d08866ee8800085eb079299`
- `ensure_skill_catalog` sha256 `bfd3141d031ca74c70f57a85638e141061675a051598a92e81af2f87e6dcf423`
- `pick_command_candidate` sha256 `2a4f8a530eecbb8ccc6e9fe5e0e4bf7c9a64c131a0700315a03526835d9ac210`
- `command_menu_overlay` sha256 `a3e2e01eea8080b65b19b1ce8d18b2e1aa19252fb917ad754fd5e10a8c8a847e`
- `toggle_composer_command_menu` sha256 `c5342f80bc847c000c942c2528c95880c86455df597f445bbd2445cb562fdc8b`

The ported but unwired `rust/crates/client/ui-commands/src/units/u144b/*`, `u078a` text search, and `u141b` input-trigger files are also byte-identical to fleet54. `fleet54-to-candidate-lane.diff` shows the actual candidate delta: host-event/question/model-settings work and a major backend command-runtime wiring change, but no slash-menu product integration.

Important changed context: `rust/apps/web/src/backend.rs:5663-5680` now reads the live profile command registry with preset scoping rather than fleet54's disconnected private empty registry. This can make host command rows available. It does **not** add client `/file` or `/model`, does **not** wire popupSelect, and does **not** invalidate GPUI caches.

## Exact candidate evidence anchors

Small exact excerpts are in `candidate-main-excerpts.txt` and `candidate-u144b-unwired-excerpts.txt`; oracle excerpts are in `oracle-excerpts.txt`.

- `rust/apps/dsh-gpui/src/main.rs:1337-1341` — `NativeCommandDescriptor` contains only `name`, `description`, `input`; no `definitionId`.
- `rust/apps/dsh-gpui/src/main.rs:12034-12072` — command catalog fetch-once cache; error inserts `Vec::new()`.
- `rust/apps/dsh-gpui/src/main.rs:12074-12101` — skill catalog fetch-once cache; failure becomes `unwrap_or_default()`.
- `rust/apps/dsh-gpui/src/main.rs:12222-12243` — picking a row inserts `/name ` for input commands or immediately executes bare commands; no popup decision path.
- `rust/apps/dsh-gpui/src/main.rs:12745-12963` — hand-rolled menu overlay: exact-name localization/order/icons, merged rows, aggregate skeletons.
- `rust/apps/dsh-gpui/src/main.rs:13547-13572` — plus/command-menu launcher mutates the draft by inserting `/`.
- `rust/apps/dsh-gpui/src/main.rs:18689-18695` — slash detection always uses `GuardTier::Plain`.
- `rust/apps/dsh-gpui/src/main.rs:18880-18898` — `InputBarFacts` computes a phase but hard-codes `blocked: false`.
- `rust/apps/dsh-gpui/src/main.rs:18949-18979` — loading flags are ORed, skills are merged into command rows, same-name skills are skipped, synthetic skill rows get `input: Some(empty)`.
- `rust/apps/dsh-gpui/src/main.rs:5038-5069` and `18850-18877` — submit/claim behavior keys off exact built-in spellings.
- `rust/crates/interaction/commands/src/units/u007c/types.rs:176-191` — backend wire descriptor does carry optional camelCase `definitionId`.
- `rust/apps/web/src/backend.rs:5663-5680` — backend `commands/list` now reads the live registry.

Exact grep facts (`exact-source-grep.txt`, `gpui-popup-grep.txt`):

- zero GPUI matches for `u144b`, `InputTriggerController`, `popupSelect`, `popup_select`, `dsh_client_ui_commands`, or `dsh-client-ui-commands`;
- zero GPUI matches for `definition_id`/`definitionId`;
- zero GPUI synthesis of `name:"file"`/`name:"model"` or paperclip/data slash glyphs;
- zero GPUI matches for `commands/change` or `agent-preset/selected`;
- two GPUI matches for `connection/reset` are new post-fleet54 plumbing, but `main.rs:7122-7124` only resets goal activation state and performs no catalog invalidation.

## Oracle anchors

- `packages/client/ui-commands/src/client/service.ts:127-132` — invalidates command directories on `commands/change`, `agent-preset/selected`, and `connection/reset`.
- `packages/client/ui-commands/src/client/service.ts:238-248` — appends available client contributions with labels/descriptions/icons.
- `packages/client/ui-commands/src/client/service.ts:250-251` — position filtering and shared TextSearchIndex over name/label.
- `packages/client/ui-conversation/src/client/apply.ts:304-310` — `/file` contribution with paperclip icon.
- `packages/client/ui-model-selection/src/client/index.ts:129-164` — `/model` popupSelect contribution with data icon.
- `packages/client/ui-permission-presets/src/client/index.ts:186-201` — `/permission` popupSelect decoration.
- `packages/client/ui-commands/src/client/presentation.ts:40-48` — canonical built-in faces; permission uses `PermissionIconFullAccessRegular`.
- `packages/client/ui-skill/src/client/index.ts:143-146` — failed skill fetches are evicted; `167-177` independent skill source order 2.
- `packages/client/ui-conversation/src/client/input/facade.ts:97-108` and `498-500` — submitting/sending/adjudicating freeze input-trigger tracking.
- `packages/client/ui-input-trigger/src/core/menu.ts:1-150` — independent generation-gated source groups and stale-while-revalidate.
- `packages/util/text-search/src/index.ts:179-230` — fuzzysort-backed fuzzy scoring.

## Filtering comparison

`compare-textsearch.mjs` mechanically compares oracle fuzzysort-backed scoring against the Rust u078a dynamic-programming approximation for an ASCII corpus. Fresh output at this candidate is in `textsearch-comparison.json`: `mismatchCount=1`; for query `mdl`, oracle order is `[model,big-model,model-list,mxoxdxexl]`, while Rust u078a yields `[model-list,model,big-model,mxoxdxexl]`.

## Defect disposition

All ten fleet54 slash-catalog defects remain residual at exact candidate 973e2052. See `defects.json` for reproduction steps and per-defect evidence. `SLASH-CATALOG-011` remains structurally fixed only inside the unwired u144b port; it is not counted as a product defect and does not change the fail verdict. No additional new slash-catalog defect was identified.

## Artifact/constraint note

No product source was edited; no commit/push/PR/branch switch occurred; no cargo build, broad test suite, dependency install, or extra worktree was used. Artifact files are small text/JSON/diff evidence only. During correction of the runtime-script artifact path, two small blocked-lock JSON files from the first attempt were accidentally written under `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central4e9c-4e9cc50/commands-catalog-residual/`; they were copied into this assigned artifact directory and **not deleted** because the lane instructions prohibit deleting files outside the assigned artifact/temp scope. Parent coordination should remove that accidental directory if fleet policy permits.
