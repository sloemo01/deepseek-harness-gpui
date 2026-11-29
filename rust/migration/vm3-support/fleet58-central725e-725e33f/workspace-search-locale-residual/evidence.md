# fleet58 workspace-search-locale-residual validation evidence

- Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (`gpui-rust-rewrite` direct central snapshot)
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence generated: 2026-11-29T14:34:50.362023Z
- Result: **FAIL — 15 residual defects; 0 fully fixed fleet45 defects; 0 new defects in this lane scope.**

## Freshness and provenance

- Exact candidate files were extracted with `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:<path>` into `/tmp/dsh58-wsl-src/candidate`; the mutable parent checkout was not inspected as product evidence.
- `binary-verification.txt`: manifest `candidate_commit` exactly matches, binary build time is `2026-11-29T14:26:27.184922+00:00`, and both SHA-256 values match the runtime manifest.
- `source-identity.json`
- `main-fleet57-to-fleet58-diff-excerpt.txt`: all lane unit/view/model/controller/locale/backend files are byte-identical to fleet57 except `main.rs`; `main.rs` changed only in unrelated transcript/browser areas in the inspected diff, while the exact-candidate scan below confirms the workspace-search integration remains mechanically unchanged. fleet57 is baseline evidence only, not proof.
- Oracle dictionary comparison is mechanical: 8 locales, 424 oracle entries and 424 Rust entries in total, zero missing, extra, or mismatched values.

## Mechanical scan results

- `directory_state_wired`: `False`
- `hardcoded_files_tab_present`: `True`
- `legacy_file_mutation_menu_literals_present`: `False`
- `manual_walker_not_ripgrep`: `True`
- `periodic_two_second_polling_present`: `False`
- `retry_search_wired`: `False`
- `search_state_host_integration_present`: `False`
- Direct host calls to `set_search_omissions`, `set_search_incomplete`, `set_search_failure`, `set_search_pending`, `set_directory_state`, `RetrySearch`, and `noWorkspace`: **zero each**.
- `files_copy` dictionary coverage: zero missing keys for currently renderable/direct or dynamic file-search states; raw-key fallback is unreachable for those keys, but 17 dictionary keys are not detected as renderable because their states remain unwired.
- Unicode probe: oracle order `ä.txt`, `é.txt`, `e.txt`, `file2.txt`, `file10.txt`, `z.txt`, `中.txt`; candidate transcription order `e.txt`, `file2.txt`, `file10.txt`, `z.txt`, `ä.txt`, `é.txt`, `中.txt`. Highlight probe for `İx.txt` + query `i` produces byte range `[0,1]`, not a valid UTF-8 boundary in the original.
- ripgrep probe/oracle fact: oracle `rg --files` omits a symlink leaf (`real.txt` only), while candidate backend explicitly presents symlinks as file leaves.

## Defect matrix

| id | classification | severity | defect |
|---|---|---|---|
| D1 | residual-unchanged | high | Non-ASCII and IME search input is rejected by a byte-length key gate |
| D2 | residual-unchanged | medium | Empty-search filter explanations never reach the integrated UI |
| D3 | residual-unchanged | medium | Incomplete search is folded into truncation and never surfaced distinctly |
| D4 | residual-unchanged | medium | No localized integrated search failure surface or retry; raw backend error is rendered |
| D5 | residual-changed | medium | Hardcoded English workspace-files copy remains in active UI |
| D6 | residual-unchanged | medium | Per-directory loading/failure/truncation notes are absent in integration |
| D7 | residual-unchanged | low-medium | noWorkspace state is absent |
| D8 | residual-unchanged | low | Search result-count semantics diverge by excluding matched directories |
| D9 | residual-unchanged | low-latent | Locale fallback chain and interpolation semantics diverge |
| D10 | residual-unchanged | medium | Nested row hover/selection fill geometry is wrong |
| D11 | residual-unchanged | low-medium | Sibling ordering is not oracle Unicode natural collation |
| D12 | residual-unchanged | high | Backend search semantics are not the oracle ripgrep contract |
| D13 | residual-unchanged | low-medium | Search-pending status is never wired |
| D14 | residual-unchanged | high | Unicode case-expansion highlight ranges can mis-highlight or panic |
| D15 | residual-changed | low-medium | Refresh loading replaces settled rows; polling trigger remains fixed |

## Defect details and reproduction

### D1 — residual-unchanged — Non-ASCII and IME search input is rejected by a byte-length key gate

**Evidence.** candidate uses key.len() == 1; Rust String::len is bytes, so é is 2 bytes and 空 is 3. No key_char/IME path reaches the search editor. Exact hit at view.rs:246.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:363-374`.

**Candidate refs.** `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:218-250`.

**Reproduction.** Open Files search and type 空 or é. The query remains unchanged; clipboard paste may work but direct typing/IME does not.

### D2 — residual-unchanged — Empty-search filter explanations never reach the integrated UI

**Evidence.** integration-wiring-scan.json has zero set_search_omissions calls in main.rs; the view/controller support is dead in the shell. The regenerated fleet58 exact-candidate scan finds zero host calls for the required state setters.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:120-140`; `packages/client/ui-sidebar-files/src/client/face.ts:520-538`.

**Candidate refs.** `rust/apps/dsh-gpui/src/main.rs:9775-9805`; `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:771-806`; `rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs:240-242`.

**Reproduction.** Search for text present only in a hidden/excluded/ignored path while its filter is active. Oracle explains the omission; candidate shows only No matches.

### D3 — residual-unchanged — Incomplete search is folded into truncation and never surfaced distinctly

**Evidence.** candidate executes truncated |= result.truncated || result.incomplete and never calls set_search_incomplete; view.rs:1006-1008 is unreachable in integration. The regenerated fleet58 exact-candidate scan finds zero host calls for the required state setters.

**Oracle refs.** `packages/api/workspace-files/src/search.ts:116-120`; `packages/client/ui-sidebar-files/src/client/face.ts:535-537`; `packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:136-140`.

**Candidate refs.** `rust/apps/dsh-gpui/src/workspace_files.rs:615-622`; `rust/apps/dsh-gpui/src/main.rs:9775-9805`; `rust/apps/dsh-gpui/src/main.rs:10042-10091`.

**Reproduction.** Create enough files to exceed the listing/file cap, run a search, and compare separate truncation/incomplete notes in oracle with only truncation in candidate.

### D4 — residual-unchanged — No localized integrated search failure surface or retry; raw backend error is rendered

**Evidence.** scan errors are assigned to workspace_error and rendered raw; zero set_search_failure calls and no RetrySearch handling in the only files subscription. The regenerated fleet58 exact-candidate scan finds zero host calls for the required state setters.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:151-160`.

**Candidate refs.** `rust/apps/dsh-gpui/src/main.rs:10073-10082`; `rust/apps/dsh-gpui/src/main.rs:16247-16255`; `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:743-769`.

**Reproduction.** Force a workspace search backend failure. Oracle shows localized search.failed plus retry; candidate renders the raw error and supplies no retry control.

### D5 — residual-changed — Hardcoded English workspace-files copy remains in active UI

**Evidence.** Files dock title is literal "Files" instead of localized type.label; watch-cap status is literal English. Fleet45 mutation-menu literals remain absent because the context menu now uses localized open-in-app actions, and dead file-operation strings are not active evidence. Exact hits at main.rs:13986 and main.rs:9903; legacy mutation-menu literals absent.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/definition.tsx:24-32`.

**Candidate refs.** `rust/apps/dsh-gpui/src/main.rs:13984-13986`; `rust/apps/dsh-gpui/src/main.rs:9901-9905`.

**Reproduction.** Switch UI locale away from English and open the Files dock; the tab title remains English. Exceed 256 watch targets to expose the English status.

### D6 — residual-unchanged — Per-directory loading/failure/truncation notes are absent in integration

**Evidence.** integration-wiring-scan.json has zero set_directory_state calls; candidate scan returns one aggregate and aborts on first directory error. The regenerated fleet58 exact-candidate scan finds zero host calls for the required state setters.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FileTree.tsx:276-299`; `packages/client/ui-sidebar-files/src/client/workspace-tree.ts:89-120`.

**Candidate refs.** `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:932-999`; `rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs:213-224`; `rust/apps/dsh-gpui/src/workspace_files.rs:486-516`.

**Reproduction.** Expand multiple directories where one is empty/hidden-only/truncated/failing. Oracle annotates each directory level; candidate cannot because states are never populated.

### D7 — residual-unchanged — noWorkspace state is absent

**Evidence.** unresolved target maps to workspace=None, but no render path uses the noWorkspace key; rendered-key-scan.json marks it not detected as renderable.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FilesBody.tsx:60-72`.

**Candidate refs.** `rust/apps/dsh-gpui/src/main.rs:11159-11215`; `rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs`.

**Reproduction.** Open Files for a session/target with no workspace directory. Oracle renders localized noWorkspace guidance; candidate renders an empty/default files surface.

### D8 — residual-unchanged — Search result-count semantics diverge by excluding matched directories

**Evidence.** oracle counts all Host matches including directories; candidate counts only rows whose kind is File and reuses that for truncation.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/face.ts:532-538`.

**Candidate refs.** `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:686-690`; `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:990-1000`; `rust/apps/dsh-gpui/src/workspace_files.rs:623-663`.

**Reproduction.** Search a term matching both directories and files. Oracle count includes matched directories; candidate status undercounts.

### D9 — residual-unchanged — Locale fallback chain and interpolation semantics diverge

**Evidence.** candidate tries [locale,en,zh] for every locale and sequentially replaces arguments; oracle follows declared fallback chains and one regex interpolation pass. Current complete dictionaries keep this latent.

**Oracle refs.** `packages/client/locale/src/client/index.ts:156-164`; `packages/client/locale/src/client/index.ts:470-478`; `packages/client/locale/src/client/index.ts:583-585`.

**Candidate refs.** `rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs:947-980`.

**Reproduction.** Introduce or simulate a missing non-zh/non-en key or replacement text containing another placeholder; fallback/interpolation differs from oracle.

### D10 — residual-unchanged — Nested row hover/selection fill geometry is wrong

**Evidence.** oracle indents the nested row box itself through a nested ul; candidate flattens rows, indents only inner left padding, and lets the rounded fill start at the unindented row origin.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FileTree.tsx:219-238`; `packages/client/ui-sidebar-files/src/client/FileTree.module.css:1-12`.

**Candidate refs.** `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:842-860`.

**Reproduction.** Expand nested directories and hover/select a child row. The candidate fill spans into the ancestor gutter instead of starting at the nested row indentation.

### D11 — residual-unchanged — Sibling ordering is not oracle Unicode natural collation

**Evidence.** unicode-order-highlight-probe.json: oracle order [ä,é,e,file2,file10,z,中] vs candidate transcription [e,file2,file10,z,ä,é,中]. ASCII numeric file2/file10 ordering remains fixed.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FileTree.tsx:141`.

**Candidate refs.** `rust/crates/client/ui-sidebar-files/src/units/u162a/model.rs:64-112`.

**Reproduction.** Place ä.txt, é.txt, e.txt, file2.txt, file10.txt, z.txt, 中.txt in one directory and compare sibling order with the oracle.

### D12 — residual-unchanged — Backend search semantics are not the oracle ripgrep contract

**Evidence.** candidate hardcodes 500/20000, hand-walks directories, treats symlinks as file leaves, applies only literal root .gitignore entries with admitted nested/negation/glob gaps, merges incomplete into truncated, and lacks oracle process/timeout semantics. ripgrep-symlink-probe.json confirms rg omits a symlink leaf. The regenerated fleet58 exact-candidate scan finds no ripgrep spawn and the same manual walker.

**Oracle refs.** `packages/api/workspace-files/src/search.ts:72-120`; `packages/api/workspace-files/src/index.ts:218-229`.

**Candidate refs.** `rust/apps/dsh-gpui/src/workspace_files.rs:38-40`; `rust/apps/dsh-gpui/src/workspace_files.rs:426-441`; `rust/apps/dsh-gpui/src/workspace_files.rs:518-564`; `rust/apps/dsh-gpui/src/workspace_files.rs:576-622`.

**Reproduction.** Use symlinks, nested or negated .gitignore rules, or a tree beyond caps; compare oracle rg-backed results/cancellation/truncation with candidate output.

### D13 — residual-unchanged — Search-pending status is never wired

**Evidence.** view has a pending branch, but integration-wiring-scan.json has zero set_search_pending calls around the 150ms debounce/search. The regenerated fleet58 exact-candidate scan finds zero host calls for the required state setters.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:394-403`; `packages/client/ui-sidebar-files/src/client/store.ts:446-457`.

**Candidate refs.** `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:691-714`; `rust/apps/dsh-gpui/src/main.rs:10042-10091`.

**Reproduction.** Type a query on a large tree and observe during the 150ms debounce/scan. Oracle exposes pending/aria-busy; candidate never sets the pending state.

### D14 — residual-unchanged — Unicode case-expansion highlight ranges can mis-highlight or panic

**Evidence.** candidate records byte offsets in a lowercased string then slices the original. unicode-order-highlight-probe.json: İx.txt + query i yields range [0,1], inside the original two-byte İ and panic_if_sliced=true.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/search-tree.ts:64-74`.

**Candidate refs.** `rust/crates/client/ui-sidebar-files/src/units/u162a/model.rs:114-132`; `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:899-929`.

**Reproduction.** Create İx.txt, search i, and expand/render the match. Candidate byte slicing is invalid at a UTF-8 boundary; oracle regexp ranges are valid string ranges.

### D15 — residual-changed — Refresh loading replaces settled rows; polling trigger remains fixed

**Evidence.** refresh sets root_loading true and the view chooses loading instead of existing rows. The old every-two-second polling trigger remains absent; watch/manual refresh still replaces settled rows. Exact hits at main.rs:9950/9962 and view.rs:741; no two-second timer hit.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/store.ts:75-85`; `packages/client/ui-sidebar-files/src/client/store.ts:326-336`; `packages/client/ui-sidebar-files/src/client/workspace-tree.ts:89-92`.

**Candidate refs.** `rust/apps/dsh-gpui/src/main.rs:9937-9988`; `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:741-742`; `rust/apps/dsh-gpui/src/main.rs:9841-9843`.

**Reproduction.** Populate the tree, then click Reload or modify a watched file. During refresh candidate replaces rows with loading rather than retaining them as oracle refreshing state does.

## Classification summary

- **Residual unchanged:** D1, D2, D3, D4, D6, D7, D8, D9, D10, D11, D12, D13, D14.
- **Residual but changed/partially fixed relative to fleet45:** D5, D15.
- **Fixed complete fleet45 defects:** none.
- **Fixed narrow portions/stale evidence:** ASCII numeric `file2`/`file10` portion of D11; mutation-menu literal portion of D5; every-two-second polling trigger portion of D15.
- **New defects in lane scope:** none detected.

## Runtime

Runtime is **blocked before launch**. `logs/runtime-results.json` verifies the exact manifest binaries (`binary_built_at` `2026-11-29T14:26:27.184922+00:00`, both hashes match), but `/tmp/dsh58-runtime-lock` remained owned by other live fleet58 lanes for this probe’s full 180-second acquisition window (14:29:06Z-14:32:07Z). The lane never launched `dsh`/`dsh-gpui`, never stole the lock, and captured no screenshots; see `runtime-lock-status.txt` and `screenshots/STATUS.json`. Static exact-candidate evidence is sufficient for the 15 residuals. Launch timestamp and screenshot timestamp are therefore empty.

## Artifact index

- `defects.json`
- `pass-fail-matrix.json`
- `sidebar-files-locale-diff.json`
- `rendered-key-scan.json`
- `oracle-mechanical-comparison.json`
- `integration-wiring-scan.json`
- `unicode-order-highlight-probe.json`
- `ripgrep-symlink-probe.json`
- `source-identity.json`
- `main-fleet57-to-fleet58-diff-excerpt.txt`
- `binary-verification.txt`
- `source-excerpts.txt`
- `commands.log`
- `commands.jsonl`
- `logs/runtime-preflight.json`
- `logs/runtime-results.json`
- `logs/runtime-actions.jsonl`
- `runtime-lock-status.txt`
- `screenshots/STATUS.json`
