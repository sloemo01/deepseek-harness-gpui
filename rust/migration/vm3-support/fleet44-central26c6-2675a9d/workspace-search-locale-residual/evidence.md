# Lane `workspace-search-locale-residual` — evidence

- **Candidate under validation:** `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`devin/vm3-central6eebbc-ui-validation` / central26c6 integration; commit time 2026-11-28T21:19:30-08:00)
- **Rust clone:** `/Users/devin/repos/deepseek-harness-gpui`, read only through `git show <candidate>:<path>` into `/tmp/dsh44-wsl-src`; no branch switch and no product-source edit.
- **TypeScript oracle:** `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- **fleet40 baseline consulted, not copied:** `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/workspace-search-locale/`.
- **Runtime binary manifest:** `/Users/devin/dsh-fleet44-runtime/build-manifest.json`, `candidate_commit` exactly matches; `built_at` 2026-11-29T05:19:43.209565+00:00. Both SHA-256 hashes and sizes matched (`binary-verification.txt`). No stale binary was used.
- **Artifact contents:** small scripts/logs/JSON/source excerpts/screenshots only. No binaries, dependency trees, target directories, or payload caches copied.

## Mechanical passes

1. **All 8 `sidebarFiles` dictionaries are verbatim oracle-identical.** `sidebar-files-locale-diff.json`: 424 oracle keys and 424 Rust keys; 0 missing, 0 extra, 0 mismatches across zh/en/ja/es/fr/de/ru/pt. This independently reran the parse; the candidate change in `locales.rs` since fleet40 is only a unit-test module appended after the dictionaries.
2. **No raw locale key is reachable through the currently rendered file-search copy.** `rendered-key-matrix.json` checks every direct or dynamic `files_copy` key in exact-candidate `view.rs`: `search.placeholder`, `settings.title`, `settings.respectGitignore`, `settings.add`, five `settings.invalid.*` keys, `settings.description`, `search.results`, `loading`, `empty`, `search.empty`, `search.truncated`, and `truncated`. All are present in every locale. The `copy()` raw-key fallback (`locales.rs` candidate lines 985-987) is therefore not reachable for these rendered keys. This is a narrow pass only; many dictionary keys are dead because the defects below never render them.
3. **Basic first-level file-row metrics mostly match.** Oracle `FileTree.module.css` lines 26-42/71-87 and candidate `view.rs` lines 715-770 share 6px icon-label gap, 5px vertical padding, 10px horizontal padding, 16px icons, 12px radius (`radius::MD` = oracle `--dsw-radius-md` 12px), ellipsis behavior, and note padding/typography. This does **not** erase the nested-row geometry defect D10.

## Defects revalidated at exact candidate

### D1 — residual/high — non-ASCII and IME search input is rejected

Candidate `rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs` line 224 accepts a typed key only when `key.len() == 1`. `len()` is bytes, so one CJK character (normally 3 bytes) or accented Latin character (normally 2 bytes) is rejected. The settings rule editor repeats the byte check at lines 581-583. There is no IME composition path. Oracle `FileNavigator.tsx` lines 363-374 uses a native `<input type="search">` and therefore accepts Unicode/IME input.

**Reproduction:** open Files search and type `空` or `é`; the Rust query remains unchanged, making CJK filename search impossible. fleet40 overlap: **residual unchanged** (line shift only).

### D2 — residual/medium — `search.emptyHint.*` copy is never rendered

Oracle `FileNavigator.tsx` lines 85-90 chooses one of seven filter explanations and lines 120-140 render `search.empty` plus an info button/tooltip using `search.emptyHint.*` and `search.emptyHint.label`. Candidate `view.rs` lines 690-706 renders bare `empty`/`search.empty` only. Grep evidence shows all eight `search.emptyHint.*` keys occur only in `locales.rs`, never in a render path.

**Reproduction:** search for text present only in hidden/excluded/ignored files. Oracle explains why matches may be hidden; Rust shows only “No matches”. fleet40 overlap: **residual unchanged**.

### D3 — residual/medium — incomplete search is folded into truncation and never surfaced distinctly

Oracle `face.ts` lines 532-538 preserves `truncated` and `incomplete` independently; `FileNavigator.tsx` lines 136-140 renders both independent notes. Candidate `rust/apps/dsh-gpui/src/workspace_files.rs` line 374 executes `truncated |= result.truncated || result.incomplete`, erasing the distinction; `search.incomplete` appears only in dictionaries and never in a render path. The UI then prints only `search.truncated` (`view.rs` lines 809-819).

fleet40 overlap: **residual unchanged**.

### D4 — residual/medium — no localized failure surface or retry; raw backend error is rendered

Oracle `FileNavigator.tsx` lines 151-160 renders localized `search.failed` with a localized failure line plus localized `search.retry`; `workspace_tree.rs` candidate lines 97-108 even contains the localized failure-line mapping, but the GPUI surface does not use it. Candidate `main.rs` lines 15954-15966 renders the raw `workspace_error` string directly, with no retry control. `search.failed` and `search.retry` occur only in dictionaries.

fleet40 overlap: **residual unchanged** (the exact render moved with the unified-right-dock integration).

### D5 — residual/high — hardcoded English copy remains in the workspace-files surface

Candidate `main.rs` contains user-visible English strings outside all locale dictionaries:

- line 10150: `Enter a file name`
- line 13777: dock tab title `Files` (this existed at fleet40 but was not called out there; it is additional evidence for the same residual)
- line 18370: `type name/path`
- line 18440: `Workspace files`
- line 18471: `Listing/search truncated; narrow the query.`
- line 18473: `Drop files here to import them.`

Oracle copy is namespace-localized (`guide.title`, validation copy, `search.truncated`, etc.). **Reproduction:** run in zh or another non-English locale; these strings remain English. fleet40 overlap: **residual/changed** — unified-right-dock integration moved the surface and added confirmable hardcoded tab-title evidence.

### D6 — residual/medium — hidden-only and per-directory empty/failure/truncation notes are absent

Oracle `FileTree.tsx` lines 276-299 renders notes per directory level: localized failure, `emptyHidden` for hidden-only directories, `empty`, and per-level `truncated`. Candidate `view.rs` lines 681-706 renders one root-level loading/empty/search-empty branch only; nested expanded directories receive no state rows, and `emptyHidden` appears only in dictionaries.

fleet40 overlap: **residual unchanged**.

### D7 — residual/low-medium — `noWorkspace` state is absent

Oracle `FilesBody.tsx` lines 64-70 renders localized `noWorkspace` when the session has no workspace directory. Candidate has no `noWorkspace` render path. The native shell instead keeps the files surface/dock and hardcoded English fallback title. fleet40 overlap: **residual unchanged**.

### D8 — residual/low — result-count semantics diverge

Oracle `face.ts` lines 532-538 counts every Host match (`answer.value.matches.length`) for both `search.results` and `search.truncated`. Candidate `view.rs` lines 653-667 counts only rows whose kind is `File`, excluding matched directories. For truncation it uses `row_count` from lines 708 and 809-817; those rows include synthesized ancestor directories created in `workspace_files.rs` lines 377-407. Rust can therefore undercount the result status and overcount the truncated “first N” copy relative to the oracle.

fleet40 overlap: **residual unchanged**.

### D9 — residual/low — fallback chain and interpolation semantics diverge

Oracle `locale/src/client/index.ts` lines 357-377 builds each language’s declared fallback chain and appends English only; it never falls through to Chinese after English. Candidate `locales.rs` lines 947-958 tries `[locale, En, Zh]` for every locale. Oracle interpolation lines 470-477 is one regex pass, so replacement text cannot re-trigger later placeholders; candidate lines 975-980 performs sequential per-argument string replacement, which is order-dependent if replacement text contains a later placeholder. Dictionaries are complete today, so this is a low practical residual. fleet40 overlap: **residual unchanged**.

### D10 — new/medium — nested row hover/selection fill geometry is wrong

Oracle nests each level in `<ul class="level">`; `FileTree.module.css` lines 8-11 give nested levels `padding-left: 22px`, so the child row box itself starts 22px later and its hover/current rounded fill is indented. Candidate flattens rows and puts the indent inside the row’s left padding (`view.rs` line 719: `pl(10 + depth * 22)`). Text/icons begin at approximately the same x coordinate, but the row background still spans the full width from x=0. A selected/hovered nested file therefore paints an unindented pill unlike the oracle’s indented row box.

**Reproduction:** expand a nested directory and hover/select a child. fleet40 overlap: **new** (not reported in the fleet40 locale lane).

### D11 — new/low-medium — sibling ordering is not oracle natural collation

Oracle `FileTree.tsx` lines 140 and 184-192 sorts directories first and names with `Intl.Collator(..., {numeric:true, sensitivity:'base'})`, so `file2` precedes `file10` and case/locale collation is natural. Candidate `u162a/model.rs` lines 267-272 sorts lowercase lexicographically, so `file10` precedes `file2`; the same ordering feeds both tree and synthesized search rows. fleet40 overlap: **new**.

### D12 — new/high — backend search semantics are not the oracle ripgrep contract

Oracle `api/workspace-files/src/search.ts` lines 35-120 runs packaged `rg --files --sort=path`, supports native ignore behavior including nested gitignore/negation/glob grammar, excludes links, uses configurable defaults of 512 results/100,000 considered files (`index.ts` lines 223-229), preserves independent `truncated`/`incomplete`, and enforces timeout/process failure semantics. Candidate `workspace_files.rs` lines 300-425 hand-walks directories, uses hardcoded 500 results/20,000 files (`lines 36-38`), implements only literal root `.gitignore` entries (its own comment at lines 319-324 admits nested/negation/glob grammar is missing), maps symlinks as searchable file leaves at lines 178-193, and merges incompleteness into truncation. This can change results even before UI rendering.

fleet40 overlap: **new** (adjacent backend evidence existed in fleet40 but this contract mismatch was not reported as a defect).

## fleet40 items now fixed or irrelevant to this lane

- The only fleet40 `locales.rs` delta in the candidate is the appended unit test; dictionary parity remains a pass, not a defect.
- Workspace/session sidebar row defects from fleet40 lanes `workspace-rows-icons` and `hero-session-list-geometry` are owned in fleet44 by `workspace-rows-icons-visual` and `hero-session-list-visual`; they are not counted here. This lane’s row-geometry defect D10 is specifically the workspace **file tree/search result** row box.

## Runtime evidence

See `result.json`, `logs/runtime-capture.log`, `logs/seed-host.json`, `logs/dsh-gpui.stderr.log`, and `screenshots/` when present. The runtime driver never steals `/tmp/dsh44-runtime-lock`; its atomic mkdir precedes any `dsh` or `dsh-gpui` launch.

## Exact source evidence

`source-excerpts.txt` contains the exact candidate and oracle line-numbered excerpts used above. `compare_sidebar_files_locales.py` is the mechanical dictionary comparator.
evidence_written_at=2026-11-29T05:34:02Z

## Runtime outcome addendum

Runtime GUI capture remained **blocked before launch**. The shared atomic lock `/tmp/dsh44-runtime-lock` was continuously owned by other fleet44 lanes while this lane's conforming mkdir waiter polled from 2026-11-29T05:32:38Z to 2026-11-29T05:38:01Z. The waiter was then terminated **before any `dsh` or `dsh-gpui` process launched**; the lane never stole or removed another owner's lock. Freshness was nevertheless proven (`binary-verification.txt`): exact candidate, matching hashes/sizes, built 2026-11-29T05:19:43.209565+00:00. Because no process launched, there are no screenshots; `screenshots/STATUS.json` records that explicitly. All defect conclusions above are exact-source/mechanical oracle evidence and do not depend on stale runtime output.
final_addendum_at=2026-11-29T05:38:44Z

cleanup_completed_at=2026-11-29T05:39:08Z
removed_temp=/tmp/dsh44-wsl-src /tmp/dsh44-wsl-runtime
