# Lane `workspace-search-locale-residual` — fleet55 evidence

- **Candidate under validation:** `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (`Render answered Ask questions in a separate native reply bubble`, commit time `2026-11-29T04:09:52-08:00`).
- **Rust source method:** exact `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>` into `/tmp/dsh55-wsl-src/candidate`; mutable checkout HEAD `57a22bc1c9747bb065bf72aa8a7435697f503641` was not used or switched.
- **TypeScript oracle:** `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (2026-11-22 16:50:28 +0800).
- **fleet54 baseline use:** prior artifacts were treated as exact evidence for the previous candidate only. Fresh fleet55 scans were regenerated. `source-identity-vs-fleet54.json` proves `workspace_files.rs`, the API wire unit, and all relevant `ui-sidebar-files` crate files are byte-identical to fleet54; although `main.rs` changed for post-fleet54 features, the six workspace file-search host integration function bodies (`apply_file_entries`, `handle_workspace_watch_event`, `navigator_changed`, `refresh_workspace`, `spawn_workspace_search`, `sync_workspace_watch`) are byte-identical. Host wiring was nevertheless rescanned at 973e2052.
- **Runtime binary freshness:** `/Users/devin/dsh-fleet55-runtime/build-manifest.json` has exact `candidate_commit`; both binary SHA-256 values and sizes match the manifest (`binary-verification.txt`, `logs/runtime-preflight.json`). Binary build time: `2026-11-29T12:16:25.255056+00:00`; verification time: `2026-11-29T12:20:56Z`.
- **Runtime status:** blocked before launch. `/tmp/dsh55-runtime-lock` was owned by a succession of other live fleet55 lanes throughout the prelaunch window (`runtime-lock-status.txt`). The lane never acquired the lock, launched no `dsh`/`dsh-gpui` process, drove no GUI, and captured no screenshots (`screenshots/STATUS.json`). Static exact-source evidence is therefore the defect proof; runtime visual confirmation is blocked, not failed.

## Mechanical passes

1. **All 8 `sidebarFiles` dictionaries are verbatim oracle-identical.** `sidebar-files-locale-diff.json`: 53 keys per locale, 424 entries per side, zero missing, zero extra, zero mismatches across zh/en/ja/es/fr/de/ru/pt.
2. **No currently renderable file-search locale key is missing.** `rendered-key-scan.json` reports zero missing keys. Raw-key fallback is therefore unreachable for currently renderable copy, although several states remain dead because integration defects below prevent them.
3. **The ASCII numeric `file2` before `file10` narrow portion remains fixed**, but D11 remains residual because Unicode collation still diverges (`unicode-order-highlight-probe.json`).
4. **The fleet45 hardcoded mutation-menu literals remain absent/stale evidence**; `integration-wiring-scan.json` finds no active `New file`/`New folder`/`Rename`/`Delete` literals.
5. **The fleet45 every-two-second polling trigger remains absent**; `integration-wiring-scan.json` finds no periodic two-second timer. Watch/manual refresh still causes D15.

## Defect matrix at exact candidate

| id | classification | severity | summary | key candidate evidence |
|---|---|---|---|---|
| D1 | residual-unchanged | high | Non-ASCII and IME search input is rejected by a byte-length key gate | rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:218-250 |
| D2 | residual-unchanged | medium | Empty-search filter explanations never reach the integrated UI | rust/apps/dsh-gpui/src/main.rs:9716-9781<br>rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:771-806<br>rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs:240-242 |
| D3 | residual-unchanged | medium | Incomplete search is folded into truncation and never surfaced distinctly | rust/apps/dsh-gpui/src/workspace_files.rs:615-622<br>rust/apps/dsh-gpui/src/main.rs:9757-9781<br>rust/apps/dsh-gpui/src/main.rs:9985-10035 |
| D4 | residual-unchanged | medium | No localized integrated search failure surface or retry; raw backend error is rendered | rust/apps/dsh-gpui/src/main.rs:10019-10025<br>rust/apps/dsh-gpui/src/main.rs:16102-16110<br>rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:743-769 |
| D5 | residual-changed | medium | Hardcoded English workspace-files copy remains in active UI | rust/apps/dsh-gpui/src/main.rs:13927<br>rust/apps/dsh-gpui/src/main.rs:9844-9848 |
| D6 | residual-unchanged | medium | Per-directory loading/failure/truncation notes are absent in integration | rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:932-999<br>rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs:213-224<br>rust/apps/dsh-gpui/src/workspace_files.rs:486-516 |
| D7 | residual-unchanged | low-medium | noWorkspace state is absent | rust/apps/dsh-gpui/src/main.rs:11101-11158<br>rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs |
| D8 | residual-unchanged | low | Search result-count semantics diverge by excluding matched directories | rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:686-690<br>rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:990-1000<br>rust/apps/dsh-gpui/src/workspace_files.rs:623-663 |
| D9 | residual-unchanged | low-latent | Locale fallback chain and interpolation semantics diverge | rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs:947-980 |
| D10 | residual-unchanged | medium | Nested row hover/selection fill geometry is wrong | rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:842-860 |
| D11 | residual-unchanged | low-medium | Sibling ordering is not oracle Unicode natural collation | rust/crates/client/ui-sidebar-files/src/units/u162a/model.rs:64-112 |
| D12 | residual-unchanged | high | Backend search semantics are not the oracle ripgrep contract | rust/apps/dsh-gpui/src/workspace_files.rs:38-40<br>rust/apps/dsh-gpui/src/workspace_files.rs:426-441<br>rust/apps/dsh-gpui/src/workspace_files.rs:518-564<br>rust/apps/dsh-gpui/src/workspace_files.rs:576-622 |
| D13 | residual-unchanged | low-medium | Search-pending status is never wired | rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:691-714<br>rust/apps/dsh-gpui/src/main.rs:9985-10035 |
| D14 | residual-unchanged | high | Unicode case-expansion highlight ranges can mis-highlight or panic | rust/crates/client/ui-sidebar-files/src/units/u162a/model.rs:114-132<br>rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:899-929 |
| D15 | residual-changed | low-medium | Refresh loading replaces settled rows; polling trigger remains fixed | rust/apps/dsh-gpui/src/main.rs:9880-9932<br>rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:741-742<br>rust/apps/dsh-gpui/src/main.rs:9784-9786 |

## Defect details and reproduction

### D1 — residual-unchanged — Non-ASCII and IME search input is rejected by a byte-length key gate

**Evidence.** candidate uses key.len() == 1; Rust String::len is bytes, so é is 2 bytes and 空 is 3. No key_char/IME path reaches the search editor.

**Oracle refs.** packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:363-374.

**Candidate refs.** rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:218-250.

**Reproduction.** Open Files search and type 空 or é. The query remains unchanged; clipboard paste may work but direct typing/IME does not.

### D2 — residual-unchanged — Empty-search filter explanations never reach the integrated UI

**Evidence.** integration-wiring-scan.json has zero set_search_omissions calls in main.rs; the view/controller support is dead in the shell. Fleet55 scan again finds zero host calls for the required state setters.

**Oracle refs.** packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:120-140; packages/client/ui-sidebar-files/src/client/face.ts:520-538.

**Candidate refs.** rust/apps/dsh-gpui/src/main.rs:9716-9781; rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:771-806; rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs:240-242.

**Reproduction.** Search for text present only in a hidden/excluded/ignored path while its filter is active. Oracle explains the omission; candidate shows only No matches.

### D3 — residual-unchanged — Incomplete search is folded into truncation and never surfaced distinctly

**Evidence.** candidate executes truncated |= result.truncated || result.incomplete and never calls set_search_incomplete; view.rs:1006-1008 is unreachable in integration. Fleet55 scan again finds zero host calls for the required state setters.

**Oracle refs.** packages/api/workspace-files/src/search.ts:116-120; packages/client/ui-sidebar-files/src/client/face.ts:535-537; packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:136-140.

**Candidate refs.** rust/apps/dsh-gpui/src/workspace_files.rs:615-622; rust/apps/dsh-gpui/src/main.rs:9757-9781; rust/apps/dsh-gpui/src/main.rs:9985-10035.

**Reproduction.** Create enough files to exceed the listing/file cap, run a search, and compare separate truncation/incomplete notes in oracle with only truncation in candidate.

### D4 — residual-unchanged — No localized integrated search failure surface or retry; raw backend error is rendered

**Evidence.** scan errors are assigned to workspace_error and rendered raw; zero set_search_failure calls and no RetrySearch handling in the only files subscription. Fleet55 scan again finds zero host calls for the required state setters.

**Oracle refs.** packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:151-160.

**Candidate refs.** rust/apps/dsh-gpui/src/main.rs:10019-10025; rust/apps/dsh-gpui/src/main.rs:16102-16110; rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:743-769.

**Reproduction.** Force a workspace search backend failure. Oracle shows localized search.failed plus retry; candidate renders the raw error and supplies no retry control.

### D5 — residual-changed — Hardcoded English workspace-files copy remains in active UI

**Evidence.** Files dock title is literal "Files" instead of localized type.label; watch-cap status is literal English. Fleet45 mutation-menu literals remain absent because the context menu now uses localized open-in-app actions, and dead file-operation strings are not active evidence.

**Oracle refs.** packages/client/ui-sidebar-files/src/client/definition.tsx:24-32.

**Candidate refs.** rust/apps/dsh-gpui/src/main.rs:13927; rust/apps/dsh-gpui/src/main.rs:9844-9848.

**Reproduction.** Switch UI locale away from English and open the Files dock; the tab title remains English. Exceed 256 watch targets to expose the English status.

### D6 — residual-unchanged — Per-directory loading/failure/truncation notes are absent in integration

**Evidence.** integration-wiring-scan.json has zero set_directory_state calls; candidate scan returns one aggregate and aborts on first directory error. Fleet55 scan again finds zero host calls for the required state setters.

**Oracle refs.** packages/client/ui-sidebar-files/src/client/FileTree.tsx:276-299; packages/client/ui-sidebar-files/src/client/workspace-tree.ts:89-120.

**Candidate refs.** rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:932-999; rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs:213-224; rust/apps/dsh-gpui/src/workspace_files.rs:486-516.

**Reproduction.** Expand multiple directories where one is empty/hidden-only/truncated/failing. Oracle annotates each directory level; candidate cannot because states are never populated.

### D7 — residual-unchanged — noWorkspace state is absent

**Evidence.** unresolved target maps to workspace=None, but no render path uses the noWorkspace key; rendered-key-scan.json marks it not detected as renderable.

**Oracle refs.** packages/client/ui-sidebar-files/src/client/FilesBody.tsx:60-72.

**Candidate refs.** rust/apps/dsh-gpui/src/main.rs:11101-11158; rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs.

**Reproduction.** Open Files for a session/target with no workspace directory. Oracle renders localized noWorkspace guidance; candidate renders an empty/default files surface.

### D8 — residual-unchanged — Search result-count semantics diverge by excluding matched directories

**Evidence.** oracle counts all Host matches including directories; candidate counts only rows whose kind is File and reuses that for truncation.

**Oracle refs.** packages/client/ui-sidebar-files/src/client/face.ts:532-538.

**Candidate refs.** rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:686-690; rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:990-1000; rust/apps/dsh-gpui/src/workspace_files.rs:623-663.

**Reproduction.** Search a term matching both directories and files. Oracle count includes matched directories; candidate status undercounts.

### D9 — residual-unchanged — Locale fallback chain and interpolation semantics diverge

**Evidence.** candidate tries [locale,en,zh] for every locale and sequentially replaces arguments; oracle follows declared fallback chains and one regex interpolation pass. Current complete dictionaries keep this latent.

**Oracle refs.** packages/client/locale/src/client/index.ts:156-164; packages/client/locale/src/client/index.ts:470-478; packages/client/locale/src/client/index.ts:583-585.

**Candidate refs.** rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs:947-980.

**Reproduction.** Introduce or simulate a missing non-zh/non-en key or replacement text containing another placeholder; fallback/interpolation differs from oracle.

### D10 — residual-unchanged — Nested row hover/selection fill geometry is wrong

**Evidence.** oracle indents the nested row box itself through a nested ul; candidate flattens rows, indents only inner left padding, and lets the rounded fill start at the unindented row origin.

**Oracle refs.** packages/client/ui-sidebar-files/src/client/FileTree.tsx:219-238; packages/client/ui-sidebar-files/src/client/FileTree.module.css:1-12.

**Candidate refs.** rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:842-860.

**Reproduction.** Expand nested directories and hover/select a child row. The candidate fill spans into the ancestor gutter instead of starting at the nested row indentation.

### D11 — residual-unchanged — Sibling ordering is not oracle Unicode natural collation

**Evidence.** unicode-order-highlight-probe.json: oracle order [ä,é,e,file2,file10,z,中] vs candidate transcription [e,file2,file10,z,ä,é,中]. ASCII numeric file2/file10 ordering remains fixed.

**Oracle refs.** packages/client/ui-sidebar-files/src/client/FileTree.tsx:141.

**Candidate refs.** rust/crates/client/ui-sidebar-files/src/units/u162a/model.rs:64-112.

**Reproduction.** Place ä.txt, é.txt, e.txt, file2.txt, file10.txt, z.txt, 中.txt in one directory and compare sibling order with the oracle.

### D12 — residual-unchanged — Backend search semantics are not the oracle ripgrep contract

**Evidence.** candidate hardcodes 500/20000, hand-walks directories, treats symlinks as file leaves, applies only literal root .gitignore entries with admitted nested/negation/glob gaps, merges incomplete into truncated, and lacks oracle process/timeout semantics. ripgrep-symlink-probe.json confirms rg omits a symlink leaf. Fleet55 scan again finds no ripgrep spawn and the same manual walker.

**Oracle refs.** packages/api/workspace-files/src/search.ts:72-120; packages/api/workspace-files/src/index.ts:218-229.

**Candidate refs.** rust/apps/dsh-gpui/src/workspace_files.rs:38-40; rust/apps/dsh-gpui/src/workspace_files.rs:426-441; rust/apps/dsh-gpui/src/workspace_files.rs:518-564; rust/apps/dsh-gpui/src/workspace_files.rs:576-622.

**Reproduction.** Use symlinks, nested or negated .gitignore rules, or a tree beyond caps; compare oracle rg-backed results/cancellation/truncation with candidate output.

### D13 — residual-unchanged — Search-pending status is never wired

**Evidence.** view has a pending branch, but integration-wiring-scan.json has zero set_search_pending calls around the 150ms debounce/search. Fleet55 scan again finds zero host calls for the required state setters.

**Oracle refs.** packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:394-403; packages/client/ui-sidebar-files/src/client/store.ts:446-457.

**Candidate refs.** rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:691-714; rust/apps/dsh-gpui/src/main.rs:9985-10035.

**Reproduction.** Type a query on a large tree and observe during the 150ms debounce/scan. Oracle exposes pending/aria-busy; candidate never sets the pending state.

### D14 — residual-unchanged — Unicode case-expansion highlight ranges can mis-highlight or panic

**Evidence.** candidate records byte offsets in a lowercased string then slices the original. unicode-order-highlight-probe.json: İx.txt + query i yields range [0,1], inside the original two-byte İ and panic_if_sliced=true.

**Oracle refs.** packages/client/ui-sidebar-files/src/client/search-tree.ts:64-74.

**Candidate refs.** rust/crates/client/ui-sidebar-files/src/units/u162a/model.rs:114-132; rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:899-929.

**Reproduction.** Create İx.txt, search i, and expand/render the match. Candidate byte slicing is invalid at a UTF-8 boundary; oracle regexp ranges are valid string ranges.

### D15 — residual-changed — Refresh loading replaces settled rows; polling trigger remains fixed

**Evidence.** refresh sets root_loading true and the view chooses loading instead of existing rows. The old every-two-second polling trigger remains absent; watch/manual refresh still replaces settled rows.

**Oracle refs.** packages/client/ui-sidebar-files/src/client/store.ts:75-85; packages/client/ui-sidebar-files/src/client/store.ts:326-336; packages/client/ui-sidebar-files/src/client/workspace-tree.ts:89-92.

**Candidate refs.** rust/apps/dsh-gpui/src/main.rs:9880-9932; rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:741-742; rust/apps/dsh-gpui/src/main.rs:9784-9786.

**Reproduction.** Populate the tree, then click Reload or modify a watched file. During refresh candidate replaces rows with loading rather than retaining them as oracle refreshing state does.

## Classification summary

- **Residual unchanged:** D1, D2, D3, D4, D6, D7, D8, D9, D10, D11, D12, D13, D14.
- **Residual but changed/partially fixed relative to fleet45:** D5, D15.
- **Fixed complete fleet45 defects:** none.
- **Fixed narrow portions/stale evidence:** ASCII numeric `file2`/`file10` portion of D11; mutation-menu literal portion of D5; every-two-second trigger portion of D15.
- **New defects in this lane scope:** none detected.

## Artifact index

- `defects.json` — machine-readable defects, reproduction steps, refs, classification.
- `pass-fail-matrix.json` — pass/fail/stale/runtime matrix.
- `sidebar-files-locale-diff.json` — fresh mechanical dictionary parity proof.
- `rendered-key-scan.json` — direct/dynamic locale-key scan.
- `integration-wiring-scan.json` — host integration call scan proving unwired state.
- `unicode-order-highlight-probe.json` — oracle/candidate collation and Unicode UTF-8 boundary probe.
- `ripgrep-symlink-probe.json` — rg symlink behavior probe.
- `source-identity.json` — exact candidate/oracle provenance.
- `source-identity-vs-fleet54.json` — byte identity versus fleet54 and relevant main-function identity.
- `binary-verification.txt` — manifest, hashes, sizes, mtimes.
- `logs/runtime-preflight.json` — binary verification before any runtime launch attempt.
- `logs/runtime-results.json` — runtime blocked result.
- `logs/runtime-actions.jsonl` — serialized runtime lock observations/actions.
- `runtime-lock-status.txt` — final lock owner/process state.
- `source-excerpts.txt` — line-numbered exact candidate and oracle excerpts.
- `commands.log` — exact command families.
- `screenshots/STATUS.json` — why no screenshots exist.
