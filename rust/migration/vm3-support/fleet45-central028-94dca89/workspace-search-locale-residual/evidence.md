# Lane `workspace-search-locale-residual` — fleet45 evidence

- **Candidate under validation:** `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation` / central028 integration; commit time 2026-11-28 21:51:08 -0800).
- **Rust clone:** `/Users/devin/repos/deepseek-harness-gpui`, read only through `git show 94dca89161d346718661593dcac0d0b06be36273:<path>` into `/tmp/dsh45-wsl-src`; no branch switch, product-source edit, commit, push, or PR.
- **TypeScript oracle:** `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- **fleet44 baseline consulted, not copied:** `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/workspace-search-locale-residual/`.
- **Runtime binary manifest:** `/Users/devin/dsh-fleet45-runtime/build-manifest.json`; `candidate_commit` exactly matches; `built_at` is `2026-11-29T06:01:22.763363+00:00`. SHA-256 and sizes match for both binaries (`binary-verification.txt`). No stale binary was used.
- **Runtime outcome:** blocked before launch. Exactly timestamped atomic `mkdir /tmp/dsh45-runtime-lock` attempts at 06:10:59, 06:12:40, and 06:14:53 UTC found the lock owned in turn by `sync-session-multiclient-residual`, `file-rwe-tools-residual`, and `tool-rows-residual` (`runtime-lock-contention.json`; one earlier attempt also found `memory-base-light`). This lane never stole the lock and never launched `dsh`/`dsh-gpui`; therefore there are no screenshots (`screenshots/STATUS.json`). All defect conclusions are exact-source and mechanical oracle evidence.

## Mechanical passes

1. **All 8 `sidebarFiles` dictionaries are verbatim oracle-identical.** `sidebar-files-locale-diff.json`: 424 oracle keys and 424 Rust keys; 0 missing, 0 extra, 0 mismatches across zh/en/ja/es/fr/de/ru/pt.
2. **No raw locale key is reachable through currently renderable file-search copy.** `rendered-key-scan.json` covers direct `files_copy` uses plus dynamic `settings.invalid.*`, `search.emptyHint.*`, empty/truncation/failure keys. Every renderable key exists. This is narrow: several dictionary keys remain dead because integration defects below keep their states unreachable.
3. **The fleet44 numeric ordering example is fixed.** `file2` now precedes `file10` through `natural_name_cmp`; however D11 remains because Unicode collation is still not oracle `Intl.Collator` behavior.
4. **central028 added component-level branches** for empty hints, failure/retry, per-directory notes, incomplete status, and search pending. Those branches are not integration fixes: `integration-wiring-scan.json` proves the host never calls their state mutators and never handles `RetrySearch`.

## Defects revalidated at exact candidate

### D1 — residual/high — non-ASCII and IME search input is rejected

Candidate `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:218-249` accepts typed input only when `key.len() == 1`. Rust `String::len` is bytes, so `é` (2 bytes) and `空` (3 bytes) are rejected; there is no IME composition path. The settings rule editor uses `key_char`, but the search input does not. Oracle `FileNavigator.tsx:363-374` uses a native `<input type="search">` whose `onChange` accepts Unicode/IME text.

**Reproduction:** open Files search and type `空` or `é`; the Rust query remains unchanged. Clipboard paste may work, but typing/IME does not.

### D2 — residual/changed/medium — empty-search filter explanations never reach the integrated UI

Oracle `FileNavigator.tsx:120-140` renders one of seven `search.emptyHint.*` explanations; `face.ts:532-538` computes hidden/excluded/ignored omission facts. central028 adds candidate view/controller support (`view.rs:771-806`, `controller.rs:29-60,240-242`), but `main.rs` never calls `set_search_omissions`; see `integration-wiring-scan.json`. The default all-false omissions mean no hint even though hidden entries are filtered by default.

**Reproduction:** search for text present only in `.hiddenmatch.txt`, an excluded path, or an ignored path while the corresponding filter is active. Oracle explains why matches may be hidden; integrated Rust shows bare “No matches”.

### D3 — residual/medium — incomplete search is folded into truncation and never surfaced distinctly

Oracle keeps independent `truncated` and `incomplete` (`api/workspace-files/src/search.ts:116-120`, `face.ts:535-537`) and renders both notes (`FileNavigator.tsx:136-140`). Candidate `workspace_files.rs:367-375` executes `truncated |= result.truncated || result.incomplete`; `main.rs` passes only that aggregate and never calls `set_search_incomplete`. The central028 view branch at `view.rs:1006-1008` is dead in the integrated shell.

### D4 — residual/changed/medium — no localized integrated failure surface or retry; raw backend error is rendered

Oracle `FileNavigator.tsx:151-160` renders localized `search.failed` plus localized retry. Candidate `main.rs:9823-9829` stores raw search errors in `workspace_error`, rendered directly at `main.rs:16115-16123`. central028 adds a localized branch and retry button in `view.rs:736-769`, but the host never calls `set_search_failure`; the only subscription arm (`main.rs:5527-5537`) handles `ContextMenu` and ignores `RetrySearch`.

### D5 — residual/changed/medium — hardcoded English workspace-files copy remains in active UI

Active exact-candidate evidence:

- `main.rs:13935-13942`: dock tab title hardcoded as `"Files"` rather than oracle localized `type.label` (`definition.tsx:25-30`).
- `main.rs:16753-16758`: active file context menu labels `"New file"`, `"New folder"`, `"Rename"`, `"Delete"` are hardcoded.
- `main.rs:10288-10314`: related file-operation validation contains hardcoded `"Enter a file name"` (secondary evidence; the tab/menu strings above are the confirmed active-copy proof).

The fleet44 examples inside `workspace_panel` (`type name/path`, `Workspace files`, `Listing/search truncated...`, `Drop files here...`) are **stale as active-ui evidence** at this commit because `workspace_panel` at `main.rs:18420` has no call sites. They were not counted as current proof; the active strings above are.

### D6 — residual/changed/medium — per-directory loading/failure/truncation notes are absent in integration

Oracle `FileTree.tsx:276-299` renders localized failure, hidden-only, empty, and truncation notes per directory level from states derived in `workspace-tree.ts:89-120`. central028 now implements basic expanded-directory `empty`/`emptyHidden` rendering inside `view.rs:960-983`, so that portion changed. However `main.rs` never populates `DirectoryListingState` (`controller.rs:213-224`); loading/failure/truncated branches in `view.rs:937-999` remain dead in integration. `workspace_files.rs:235-267` returns one aggregate scan; a directory error aborts the whole scan at line 258 and truncation is only a single boolean.

### D7 — residual/low-medium — `noWorkspace` state is absent

Oracle `FilesBody.tsx:64-70` renders localized `noWorkspace` when there is no workspace directory. Candidate has no render path; `noWorkspace` appears in the dead-key list of `rendered-key-scan.json`. `main.rs:10935-10966` explicitly maps an unresolved target to `workspace = None`, yet the files surface still renders the normal empty shell rather than the localized state.

### D8 — residual/low — result-count semantics diverge

Oracle `face.ts:532-538` counts every Host match (`answer.value.matches.length`), including matched directories, and uses that count for both `search.results` and `search.truncated`. Candidate `view.rs:686-690` counts only rows whose kind is `File`; `view.rs:984-1004` reuses the same file-only count for truncation. Because candidate search synthesis adds ancestor directories (`workspace_files.rs:377-421`), the status can materially undercount oracle matches.

### D9 — residual/latent/low — fallback chain and interpolation semantics diverge

Oracle locale runtime builds each language’s declared fallback chain and appends English only (`packages/client/locale/src/client/index.ts:356-377`; the six non-zh additional languages all declare `fallback: 'en'` at lines 583-584); interpolation is one regex pass (`index.ts:470-477`). Candidate `locales.rs:947-958` tries `[locale, En, Zh]` for every locale, and `locales.rs:975-980` performs sequential per-argument replacement, so replacement text can re-trigger later placeholders. Current dictionaries are complete and mostly single-placeholder, so this remains low-severity latent parity divergence.

### D10 — residual/medium — nested row hover/selection fill geometry is wrong

Oracle nests expanded children in `<ul className={css.level}>` (`FileTree.tsx:219-238`); nested levels get `padding-left: calc(16px + 6px)` (`FileTree.module.css:8-11`), so the child row box/fill itself is indented. Candidate flattens rows and puts indentation inside the row’s left padding (`view.rs:842-851`: `pl(10 + depth * 22)`) while the rounded row background still spans from the unindented row origin. Hover/selection of nested rows therefore paints the wrong geometry.

### D11 — residual/changed/low-medium — sibling ordering is not oracle Unicode natural collation

Oracle uses `Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })` (`FileTree.tsx:140-141,188-192`). Candidate `model.rs:64-112` hand-compares ASCII digit runs and lowercase Unicode scalar values. The fleet44 `file2`/`file10` case is fixed, but `unicode-order-highlight-probe.json` shows the oracle ordering probe `[ä.txt, é.txt, e.txt, file2.txt, file10.txt, z.txt, 中.txt]` versus candidate transcription `[e.txt, file2.txt, file10.txt, z.txt, ä.txt, é.txt, 中.txt]`; accented Latin names diverge.

### D12 — residual/changed/high — backend search semantics are not the oracle ripgrep contract

Oracle `api/workspace-files/src/search.ts:35-120` runs packaged `rg --files --sort=path`, uses native ignore behavior, excludes links, has cancellation/timeout/process semantics, independently reports truncation/incompleteness, and has configurable defaults of 512 results/100,000 considered files (`index.ts:218-229`). Candidate `workspace_files.rs`:

- hardcodes 500 results/20,000 files at lines 36-39;
- hand-walks directories at lines 270-325 rather than running ripgrep;
- treats symlinks as searchable file leaves at lines 189-191;
- implements only literal root `.gitignore` entries and admits nested/negation/glob gaps at lines 328-332;
- merges incomplete into truncation at line 374;
- has no oracle-equivalent timeout/process-failure behavior.

central028 improved reuse of the `search_listed_files` projection but not the fundamental contract.

### D13 — new/low-medium — search-pending status is never wired

Oracle shows a pending `StateDot` and `aria-busy` while a search is under way (`FileNavigator.tsx:393-404`; store pending state at `store.ts:442-447`). central028 candidate view has a pending branch (`view.rs:691-714`), but `main.rs:9789-9839` never calls `set_search_pending` before or after the 150ms debounce/scan. `integration-wiring-scan.json` confirms no host call exists.

### D14 — new/high — Unicode case-expansion highlight ranges can mis-highlight or panic

Oracle highlighting uses a Unicode-aware case-insensitive regexp returning valid string ranges (`search-tree.ts:61-74`). Candidate `model.rs:114-132` lowercases the whole string, records UTF-8 byte offsets/lengths from the lowered string, and `view.rs:899-929` slices the original string with those byte offsets. Case expansion changes byte layout: `unicode-order-highlight-probe.json` shows filename `İx.txt`, query `i`, lowered byte range `[0,1]`, which is inside the original two-byte `İ` and would panic if sliced. Even when no panic occurs, offsets after expansion can highlight the wrong bytes.

### D15 — new/medium — polling refresh replaces settled rows with the root loading note every 2 seconds

Oracle marks an already-ready directory as `refreshing` while keeping its entries (`store.ts:331-335`); its directory states document loading as “until its first listing settles” (`workspace-tree.ts:89-92`). Candidate `start_workspace_polling` calls `refresh_workspace` every 2 seconds (`main.rs:9764-9775`); `refresh_workspace` sets `root_loading` true (`main.rs:9671-9674`), and `view.rs:741-742` chooses the loading branch instead of existing rows. This causes visible tree/result instability even without a filesystem change.

## fleet44 classification summary

- **Residual unchanged:** D1, D3, D7, D8, D9, D10.
- **Residual but changed/partially implemented:** D2, D4, D5, D6, D11, D12.
- **Fixed:** the narrow `file2` before `file10` portion of fleet44 D11 only; no complete fleet44 defect is fixed.
- **Stale evidence:** hardcoded strings in uncalled `workspace_panel` are no longer active-ui proof, though D5 remains through active hardcoded copy.
- **New at central028:** D13, D14, D15.

## Artifact index

- `defects.json` — machine-readable defect records and reproduction steps.
- `pass-fail-matrix.json` — pass/fail/blocked/stale matrix.
- `sidebar-files-locale-diff.json` — mechanical dictionary parity proof.
- `rendered-key-scan.json` — direct/dynamic locale-key coverage scan.
- `integration-wiring-scan.json` — proof that central028 view/controller state is not wired by the host.
- `unicode-order-highlight-probe.json` — oracle/candidate collation and Unicode highlight probe.
- `ripgrep-symlink-probe.json` — probe that oracle-style `rg --files` omits a symlink emitted by the candidate as a file leaf.
- `binary-verification.txt` — manifest, hashes, sizes, mtimes.
- `runtime-lock-contention.json`, `logs/runtime-capture.log`, `screenshots/STATUS.json` — serialized runtime blockage evidence.
- `source-excerpts.txt` — exact candidate/oracle line-numbered excerpts.
- `commands.log` — exact command families used.
cleanup_completed_at=/tmp/dsh45-wsl-src 2026-11-29T06:16:56Z; /tmp/dsh45-rgprobe final probe cleanup 2026-11-29T06:18:27Z
removed_temp=/tmp/dsh45-wsl-src /tmp/dsh45-rgprobe
