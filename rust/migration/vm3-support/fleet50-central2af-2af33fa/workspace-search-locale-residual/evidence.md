# fleet50 workspace-search-locale-residual evidence

Lane: `workspace-search-locale-residual`  
Candidate: `2af33fae601a4cfcadca2582fa313f4737286564`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail** — 15 exact-candidate defects remain residual or changed-residual. No new lane defects found.

## Method and freshness

- Exact candidate source was extracted with `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>` into `/tmp/dsh50-wsl-src`; oracle source was extracted with `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>` into `/tmp/dsh50-wsl-oracle`. The mutable checkout was not used for source truth and no branch was switched.
- Mechanical artifacts:
  - `source-identity.json` — hashes across fleet45/fleet47/fleet48/candidate and focused main-function identity.
  - `integration-wiring-scan.json` — exact line scan for host state/event wiring, hardcoded copy, row geometry, backend search, refresh model, input gate, locale fallback.
  - `sidebar-files-locale-diff.json` — mechanical dictionary comparison.
  - `rendered-key-scan.json` — renderable key/dictionary coverage scan.
  - `unicode-order-highlight-probe.json` — Node `Intl.Collator` oracle comparison plus UTF-8 boundary probe.
  - `ripgrep-symlink-probe.json` — fresh controlled symlink probe.
  - `pass-fail-matrix.json` and `defects.json` — machine-readable verdicts.
  - `source-excerpts.txt` — line-numbered exact-source and oracle excerpts.
- Runtime freshness: `/Users/devin/dsh-fleet50-runtime/build-manifest.json` was absent at 08:42:18Z, 08:43:29Z, 08:45:11Z, 08:46:13Z, and 08:47:22Z (`runtime-manifest-polls.json`). No stale fleet48/fleet49 binary was used, no product process was launched, no runtime lock was acquired, and no screenshot was captured (`screenshots/STATUS.json`). This blocks runtime visual confirmation but not the deterministic static residuals below.

## Drift since fleet48/fleet45

`source-identity.json` shows:

- `ui-sidebar-files` `view.rs`, `controller.rs`, `model.rs` are byte-identical to fleet45/fleet47/fleet48.
- `workspace_files.rs` is byte-identical to fleet47/fleet48.
- Focused `main.rs` functions `file_workspace_target_for_session`, `file_workspace_target_with_hint`, `refresh_workspace`, `spawn_workspace_search`, and `rebind_file_workspace` are byte-identical to fleet48 even though `main.rs` as a whole was broadly refactored.
- `locales.rs` drift is only deletion of its `#[cfg(test)]` module; production fallback/interpolation code is unchanged.
- `api/workspace-files` drift concerns untagged watch-change/error-message wire shape, not search behavior.

Therefore fleet45/48 conclusions were not blindly copied: each listed defect was rechecked against exact candidate source and current scans/probes.

## Passes

1. **Dictionary parity passes.** `sidebar-files-locale-diff.json`: 8 locales × 53 keys on both sides, 424 keys per side, zero missing/extra/mismatched entries.
2. **No currently renderable raw locale key passes.** `rendered-key-scan.json`: zero missing dictionary keys for direct and dynamic renderable keys. The raw-key fallback exists (`locales.rs:985-987`) but is not reachable for currently renderable keys in the shipped complete dictionaries.
3. **fleet45 two-second polling trigger remains fixed.** `integration-wiring-scan.json` finds no `from_secs(2)`/`start_workspace_polling`; watcher-driven refresh remains.
4. Exact source/oracle extraction and mechanical comparison completed without using mutable branch state.

## Residual defects (15)

See `defects.json` for full machine-readable detail. Short matrix:

| ID | Classification | Exact-candidate evidence |
|---|---|---|
| D1 | residual | `view.rs:218-250`; byte-length `key.len()==1` typing gate rejects non-ASCII/IME input, unlike oracle native `<input type="search">` at `FileNavigator.tsx:363-374`. |
| D2 | residual | `view.rs:771-806` implements empty-filter hints, `controller.rs:240-242` exposes state, but fresh scan finds zero `set_search_omissions` in `main.rs`; empty result lacks hidden/excluded/ignored explanation. |
| D3 | residual | `workspace_files.rs:615-623` merges `result.incomplete` into `truncated`; no `set_search_incomplete` host call. Oracle independently renders `search.incomplete` (`FileNavigator.tsx:136-140`, `search.ts:116-120`). |
| D4 | residual | `main.rs:10003-10012` writes raw search errors to `workspace_error`, rendered at `16089-16097`; no `set_search_failure` or `RetrySearch` wiring, so localized retry UI at `view.rs:736-769` is unreachable. |
| D5 | residual/changed | `main.rs:13912-13915` still hardcodes dock tab title `Files`; oracle uses localized `type.label` (`definition.tsx:20-36`). fleet45 mutation-menu literals remain stale because that menu shape changed. |
| D6 | residual | `view.rs:932-999` and `controller.rs:9-24,213-224` define per-directory states, but scan finds no host wiring; `workspace_files.rs:444-516` collapses directory errors/truncation. Oracle preserves per-level state (`workspace-tree.ts:89-120`). |
| D7 | residual | `main.rs:2377-2448,11088-11144` still models unresolved as `None` then renders the normal navigator at `16080-16107`; no `noWorkspace` key use. Oracle renders localized `noWorkspace` at `FilesBody.tsx:60-72`. |
| D8 | residual | `view.rs:686-690` and `990-1004` count only file rows; oracle count is `answer.value.matches.length` including directory matches (`face.ts:532-538`). |
| D9 | residual/latent | `locales.rs:945-988` always falls back active→en→zh and sequentially replacements; oracle uses declared fallback chain plus English and single regex substitution (`index.ts:356-377,470-487`). Complete dictionaries make this latent today. |
| D10 | residual | `view.rs:842-861` uses flat rows with `pl(10 + depth*22)` while rounded hover/selected fill begins at full row x-origin; oracle nested `ul.level` shifts the child row/fill itself (`FileTree.tsx:219-238`, `FileTree.module.css:8-42,56-69`). |
| D11 | residual | `model.rs:64-112,252-276` uses scalar lowercase ordering. Probe: oracle `[ä,é,e,file2,file10,z,中]`, candidate transcription `[e,file2,file10,z,ä,é,中]`; `order_matches_oracle=false`. |
| D12 | residual | `workspace_files.rs:426-440,518-668` hand-walks entries, treats symlinks as file leaves, hardcodes 20,000/500 caps, literal root `.gitignore`, no timeout, merged incomplete. Oracle uses packaged ripgrep with native ignore/timeout/cancellation (`search.ts:1-18,44-120`). Fresh rg probe emits `real.txt` but not `link.txt`. |
| D13 | residual | `view.rs:682-714` can paint pending, but scan finds no `set_search_pending` in `main.rs:9972-10021`; oracle sets pending and `aria-busy` (`store.ts:438-447`, `FileNavigator.tsx:393-404`). |
| D14 | residual | `model.rs:114-132` calculates ranges in lowercased UTF-8 bytes; `view.rs:917-928` slices the original string. Probe for `İx.txt` query `i` gives byte range `[0,1]`, invalid boundary, `panic_if_sliced=true`; oracle uses Unicode-aware regexp (`search-tree.ts:70-73`). |
| D15 | changed residual | `main.rs:9879-9881` sets root loading on refresh and `view.rs:741-742` replaces rows with loading; oracle preserves ready entries while marking refresh (`store.ts:326-336`). The fleet45 every-2-second trigger remains fixed. |

## Reproduction index

Detailed reproduction steps are embedded per defect in `defects.json`. The highest-signal quick reproductions are:

1. Type `空` or `é` in Files search: nothing is appended (D1).
2. Search a term present only in `.hiddenmatch.txt` while hidden files are off: bare “No matches”, no omission explanation (D2).
3. Remove or deny the workspace root and search: raw header error, no localized retry (D4).
4. Expand `nested/inner`, hover/select `beta.rs`: fill starts at the flat row’s full-width x-origin instead of nested indent (D10).
5. Create `İx.txt`, search ASCII `i`: invalid UTF-8 highlight range/panic risk (D14).

## Constraint compliance

No product source was edited; no commit/push/PR; no branch switch; no cargo build/test suite/dependency install/worktree; no runtime state or binaries copied to artifacts. Temporary extraction/probe directories are cleaned after artifact generation.
