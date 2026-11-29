#!/usr/bin/env python3
import json,pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/slash-catalog-residual')
def load(n):
 try:return json.loads((ART/n).read_text())
 except Exception:return {}
res=load('result.json'); static=load('static-checks.json'); text=load('textsearch-comparison.json'); runtime=res.get('runtime',{}); rs=runtime.get('runtime_summary') or {}; lock=runtime.get('lock_attempt') or {}; binver=load('binary-verification.json'); repo=load('repo-inspection.json')
fns=static.get('function_comparisons',[])
lines=[]
lines += [
'# fleet57 slash-catalog-residual evidence','',
'Lane: `slash-catalog-residual`  ',
'Candidate: `4265dcaee0524760e053106a80a1dab890e3831f`  ',
'Immediate baseline: fleet56 central `71192adb8480ad4c6102f808a241edc620829e61`  ',
'TypeScript oracle HEAD inspected: `%s` (clean worktree recorded in `repo-inspection.json`)  '%(static.get('oracle_repo_head')),
'Verdict: **fail — 10 residual product defects; no new slash-catalog defect identified**.','',
'## Freshness, immutability, and runtime serialization','',
'- Manifest copy: `build-manifest-copy.json`, candidate `%s`, built at `%s`.'%(runtime.get('manifest_candidate_commit'),runtime.get('manifest_built_at')),
'- Binary verification: `binary-verification.json`; exact sha256/size match for both `dsh` and `dsh-gpui` is `%s`.'%(runtime.get('binary_exact_manifest_match')),
'- Lane-scope diffstat from fleet56 71192adb to candidate 4265dcae is empty (`fleet56-to-candidate-lane.diffstat.txt`): the entire GPUI `main.rs`, GPUI `Cargo.toml`, ported ui-commands/input-trigger/text-search units, command wire types, and web `backend.rs` are byte-identical. Therefore the post-fleet56 central changes named in the lane prompt do not touch this slash-catalog implementation.',
'- Runtime lock path `/tmp/dsh57-runtime-lock`; acquisition record: `%s`.'%(json.dumps(lock,ensure_ascii=False)),
'- Runtime status: `%s`; launch `%s`; ready `%s`; finished `%s`; screenshot `null` because no runtime process was launched.'%(runtime.get('status'),runtime.get('launch_at'),runtime.get('ready_at'),runtime.get('finished_at')),
]
if rs.get('launch_at'):
 lines.append('- Runtime summary: session/create HTTP `%s` ok=`%s`; commands/list HTTP `%s` ok=`%s`; exact oracle catalog equal=`%s`.'%(rs.get('session_create_status'),rs.get('session_create_result_ok'),rs.get('commands_list_status'),rs.get('commands_list_result_ok'),rs.get('exact_oracle_catalog_equal')))
lines += ['', '## Exact-source mechanical comparison','']
lines.append('All five production GPUI slash functions are byte-identical among fleet54 `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`, fleet56 `71192adb8480ad4c6102f808a241edc620829e61`, and exact fleet57 candidate `4265dcaee0524760e053106a80a1dab890e3831f`:')
lines.append('')
lines.append('| function | candidate sha256 | identical to fleet56 | identical to fleet54 |')
lines.append('|---|---:|---:|---:|')
for f in fns:
 lines.append('| `%s` | `%s` | %s | %s |'%(f['function'],f['candidate_sha256'][:16],f.get('byte_identical_to_fleet56_71192adb'),f.get('byte_identical_to_fleet54')))
lines += ['', '`unit-hashes.json` additionally records byte-identical Git blob ids for all lane-relevant files. `exact-source-grep.txt` records:', '',
'- zero GPUI popup integration references (`u144b`, `InputTriggerController`, `popupSelect`, `popup_select`, `dsh_client_ui_commands`);',
'- zero GPUI `definition_id`/`definitionId` references;',
'- zero synthesized `/file` or `/model` rows and zero paperclip/data slash glyphs;',
'- zero `commands/change` or `agent-preset/selected` invalidation references;',
'- two `connection/reset` references, but the handler only resets goal activation and does not invalidate catalogs.',
'', '## Exact candidate anchors','',
'- `rust/apps/dsh-gpui/src/main.rs:1338-1342` — `NativeCommandDescriptor` has only `name`, `description`, `input`; no `definitionId`.',
'- `rust/apps/dsh-gpui/src/main.rs:12039-12075` — command catalog fetch-once cache; error inserts `Vec::new()`.',
'- `rust/apps/dsh-gpui/src/main.rs:12079-12105` — skill catalog fetch-once cache; failure becomes `unwrap_or_default()`.',
'- `rust/apps/dsh-gpui/src/main.rs:12227-12247` — picking a row inserts `/name ` or immediately executes; no popup decision path.',
'- `rust/apps/dsh-gpui/src/main.rs:12750-12968` — hand-rolled menu overlay: exact-name localization/order/icons, merged rows, aggregate skeletons.',
'- `rust/apps/dsh-gpui/src/main.rs:13552-13576` — plus/command-menu launcher mutates the draft by inserting `/`.',
'- `rust/apps/dsh-gpui/src/main.rs:18694-18699` — slash detection always uses `GuardTier::Plain`.',
'- `rust/apps/dsh-gpui/src/main.rs:18885-18902` — `InputBarFacts` computes a phase but hard-codes `blocked:false`.',
'- `rust/apps/dsh-gpui/src/main.rs:18954-18983` — loading flags are ORed, skills are merged into command rows, same-name skills are skipped, synthetic skill rows get `input:Some(empty)`.',
'- `rust/apps/dsh-gpui/src/main.rs:5030-5068` and `18855-18879` — submit/claim behavior keys off exact built-in spellings.',
'- `rust/apps/dsh-gpui/src/main.rs:3404` and `7125-7126` — `connection/reset` is forwarded but only resets goal activation state; no catalog invalidation.',
'- `rust/crates/interaction/commands/src/units/u007c/types.rs:179-183` — backend wire descriptor carries optional camelCase `definitionId`.',
'- `rust/apps/web/src/backend.rs:5685-5697` — backend `commands/list` reads the live registry with preset scoping.',
'', 'Small exact excerpts are in `candidate-main-excerpts.txt`, `candidate-u144b-unwired-excerpts.txt`, and `oracle-excerpts.txt`.', '',
'## Oracle anchors','',
'- `packages/client/ui-commands/src/client/service.ts:127-132` — invalidates command directories on `commands/change`, `agent-preset/selected`, and `connection/reset`.',
'- `packages/client/ui-commands/src/client/service.ts:238-248` — appends available client contributions with labels/descriptions/icons.',
'- `packages/client/ui-commands/src/client/service.ts:250-251` — position filtering and shared TextSearchIndex over name/label.',
'- `packages/client/ui-conversation/src/client/apply.ts:304-310` — `/file` contribution with paperclip icon.',
'- `packages/client/ui-model-selection/src/client/index.ts:124-164` — `/model` popupSelect contribution with data icon.',
'- `packages/client/ui-permission-presets/src/client/index.ts:186-201` — `/permission` popupSelect decoration.',
'- `packages/client/ui-commands/src/client/presentation.ts:40-48` — canonical built-in faces; permission uses `PermissionIconFullAccessRegular`.',
'- `packages/client/ui-skill/src/client/index.ts:143-146` — failed skill fetches are evicted; `167-177` independent skill source order 2.',
'- `packages/client/ui-conversation/src/client/input/facade.ts:97-108` and `498-500` — submitting/sending/adjudicating freeze input-trigger tracking.',
'- `packages/client/ui-input-trigger/src/core/menu.ts:1-150` — independent generation-gated source groups and stale-while-revalidate.',
'- `packages/util/text-search/src/index.ts:179-230` — fuzzysort-backed fuzzy scoring.',
'', '## Filtering comparison','',
'`compare-textsearch.mjs` mechanically compares oracle fuzzysort-backed scoring against Rust u078a. Fresh output: `textsearch-comparison.json` mismatchCount=`%s`.'%(text.get('mismatchCount')),
]
if text.get('mismatches'):
 m=text['mismatches'][0]; lines.append('For query `%s`, oracle order is `%s`, while Rust u078a yields `%s`.'%(m['query'],m['oracle'],m['rust']))
lines += ['', '## Defect disposition','', 'All ten fleet45/fleet56 slash-catalog defects remain **residual** at exact candidate 4265dcae. See `defects.json` for reproduction steps and per-defect evidence. `SLASH-CATALOG-011` remains structurally fixed only inside the unwired u144b port; it is not counted as a product defect and does not change the fail verdict. No additional new GPUI slash-catalog defect was identified.', '', '## Artifact/constraint note','', res.get('constraint_note','No product source was edited; no commit/push/PR/branch switch occurred.')]
(ART/'evidence.md').write_text('\n'.join(lines)+'\n')
print('wrote evidence.md')
