# slash-catalog-residual validation evidence

- Lane: `slash-catalog-residual`
- Exact candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- Oracle repo head: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Verdict: **fail** — 10 residual or residual-changed user-visible defects; 1 fleet40 defect fixed.
- Authority: exact candidate source was read with `git show`/`git grep`, not the mutable checkout. Oracle comparisons cite `/Users/devin/repos/deepseek-harness` files and line numbers.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet44-runtime/build-manifest.json`, copied to `build-manifest.copy.json`.
- Manifest candidate commit matches exactly: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`.
- Binary built at: `2026-11-29T05:19:43.209565+00:00`.
- SHA256 verification at validation time: `dsh` `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53`; `dsh-gpui` `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`; both match manifest (`binary-sha256.txt`, `binary-stat.txt`).
- Launch time: not applicable; no process launched. Screenshot time: not applicable; no screenshot captured.
- Runtime serialization: `/tmp/dsh44-runtime-lock` was already owned by other fleet44 lanes at each check (latest recorded owner in `runtime-lock-check.txt`). The lock was never stolen, so this lane launched no `dsh`/GUI process. Runtime visual comparison is marked not-run rather than evidence. All pass/fail conclusions below are exact-source or mechanical and do not depend on stale runtime output.

## Fleet40 overlap classification

| fleet40 defect | classification at candidate | summary |
|---|---:|---|
| SLASH-CATALOG-001 | residual-changed | Client contribution semantics are still absent: /model is missing and /file is only a hard-coded partial row |
| SLASH-CATALOG-002 | residual | popupSelect commands are still not integrated into the GPUI composer |
| SLASH-CATALOG-003 | residual-changed | definitionId transport/resolution is fixed, but menu presentation, ordering, claims, and icons still key off exact names |
| SLASH-CATALOG-004 | residual | Command and skill catalogs are still fetch-once-per-session caches; failures permanently become empty catalogs |
| SLASH-CATALOG-005 | residual | Skills remain merged into the command vector and same-name skills are dropped instead of forming an independent source group |
| SLASH-CATALOG-006 | residual | Typed-query fuzzy ranking still differs mechanically from oracle fuzzysort |
| SLASH-CATALOG-007 | residual-changed | Icons remain incomplete and permission still uses generic shield artwork; file now appears without its paperclip icon |
| SLASH-CATALOG-008 | residual | Slash-trigger tracking still always runs as Plain and composer blocked is hard-coded false |
| SLASH-CATALOG-009 | residual | The plus/command-menu launcher still mutates the draft instead of opening a synthetic menu over the current selection |
| SLASH-CATALOG-010 | residual | Loading and empty behavior are still collapsed into one aggregate state instead of independent source generations |
| SLASH-CATALOG-011 | fixed | The popupSelect filtering core now uses the shared text-search contract |

## Pass/fail matrix

| surface | status | evidence |
|---|---|---|
| trigger token detection (slash boundary, URLs, whitespace) | pass | ui-input-trigger u141b file is byte-identical to fleet40 and mirrors oracle detect.ts control flow; unchanged-unit-hashes.txt. |
| inline position hides input/claim commands | pass | main.rs:12900-12905 filters input-bearing rows outside leading position; oracle service.ts:250. |
| empty-query usage ordering for rows that exist | partial | main.rs:12947-12958 implements file/goal/plan/feedback then compact/permission/model/export ordering, but model cannot be produced and canonical renamed rows/skills do not follow oracle semantics. |
| typed query searches name/label and excludes description | partial | main.rs:12937-12945 key selection matches service.ts:251, but ordering fails SLASH-CATALOG-006. |
| empty/no-match menu closure | pass-with-residual | main.rs:18958-18960 closes when combined rows are empty; independent generation semantics remain SLASH-CATALOG-010. |
| loading skeleton presence | partial | Two skeleton bars exist in main.rs:12982-12996 but are aggregate rather than per-source. |
| catalog contents: host + skill + client contributions | fail | SLASH-CATALOG-001 and SLASH-CATALOG-005. |
| canonical built-in recognition | partial | Typed resolution fixed; canonical presentation/ordering/icons still fail as SLASH-CATALOG-003. |
| icons | fail | SLASH-CATALOG-007. |
| blocked/frozen state handling | fail | SLASH-CATALOG-008. |
| popupSelect product integration and states | fail | SLASH-CATALOG-002. |
| popupSelect filtering core algorithm | pass-unused | SLASH-CATALOG-011 fixed in ui-commands core but unreachable in product. |
| plus launcher draft preservation | fail | SLASH-CATALOG-009. |
| runtime visual comparison | not-run | Fresh hashes verified, but /tmp/dsh44-runtime-lock was continuously owned by other lanes; no dsh/dsh-gpui process launched and no screenshot captured. Static source and mechanical evidence are decisive. |

## Defects and reproduction steps

### SLASH-CATALOG-001 — Client contribution semantics are still absent: /model is missing and /file is only a hard-coded partial row

- Fleet40 overlap: `SLASH-CATALOG-001`, classification `residual-changed`.
- Severity/surface: high / catalog contributions and coverage.
- Oracle: `service.ts:238-248 appends registered contributions with label/description/icon; apply.ts:302-310 registers available /file with paperclip icon; ui-model-selection/index.ts:129-164 registers /model popupSelect.`
- Rust candidate: `main.rs:12887-12898 hard-codes only a file row with empty description and no availability check; main.rs:12907-12921 leaves it unlocalized; no model row is synthesized anywhere; main.rs:12356-12358 hard-codes file invocation.`
- Impact: /model does not appear and cannot be picked. /file now appears in ordinary leading menus, but without the oracle contribution contract: no availability check, localized label, description, or icon.
- Reproduction: Open a normal session and type `/` with an empty query. Oracle shows file plus model contributions when available. Rust can only show the hard-coded file row; no source path can produce model. Inspect file: it lacks the oracle paperclip icon and localized contribution copy, and remains present even when composer file intake is unavailable.

### SLASH-CATALOG-002 — popupSelect commands are still not integrated into the GPUI composer

- Fleet40 overlap: `SLASH-CATALOG-002`, classification `residual`.
- Severity/surface: high / popupSelect integration.
- Oracle: `ui-model-selection/index.ts:135-164 registers /model popupSelect; ui-permission-presets/index.ts:186-200 decorates /permission; popup.ts and PopupSelectView.tsx implement pending/empty/no-results/error/retry/submission/confirmation behavior.`
- Rust candidate: `main.rs:12359-12373 treats input commands as textual claims and bare commands as immediate execution. git grep at exact commit finds PopupSelectController/dispatch_menu_pick only inside ui-commands implementation/tests, never in dsh-gpui production wiring (production-integration-gitgrep.txt).`
- Impact: The model/permission option popover cannot appear. Loading, empty, no-results, load-failure retry, submission failure, grouped options, and risk confirmation states are unreachable in the product.
- Reproduction: Pick `/permission` from `/` (or attempt `/model`, which is absent). Oracle opens a searchable popup; Rust either inserts a textual claim or executes the command text, with no popup surface.

### SLASH-CATALOG-003 — definitionId transport/resolution is fixed, but menu presentation, ordering, claims, and icons still key off exact names

- Fleet40 overlap: `SLASH-CATALOG-003`, classification `residual-changed`.
- Severity/surface: medium / canonical built-in identity and presentation.
- Oracle: `types.ts:57-65 carries definitionId; builtin.ts:27-49 resolves canonical identity/aliases; presentation.ts:57-63 derives label/description/icon through builtinCommandName(descriptor).`
- Rust candidate: `main.rs:1317-1380 now deserializes definitionId and resolve_native_command uses it, so the original transport/typed-resolution half is fixed. However main.rs:12907-12921, 12947-12958, 13018-13025, and 12360-12369 all match command.name literally instead of native_builtin_command_name(descriptor).`
- Impact: A scoped/renamed first-party command now resolves typed aliases correctly, but its menu row still loses canonical localization, ordering, artwork, and claim-token behavior.
- Reproduction: Serve a goal command with definitionId `@deepseek-ai/dsh-command-goal` and name `renamed-goal`. Oracle renders the canonical goal face/icon because it uses definitionId. Rust resolves `/目标` to it, but displays it as an unscoped custom row without goal ordering/icon/localized label.

### SLASH-CATALOG-004 — Command and skill catalogs are still fetch-once-per-session caches; failures permanently become empty catalogs

- Fleet40 overlap: `SLASH-CATALOG-004`, classification `residual`.
- Severity/surface: high / catalog freshness and stale failure semantics.
- Oracle: `service.ts:127-132 invalidates commands on commands/change, agent-preset/selected, and connection/reset; directory.ts:61-88 and 136-145 repull after invalidation/failure; ui-skill/index.ts:143-146 evicts failed fetches and 247-255 invalidates skills on preset/plugin/connection changes.`
- Rust candidate: `main.rs:11974-11992 returns whenever a command entry exists and inserts Vec::new() on commands/list error; main.rs:12014-12026 does the same for skills with unwrap_or_default. Exact-source grep finds no commands/change/preset/plugin/connection invalidation of these maps.`
- Impact: Newly installed/removed commands or skills never update the menu within the session. One transient first RPC failure makes that catalog permanently empty even after the backend recovers.
- Reproduction: Open `/` once, then install/remove a command or switch preset and reopen `/`: Rust reuses the cached roster. Alternatively force the first commands/list or skills/list RPC to fail, restore the backend, and reopen `/`: the empty cached vector/catalog is still returned.

### SLASH-CATALOG-005 — Skills remain merged into the command vector and same-name skills are dropped instead of forming an independent source group

- Fleet40 overlap: `SLASH-CATALOG-005`, classification `residual`.
- Severity/surface: medium / skill grouping and duplicate semantics.
- Oracle: `ui-skill/index.ts:167-183 registers a separate slash source named skill (order 2) filtering skill names; MenuView.tsx:137-155 renders independent source groups.`
- Rust candidate: `main.rs:18932-18955 appends skills into the same command vector and explicitly skips a skill when any command has the same name (18935-18937).`
- Impact: Commands/Skills grouping, group titles, keyboard highlight coordinates, and duplicate visibility differ from the oracle. A user-invocable skill sharing a command name is invisible.
- Reproduction: Define a user-invocable skill whose name equals a host command and type `/`. Oracle can render both rows in their source groups; Rust keeps only the command and discards the skill.

### SLASH-CATALOG-006 — Typed-query fuzzy ranking still differs mechanically from oracle fuzzysort

- Fleet40 overlap: `SLASH-CATALOG-006`, classification `residual`.
- Severity/surface: high / typed-query fuzzy filtering/ranking.
- Oracle: `service.ts:250-251 uses TextSearchIndex over fuzzy [name,label]; util/text-search/index.ts:179-223 ranks subsequences by fuzzysort score.`
- Rust candidate: `main.rs:12937-12945 uses rust/crates/util/text-search; that exact file is byte-identical to fleet40 (unchanged-unit-hashes.txt) and implements a different dynamic-programming approximation.`
- Impact: The first highlighted row and subsequent ordering can differ, so Enter/Tab may choose a different command than the oracle for the same typed query.
- Reproduction: For catalog names [model,big-model,model-list,mxoxdxexl], query `mdl`: oracle order is [model,big-model,model-list,mxoxdxexl], Rust order is [model-list,model,big-model,mxoxdxexl] (textsearch-comparison.json; 50 mechanical mismatches found by the deterministic comparison).

### SLASH-CATALOG-007 — Icons remain incomplete and permission still uses generic shield artwork; file now appears without its paperclip icon

- Fleet40 overlap: `SLASH-CATALOG-007`, classification `residual-changed`.
- Severity/surface: medium / icons/artwork.
- Oracle: `presentation.ts:41-47 maps goal/plan/feedback/compact/permission/export, with permission as PermissionIconFullAccessRegular; apply.ts:304-309 gives file IconPaperclipOutlineRegular; ui-model-selection/index.ts:129-134 gives model IconDataOutlineRegular.`
- Rust candidate: `main.rs:13018-13025 hard-codes only goal/plan/feedback/compact/permission/export names; permission is shield-outline; file and model have no glyph branch, and renamed built-ins also receive none.`
- Impact: The slash catalog is visually distinguishable even for rows that exist. Permission communicates the wrong glyph and file lacks the oracle paperclip.
- Reproduction: Open `/` and inspect permission and file rows. Compare Rust permission shield-only/no-file-icon presentation with oracle full-access permission artwork and paperclip file artwork.

### SLASH-CATALOG-008 — Slash-trigger tracking still always runs as Plain and composer blocked is hard-coded false

- Fleet40 overlap: `SLASH-CATALOG-008`, classification `residual`.
- Severity/surface: high / blocked/frozen composer state handling.
- Oracle: `input/facade.ts:96-102 maps adjudicating/submitting/sending to frozen; 258-260 tracks with that tier; 498-500 force-tracks frozen on submit.`
- Rust candidate: `main.rs:18649-18655 always passes GuardTier::Plain; main.rs:18857 hard-codes blocked:false. input_bar.rs:160-170 shows machine_busy is separate from locked, and input_bar.rs:896 renders the overlay whenever not locked, so sending/submission does not inherently suppress it.`
- Impact: A slash menu can remain or reopen during submission/sending states that freeze oracle trigger tracking. Owner-blocked composers are also never represented as blocked, so the launcher/composer state diverges.
- Reproduction: Type `/` to open the menu, then submit the draft or place the composer in adjudicating/submitting/sending. Oracle force-tracks frozen and dismisses trigger UI; Rust continues evaluating the same draft with GuardTier::Plain and does not mark blocked.

### SLASH-CATALOG-009 — The plus/command-menu launcher still mutates the draft instead of opening a synthetic menu over the current selection

- Fleet40 overlap: `SLASH-CATALOG-009`, classification `residual`.
- Severity/surface: medium / plus/command-menu launcher behavior.
- Oracle: `apply.ts:546-558 calls inputTriggers.toggleSource with a synthetic hit whose span is the existing selection, without inserting text.`
- Rust candidate: `main.rs:13394-13415 detects an existing trigger or appends whitespace plus a slash character into the draft when none is active.`
- Impact: Clicking plus dirties user text, changes caret/draft content, and can affect later submission, unlike the oracle.
- Reproduction: With a nonempty draft not ending in whitespace, click the composer plus button. Oracle opens the command menu without editing. Rust inserts ` /` into the draft.

### SLASH-CATALOG-010 — Loading and empty behavior are still collapsed into one aggregate state instead of independent source generations

- Fleet40 overlap: `SLASH-CATALOG-010`, classification `residual`.
- Severity/surface: medium / independent loading/empty generations.
- Oracle: `core/menu.ts:81-129 settles/fails source groups independently; MenuView.tsx:137-155 hides empty ready groups and shows pending-group skeletons independently.`
- Rust candidate: `main.rs:18930-18931 ORs command/skill loading; command_menu_overlay shows skeletons only when the combined row vector is empty (main.rs:12973-12996 region), and skills are pre-merged into commands.`
- Impact: When commands are ready but skills are pending (or vice versa), Rust exposes a partial roster with no independent pending-source affordance; users cannot tell more rows are loading.
- Reproduction: Delay only skills/list while commands/list has returned, then type `/`. Oracle shows ready command rows plus a pending Skills group skeleton. Rust renders the combined partial command roster with no separate skill pending group.

## Fixed fleet40 defect

### SLASH-CATALOG-011 — The popupSelect filtering core now uses the shared text-search contract

u144b/mod.rs:234-247 groups options then uses TextSearchIndex with fuzzy label and substring detail, matching oracle popup.ts:99-101. The fleet40 hand-rolled search_fold/fuzzy_score implementation was removed from this path. This remains unreachable in product because SLASH-CATALOG-002 is residual.

## Mechanical filtering check

`compare-textsearch.cjs` from fleet40 was rerun unchanged. The exact candidate Rust text-search file is byte-identical to the fleet40 file (`unchanged-unit-hashes.txt`), so the mechanical comparison remains applicable rather than copied blindly. Fresh output: `textsearch-comparison.json`; stderr: `textsearch-comparison.stderr`. It reports 50 mismatches. The concrete catalog-relevant case is query `mdl` over `[model,big-model,model-list,mxoxdxexl]`:

- oracle: `model`, `big-model`, `model-list`, `mxoxdxexl`
- Rust: `model-list`, `model`, `big-model`, `mxoxdxexl`

This affects row order and therefore default highlight / Enter selection.

## Evidence file guide

- `result.json`: machine-readable verdict, defects, matrix, runtime freshness.
- `pass-fail-matrix.json`: matrix alone.
- `candidate-main-excerpts.txt`: numbered exact-candidate `main.rs` excerpts.
- `candidate-unit-excerpts.txt`: numbered exact-candidate ui-commands/text-search/input-bar excerpts.
- `oracle-excerpts.txt`: numbered oracle excerpts and oracle head.
- `production-integration-gitgrep.txt`: exact-commit grep proving popup/decision implementations are not wired into production.
- `invalidation-gitgrep.txt`: exact-commit grep evidence for absent catalog invalidation.
- `unchanged-unit-hashes.txt`: byte identity of text-search/input-trigger units since fleet40.
- `fleet40-to-candidate-relevant.diffstat` and `fleet40-to-candidate-main-relevant.diffgrep`: scoped delta evidence.
- Temporary exact-source copies used for line-stable local analysis were removed after excerpting to satisfy artifact-size discipline; the retained excerpts above carry line numbers.
- No screenshots are present because runtime interaction was not performed under the required lock.
