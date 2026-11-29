# fleet45 thinking-rows-residual validation evidence

Lane: `thinking-rows-residual`  
Candidate: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation`, central028 integration)  
Oracle: TypeScript/React at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Result: **FAIL — 9 residual defects, 0 relevant fleet44 defect fixed outright; 5 supporting passes**  
Generated: 2026-11-29T06:24Z

## Verdict

The exact candidate still does not implement oracle-equivalent thinking/running rows, shimmer, elapsed behavior, or paragraph/state transitions. The decisive evidence is exact-commit static and mechanical evidence, not hand-waved similarity. Pure text preparation and elapsed/footer helper logic pass mechanically, and the whale source bytes are identical, but production integration still loses or misrepresents the state needed for the oracle visuals.

Fleet44 conclusions were revalidated rather than copied: `relevant-source-hash-comparison.json` shows the relevant UI files are byte-identical between fleet44 baseline `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` and this candidate, while `main.rs` changed only through unrelated additive model-picker wiring. Therefore all nine relevant findings remain **residual**; several are marked “partially changed” because surrounding code moved or partial chrome improved, not because parity was achieved.

## Exact-source provenance

- Candidate source was read with `git show 94dca89161d346718661593dcac0d0b06be36273:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable checkout was not used as authority.
- Oracle files were read from clean `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Full small excerpts: `candidate-source-excerpts.txt`, `oracle-source-excerpts.txt`.
- Mechanical helper corpus: `mechanical_compare.py`, `mechanical_compare.log`, `mechanical-pure-helper-results.json`.
- Structural negative checks: `static-structural-checks.json`.
- Pass/fail matrix with oracle and candidate file/line references: `pass-fail-matrix.json`.
- Commands and timestamps: `commands.txt`, `static-provenance.txt`, `validation-started-at.txt`.

## Defect summary

Detailed reproduction and exact references are in `pass-fail-matrix.json`; concise classifications:

| id | classification | severity | surface |
|---|---|---:|---|
| D1 | residual | major | Streaming Think rows cannot enter running state: flat `Row::Reasoning` has no running bit, projection drops row status, and `transcript.rs:1629` hard-codes `running=false`. |
| D2 | residual, partially changed | major | Think shimmer/chrome/clipping/typography are not oracle-equivalent: opacity pulse rather than opposed translated masks, no collapsed hover chevron, ellipsis rather than streaming fade/clip, fixed body geometry. |
| D3 | residual | major | Nested Think disclosure state survives parent Turn folding; no oracle `disclosureReset` generation equivalent. |
| D4 | residual, partially changed | major | Stopped/failed processes lack always-open invariant; older terminal-error turns can hide process rows with no reopen control. |
| D5 | residual, partially changed | major | Running status uses non-oracle shimmer, no tabular elapsed numerals, unconditional divider. |
| D6 | residual | major | Elapsed keeps advancing from wall-clock `Utc::now`; no disconnected/paused freeze equivalent. |
| D7 | residual | major | Byte-identical whale APNG is passed to GPUI PNG decoding, which yields only one frame; whale remains static. |
| D8 | residual | major | Presentation policy (`verbose/no-fold`, folded replies, collapse timing, generation/interleaving policy) is not consumed by the flat transcript pipeline. |
| D9 | residual | minor | Footer micro-transitions and shared shimmer primitive are not oracle-equivalent. |

## Passing/narrow parity evidence

1. `P1`: pure reasoning paragraph/signature preparation matches the oracle corpus: 5,911 paragraph cases plus signature cases, zero mismatches (`mechanical-pure-helper-results.json`).
2. `P2`: duration fragments and closed-turn footer label decision match the mechanical oracle corpus.
3. `P3`: whale asset bytes are identical (`apng-asset-comparison.json`), though integration is still defective as D7.
4. `P4`: closed footer numeric fragments use code font/tabular numerals in candidate `transcript.rs:917-964`; this does not extend to running elapsed.
5. `P5`: runtime manifest is exact-candidate and both binary hashes/sizes verify (`binary-verification.json`).

## Runtime evidence and limitations

Runtime used only `/Users/devin/dsh-fleet45-runtime/dsh-gpui` described by `/Users/devin/dsh-fleet45-runtime/build-manifest.json`:

- manifest candidate: `94dca89161d346718661593dcac0d0b06be36273`
- manifest built at: `2026-11-29T06:01:22.763363+00:00`
- `dsh-gpui` sha256: `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`
- valid probe launch: `2026-11-29T06:20:31.915182Z`
- screenshots: `2026-11-29T06:20:33Z` through `2026-11-29T06:20:54Z`
- lock: `/tmp/dsh45-runtime-lock` acquired before launch, owner/pid written, process tree killed, temporary `/tmp/dsh45-thinking-rows-residual` removed, lock released at `2026-11-29T06:20:56Z`.

The valid live NVIDIA NIM probe (`runtime-summary.json`, `runtime-actions.jsonl`, `runtime-session-events.jsonl`, `runtime-session-summary.json`) submitted the exact prompt and recorded an 11-event session. It completed in about 1.44 seconds, emitted only numbered text, and contained **no reasoning content/events**, so it could not visually validate Think rows. Post-submit screenshots were pixel-identical and showed a blank transcript region while the bottom status strip reported `1 turns 1 steps · 94 tok/s · 1.3K tok`; because this anomaly is outside the lane and was not isolated further, it is documented as a runtime limitation rather than counted as a ninth/tenth lane defect. Runtime visual evidence is therefore inconclusive; it neither weakens nor replaces the exact static proof of D1-D9.

Two additional interaction attempts are preserved for audit only:

- `runtime-attempt1-invalid/`: clicked the bottom composer location while the hero composer was centered; prompt never pasted.
- `runtime-attempt3-long-nosubmit/`: long prompt visibly pasted, but Enter did not create a session turn; session contained only the initial session event.

No secret value was written to artifacts. `NVIDIA_NIM_API_KEY` existed only in the child process environment. Raw session evidence copied is an 8,157-byte JSONL excerpt, not a runtime-state tree.

## Reproduction overview

Exact per-defect reproduction steps are embedded in `pass-fail-matrix.json`. In general:

1. Run a reasoning-capable turn in the oracle and candidate.
2. Observe streaming Think state, collapsed hover chrome, shimmer sweep, paragraph clipping, nested disclosure reset across parent Turn folds, stopped/failed process openness, running whale animation, elapsed behavior during disconnect, and policy changes.
3. The candidate behaviors are predetermined by the exact source paths above: running is unreachable in production reasoning rows, the shimmer primitive is opacity-only, elapsed is wall-clock, PNG is single-frame, and policy/disclosure generation state is absent.

## Artifact inventory

Small evidence only; no binaries, node_modules, target directories, payload caches, or extracted runtime trees were copied. Notable files:

- `result.json`, `pass-fail-matrix.json`, `static-structural-checks.json`
- `candidate-source-excerpts.txt`, `oracle-source-excerpts.txt`
- `mechanical_compare.py`, `mechanical_compare.log`, `mechanical-pure-helper-results.json`
- `binary-verification.json`, `runtime-analysis.json`, `runtime-summary.json`, `runtime-actions.jsonl`, `runtime-session-summary.json`, `runtime-session-events.jsonl`
- `screenshots/` plus audit-only `runtime-attempt*/`
- `fleet44-to-candidate-diff.txt`, `main-diff-fleet44-to-candidate.diff`, `relevant-source-hash-comparison.json`
- `apng-asset-comparison.json`, `gpui-img-frames-excerpt.txt`

No product source was edited, committed, pushed, or PR'd; no branch was switched; no cargo build/test suite/dependency install/worktree was run.
