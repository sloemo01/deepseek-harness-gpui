# fleet51 workspace-search-locale-residual evidence

Lane: `workspace-search-locale-residual`  
Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail** — 15 workspace file-search defects remain residual or changed-residual at exact candidate. No new lane defect is counted.

## Method and freshness

- Exact candidate source was extracted with `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>` into `/tmp/dsh51-wsl-src`; oracle source was extracted with `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>` into `/tmp/dsh51-wsl-oracle`. The mutable parent checkout was not used as source truth and no branch was switched.
- Extraction completed at approximately `2026-11-29T09:25Z`; scans/probes ran `09:26Z-09:29Z` (see `commands.log`).
- Mechanical artifacts:
  - `source-identity.json` — exact byte/function identity versus fleet50 candidate `2af33fae`.
  - `integration-wiring-scan.json` — exact-line scan for host state/event wiring, hardcoded copy, row geometry, backend search, refresh model, input gate, locale fallback.
  - `sidebar-files-locale-diff.json` — byte-decoded dictionary comparison.
  - `rendered-key-scan.json` — renderable key/dictionary coverage scan.
  - `unicode-order-highlight-probe.json` — Node `Intl.Collator` oracle comparison plus UTF-8 boundary probe.
  - `ripgrep-symlink-probe.json` — controlled symlink probe.
  - `pass-fail-matrix.json` and `defects.json` — machine-readable verdicts.
  - `source-excerpts.txt` — line-numbered exact-source and oracle excerpts.

## Runtime status

`/Users/devin/dsh-fleet51-runtime/build-manifest.json` exists, names exact candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`, and reports built at `2026-11-29T09:24:01.185045+00:00`. At `2026-11-29T09:29:00Z`, both binary sha256 values and sizes matched the manifest exactly (`binary-verification.txt`). However, filesystem mtimes (`dsh` `2026-11-29T01:17:15-0800`, `dsh-gpui` `2026-11-29T01:20:52-0800`) did not equal the manifest mtime fields (`09:24:01Z`), so that discrepancy is recorded.

No GUI runtime was launched: `/tmp/dsh51-runtime-lock` was owned by another fleet51 lane at observation (`lane=workspace-relaunch-autoselect`, pid `99131`, acquired `2026-11-29T09:29:12Z`; see `runtime-lock-status.txt`). The lock was not stolen, no product process tree was started, and no screenshot was captured (`screenshots/STATUS.json`, `logs/runtime-capture.log`). Launch time and screenshot time are therefore empty. This blocks live visual confirmation but not the deterministic static residuals below; the row-geometry defect follows directly from contradictory layout construction, and every host-integration defect is an absence in exact source.

## Drift since fleet50/fleet45

`source-identity.json` shows exact candidate 43a8b500:

- `ui-sidebar-files` `view.rs`, `controller.rs`, `model.rs`, `locales.rs` and `apps/dsh-gpui/src/workspace_files.rs` are byte-identical to fleet50 candidate `2af33fae`.
- `main.rs` as a whole changed, but focused behavior-bearing functions `navigator_changed`, `apply_file_entries`, `file_workspace_target_for_session`, `file_workspace_target_with_hint`, `refresh_workspace`, `spawn_workspace_search`, and `rebind_file_workspace` are byte-identical to fleet50.
- Fresh exact-candidate scans still find zero host calls for `set_search_omissions`, `set_search_incomplete`, `set_search_failure`, `set_search_pending`, and `set_directory_state`; zero `RetrySearch` host handling; zero `noWorkspace` rendering; zero ripgrep use; and zero two-second polling.

Thus fleet45/fleet50 conclusions were not blindly copied: current hashes, scans, probes, and oracle comparisons were rerun against exact candidate 43a8b500.

## Passes

1. **Dictionary parity passes.** `sidebar-files-locale-diff.json`: 8 locales × 53 keys on both sides, 424 keys per side, zero missing/extra/mismatched entries.
2. **No currently renderable raw locale key passes.** `rendered-key-scan.json`: zero missing dictionary keys for direct and dynamic renderable keys. The raw-key fallback exists (`locales.rs:986`) but is not reachable for currently renderable keys in the shipped complete dictionaries.
3. **fleet45 two-second polling trigger remains fixed.** `integration-wiring-scan.json` finds no `from_secs(2)`/`start_workspace_polling`; watcher-driven refresh remains.
4. Exact source/oracle extraction and mechanical comparison completed without using mutable branch state.

## Residual defects (15)

See `defects.json` for machine-readable detail. Short matrix:

| ID | fleet45 overlap | Exact-candidate evidence |
|---|---|---|
| D1 | residual | `view.rs:218-250`; byte-length `key.len()==1` typing gate rejects non-ASCII/IME input, unlike oracle native `<input type="search">` at `FileNavigator.tsx:363-374`. |
| D2 | residual | `view.rs:771-806` implements empty-filter hints and `controller.rs:26-65,240-242` exposes state, but exact scan finds zero `set_search_omissions` in `main.rs`; empty result lacks hidden/excluded/ignored explanation. |
| D3 | residual | `workspace_files.rs:615-623` merges `result.incomplete` into `truncated`; no `set_search_incomplete` host call. Oracle independently renders `search.incomplete` (`FileNavigator.tsx:139`, `search.ts:117-119`). |
| D4 | residual | `main.rs:10185-10191` writes raw search errors to `workspace_error`, rendered at `16268-16276`; no `set_search_failure` or `RetrySearch` host wiring, so localized retry UI at `view.rs:736-769` is unreachable. |
| D5 | residual/changed | `main.rs:14091-14094` still hardcodes dock tab title `Files`; oracle uses localized `type.label` (`definition.tsx:30`). fleet45 mutation-menu literals remain stale evidence because exact quoted literals are absent. |
| D6 | residual | `view.rs:932-999` and `controller.rs:9-24,213-224` define per-directory states, but scan finds no host wiring; `workspace_files.rs:486-516` collapses directory errors/truncation. Oracle preserves per-level state (`workspace-tree.ts:89-120`). |
| D7 | residual | `main.rs:2463-2527,11267-11324` still models unresolved as `None` then renders the normal navigator at `16259-16287`; no `noWorkspace` key use. Oracle renders localized `noWorkspace` at `FilesBody.tsx:67`. |
| D8 | residual | `view.rs:686-690,990-1004` counts only file rows; oracle count is `answer.value.matches.length` including directory matches (`face.ts:535`). |
| D9 | residual/latent | `locales.rs:948-986` always falls back active→en→zh and sequentially replaces placeholders; oracle uses declared fallback chain plus English and single regex substitution (`index.ts:356-377,470-487`). Complete dictionaries make this latent today. |
| D10 | residual | `view.rs:842-861` uses flat rows with `pl(10 + depth*22)` while rounded hover/selected fill begins at the full row x-origin; oracle nested `ul.level` shifts the child row/fill itself (`FileTree.tsx:237`, `FileTree.module.css`). |
| D11 | residual | `model.rs:64-112,252-276` uses scalar lowercase ordering. Probe: oracle `[ä,é,e,file2,file10,z,中]`, candidate transcription `[e,file2,file10,z,ä,é,中]`; `order_matches_oracle=false`. |
| D12 | residual | `workspace_files.rs:426-440,518-668` hand-walks entries, treats symlinks as file leaves, hardcodes 20,000/500 caps, applies literal root `.gitignore` only, no timeout/cancellation, merged incomplete. Oracle uses packaged ripgrep with native ignore/timeout/cancellation (`search.ts:1-18,44-120`). Fresh rg probe emits `real.txt` but not `link.txt`. |
| D13 | residual | `view.rs:682-714` can paint pending, but scan finds no `set_search_pending` in `main.rs:10151-10201`; oracle sets pending and `aria-busy` (`store.ts:438-447`, `FileNavigator.tsx:393-404`). |
| D14 | residual | `model.rs:119-129` calculates ranges in lowercased UTF-8 bytes; `view.rs:917-928` slices the original string. Probe for `İx.txt` query `i` gives byte range `[0,1]`, invalid boundary, `panic_if_sliced=true`; oracle uses Unicode-aware regexp (`search-tree.ts:72`). |
| D15 | changed residual | `main.rs:10058-10060` sets root loading on refresh and `view.rs:741-742` replaces rows with loading; oracle preserves ready entries while marking refresh (`store.ts:326-336`). The fleet45 every-two-second trigger remains fixed. |

## Reproduction index

Detailed reproduction steps are embedded per defect in `defects.json`. Highest-signal quick reproductions:

1. Type `空` or `é` in Files search: nothing is appended (D1).
2. Search a term present only in `.hiddenmatch.txt` while hidden files are off: bare “No matches”, no omission explanation (D2).
3. Remove or deny the workspace root and search: raw header error, no localized retry (D4).
4. Expand `nested/inner`, hover/select `beta.rs`: fill starts at the flat row’s full-width x-origin instead of nested indent (D10).
5. Create `İx.txt`, search ASCII `i`: invalid UTF-8 highlight range/panic risk (D14).

## Constraint compliance

No product source was edited; no commit/push/PR; no branch switch; no cargo build/test suite/dependency install/worktree; no runtime state, binary, target directory, node_modules, or payload cache copied to artifacts. Temporary extraction/probe directories are cleaned after artifact generation.
