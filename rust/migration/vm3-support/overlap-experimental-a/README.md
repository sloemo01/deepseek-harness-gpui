# Overlap reconciliation: experimental-a

Read-only validation lane. No production implementation, crate manifest, migration ownership file, or git state was changed.

## Inputs and limits

Verified inputs:

- Broad lane: `origin/devin/lane-experimental-a` in `/Users/devin/repos/deepseek-harness-gpui`, head `d83e2ba7425f783bd6227f29b93aabf9817333c3`.
- Ownership snapshot: `rust/migration/vm3-support/ownership/dsh-ownership-report.json`, `lanes.json`, and `shared-support-assignments.json`.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness`.
- Machine-readable detail: [`overlap-report.json`](overlap-report.json).
- Read-only consistency checker: [`validate_overlap.py`](validate_overlap.py) (syntax-checked only; not executed here).

Important limit: direct support-implementation comparison is **not possible** for the 14 exact overlaps in this VM. No remote ref is visible for any support lane that owns one of those files. The `vm1` head object `11b690809265bc02b50f6e292a51bba4e64243bd` is present, but `git show --stat` shows it only expands `rust/migration/shared-support-assignments.json`; it is not implementation content. Therefore, behavioral comparison below is between the broad lane and the TypeScript oracle/scope assignments, not between the broad lane and unavailable support working copies.

## Verified scope facts

- Ownership snapshot marks `experimental-a` completed, with 83,474 original LOC: 82,834 reassigned to support, 640 retained residual, 0 baseline-complete.
- 45 package entries were reassigned to seven support lanes. The lane diff visibly touches only 14 of those entries/scopes (12,291 oracle LOC, 14.8%). 31 reassigned entries (70,543 oracle LOC) have no visible lane `mod.rs` change.
- The ownership report's exact overlap list contains 14 files. Those are precisely the files analyzed row-by-row below and in `overlap-report.json`.
- The lane's retained residual set has 10 entries, but only 8 have a changed `mod.rs` in the observed lane diff. No `mod.rs` change is visible for:
  - `rust/crates/experimental/session-title-all-prompts-llm/src/units/u081a`
  - `rust/crates/experimental/webhook-github/src/units/u069c`
- The lane diff observed here contains 37 Rust-area paths, while the ownership report says 36 changed files. This is a count-basis discrepancy, not evidence of an extra overlap: the observed list includes `rust/Cargo.lock`, Cargo manifests, and `rust/migration/lanes.json`.
- No compilation or test result is claimed. Per lane constraints, no cargo build/check was run.

## Exact overlapping files and reconciliation assessment

| Overlapping lane file | Support owner | Assessment | Merge guidance |
|---|---|---|---|
| `rust/crates/experimental/computer-use-cua-driver-mcp/src/units/u073a/mod.rs` | `support-experimental-cua-voice-browser` | **Partial.** Only config/process planning (`plan_cua_driver_mcp`, lane lines 65-89). The oracle's plugin identity/injection and lifecycle are absent (`packages/experimental/computer-use-cua-driver-mcp/src/index.ts` lines 15-18, 53-72): no exclusive `computerUse` reservation, child activation, rollback/disposal ordering, or discovery await. | Support implementation wins. Salvage only pure validation if the owner deliberately keeps that split. |
| `rust/crates/experimental/forge-bundle/src/units/u083a/mod.rs` | `support-experimental-forge-backends` | **Aligned but trivial.** Oracle `src/index.ts` lines 1-2 is `export {}`; lane is documentation-only composition glue. | Low semantic conflict, but support-owned file remains canonical. |
| `rust/crates/experimental/session-inspector/src/units/u068b/mod.rs` | `vm1-experimental-inspector` | **Partial pure-model port.** Covers JSON-oriented preview/label/raw JSON/table/filter/layout fragments. Missing scoped chat-node, session-log, UI components, tab registration, and live-object inspection. `inspector_object_label`/`raw_json` (lane lines 90-122) handle only `serde_json::Value`; oracle `object-value.ts` lines 36-99 inspects live Maps/Sets/class instances/accessors and `raw-json.ts` lines 3-43 handles circular references, Map/Set, and bigint. | Support implementation wins. Lane table/filter/layout code is reference material only after parity review. |
| `rust/crates/experimental/timeline/src/units/u053a/mod.rs` | `vm1-experimental-webworker-timeline` | **Partial, cross-unit contaminated, and divergent.** Lane implements `patch_tasks`/`measure_all`/priority logic (lines 172-554), but ownership assigns `reports.ts`, `storage.ts`, and `tools.ts` to `u053a` (`shared-support-assignments.json` lines 3416-3418) while `tasks.ts` belongs to `u053b` (line 3464). Lane lacks `TimelineStorage` (`storage.ts` line 62), `installReports` (`reports.ts` line 72), `installTools` (`tools.ts` line 41), durable append/projection/call-id idempotency, and scoped client UI behavior. | Do not merge wholesale. Split any task-domain salvage into the correct unit/owner decision; implement actual `u053a` storage/report/tool/UI scope independently. |
| `rust/crates/experimental/worktree/src/units/u079b/mod.rs` | `support-experimental-cua-voice-browser` | **Partial and divergent.** Local Git helper sketches exist, but no service registration/config, working-directory movement, exit, session record writes, cancellation, sandbox authority, phase callbacks, restore implementation, removal inspection, or archive reclamation. Projection and naming are oracle-incompatible (details below). | Do not merge as implementation. Mine only error/type vocabulary after correcting oracle semantics. |
| `rust/crates/util/brand/src/units/u080b/mod.rs` | `support-test-support-util` | **Aligned candidate.** Rust marker wrappers preserve primitive serde/display/ordering behavior appropriate to compile-time-only TS brands. | Candidate salvage, subject to owner review. |
| `rust/crates/util/code-language/src/units/u073c/mod.rs` | `support-test-support-util` | **Aligned candidate.** The flattened 115-extension table is exactly equal to the oracle table; `validate_overlap.py` checks this. | Strong salvage candidate after independent behavioral tests. |
| `rust/crates/util/deque/src/units/u082b/mod.rs` | `support-test-support-util` | **Aligned core with additive API.** Core queue behavior maps to `VecDeque`; `pop_back`, `front`, `back`, and iterators are additive. | Candidate salvage for core behavior. |
| `rust/crates/util/file-drag/src/units/u067c/mod.rs` | `support-test-support-util` | **Partial with a verified defect.** Missing `DesktopFileDrag` operations (`prepare`/`cancel`/`start`/`release`, oracle lines 27-41). Also, lane `compatible_extension` prefixes a dot (lines 90-93) before comparing against dotless `mime_guess` extensions, so compatible alternate suffixes such as `.jpeg` are not preserved as oracle lines 53-59 require. | Do not merge filename logic without fixing extension comparison; complete/delegate native operations explicitly. |
| `rust/crates/util/home-paths/src/units/u075b/mod.rs` | `support-test-support-util` | **Mostly aligned.** Core home resolution, tilde expansion, category paths, display labels, and watch-path canonicalization are present. API shape necessarily differs around TS overloads such as `dshCachePath`. | Candidate salvage after owner review of API adaptation and platform home fallback. |
| `rust/crates/util/lazy-require/src/units/u077b/mod.rs` | `support-test-support-util` | **Partial adaptation, not oracle-complete.** Oracle `createLazyRequire(specifier,parentURL)` binds caller-relative CommonJS resolution (oracle lines 13-23); lane only caches caller-provided zero-argument loaders (`LazyRequire`, lines 11-65). Concurrent Rust callers may also both run a loader because the code manually checks then sets `OnceLock` (inference, lines 34-55). | Treat as design input, not a complete port. |
| `rust/crates/util/output-retention/src/units/u083b/mod.rs` | `support-test-support-util` | **Aligned candidate.** Item/text retention, byte-bounded memory behavior, UTF-8 cut trimming, exact omission accounting, notices, and surrogate-safe truncation closely mirror oracle `packages/util/output-retention/src/index.ts`. | Strong salvage candidate, but support owner still needs focused edge-case tests. |
| `rust/crates/util/time/src/units/u078b/mod.rs` | `support-test-support-util` | **Small partial fragment with critical API/semantic divergence.** Missing Cron, RRule, recurrence, `resolveLocalInstant`, `formatFourDigitYearInstant`, and real timezone canonicalization. Details below. | Do not merge as time implementation; re-port missing families and fix parser semantics before any salvage. |
| `rust/crates/util/values/src/units/u079c/mod.rs` | `support-test-support-util` | **Partial and divergent.** Missing `refresh`/`invalid`, `LengthReadOptions`, `deepFreeze`, and `WeakMapWithValues`; streaming string length/value semantics differ. Details below. | Do not merge as values implementation. Port oracle partial-json semantics first. |

## Highest-risk divergences

These are verified facts unless explicitly marked inference.

1. **Timeline ordering and validation drift**
   - Lane uses `BTreeMap` (`u053a/mod.rs` lines 186-190) and returns `into_values()` at line 399, so task order becomes lexicographic. Oracle `tasks.ts` line 51 uses insertion-ordered `Map`.
   - Lane note checks use empty-string tests at lines 227-249; oracle lines 70-81 trim whitespace, so lane accepts whitespace-only notes.
   - Lane `patch_tasks` signature lines 172-177 has no `source` parameter. Oracle lines 43-49 accept `source: 'edit' | 'checkpoint'`, and line 80 applies the reason requirement only for edits.
2. **Worktree projection/name/fetch incompatibility**
   - Lane invents `plugin:worktree/exited` and `plugin:worktree/restored` records and stores one current entered checkout (`u079b/mod.rs` lines 149-190). Oracle projection state is `created` plus `entered` arrays and `inheritedEventCount` (`projection.ts` lines 38-42), folded at lines 79-96; no exited/restored record types exist.
   - Lane generated names use caller-supplied 8 random hex digits and filter any leading hex chars (`u079b/mod.rs` lines 230-242; test expects `dsh-550e8400-abcdef12`). Oracle extracts the first UUID and appends 4 random hex digits (`name.ts` lines 6-20).
   - Lane fetch logic (`u079b/mod.rs` lines 419-452) does not validate configured remotes and uses only `--no-tags`. Oracle `fetchRemoteBranch` validates the longest configured remote and uses `--quiet --no-tags --no-recurse-submodules --no-write-fetch-head --no-auto-maintenance --end-of-options` (`index.ts` lines 500-514).
   - Lane `enter_worktree` compares only `path.file_name()` (`u079b/mod.rs` lines 548-564). Oracle treats `name` as a relative pool path, records entry, and changes working directory (`index.ts` lines 228-252, 373-393).
3. **Time API inversion and parser mismatch**
   - Lane implements `four_digit_year_epoch(epoch)->Option<epoch>` and `is_four_digit_year_instant(text)->bool` (`u078b/mod.rs` lines 295-306). Oracle implements `fourDigitYearEpoch(text)->InstantResult` and `isFourDigitYearInstant(epoch)->bool` (`instant.ts` lines 229-247).
   - Lane accepts `-00:00` because lines 276-291 check only numeric ranges; oracle rejects negative zero at `instant.ts` lines 210-218.
   - Lane `canonical_client_time_zone` lines 308-328 is lexical only. Oracle `canonicalizeTimeZone` resolves through platform time-zone data and returns the canonical zone (`instant.ts` lines 275-290).
4. **Values streaming semantics mismatch**
   - Lane counts Unicode scalar values with `.chars()` (`u079c/mod.rs` lines 250-264). Oracle contract is decoded UTF-16 length/prefix units (`partial-json.ts` lines 239-257, implementation lines 334-345).
   - Lane `value()` can return strings (`u079c/mod.rs` lines 166-178, 267-270). Oracle `value()` is explicitly non-string-only (`partial-json.ts` lines 284-290, 385-390).
   - Lane has no remembered-read `refresh()` or `invalid` bit; oracle has them at `partial-json.ts` lines 137-141 and 177-195.
5. **Mis-scoped webworker implementation outside the exact-overlap list**
   - The lane writes 539 lines into `rust/crates/experimental/webworker-runtime/src/units/u052c/mod.rs`, while canonical `u052b/mod.rs` remains a placeholder.
   - Lane `u052c` lines 1-7 say it implements `storage/tar.ts`, `storage/image-gzip.ts`, `transport/frames.ts`, and `transport/synthetic-http.ts`. Those files are assigned to `rust/crates/experimental/webworker-runtime/src/units/u052b` under `vm1-experimental-webworker-timeline` (`shared-support-assignments.json` lines 3371-3396).
   - `u052c` is not a lane target in `lanes.json`. This is a semantic overlap even though it is not one of the report's 14 path-exact overlaps.

## Merge/reconciliation guidance

1. **Do not merge `devin/lane-experimental-a` wholesale.** It is exploratory and incomplete relative to the reassigned scope set.
2. **Support `target_scope` owners are authoritative.** For every one of the 14 exact overlaps, the support-owned version must be the base. The lane file can only be reference input.
3. **Triage by risk:**
   - Low-risk salvage candidates: `brand`, `code-language`, `deque`, `home-paths`, `output-retention`, and trivial `forge-bundle`.
   - Partial/design-input-only: `computer-use-cua-driver-mcp`, `session-inspector`, `lazy-require`.
   - Do not merge without correction/re-port: `timeline`, `worktree`, `file-drag`, `time`, `values`.
4. **Handle the webworker misplacement explicitly.** Either discard `u052c` or have `vm1-experimental-webworker-timeline` review and reapply any useful pieces into canonical `u052b`; do not treat `u052c` as owned implementation output.
5. **Separate non-scope files.** Cargo manifests, `rust/Cargo.lock`, and `rust/migration/lanes.json` require orchestrator-level dependency/workspace reconciliation. This lane did not edit or validate them.
6. **Required validation before canonizing any salvage:** focused Rust behavior tests against oracle cases for exact edge behavior, plus a compile check owned by the integration lane. No such compile/test signal exists here.

## Fact/inference boundary

Everything in `overlap-report.json` is marked per-divergence as `verified` or `inference`. The only inference labeled in this report is the possible concurrent loader race in `lazy-require`; all other divergence statements are direct comparisons of visible source text, ownership mappings, or git diff output.
