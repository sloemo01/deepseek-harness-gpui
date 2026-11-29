# Lane `workspace-search-locale-residual` — fleet53 evidence

- **Candidate under validation:** `6839679c8d6163bd9a392e397c242a1b385b661f` (direct central `gpui-rust-rewrite` snapshot; commit time 2026-11-29 02:48:41 -0800).
- **Rust clone:** `/Users/devin/repos/deepseek-harness-gpui`, read only through `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>` into `/tmp/dsh53-wsl-src`; no branch switch, product-source edit, commit, push, or PR.
- **TypeScript oracle:** `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- **Prior evidence consulted, not copied:** fleet45 central028 and fleet48 central5fb artifacts for this lane. `source-identity.json` shows `workspace_files.rs`, `view.rs`, `model.rs`, and `controller.rs` are byte-identical to fleet48; `locales.rs` differs only by removal of its test module; the API drift is non-search wire/error text; `main.rs` changed broadly after the visual-parity merge, so every host-integration conclusion was mechanically rescanned.
- **Runtime binary manifest:** `/Users/devin/dsh-fleet53-runtime/build-manifest.json`; `candidate_commit` exactly matches and `built_at` is `2026-11-29T10:56:56.692688+00:00`. SHA-256 and sizes match both binaries (`binary-verification.txt`). No stale binary was used.
- **Runtime outcome:** blocked before launch. Atomic `mkdir /tmp/dsh53-runtime-lock` observation at 2026-11-29T11:05 UTC found the lock owned by another fleet53 lane; successive observations found it reowned by other lanes including `double-escape-cancel-residual`, `terminal-basic-lifecycle-residual`, and `stats-pills-elapsed-residual` (`runtime-lock-attempt-*.txt`, `runtime-lock-status.json`). This lane never stole the lock and never launched `dsh`/`dsh-gpui`; there are no screenshots (`screenshots/STATUS.json`). All defect conclusions are exact-source and mechanical oracle evidence.

## Mechanical passes

1. **All 8 `sidebarFiles` dictionaries are verbatim oracle-identical.** `sidebar-files-locale-diff.json`: 424 oracle keys and 424 Rust keys; 0 missing, 0 extra, 0 mismatches across zh/en/ja/es/fr/de/ru/pt.
2. **No raw locale key is reachable through currently renderable file-search copy.** `rendered-key-scan.json` covers direct `files_copy` uses plus dynamic `settings.invalid.*`, `search.emptyHint.*`, empty/truncation/failure keys. Every renderable key exists. This is narrow: several dictionary keys remain dead because integration defects below keep their states unreachable.
3. **The numeric `file2` before `file10` portion of D11 remains fixed** through `natural_name_cmp`, but D11 itself remains residual because Unicode collation still diverges.
4. **The fleet45 hardcoded mutation-menu evidence is stale/fixed in that portion.** The active file context menu now uses localized open-in-app labels at candidate `main.rs:16863-16898`; the old `New file`/`New folder`/`Rename`/`Delete` literals are absent. D5 remains through other active hardcoded copy.
5. **The fleet45 every-two-second polling trigger is absent.** The candidate uses workspace watch invalidation plus manual refresh; however the underlying root-loading row replacement defect remains (D15).

## Defects revalidated at exact candidate

### D1 — residual/high — non-ASCII and IME search input is rejected

Candidate `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:218-250` accepts typed input only when `key.len() == 1`. Rust `String::len` is bytes, so `é` (2 bytes) and `空` (3 bytes) are rejected; the search editor never uses `key_char` or an IME composition path. Oracle `FileNavigator.tsx:363-374` uses a native `<input type="search">` whose `onChange` accepts Unicode/IME text.

**Reproduction:** open Files search and type `空` or `é`; the Rust query remains unchanged. Clipboard paste may work, but typing/IME does not.

### D2 — residual/medium — empty-search filter explanations never reach the integrated UI

Oracle `FileNavigator.tsx:120-140` renders one of seven `search.emptyHint.*` explanations; `face.ts:520-538` computes hidden/excluded/ignored omission facts. Candidate view/controller support exists (`view.rs:771-806`, `controller.rs:240-242`), but `main.rs:9882-9915` never calls `set_search_omissions`; `integration-wiring-scan.json` confirms zero host calls. The default all-false omissions mean no hint even though hidden entries are filtered by default.

**Reproduction:** search for text present only in `.hiddenmatch.txt`, an excluded path, or an ignored path while the corresponding filter is active. Oracle explains why matches may be hidden; integrated Rust shows bare “No matches”.

### D3 — residual/medium — incomplete search is folded into truncation and never surfaced distinctly

Oracle keeps independent `truncated` and `incomplete` (`api/workspace-files/src/search.ts:116-120`, `face.ts:535-537`) and renders both notes (`FileNavigator.tsx:136-140`). Candidate `workspace_files.rs:615-622` executes `truncated |= result.truncated || result.incomplete`; `main.rs` passes only that aggregate and never calls `set_search_incomplete`. The view branch at `view.rs:1006-1008` is dead in the integrated shell.

### D4 — residual/medium — no localized integrated failure surface or retry; raw backend error is rendered

Oracle `FileNavigator.tsx:151-160` renders localized `search.failed` plus localized retry. Candidate `main.rs:10185-10190` stores raw search errors in `workspace_error`, rendered directly at `main.rs:16268-16275`. The localized branch and retry button in `view.rs:743-769` are not integrated: the only files navigator subscription (`main.rs:5864-5874`) handles `ContextMenu` and ignores `RetrySearch`; `integration-wiring-scan.json` confirms zero `set_search_failure` calls.

### D5 — residual/changed/medium — hardcoded English workspace-files copy remains in active UI

Active exact-candidate evidence:

- `main.rs:14091-14094`: dock tab title hardcoded as `"Files"` rather than oracle localized `type.label` (`definition.tsx:24-32`).
- `main.rs:10010-10014`: watch-cap user status is hardcoded English.

Changed/stale evidence: the fleet45 mutation menu literals are absent because the context menu now uses localized open-in-app labels (`main.rs:16863-16898`). Strings in uncalled `workspace_panel` and uncalled file-operation validation remain non-active evidence and were not counted.

### D6 — residual/medium — per-directory loading/failure/truncation notes are absent in integration

Oracle `FileTree.tsx:276-299` renders localized failure, hidden-only, empty, and truncation notes per directory level from states derived in `workspace-tree.ts:89-120`. Candidate view branches exist at `view.rs:932-999`, and `controller.rs:213-224` has state mutators, but `main.rs` never populates them. `workspace_files.rs:486-516` returns one aggregate scan; a directory error aborts the scan at line 506 and truncation is one boolean.

### D7 — residual/low-medium — `noWorkspace` state is absent

Oracle `FilesBody.tsx:60-72` renders localized `noWorkspace` when there is no workspace directory. Candidate `main.rs:11290-11323` maps an unresolved target to `workspace = None`, yet no render path uses the existing `noWorkspace` dictionary key; `rendered-key-scan.json` marks it not detected as renderable.

### D8 — residual/low — result-count semantics diverge

Oracle `face.ts:532-538` counts every Host match (`answer.value.matches.length`), including matched directories, and uses that count for both `search.results` and `search.truncated`. Candidate `view.rs:686-690` counts only rows whose kind is `File`; `view.rs:990-1000` reuses the same file-only count for truncation. Because candidate search synthesis adds ancestor directories (`workspace_files.rs:623-663`), the status can materially undercount oracle matches.

### D9 — residual/latent/low — fallback chain and interpolation semantics diverge

Oracle locale runtime walks each language’s declared fallback chain (`packages/client/locale/src/client/index.ts:156-164`); interpolation is one regex pass (`index.ts:470-478`); additional non-zh languages declare fallback `en` (`index.ts:583-585`). Candidate `locales.rs:947-958` tries `[locale, En, Zh]` for every locale, and `locales.rs:975-980` performs sequential per-argument replacement, so replacement text can re-trigger later placeholders. Current dictionaries are complete and mostly single-placeholder, so this remains low-severity latent parity divergence.

### D10 — residual/medium — nested row hover/selection fill geometry is wrong

Oracle nests expanded children in `<ul className={css.level}>` (`FileTree.tsx:219-238`); nested levels get `padding-left: calc(16px + 6px)` (`FileTree.module.css:1-12`), so the child row box/fill itself is indented. Candidate flattens rows and puts indentation inside the row’s left padding (`view.rs:842-850`: `pl(10 + depth * 22)`) while the rounded row background/fill still spans from the unindented row origin (`view.rs:851-860`). Hover/selection of nested rows therefore paints the wrong geometry.

### D11 — residual/low-medium — sibling ordering is not oracle Unicode natural collation

Oracle uses `Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })` (`FileTree.tsx:141`). Candidate `model.rs:64-112` hand-compares ASCII digit runs and lowercase Unicode scalar values. `unicode-order-highlight-probe.json` shows oracle ordering `[ä.txt, é.txt, e.txt, file2.txt, file10.txt, z.txt, 中.txt]` versus candidate transcription `[e.txt, file2.txt, file10.txt, z.txt, ä.txt, é.txt, 中.txt]`; accented Latin names diverge.

### D12 — residual/high — backend search semantics are not the oracle ripgrep contract

Oracle `api/workspace-files/src/search.ts:72-120` runs packaged `rg --files --sort=path`, uses native ignore behavior, excludes symlinks, has cancellation/timeout/process semantics, independently reports truncation/incompleteness, and `index.ts:218-229` has configurable defaults of 512 results/100,000 considered files/30s. Candidate `workspace_files.rs`:

- hardcodes 500 results/20,000 files at lines 39-40;
- hand-walks directories at lines 518-564 rather than running ripgrep;
- treats symlinks as searchable file leaves at lines 426-441;
- implements only literal root `.gitignore` entries and admits nested/negation/glob gaps at lines 576-601;
- merges incomplete into truncation at line 622;
- has no oracle-equivalent timeout/process-failure behavior.

`ripgrep-symlink-probe.json` confirms oracle-style `rg --files` omits the symlink leaf emitted as a file candidate by the Rust conversion.

### D13 — residual/low-medium — search-pending status is never wired

Oracle shows a pending `StateDot` and `aria-busy` while a search is under way (`FileNavigator.tsx:394-403`; store pending state at `store.ts:446-457`). Candidate view has a pending branch (`view.rs:691-714`), but `main.rs:10151-10201` never calls `set_search_pending` before or after the 150ms debounce/scan. `integration-wiring-scan.json` confirms no host call exists.

### D14 — residual/high — Unicode case-expansion highlight ranges can mis-highlight or panic

Oracle highlighting uses a Unicode-aware case-insensitive regexp returning valid string ranges (`search-tree.ts:64-74`). Candidate `model.rs:114-132` lowercases the whole string, records UTF-8 byte offsets/lengths from the lowered string, and `view.rs:899-929` slices the original string with those byte offsets. Case expansion changes byte layout: `unicode-order-highlight-probe.json` shows filename `İx.txt`, query `i`, lowered byte range `[0,1]`, which is inside the original two-byte `İ` and would panic if sliced. Even when no panic occurs, offsets after expansion can highlight the wrong bytes.

### D15 — residual/changed/low-medium — refresh loading replaces settled rows; polling trigger is fixed

Oracle marks an already-ready directory as `refreshing` while keeping its entries (`store.ts:75-85,326-336`); loading is “until its first listing settles” (`workspace-tree.ts:89-92`). Candidate `refresh_workspace` sets `root_loading` true (`main.rs:10058-10060`) and false after the scan (`main.rs:10070-10072`); `view.rs:741-742` chooses the loading branch instead of existing rows. The fleet45 every-two-second polling trigger is absent (`main.rs:9950-9953` documents watch/no polling), so the frequency evidence is fixed/stale, but manual and watch-triggered refreshes still visibly replace settled rows.

## fleet45/fleet48 classification summary

- **Residual unchanged:** D1, D2, D3, D4, D6, D7, D8, D9, D10, D11, D12, D13, D14.
- **Residual but changed/partially implemented:** D5, D15.
- **Fixed complete fleet45 defects:** none.
- **Fixed narrow portions/stale evidence:** numeric `file2`/`file10` portion of D11; mutation-menu literal portion of D5; every-two-second trigger portion of D15; uncalled `workspace_panel` strings remain non-active evidence.
- **New at fleet45 and still residual:** D13, D14, D15.

## Artifact index

- `defects.json` — machine-readable defect records and reproduction steps.
- `pass-fail-matrix.json` — pass/fail/blocked/stale matrix.
- `sidebar-files-locale-diff.json` — mechanical dictionary parity proof.
- `rendered-key-scan.json` — direct/dynamic locale-key coverage scan.
- `integration-wiring-scan.json` — proof that view/controller state is not wired by the host.
- `unicode-order-highlight-probe.json` — oracle/candidate collation and Unicode highlight probe.
- `ripgrep-symlink-probe.json` — probe that oracle-style `rg --files` omits a symlink emitted by the candidate as a file leaf.
- `source-identity.json` — mechanical fleet48-to-candidate relevant-source identity/drift comparison.
- `binary-verification.txt` — manifest, hashes, sizes, mtimes.
- `runtime-lock-attempt-1.txt`, `runtime-lock-status.json`, `logs/runtime-capture.log`, `screenshots/STATUS.json` — serialized runtime blockage evidence.
- `source-excerpts.txt` — exact candidate/oracle line-numbered excerpts.
- `scan_rendered_keys.py`, `scan_integration.py`, `probe_unicode_order_highlight.py` — small reproducible scanners/probes.
- `commands.log` — exact command families used.
