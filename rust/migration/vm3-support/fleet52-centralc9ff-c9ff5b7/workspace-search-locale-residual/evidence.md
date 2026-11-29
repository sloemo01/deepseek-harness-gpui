# fleet52 workspace-search-locale-residual evidence

Lane: `workspace-search-locale-residual`  
Candidate: `c9ff5b7565c004d124b2c523119c712b01256938`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail** — 15 workspace file-search defects remain residual or changed-residual at exact candidate c9ff5b75. No new lane defect is counted.

## Method and freshness

- Exact candidate source was extracted with `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>` into `/tmp/dsh52-wsl-src`; oracle source was extracted with `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>` into `/tmp/dsh52-wsl-oracle`. The mutable parent checkout was not used as source truth and no branch was switched.
- Extraction completed at `2026-11-29T10:00:52Z`; scans/probes and runtime-lock observations ran through approximately `10:07Z` (see `commands.log`).
- `source-identity.json` is important drift evidence: `ui-sidebar-files` `view.rs`, `controller.rs`, `model.rs`, `locales.rs`, `apps/dsh-gpui/src/workspace_files.rs`, and even the whole `apps/dsh-gpui/src/main.rs` are byte-identical between exact fleet52 candidate c9ff5b75 and fleet51 candidate 43a8b500. Despite that identity, the fleet52 scans and probes below were rerun on the c9ff extraction; conclusions were not blindly copied.
- Mechanical artifacts:
  - `integration-wiring-scan.json` — exact-line scan for host state/event wiring, hardcoded copy, row geometry, backend search, refresh model, input gate, locale fallback.
  - `sidebar-files-locale-diff.json` — byte-decoded dictionary comparison.
  - `rendered-key-scan.json` — renderable key/dictionary coverage scan.
  - `unicode-order-highlight-probe.json` — Node `Intl.Collator` oracle comparison plus UTF-8 boundary probe.
  - `ripgrep-symlink-probe.json` — controlled symlink probe.
  - `pass-fail-matrix.json` and `defects.json` — machine-readable verdicts.
  - `source-excerpts.txt` — line-numbered exact-source and oracle excerpts.

## Runtime status

`/Users/devin/dsh-fleet52-runtime/build-manifest.json` exists, names exact candidate `c9ff5b7565c004d124b2c523119c712b01256938`, and reports built at `2026-11-29T09:59:45.796335+00:00`. At `2026-11-29T10:03:41Z`, both binary sha256 values and sizes matched the manifest exactly (`binary-verification.txt` / `.json`). Filesystem mtimes (`dsh` `2026-11-29T09:59:05.929641Z`, `dsh-gpui` `2026-11-29T09:58:59.282871Z`) do not exactly equal the manifest mtime fields (`09:59:45Z`); that discrepancy is recorded.

No GUI runtime was launched. `/tmp/dsh52-runtime-lock` was owned by other fleet52 lanes at three observations (`slash-catalog-residual` around `10:00Z`, `composer-icons-geometry-residual` at `10:03:12Z`, then `memory-base-light` at `10:06:52Z`; see `runtime-lock-contention.json`). The lock was not stolen, no product process tree was started, and no screenshot was captured (`screenshots/STATUS.json`, `logs/runtime-capture.log`). Launch time and screenshot time are therefore empty. This blocks live visual confirmation but not the deterministic static residuals below: the row-geometry defect follows directly from contradictory layout construction, and every host-integration defect is an absence in exact source.

## Passes

1. **Dictionary parity passes.** `sidebar-files-locale-diff.json`: 8 locales × 53 keys on both sides, 424 keys per side, zero missing/extra/mismatched entries.
2. **No currently renderable raw locale key passes.** `rendered-key-scan.json`: zero missing dictionary keys for direct and dynamic renderable keys. The raw-key fallback exists (`locales.rs:986`) but is not reachable for currently renderable keys in the shipped complete dictionaries.
3. **fleet45 two-second polling trigger remains fixed.** `integration-wiring-scan.json` finds no `from_secs(2)`/`start_workspace_polling`; watcher-driven refresh remains.
4. Exact source/oracle extraction and mechanical comparison completed without using mutable branch state.

## Residual defects (15)

See `defects.json` for machine-readable detail and reproduction steps. Short matrix:

| ID | fleet45 overlap | Exact-candidate evidence |
|---|---|---|
| D1 | residual | `view.rs:218-250`; byte-length `key.len()==1` typing gate rejects non-ASCII/IME input, unlike oracle native `<input type="search">` at `FileNavigator.tsx:363-374`. |
| D2 | residual | `view.rs:771-806` implements empty-filter hints and `controller.rs:240-242` exposes state, but exact scan finds zero `set_search_omissions` in `main.rs`; empty result lacks hidden/excluded/ignored explanation. |
| D3 | residual | `workspace_files.rs:622` merges `result.incomplete` into `truncated`; no `set_search_incomplete` host call. Oracle independently renders `search.incomplete` (`FileNavigator.tsx:139`, `search.ts:117-119`). |
| D4 | residual | `main.rs:10190` writes raw search errors to `workspace_error`, rendered at `16275`; no `set_search_failure` or `RetrySearch` host wiring, so localized retry UI at `view.rs:736-769` is unreachable. |
| D5 | residual/changed | `main.rs:14093` still hardcodes dock tab title `Files`; oracle uses localized `type.label` (`definition.tsx:30`). fleet45 mutation-menu literals remain stale evidence because exact quoted literals are absent. |
| D6 | residual | `view.rs:932-999` and `controller.rs:14-24,214-224` define per-directory states, but scan finds no host wiring; `workspace_files.rs:518-668` collapses directory errors/truncation. Oracle preserves per-level state (`workspace-tree.ts:89-120`). |
| D7 | residual | `main.rs:11308-11314` still models unresolved as `None` then renders the normal navigator at `16285`; no `noWorkspace` key use. Oracle renders localized `noWorkspace` at `FilesBody.tsx:67`. |
| D8 | residual | `view.rs:686-690,990-1004` counts only file rows; oracle count is `answer.value.matches.length` including directory matches (`face.ts:535`). |
| D9 | residual/latent | `locales.rs:948-986` always falls back active→en→zh and sequentially replaces placeholders; oracle uses declared fallback chain plus English and single regex substitution (`index.ts:356-377,470-487`). Complete dictionaries make this latent today. |
| D10 | residual | `view.rs:842-861` uses flat rows with `pl(10 + depth*22)` while rounded hover/selected fill begins at the full row x-origin; oracle nested `ul.level` shifts the child row/fill itself (`FileTree.tsx:237`, `FileTree.module.css:8-11`). |
| D11 | residual | `model.rs:64-112,252-276` uses scalar lowercase ordering. Probe: oracle `[ä,é,e,file2,file10,z,中]`, candidate transcription `[e,file2,file10,z,ä,é,中]`; `order_matches_oracle=false`. |
| D12 | residual | `workspace_files.rs:426-440,518-668` hand-walks entries, treats symlinks as file leaves, hardcodes 20,000/500 caps, applies literal root `.gitignore` only, no timeout/cancellation, merged incomplete. Oracle uses packaged ripgrep with native ignore/timeout/cancellation (`search.ts:1-18,44-120`). Fresh rg probe emits `real.txt` but not `link.txt`. |
| D13 | residual | `view.rs:682-714` can paint pending, but scan finds no `set_search_pending` in `main.rs:10151-10201`; oracle sets pending and `aria-busy` (`store.ts:438-447`, `FileNavigator.tsx:393-404`). |
| D14 | residual | `model.rs:119-129` calculates ranges in lowercased UTF-8 bytes; `view.rs:917-928` slices the original string. Probe for `İx.txt` query `i` gives byte range `[0,1]`, invalid boundary, `panic_if_sliced=true`; oracle uses Unicode-aware regexp (`search-tree.ts:61-74`). |
| D15 | changed residual | `main.rs:10059` sets root loading on refresh and `view.rs:741-742` replaces rows with loading; oracle preserves ready entries while marking refresh (`store.ts:326-336`). The fleet45 every-two-second trigger remains fixed. |

## Reproduction index

Detailed reproduction steps are embedded per defect in `defects.json`. Highest-signal quick reproductions:

1. Type `空` or `é` in Files search: nothing is appended (D1).
2. Search a term present only in `.hiddenmatch.txt` while hidden files are off: bare “No matches”, no omission explanation (D2).
3. Remove or deny the workspace root and search: raw header error, no localized retry (D4).
4. Expand `nested/inner`, hover/select `beta.rs`: fill starts at the flat row’s full-width x-origin instead of nested indent (D10).
5. Create `İx.txt`, search ASCII `i`: invalid UTF-8 highlight range/panic risk (D14).

## fleet45 classification summary

- **Residual unchanged:** D1, D2, D3, D4, D6, D7, D8, D9, D10, D11, D12, D13, D14.
- **Residual but changed/partially implemented:** D5, D15.
- **Fixed narrow subpart:** fleet45 D15's every-two-second polling trigger remains fixed; the underlying refresh loading replacement is still residual.
- **Stale evidence:** fleet45 hardcoded mutation-menu literals (`New file`, `New folder`, `Rename`, `Delete`) remain absent because that menu shape changed; this is not evidence of fixed localization because active hardcoded copy remains.
- **New at fleet52:** none.

## Constraint compliance

No product source was edited; no commit/push/PR; no branch switch; no cargo build/test suite/dependency install/worktree; no runtime state, binary, target directory, node_modules, or payload cache copied to artifacts. Temporary extraction/probe directories are cleaned after artifact generation.

cleanup_completed_at=2026-11-29T10:07:56Z  
removed_temp=`/tmp/dsh52-wsl-src`, `/tmp/dsh52-wsl-oracle`, `/tmp/dsh52-rgprobe`, `/tmp/dsh52-scan.py`, transient lock-error files
