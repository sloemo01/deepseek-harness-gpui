# fleet47 workspace-search-locale-residual evidence

- Lane: `workspace-search-locale-residual`
- Candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (`devin/vm3-central6eebbc-ui-validation` / centraleb integration)
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Validated: `2026-11-29T07:04:40.667439+00:00`
- Static source method: exact `git show <commit>:path` extractions under `/tmp/dsh47-wsl-src` and `/tmp/dsh47-wsl-oracle`; no mutable checkout or branch switch used.
- Overall: **fail** — 15 defects remain in fixed/changed/residual form. Runtime interaction was blocked by lock contention, but the reported defects are deterministic exact-source integration/semantics failures.

## Runtime freshness and serialization

`binary-verification.txt` verifies `/Users/devin/dsh-fleet47-runtime/build-manifest.json` candidate_commit exactly matches the required candidate and both binary sha256/size values match: `dsh` 7424dac1…, `dsh-gpui` 4bf12c2c…, built_at `2026-11-29T06:54:46.166035+00:00`.

No GUI/product process was launched. Atomic `mkdir /tmp/dsh47-runtime-lock` attempts at 06:59:47Z, 07:02:44Z, and 07:04:20Z found the lock owned by other lanes (`memory-base-light`, `bash-foreground-env-cwd`, then `workspace-relaunch-autoselect`). This lane never stole the lock and therefore captured no screenshot. See `runtime-lock-status.txt`, `logs/runtime-capture.log`, and `screenshots/STATUS.json`.

## Mechanical passes

- `sidebar-files-locale-diff.json`: all 8 sidebarFiles dictionaries are byte-for-byte oracle-identical after parsing: 53 keys per locale, 424 keys per side, zero missing/extra/mismatched entries.
- `rendered-key-scan.json`: no currently renderable file-search locale key is missing; raw-key fallback is not reachable for those keys with the shipped complete dictionaries.
- `source-identity.txt`: `view.rs`, `controller.rs`, `model.rs`, `locales.rs`, and API `u008b/mod.rs` are byte-identical to fleet45 central028. The `workspace_files.rs` diff adds watcher support/tests and does not alter the scan/search implementation; the `main.rs` diff removes the two-second polling loop and adds watcher integration.
- The exact fleet45 D15 trigger (`start_workspace_polling` every 2 seconds) is fixed. A smaller refresh-loading divergence remains as changed D15.
- The fleet45 D5 right-click mutation literals are stale evidence because those menu entries no longer exist in the rewritten open/reveal/copy-path menu; the active hardcoded `Files` tab title remains a defect.

## Defect matrix

| id | fleet45 classification | severity | status at a70f872 | exact evidence |
|---|---|---:|---|---|
| D1 | residual | high | Non-ASCII and IME search input is still rejected | Rust: rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:218-249<br>Oracle: packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:363-374 |
| D2 | residual | medium | Empty-search filter explanations are implemented in the view but never populated in the integrated shell | Rust: rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:771-806; rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs:29-60,240-242; rust/apps/dsh-gpui/src/main.rs:9793-9826,9834-9859,10062-10112; integration-wiring-scan.json<br>Oracle: packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:120-140; packages/client/ui-sidebar-files/src/client/face.ts:532-538 |
| D3 | residual | medium | Incomplete search is still folded into truncation and never surfaced distinctly | Rust: rust/apps/dsh-gpui/src/workspace_files.rs:615-623; rust/apps/dsh-gpui/src/main.rs:10093-10102; integration-wiring-scan.json<br>Oracle: packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:136-140; packages/client/ui-sidebar-files/src/client/face.ts:532-538; packages/api/workspace-files/src/search.ts:116-120 |
| D4 | residual | medium | Search failure surface is not localized/retriable in the integrated shell | Rust: rust/apps/dsh-gpui/src/main.rs:5685-5695,10093-10102,16391-16399; rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:736-769; integration-wiring-scan.json<br>Oracle: packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:144-160,406-418 |
| D5 | residual/changed | medium | Hardcoded English workspace-files copy remains in active integrated UI | Rust: rust/apps/dsh-gpui/src/main.rs:14212-14215; integration-wiring-scan.json<br>Oracle: packages/client/ui-sidebar-files/src/client/definition.tsx:25-36; packages/client/ui-sidebar-files/src/client/locales.ts:24,84 |
| D6 | residual | medium | Per-directory loading/failure/truncation notes are not integrated; empty/hidden-only support is only partial | Rust: rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:932-999; rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs:213-224; rust/apps/dsh-gpui/src/workspace_files.rs:444-516; integration-wiring-scan.json<br>Oracle: packages/client/ui-sidebar-files/src/client/FileTree.tsx:276-299; packages/client/ui-sidebar-files/src/client/workspace-tree.ts:89-120 |
| D7 | residual | low-medium | Localized noWorkspace state is still absent | Rust: rust/apps/dsh-gpui/src/main.rs:2836-2914,11192-11248,16297-16409; rendered-key-scan.json<br>Oracle: packages/client/ui-sidebar-files/src/client/FilesBody.tsx:64-70 |
| D8 | residual | low | Result-count semantics still diverge | Rust: rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:682-714,990-1004; rust/apps/dsh-gpui/src/workspace_files.rs:623-668<br>Oracle: packages/client/ui-sidebar-files/src/client/face.ts:532-538; packages/api/workspace-files/src/search.ts:90-120 |
| D9 | residual/latent | low | Locale fallback chain and interpolation semantics still diverge | Rust: rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs:945-987<br>Oracle: packages/client/locale/src/client/index.ts:356-377,470-487 |
| D10 | residual | medium | Nested row hover/selection fill geometry is still wrong | Rust: rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:842-861<br>Oracle: packages/client/ui-sidebar-files/src/client/FileTree.tsx:219-238; packages/client/ui-sidebar-files/src/client/FileTree.module.css:8-42,56-69 |
| D11 | residual | low-medium | Sibling ordering is only ASCII-natural, not oracle Intl.Collator collation | Rust: rust/crates/client/ui-sidebar-files/src/units/u162a/model.rs:64-112,252-276; unicode-order-highlight-probe.json<br>Oracle: packages/client/ui-sidebar-files/src/client/FileTree.tsx:140-141,183-192 |
| D12 | residual | high | Backend search semantics are still not the oracle ripgrep contract | Rust: rust/apps/dsh-gpui/src/workspace_files.rs:38-40,426-440,518-668; rust/crates/api/workspace-files/src/units/u008b/mod.rs:325-397; ripgrep-symlink-probe.json<br>Oracle: packages/api/workspace-files/src/search.ts:35-120; packages/api/workspace-files/src/index.ts:218-229 |
| D13 | residual | low-medium | Search-pending status is never wired, so the integrated UI shows no ongoing-search indicator | Rust: rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:691-714; rust/apps/dsh-gpui/src/main.rs:10062-10112; integration-wiring-scan.json<br>Oracle: packages/client/ui-sidebar-files/src/client/FileNavigator.tsx:393-404; packages/client/ui-sidebar-files/src/client/store.ts:442-447 |
| D14 | residual | high | Unicode case-expansion highlight ranges can mis-highlight or panic on invalid UTF-8 byte boundaries | Rust: rust/crates/client/ui-sidebar-files/src/units/u162a/model.rs:114-132; rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:899-929; unicode-order-highlight-probe.json<br>Oracle: packages/client/ui-sidebar-files/src/client/search-tree.ts:61-74 |
| D15 | changed/partially-fixed | low-medium | Refresh loading still replaces settled rows; the fleet45 every-2-second trigger is fixed | Rust: rust/apps/dsh-gpui/src/main.rs:9957-10009; rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs:741-742; fleet45-to-candidate-focused.diff<br>Oracle: packages/client/ui-sidebar-files/src/client/store.ts:326-335; packages/client/ui-sidebar-files/src/client/workspace-tree.ts:89-120 |

## Reproductions and notes

### D1 — Non-ASCII and IME search input is still rejected

Open the workspace Files search and type 空 or é. The Rust branch accepts only key.len()==1; String::len is bytes, so these UTF-8 characters are never appended. The oracle uses a native search input and onChange, so Unicode and IME composition work.

Notes: ui-sidebar-files view.rs is byte-identical to fleet45 central028 (source-identity.txt). Clipboard paste can insert Unicode, so this is specifically typing/IME input rejection.

### D2 — Empty-search filter explanations are implemented in the view but never populated in the integrated shell

With hidden files not shown, search for text present only in .hiddenmatch.txt (or only in an excluded/ignored path) so the result set is empty. Oracle shows No matches plus the info control explaining hidden/excluded/ignored omissions; integrated Rust shows bare No matches because SearchOmissions stays default.

Notes: integration-wiring-scan.json finds zero set_search_omissions calls in main.rs at exact candidate.

### D3 — Incomplete search is still folded into truncation and never surfaced distinctly

Create enough files to pass the candidate 20,000-file scan cap or make a directory unreadable, then run a search. Oracle independently reports search.incomplete; candidate merges result.incomplete into truncated and never calls set_search_incomplete.

Notes: The scan/search implementation region is unchanged; workspace_files.rs diff since fleet45 adds watcher code and tests only.

### D4 — Search failure surface is not localized/retriable in the integrated shell

Make the backend search fail (for example remove/unreadable workspace root before issuing a query). Oracle renders localized search.failed plus search.retry. Candidate writes the raw error into workspace_error and paints it in the page header; the localized retry branch is unreachable and RetrySearch has no subscription arm.

Notes: integration-wiring-scan.json finds zero set_search_failure calls and zero RetrySearch matches in main.rs.

### D5 — Hardcoded English workspace-files copy remains in active integrated UI

Run in zh or another non-English locale and open the Files page. The dock tab is hardcoded “Files” instead of localized type.label.

Notes: fleet45’s hardcoded right-click mutation labels are stale evidence at this candidate: those literals no longer exist because the rewritten context menu exposes only open/reveal/copy-path actions. The mutation validation string remains in dead/unwired operation code, so it is not counted as active copy. The active tab-title defect remains.

### D6 — Per-directory loading/failure/truncation notes are not integrated; empty/hidden-only support is only partial

Expand nested directories covering four cases: an empty directory, a hidden-only directory, a directory with more entries than the listing cap, and an unreadable directory. Candidate renders only basic empty/emptyHidden lines; oracle also preserves per-directory loading, localized failure, and truncated notes. Candidate never supplies DirectoryListingState and scan_visible collapses directory failures/truncation into one aggregate result or one whole-scan error.

Notes: integration-wiring-scan.json finds no directory-state host wiring. list_workspace_dir also discards list_directory’s per-directory truncated flag.

### D7 — Localized noWorkspace state is still absent

Open the files surface while the active Session has no resolvable workspace directory. Oracle renders localized noWorkspace. Candidate either explicitly binds None and still renders the normal files shell with an empty root path/tree, or falls back to the launch/manual workspace for a cwd-less known Session; noWorkspace is a dead dictionary key.

Notes: The unresolved target is still represented at main.rs:2840 and None is bound at 11217/11236-11241 without a no-workspace surface.

### D8 — Result-count semantics still diverge

Search a term matching both a directory and files beneath it. Oracle count is answer.value.matches.length, including directory matches; candidate counts only rendered rows whose kind is File, and reuses that file-only count for search.truncated.

Notes: Synthesized ancestor directories make the divergence especially visible.

### D9 — Locale fallback chain and interpolation semantics still diverge

This is latent with today’s complete one-placeholder dictionaries: if a non-Chinese locale lacks a key that exists in zh but not en, Rust shows Chinese while oracle stops at its declared chain/English; replacement text containing a later placeholder can be re-substituted by Rust’s sequential replace but not by oracle’s single regex pass.

Notes: Dictionary completeness currently prevents user-visible fallback divergence for shipped keys, so severity remains low.

### D10 — Nested row hover/selection fill geometry is still wrong

Expand nested/inner and hover or select beta.rs. Oracle nests a ul.level, so the child row box/fill begins 22px later; candidate flattens rows and puts 10+depth*22 inside left padding while the rounded fill still starts at the row’s full-width x origin.

Notes: ui-sidebar-files view.rs is byte-identical to fleet45 central028; the central visual parity merge did not change this flat-row structure.

### D11 — Sibling ordering is only ASCII-natural, not oracle Intl.Collator collation

List/search siblings ä.txt, é.txt, e.txt, z.txt. Oracle Intl.Collator(numeric:true,sensitivity:base) orders accented Latin letters with their base letters before z in the probe environment; candidate Unicode-scalar lowercase ordering places z before ä/é. Probe JSON shows oracle order [ä,é,e,file2,file10,z,中] versus candidate transcription [e,file2,file10,z,ä,é,中].

Notes: The older file2-before-file10 portion remains fixed, but the oracle collation contract is still not fully implemented.

### D12 — Backend search semantics are still not the oracle ripgrep contract

Use nested .gitignore files, negation/glob ignore rules, symlinked files, or workspaces exceeding 20,000 files/500 matches. Oracle runs packaged rg with native ignore behavior, excludes links, uses configurable defaults 512/100,000 with timeout/cancellation and independent incomplete; candidate hand-walks directories, treats symlinks as searchable file leaves, applies only literal root .gitignore entries, hardcodes 500/20,000, has no timeout, and merges incomplete.

Notes: The fresh rg probe at exact validation time emitted only real.txt and not link.txt; candidate conversion still presents symlinks as file leaves.

### D13 — Search-pending status is never wired, so the integrated UI shows no ongoing-search indicator

Type a query in a large workspace. During the 150ms debounce and filesystem scan, oracle shows the StateDot pending indicator and aria-busy; candidate never calls set_search_pending, so the status row behaves as if the prior/current rows are settled.

Notes: central028 added the visual branch; exact candidate still lacks the host state transition.

### D14 — Unicode case-expansion highlight ranges can mis-highlight or panic on invalid UTF-8 byte boundaries

Create İx.txt and search i (plain ASCII input suffices). Rust lowercases to i̇x.txt, finds byte range 0..1, then slices the original UTF-8 string inside the two-byte İ character; probe marks panic_if_sliced=true. Oracle uses a Unicode-aware case-insensitive regexp and valid string ranges.

Notes: This is independent of D1: typing ASCII i is enough; Unicode input rejection does not mask it.

### D15 — Refresh loading still replaces settled rows; the fleet45 every-2-second trigger is fixed

Open the Files page with a populated tree, then press the page reload control or cause a watched filesystem invalidation. refresh_workspace sets root_loading true and the view chooses the loading branch instead of existing rows. Oracle marks a ready level refreshing while keeping entries visible.

Notes: The exact fleet45 regression “every 2 seconds” is fixed: start_workspace_polling and its 2s timer were removed and replaced by watcher-driven refresh (integration-wiring-scan.json finds no 2s polling). The smaller loading-preservation divergence remains, so this is counted as a changed residual rather than fully fixed.

## Probe outcomes

- `unicode-order-highlight-probe.json`: oracle ordering `[ä, é, e, file2, file10, z, 中]`; candidate transcription `[e, file2, file10, z, ä, é, 中]`; `order_matches_oracle=false`. The `İx.txt` + query `i` highlight probe yields byte range `[0,1]` and `panic_if_sliced=true`.
- `ripgrep-symlink-probe.json`: oracle-style `rg --files` emitted only `real.txt`, not `link.txt`; exact candidate still classifies symlinks as searchable file leaves at `workspace_files.rs:437-440`.
- `integration-wiring-scan.json`: zero `set_search_omissions`, `set_search_incomplete`, `set_search_failure`, `set_search_pending`, `RetrySearch`, or directory-state calls in integrated `main.rs`; hardcoded `open_dock_page("files", "Files")` remains; no two-second polling call remains.

## Artifact map

- `binary-verification.txt`
- `commands.log`
- `compare_sidebar_files_locales.py`
- `defects.json`
- `fleet45-to-candidate-focused.diff`
- `integration-wiring-scan.json`
- `pass-fail-matrix.json`
- `probe_unicode_order_highlight.py`
- `rendered-key-scan.json`
- `ripgrep-symlink-probe.json`
- `runtime-lock-status.txt`
- `scan_rendered_keys.py`
- `sidebar-files-locale-diff.json`
- `source-excerpts.txt`
- `source-identity.txt`
- `unicode-order-highlight-probe.json`
- `logs/runtime-capture.log`
- `screenshots/STATUS.json`

## Cleanup and constraints

No product source was edited; no commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees. Temporary probe `/tmp/dsh47-rgprobe` was removed. `/tmp/dsh47-wsl-src` and `/tmp/dsh47-wsl-oracle` are small exact-source extraction trees outside artifacts and are removed at lane completion after result generation. No binaries, node_modules, target directories, payload caches, or large runtime state were copied into artifacts.
