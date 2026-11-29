# workspace-search-locale-residual validation evidence

- Lane: `workspace-search-locale-residual`
- Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- Immediate prior complete baseline: fleet58 central `725e33f29b3c3e336fa9aade145c7de68d95701b`
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`/Users/devin/repos/deepseek-harness`, clean)
- Generated: `2026-11-29T15:51:13.424288Z`

## Freshness and candidate-delta review

- Exact candidate source was extracted with `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:path` into `/tmp/dsh60-wsl-src/candidate`; the mutable parent checkout was not inspected for source behavior and remains clean.
- `6` of `7` lane source blobs are byte-identical to fleet58; only `rust/apps/dsh-gpui/src/main.rs` changed.
- `main-fleet58-to-fleet60-diff-excerpt.txt` shows the fleet58..candidate main.rs delta is Browser workspace/storage/session isolation plus tests; a mechanical grep of added/removed diff lines for workspace-search/file-sidebar integration terms finds `(none)`. Thus fleet58 conclusions were not blindly copied: all scans, dictionary comparisons, probes, hashes, line references, and oracle comparisons were regenerated at exact candidate d6e23593.
- Runtime binary freshness is recorded in `binary-verification.txt` and `logs/runtime-preflight.json`: both runtime copies match the manifest for candidate d6e23593; manifest `built_at` is `2026-11-29T15:20:18.665153+00:00`.

## Mechanical oracle comparison

- `oracle-mechanical-comparison.json` compares 11 behavior areas mechanically. None matches the oracle completely.
- `sidebar-files-locale-diff.json`: dictionaries are exactly at parity across zh/en/ja/es/fr/de/ru/pt: 424 oracle entries, 424 Rust entries, 0 missing, 0 extra, 0 mismatched.
- `rendered-key-scan.json`: no currently renderable file-search key is missing from dictionaries, so raw locale keys are not the primary user-visible failure. The failures are unwired states, hardcoded English shell copy, raw backend errors, and dead localized surfaces.
- `unicode-order-highlight-probe.json`: oracle order is `['ä.txt', 'é.txt', 'e.txt', 'file2.txt', 'file10.txt', 'z.txt', '中.txt']`; candidate transcription order is `['e.txt', 'file2.txt', 'file10.txt', 'z.txt', 'ä.txt', 'é.txt', '中.txt']`. The highlight probe for `İx.txt` + `i` yields byte range `[0,1]`, not a UTF-8 boundary in the original.
- `integration-wiring-scan.json`: zero host calls for `set_search_omissions`, `set_search_incomplete`, `set_search_failure`, `set_search_pending`, and `set_directory_state`; zero `RetrySearch` handling; zero `noWorkspace` rendering; no ripgrep spawn; manual walker present; hardcoded `Files` and English watch-cap strings present.

## Runtime evidence status

- Runtime probe launched exact-hash `dsh-gpui` at `2026-11-29T15:49:10.112853Z`; binary build `2026-11-29T15:20:18.665153+00:00`. Seed RPC/status and actions are in `logs/runtime-results.json` and `logs/runtime-actions.jsonl`.
- Successful-attempt runtime screenshots captured: 16 (20 PNGs including preserved attempt artifacts). Screenshot timestamps are embedded per file in `logs/runtime-results.json`; crops are evidence aids only.
- Runtime visual corroboration is indexed in `runtime-visual-analysis.json`: Chinese UI with English `Files` tab, non-oracle accent ordering, `parentdir` directory row beside `0 个结果`, and no empty-filter hint. Unicode/case-expansion/nested-row later probes are marked inconclusive there because Escape did not reset the coordinate-driven query; static exact-source evidence remains decisive for those rows.

## Pass/fail matrix summary

| item | classification | severity | summary |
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

**Evidence.** integration-wiring-scan.json has zero set_search_omissions calls in main.rs; the view/controller support is dead in the shell. The regenerated fleet60 exact-candidate scan finds zero host calls for the required state setters.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:120-140`; `packages/client/ui-sidebar-files/src/client/face.ts:520-538`.

**Candidate refs.** `rust/apps/dsh-gpui/src/main.rs:9793-9826`; `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:771-806`; `rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs:240-242`.

**Reproduction.** Search for text present only in a hidden/excluded/ignored path while its filter is active. Oracle explains the omission; candidate shows only No matches.

### D3 — residual-unchanged — Incomplete search is folded into truncation and never surfaced distinctly

**Evidence.** candidate executes truncated |= result.truncated || result.incomplete and never calls set_search_incomplete; view.rs:1006-1008 is unreachable in integration. The regenerated fleet60 exact-candidate scan finds zero host calls for the required state setters.

**Oracle refs.** `packages/api/workspace-files/src/search.ts:116-120`; `packages/client/ui-sidebar-files/src/client/face.ts:535-537`; `packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:136-140`.

**Candidate refs.** `rust/apps/dsh-gpui/src/workspace_files.rs:615-622`; `rust/apps/dsh-gpui/src/main.rs:9793-9826`; `rust/apps/dsh-gpui/src/main.rs:10062-10112`.

**Reproduction.** Create enough files to exceed the listing/file cap, run a search, and compare separate truncation/incomplete notes in oracle with only truncation in candidate.

### D4 — residual-unchanged — No localized integrated search failure surface or retry; raw backend error is rendered

**Evidence.** scan errors are assigned to workspace_error and rendered raw; zero set_search_failure calls and no RetrySearch handling in the only files subscription. The regenerated fleet60 exact-candidate scan finds zero host calls for the required state setters.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:151-160`.

**Candidate refs.** `rust/apps/dsh-gpui/src/main.rs:10093-10102`; `rust/apps/dsh-gpui/src/main.rs:16289-16297`; `rust/apps/dsh-gpui/src/main.rs:5770-5780`; `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:743-769`.

**Reproduction.** Force a workspace search backend failure. Oracle shows localized search.failed plus retry; candidate renders the raw error and supplies no retry control.

### D5 — residual-changed — Hardcoded English workspace-files copy remains in active UI

**Evidence.** Files dock title is literal "Files" instead of localized type.label; watch-cap status is literal English. Fleet45 mutation-menu literals remain absent because the context menu now uses localized open-in-app actions, and dead file-operation strings are not active evidence. Exact hits at main.rs:14008 and main.rs:9923; legacy mutation-menu literals absent.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/definition.tsx:24-32`.

**Candidate refs.** `rust/apps/dsh-gpui/src/main.rs:14006-14008`; `rust/apps/dsh-gpui/src/main.rs:9922-9925`.

**Reproduction.** Switch UI locale away from English and open the Files dock; the tab title remains English. Exceed 256 watch targets to expose the English status.

### D6 — residual-unchanged — Per-directory loading/failure/truncation notes are absent in integration

**Evidence.** integration-wiring-scan.json has zero set_directory_state calls; candidate scan returns one aggregate and aborts on first directory error. The regenerated fleet60 exact-candidate scan finds zero host calls for the required state setters.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FileTree.tsx:276-299`; `packages/client/ui-sidebar-files/src/client/workspace-tree.ts:89-120`.

**Candidate refs.** `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:932-999`; `rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs:213-224`; `rust/apps/dsh-gpui/src/workspace_files.rs:486-516`.

**Reproduction.** Expand multiple directories where one is empty/hidden-only/truncated/failing. Oracle annotates each directory level; candidate cannot because states are never populated.

### D7 — residual-unchanged — noWorkspace state is absent

**Evidence.** unresolved target maps to workspace=None, but no render path uses the noWorkspace key; rendered-key-scan.json marks it not detected as renderable.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FilesBody.tsx:60-72`.

**Candidate refs.** `rust/apps/dsh-gpui/src/main.rs:11179-11236`; `rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs`.

**Reproduction.** Open Files for a session/target with no workspace directory. Oracle renders localized noWorkspace guidance; candidate renders an empty/default files surface.

### D8 — residual-unchanged — Search result-count semantics diverge by excluding matched directories

**Evidence.** oracle counts all Host matches including directories; candidate counts only rows whose kind is File and reuses that for truncation.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/face.ts:532-538`.

**Candidate refs.** `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:686-690`; `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:990-1008`; `rust/apps/dsh-gpui/src/workspace_files.rs:623-663`.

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

**Evidence.** candidate hardcodes 500/20000, hand-walks directories, treats symlinks as file leaves, applies only literal root .gitignore entries with admitted nested/negation/glob gaps, merges incomplete into truncated, and lacks oracle process/timeout semantics. ripgrep-symlink-probe.json confirms rg omits a symlink leaf. The regenerated fleet60 exact-candidate scan finds no ripgrep spawn and the same manual walker.

**Oracle refs.** `packages/api/workspace-files/src/search.ts:72-120`; `packages/api/workspace-files/src/index.ts:218-229`.

**Candidate refs.** `rust/apps/dsh-gpui/src/workspace_files.rs:38-40`; `rust/apps/dsh-gpui/src/workspace_files.rs:426-441`; `rust/apps/dsh-gpui/src/workspace_files.rs:518-564`; `rust/apps/dsh-gpui/src/workspace_files.rs:576-622`.

**Reproduction.** Use symlinks, nested or negated .gitignore rules, or a tree beyond caps; compare oracle rg-backed results/cancellation/truncation with candidate output.

### D13 — residual-unchanged — Search-pending status is never wired

**Evidence.** view has a pending branch, but integration-wiring-scan.json has zero set_search_pending calls around the 150ms debounce/search. The regenerated fleet60 exact-candidate scan finds zero host calls for the required state setters.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:394-403`; `packages/client/ui-sidebar-files/src/client/store.ts:446-457`.

**Candidate refs.** `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:691-714`; `rust/apps/dsh-gpui/src/main.rs:10062-10112`.

**Reproduction.** Type a query on a large tree and observe during the 150ms debounce/scan. Oracle exposes pending/aria-busy; candidate never sets the pending state.

### D14 — residual-unchanged — Unicode case-expansion highlight ranges can mis-highlight or panic

**Evidence.** candidate records byte offsets in a lowercased string then slices the original. unicode-order-highlight-probe.json: İx.txt + query i yields range [0,1], inside the original two-byte İ and panic_if_sliced=true.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/search-tree.ts:64-74`.

**Candidate refs.** `rust/crates/client/ui-sidebar-files/src/units/u162a/model.rs:114-132`; `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:899-929`.

**Reproduction.** Create İx.txt, search i, and expand/render the match. Candidate byte slicing is invalid at a UTF-8 boundary; oracle regexp ranges are valid string ranges.

### D15 — residual-changed — Refresh loading replaces settled rows; polling trigger remains fixed

**Evidence.** refresh sets root_loading true and the view chooses loading instead of existing rows. The old every-two-second polling trigger remains absent; watch/manual refresh still replaces settled rows. Exact hits at main.rs:9970/9982 and view.rs:741; no two-second timer hit.

**Oracle refs.** `packages/client/ui-sidebar-files/src/client/store.ts:75-85`; `packages/client/ui-sidebar-files/src/client/store.ts:326-336`; `packages/client/ui-sidebar-files/src/client/workspace-tree.ts:89-92`.

**Candidate refs.** `rust/apps/dsh-gpui/src/main.rs:9957-9988`; `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:741-742`; `rust/apps/dsh-gpui/src/main.rs:9861-9864`.

**Reproduction.** Populate the tree, then click Reload or modify a watched file. During refresh candidate replaces rows with loading rather than retaining them as oracle refreshing state does.

## Classification summary

- **Residual unchanged:** D1, D2, D3, D4, D6, D7, D8, D9, D10, D11, D12, D13, D14.
- **Residual but changed/partially fixed relative to fleet45:** D5, D15.
- **Fixed complete fleet45 defects:** none.
- **Fixed narrow portions/stale evidence:** ASCII numeric `file2`/`file10` portion of D11; mutation-menu literal portion of D5; every-two-second polling trigger portion of D15.
- **New defects in lane scope:** none detected.

## Artifact index

- `defects.json` / `pass-fail-matrix.json` — machine-readable conclusions and reproduction steps
- `integration-wiring-scan.json` — exact-candidate negative/positive host integration scan
- `oracle-mechanical-comparison.json` — mechanical oracle/candidate behavior comparison
- `sidebar-files-locale-diff.json` — full eight-locale dictionary parity result
- `rendered-key-scan.json` — renderable key coverage/raw-key analysis
- `unicode-order-highlight-probe.json` and `ripgrep-symlink-probe.json` — oracle semantic probes
- `source-identity.json`, `main-fleet58-to-fleet60-diff-excerpt.txt`, `source-excerpts.txt` — provenance, delta, exact line evidence
- `binary-verification.txt`, `commands.log`, `commands.jsonl` — freshness and exact command evidence
- `logs/runtime-*`, `logs-runtime-runner.stdout.log`, `runtime-lock-status.txt`, `screenshots/STATUS.json` — runtime lock/launch/actions/screenshots when acquired
