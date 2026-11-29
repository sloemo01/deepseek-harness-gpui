# fleet46 workspace-search-locale-residual evidence

- **Lane:** `workspace-search-locale-residual`
- **Exact candidate:** `31fa71b4669701467269b310d760e99e69779a77`
- **Candidate metadata:** parent `b850b4d60734e5d65819fcb24a81640d25712265`; commit time `2026-11-28 22:24:36 -0800`; subject `Deduplicate web core agent dependency`
- **Rust clone:** `/Users/devin/repos/deepseek-harness-gpui`, read only through exact-commit `git show`/`git grep`; no branch switch or product-source edit.
- **TypeScript oracle:** `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- **fleet45 baseline consulted, not copied:** `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/workspace-search-locale-residual/`.
- **Runtime manifest:** `/Users/devin/dsh-fleet46-runtime/build-manifest.json`; `candidate_commit` and `validation_head` exactly match, `built_at` `2026-11-29T06:28:47.371348+00:00`. Both binary SHA-256 values and sizes match the manifest (`binary-verification.txt`).
- **Runtime outcome:** not run because `/tmp/dsh46-runtime-lock` remained owned by other fleet46 lanes across five atomic `mkdir` attempts (`runtime-lock-contention.json`). No lock was stolen; no `dsh`/`dsh-gpui` process was launched; no screenshots exist (`screenshots/STATUS.json`). The defects below are exact-source/mechanical oracle evidence and do not depend on runtime observation.

## What changed since fleet45 central028

`relevant-file-drift.json` mechanically compares exact blobs:

- `rust/apps/dsh-gpui/src/workspace_files.rs`: byte-identical to fleet45 candidate.
- `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs`: byte-identical.
- `controller.rs`: byte-identical.
- `model.rs`: byte-identical.
- `locales.rs`: byte-identical.
- `rust/apps/dsh-gpui/src/main.rs`: changed.

The main-shell change did **not** wire the file-search state setters. `integration-wiring-scan.json` proves the integrated host still never calls `set_search_omissions`, `set_search_incomplete`, `set_search_failure`, `set_search_pending`, or `set_directory_state`, and never handles `RetrySearch`. It did remove the previously active hardcoded file mutation menu actions; that portion of fleet45 D5 evidence is stale, while the hardcoded dock title remains.

## Mechanical passes

1. **All `sidebarFiles` key/value pairs match the oracle.** `sidebar-files-locale-diff.json`: aggregate 424 oracle keys and 424 Rust keys; zero missing, zero extra, zero mismatches across zh/en/ja/es/fr/de/ru/pt.
2. **No currently renderable file-search locale key is missing.** `rendered-key-scan.json` covers direct `files_copy` uses plus dynamic settings/empty/search families; missing-key list is empty. Thus raw-key fallback is not reachable for currently renderable keys. This is narrow: keys such as `noWorkspace` and `type.label` remain dead or bypassed because of the defects below.
3. **The numeric portion of natural ordering is fixed.** `file2` precedes `file10`, but D11 remains because Unicode collation is not oracle `Intl.Collator` behavior.
4. **fleet45's hardcoded context-menu mutation labels are no longer active evidence.** Exact candidate `main.rs:16899-17020` now renders only localized open/reveal/copy-path style context actions. The old `New file`/`New folder`/`Rename`/`Delete` rows are absent and the leftover file-operation editor has no external caller. D5 is therefore narrowed, not fixed.

## Defects revalidated at exact candidate

### D1 — residual/high — non-ASCII and IME search input is rejected

Candidate `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:218-249` accepts typed input only when `key.len() == 1`. Rust `String::len` is bytes, so `é` (2 bytes) and `空` (3 bytes) are rejected; unlike the settings-rule editor, the search input does not use `key_char` and has no IME composition path. Oracle `FileNavigator.tsx:363-374` uses native `<input type="search">` and `onChange`, so Unicode and IME input work.

**Reproduction:** open Files search and type `空` or `é`; the Rust query remains unchanged. Clipboard paste may insert Unicode, but typing/IME does not.

### D2 — residual/changed/medium — empty-search filter explanations never reach the integrated UI

Oracle `FileNavigator.tsx:120-140` renders one of seven `search.emptyHint.*` explanations; `face.ts:532-538` computes hidden/excluded/ignored omission facts. Candidate view/controller support exists (`view.rs:771-806`, `controller.rs:26-65,240-242`), but `main.rs` never calls `set_search_omissions` (`integration-wiring-scan.json`). Default all-false omissions mean no hint even though hidden entries are filtered by default.

**Reproduction:** search for text present only in `.hiddenmatch.txt`, an excluded path, or an ignored path while the corresponding filter is active. Oracle explains why matches may be hidden; integrated Rust shows bare “No matches”.

### D3 — residual/medium — incomplete search is folded into truncation and never surfaced distinctly

Oracle keeps independent `truncated` and `incomplete` (`api/workspace-files/src/search.ts:116-120`, `face.ts:535-537`) and renders both notes (`FileNavigator.tsx:136-140`). Candidate `workspace_files.rs:374` executes `truncated |= result.truncated || result.incomplete`; `main.rs` passes only that aggregate and never calls `set_search_incomplete`. The view branch at `view.rs:1006-1008` is dead in the integrated shell.

### D4 — residual/changed/medium — no localized integrated failure surface or retry; raw backend error is rendered

Oracle `FileNavigator.tsx:151-160` renders localized `search.failed` plus localized retry. Candidate `main.rs:10021-10025` stores raw search errors in `workspace_error`, rendered directly at `main.rs:16311-16323`. The localized branch/retry button exists at `view.rs:736-769`, but the host never calls `set_search_failure`; the only subscription arm (`main.rs:5683-5692`) handles `ContextMenu` and ignores `RetrySearch`.

### D5 — residual/changed/narrowed/medium — hardcoded English workspace-files copy remains in active UI

Active exact-candidate evidence: `main.rs:14132-14135` opens the files dock page with hardcoded `"Files"` instead of oracle localized `type.label` (`definition.tsx:22-31`). In a non-English locale the dock tab title is wrong.

fleet45's active menu evidence is **stale** at this candidate: `main.rs:16899-17020` no longer includes hardcoded `New file`, `New folder`, `Rename`, or `Delete` context rows. `Enter a file name` remains only inside the now-unreachable file-operation workflow (`begin_file_operation` has no external caller), so it is not current user-visible proof. D5 remains through the active dock title.

### D6 — residual/changed/medium — per-directory loading/failure/truncation notes are absent in integration

Oracle `FileTree.tsx:276-299` renders localized failure, hidden-only, empty, and truncation notes per directory level from states documented in `workspace-tree.ts:89-120`. Candidate view support exists (`view.rs:937-999`), but `main.rs` never populates `DirectoryListingState` (`controller.rs:213-224`). `workspace_files.rs:235-267` returns one aggregate scan; a directory error aborts the whole scan at line 258 and truncation is only a single boolean.

### D7 — residual/low-medium — `noWorkspace` state is absent

Oracle `FilesBody.tsx:64-70` renders localized `noWorkspace` when there is no workspace directory. Candidate has no render path; `main.rs:11131-11168` explicitly maps an unresolved target to `workspace = None`, yet the files surface renders the normal empty shell rather than the localized state. `noWorkspace` is present only in dictionaries and is dead in `rendered-key-scan.json`.

### D8 — residual/low — result-count semantics diverge

Oracle `face.ts:532-538` counts every Host match (`answer.value.matches.length`), including matched directories, and uses that count for both `search.results` and `search.truncated`. Candidate `view.rs:686-690` counts only rows whose kind is `File`; `view.rs:990-1004` reuses the same file-only count for truncation. Because candidate search synthesis adds ancestor directories (`workspace_files.rs:377-421`), the status can materially undercount oracle matches.

### D9 — residual/latent/low — fallback chain and interpolation semantics diverge

Oracle locale runtime builds each language’s declared fallback chain and appends English (`packages/client/locale/src/client/index.ts:356-377`; additional languages declare English fallback); interpolation is one regex pass (`index.ts:470-477`). Candidate `locales.rs:947-958` tries `[locale, En, Zh]` for every locale, and `locales.rs:975-980` performs sequential per-argument replacement, so replacement text can re-trigger later placeholders. Current dictionaries are complete and mostly single-placeholder, so this remains low-severity latent parity divergence.

### D10 — residual/medium — nested row hover/selection fill geometry is wrong

Oracle nests expanded children in `<ul className={css.level}>` (`FileTree.tsx:219-238`); nested levels get `padding-left: calc(16px + 6px)` (`FileTree.module.css:8-11`), so the child row box/fill itself is indented. Candidate flattens rows and puts indentation inside the row’s left padding (`view.rs:842-851`: `pl(10 + depth * 22)`) while the rounded row background still spans from the unindented row origin. Hover/selection of nested rows therefore paints the wrong geometry.

### D11 — residual/changed/low-medium — sibling ordering is not oracle Unicode natural collation

Oracle uses `Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })` (`FileTree.tsx:140-141,188-192`). Candidate `model.rs:64-112` hand-compares ASCII digit runs and lowercase Unicode scalar values. The fleet44/fleet45 numeric `file2`/`file10` case remains fixed, but `unicode-order-highlight-probe.json` shows oracle ordering `[ä.txt, é.txt, e.txt, file2.txt, file10.txt, z.txt, 中.txt]` versus candidate transcription `[e.txt, file2.txt, file10.txt, z.txt, ä.txt, é.txt, 中.txt]`; accented Latin names diverge.

### D12 — residual/high — backend search semantics are not the oracle ripgrep contract

Oracle `api/workspace-files/src/search.ts:35-120` runs packaged `rg --files --sort=path`, uses native ignore behavior, excludes links, has cancellation/timeout/process semantics, independently reports truncation/incompleteness, and has configurable defaults of 512 results/100,000 considered files (`index.ts:218-229`). Candidate `workspace_files.rs`:

- hardcodes 500 results/20,000 files at lines 36-39;
- hand-walks directories at lines 270-325 rather than running ripgrep;
- treats symlinks as searchable file leaves at lines 189-191;
- implements only literal root `.gitignore` entries and admits nested/negation/glob gaps at lines 328-332;
- merges incomplete into truncation at line 374;
- has no oracle-equivalent timeout/process-failure behavior.

`ripgrep-symlink-probe.json` reran the oracle-style probe at this validation: `rg --files` emitted only `real.txt`, not `link.txt`, while the exact candidate still classifies symlinks as file leaves.

### D13 — residual/low-medium — search-pending status is never wired

Oracle shows a pending `StateDot` and `aria-busy` while a search is under way (`FileNavigator.tsx:392-404`; store pending state). Candidate view has a pending branch (`view.rs:691-714`), but `main.rs:9985-10055` never calls `set_search_pending` before or after the 150 ms debounce/scan. `integration-wiring-scan.json` confirms no host call exists.

### D14 — residual/high — Unicode case-expansion highlight ranges can mis-highlight or panic

Oracle highlighting uses a Unicode-aware case-insensitive regexp returning valid string ranges (`search-tree.ts:61-74`). Candidate `model.rs:114-132` lowercases the whole string, records UTF-8 byte offsets/lengths from the lowered string, and `view.rs:899-929` slices the original string with those byte offsets. Case expansion changes byte layout: `unicode-order-highlight-probe.json` shows filename `İx.txt`, query `i`, lowered byte range `[0,1]`, which is inside the original two-byte `İ` and would panic if sliced. Even when no panic occurs, offsets after expansion can highlight the wrong bytes.

### D15 — residual/medium — polling refresh replaces settled rows with the root loading note every 2 seconds

Oracle marks an already-ready directory as `refreshing` while keeping its entries (`store.ts:326-335`); directory loading is only until its first listing settles (`workspace-tree.ts:75-92`). Candidate `start_workspace_polling` calls `refresh_workspace` every 2 seconds (`main.rs:9963-9982`); `refresh_workspace` sets `root_loading` true (`main.rs:9855-9874`), and `view.rs:741-742` chooses the loading branch instead of existing rows. This causes visible tree/result instability even without a filesystem change.

## fleet45 classification summary

- **Fixed completely:** none.
- **Residual unchanged:** D1, D3, D7, D8, D9, D10, D13, D14, D15.
- **Residual but changed/partially implemented or narrowed:** D2, D4, D5, D6, D11, D12.
- **Stale fleet45 evidence:** hardcoded file-mutation context-menu labels are no longer active evidence; the old `workspace_panel` evidence remains stale as well. D5 survives only in narrowed form through the hardcoded dock title.
- **New at fleet46:** none found in this lane’s scope.

## Artifact index

- `defects.json` — machine-readable defect records and reproduction steps.
- `pass-fail-matrix.json` — pass/fail/stale matrix.
- `sidebar-files-locale-diff.json` — mechanical oracle dictionary parity proof.
- `rendered-key-scan.json` — direct/dynamic locale-key coverage scan.
- `integration-wiring-scan.json` — exact negative wiring proof.
- `relevant-file-drift.json` — fleet45-to-fleet46 exact blob comparison.
- `unicode-order-highlight-probe.json` — oracle/candidate collation and Unicode highlight probe.
- `ripgrep-symlink-probe.json` — oracle-style symlink discovery probe.
- `binary-verification.txt` — manifest, hashes, sizes, mtimes.
- `runtime-lock-contention.json`, `logs/runtime-capture.log`, `screenshots/STATUS.json` — serialized runtime non-launch evidence.
- `source-excerpts.txt` — exact candidate/oracle line-numbered excerpts.
- `commands.log` — exact command families used.
