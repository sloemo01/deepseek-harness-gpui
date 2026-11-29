# fleet57 slash-catalog-residual evidence

Lane: `slash-catalog-residual`  
Candidate: `4265dcaee0524760e053106a80a1dab890e3831f`  
Immediate baseline: fleet56 central `71192adb8480ad4c6102f808a241edc620829e61`  
TypeScript oracle HEAD inspected: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (clean worktree recorded in `repo-inspection.json`)  
Verdict: **fail — 10 residual product defects; no new slash-catalog defect identified**.

## Freshness, immutability, and runtime serialization

- Manifest copy: `build-manifest-copy.json`, candidate `4265dcaee0524760e053106a80a1dab890e3831f`, built at `2026-11-29T13:44:49.602918+00:00`.
- Binary verification: `binary-verification.json`; exact sha256/size match for both `dsh` and `dsh-gpui` is `True`.
- Lane-scope diffstat from fleet56 71192adb to candidate 4265dcae is empty (`fleet56-to-candidate-lane.diffstat.txt`): the entire GPUI `main.rs`, GPUI `Cargo.toml`, ported ui-commands/input-trigger/text-search units, command wire types, and web `backend.rs` are byte-identical. Therefore the post-fleet56 central changes named in the lane prompt do not touch this slash-catalog implementation.
- Runtime lock path `/tmp/dsh57-runtime-lock`; acquisition record: `{"acquired": false, "path": "/tmp/dsh57-runtime-lock", "at": "2026-11-29T13:52:34.201231Z", "attempts": 12059, "last_owner": "lane=memory-payload-node-attribution\npid=52060\nacquired=2026-11-29T13:52:22Z\n", "waited_seconds": 300}`.
- Runtime status: `blocked-lock`; launch `None`; ready `None`; finished `None`; screenshot `null` because no runtime process was launched.

## Exact-source mechanical comparison

All five production GPUI slash functions are byte-identical among fleet54 `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`, fleet56 `71192adb8480ad4c6102f808a241edc620829e61`, and exact fleet57 candidate `4265dcaee0524760e053106a80a1dab890e3831f`:

| function | candidate sha256 | identical to fleet56 | identical to fleet54 |
|---|---:|---:|---:|
| `ensure_command_catalog` | `a9c40ede4d73c4d3` | True | True |
| `ensure_skill_catalog` | `bfd3141d031ca74c` | True | True |
| `pick_command_candidate` | `2a4f8a530eecbb8c` | True | True |
| `command_menu_overlay` | `a3e2e01eea8080b6` | True | True |
| `toggle_composer_command_menu` | `c5342f80bc847c00` | True | True |

`unit-hashes.json` additionally records byte-identical Git blob ids for all lane-relevant files. `exact-source-grep.txt` records:

- zero GPUI popup integration references (`u144b`, `InputTriggerController`, `popupSelect`, `popup_select`, `dsh_client_ui_commands`);
- zero GPUI `definition_id`/`definitionId` references;
- zero synthesized `/file` or `/model` rows and zero paperclip/data slash glyphs;
- zero `commands/change` or `agent-preset/selected` invalidation references;
- two `connection/reset` references, but the handler only resets goal activation and does not invalidate catalogs.

## Exact candidate anchors

- `rust/apps/dsh-gpui/src/main.rs:1338-1342` — `NativeCommandDescriptor` has only `name`, `description`, `input`; no `definitionId`.
- `rust/apps/dsh-gpui/src/main.rs:12039-12075` — command catalog fetch-once cache; error inserts `Vec::new()`.
- `rust/apps/dsh-gpui/src/main.rs:12079-12105` — skill catalog fetch-once cache; failure becomes `unwrap_or_default()`.
- `rust/apps/dsh-gpui/src/main.rs:12227-12247` — picking a row inserts `/name ` or immediately executes; no popup decision path.
- `rust/apps/dsh-gpui/src/main.rs:12750-12968` — hand-rolled menu overlay: exact-name localization/order/icons, merged rows, aggregate skeletons.
- `rust/apps/dsh-gpui/src/main.rs:13552-13576` — plus/command-menu launcher mutates the draft by inserting `/`.
- `rust/apps/dsh-gpui/src/main.rs:18694-18699` — slash detection always uses `GuardTier::Plain`.
- `rust/apps/dsh-gpui/src/main.rs:18885-18902` — `InputBarFacts` computes a phase but hard-codes `blocked:false`.
- `rust/apps/dsh-gpui/src/main.rs:18954-18983` — loading flags are ORed, skills are merged into command rows, same-name skills are skipped, synthetic skill rows get `input:Some(empty)`.
- `rust/apps/dsh-gpui/src/main.rs:5030-5068` and `18855-18879` — submit/claim behavior keys off exact built-in spellings.
- `rust/apps/dsh-gpui/src/main.rs:3404` and `7125-7126` — `connection/reset` is forwarded but only resets goal activation state; no catalog invalidation.
- `rust/crates/interaction/commands/src/units/u007c/types.rs:179-183` — backend wire descriptor carries optional camelCase `definitionId`.
- `rust/apps/web/src/backend.rs:5685-5697` — backend `commands/list` reads the live registry with preset scoping.

Small exact excerpts are in `candidate-main-excerpts.txt`, `candidate-u144b-unwired-excerpts.txt`, and `oracle-excerpts.txt`.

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

`compare-textsearch.mjs` mechanically compares oracle fuzzysort-backed scoring against Rust u078a. Fresh output: `textsearch-comparison.json` mismatchCount=`1`.
For query `mdl`, oracle order is `['model', 'big-model', 'model-list', 'mxoxdxexl']`, while Rust u078a yields `['model-list', 'model', 'big-model', 'mxoxdxexl']`.

## Defect disposition

All ten fleet45/fleet56 slash-catalog defects remain **residual** at exact candidate 4265dcae. See `defects.json` for reproduction steps and per-defect evidence. `SLASH-CATALOG-011` remains structurally fixed only inside the unwired u144b port; it is not counted as a product defect and does not change the fail verdict. No additional new GPUI slash-catalog defect was identified.

## Artifact/constraint note

No product source edits, commits, pushes, PRs, branch switches, cargo builds, dependency installs, broad test suites, or extra worktrees. No lane-owned runtime temp tree was created because the probe never acquired the lock; artifacts are small source excerpts/logs/JSON/scripts only.
