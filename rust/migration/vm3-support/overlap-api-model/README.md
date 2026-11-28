# overlap-api-model: api/model overlap reconciliation

Read-only reconciliation analysis for original lane `devin/lane-api-model` and the support scopes carved out of that lane. No production files, crate manifests, ownership files, or git refs were modified. No Rust compilation was run.

## Inputs and visibility limits

Analyzed rewrite refs in `/Users/devin/repos/deepseek-harness-gpui`:

- common implementation base: `523892642c4e59f0cf62cba89a390bd59cd19aed` (`Define eight full rewrite lanes`)
- original lane: `origin/devin/lane-api-model` = `6a3eb7fa64eb0faaebaef6a136174c38ae1a6936`
- visible LLM/Typert support branch: `origin/devin/support-llm-typert` = `23016aadc765f3f46acc17003e00cef72dd09e2a`
- TypeScript oracle worktree: `/Users/devin/repos/deepseek-harness`

Visibility gaps are material:

- Ownership snapshot records `devin/vm1-api-surface` at `07e43aaa54b5ec803acc8f1c6e67d2ef8906c415`, but neither the ref nor object is present in the visible repository.
- Ownership snapshot records `support-llm-typert` at `f1af6506089df22a38506cd62a7eec43ea6aed23`, but that object is also absent. The visible pushed ref `23016aadc765f3f46acc17003e00cef72dd09e2a` was therefore analyzed.
- Because vm1 uses local commits only, statements about `vm1-api-surface` implementation content are necessarily incomplete.

## Scope ownership facts

The api-model lane has 24 reassigned support scopes:

- 13 scopes owned by `support-llm-typert` (LLM providers/core plus Typert), totaling 26,750 oracle LOC.
- 11 scopes owned by `vm1-api-surface` (API surface, account, ACP, attachment-local, host web/open-in-app, SDK client/server), totaling 16,079 oracle LOC.

`lane-api-model` changed exactly 9 files inside reassigned scopes, matching the ownership report:

- 7 files in `rust/crates/llm/llm/src/units/u085a`: `assembler.rs`, `call_config.rs`, `content.rs`, `error.rs`, `message.rs`, `retry.rs`, `types.rs`
- 2 files in `rust/crates/sdk/client/src/units/u011b`: `README.md`, `mod.rs`

The visible `support-llm-typert` branch changed 21 files inside reassigned scopes: 9 files in `u085a` plus one `mod.rs` in each of its 12 other scopes. `lane-api-model` did not change those 12 other support-llm scopes or any vm1 scope other than SDK client.

## Exact file overlap

Strict same-path implementations in both visible branches are exactly these five files:

- `rust/crates/llm/llm/src/units/u085a/assembler.rs`
- `rust/crates/llm/llm/src/units/u085a/content.rs`
- `rust/crates/llm/llm/src/units/u085a/error.rs`
- `rust/crates/llm/llm/src/units/u085a/message.rs`
- `rust/crates/llm/llm/src/units/u085a/types.rs`

None is byte-identical. Additional semantic overlap exists but not at the same path:

- lane `retry.rs` versus support `retry_policy.rs`
- lane `call_config.rs` versus call-config pieces inside support `runtime.rs`

SDK client is only a confirmed lane overlap with an owned support scope, not a confirmed dual implementation: lane has `u011b/README.md` and `u011b/mod.rs`; the visible support-llm branch does not implement them, and vm1's implementation is unavailable.

## Verified behavioral divergences

Line numbers refer to the analyzed refs above and are machine-extracted in `overlap_report.json`.

1. **Lane u085a is inert as committed.** Lane `rust/crates/llm/llm/src/units/u085a/mod.rs` is still the generated placeholder at lines 1-3, so its seven sibling files are not declared as Rust modules. Support `u085a/mod.rs` declares and re-exports implementation modules starting at line 3.
2. **Support is broader but still partial.** Support uniquely has `assistant_stream.rs` (`expand_assistant_stream` line 337), `runtime.rs` (`LlmAdapterRegistry` line 133, `prepare_call` line 518), and request-image helpers (`required_image_offload` line 495). Lane has neither runtime nor assistant-stream files. The oracle's full service is `packages/llm/llm/src/index.ts` `LlmRuntime` line 336; support runtime is only a partial adapter registry/preparation layer.
3. **Lane is closer for merge-extensible durable vocabulary.** Oracle content/finish maps are merge-extensible at `packages/llm/llm/src/types.ts` lines 144 and 163; message sources are merge-extensible at `packages/llm/llm/src/message.ts` line 135. Lane preserves unknown content/finish values (`types.rs` lines 105 and 209) and raw message-source JSON (`message.rs` line 52). Support uses closed serde enums (`types.rs` line 86) and `MessageSource::Other` (`message.rs` line 61), which drops unknown source payload details.
4. **Lane is closer for notice-summary length.** Oracle `boundContextSummary` uses JavaScript `length`/`slice` semantics at `packages/llm/llm/src/message.ts` lines 154-158 (UTF-16 code units). Lane implements UTF-16-aware bounding at `message.rs` line 14. Support counts Unicode scalar values with `chars()` at `message.rs` line 12.
5. **Support hides assembler failures on one path.** Lane `BlockAssembler.blocks()` is fallible at `assembler.rs` line 133, matching the oracle's throwing behavior. Support has fallible `try_blocks()` at line 189, but `blocks()` uses `unwrap_or_default()` at line 185 and `message()` calls `blocks()` at line 229, so an unknown open block can become an empty assistant message rather than an error.
6. **Support is closer for provider wording classifiers.** Support ports the oracle's regex-shaped context/quota classifiers in `error.rs` line 126; lane uses broader substring heuristics at line 99. Oracle classification starts at `packages/llm/llm/src/error.ts` line 141. Neither Rust file is a complete port of oracle `errorChain`/`isHarnessError` behavior (`error.ts` line 175).
7. **Retry policy overlaps with incompatible shapes.** Lane `retry.rs` models the oracle's nested mode/backoff shape and enforces `MAX_TIMER_DELAY_MS` (`retry.rs` lines 7 and 105). Support `retry_policy.rs` flattens options (`RetryPolicyOptions` line 23) and its resolver (line 91) lacks the oracle's timer upper bound from `packages/llm/llm/src/retry-policy.ts` lines 85-86 and 155-202.
8. **Call configuration is split.** Lane has `LlmCallControls` line 7, `ConfigureCall` line 33, adapter-default flags, equality helpers, and loop-request marking in `call_config.rs`. Support only has `LlmCallConfig` and equality embedded in `runtime.rs` line 48, with no control-selection callback surface. Oracle definitions begin at `packages/llm/llm/src/call-config.ts` line 15.
9. **Attachment/file/image behavior is complementary.** Lane ports the attachment access bridge at `content.rs` line 19 and uses attachment-crate reference types. Support omits that bridge and duplicates attachment-shaped types locally, but uniquely implements request-image budget helpers (`content.rs` lines 444, 495, 518; oracle `request-images.ts` lines 26, 77, 98). Support `prepare_call` currently passes `project_files_to_text(&options.messages, |_| None)` at `runtime.rs` line 530, so file handles always report that no readable path is available.
10. **Tool-history reset ordering differs in both.** Oracle `rebaseAdditionOnlyHistory` preserves JavaScript `Map` insertion order (`packages/llm/llm/src/content.ts` line 345). Lane sorts reset baseline tools by name (`content.rs` line 291); support collects `HashMap` values (`content.rs` line 299), which is not insertion ordered.
11. **Lane SDK client is a partial seed, not the oracle surface.** Lane `u011b/mod.rs` implements launch resolution (line 86), notification subscription state (line 118), and a small `RunResult` shape. Oracle SDK client also has `DeepSeekHarness` (`packages/sdk/client/src/api.ts` line 22), `HarnessSession` line 229, and full `HarnessClient` (`client.ts` line 192). Lane's own README says subprocess spawn/dispose and request-correlation integration remain.

## Which branch appears more complete

This is an inference from the verified evidence, not a compile/test result:

- **For `u085a` and the LLM/Typert support domain, `support-llm-typert` is the better merge base.** It is wired through `mod.rs`, covers assistant streaming and adapter/runtime scaffolding, and implements all 12 other assigned provider/Typert scopes that lane did not touch.
- **Support is not strictly more oracle-complete in every behavior.** Lane contains important oracle-faithful details absent or regressed in support: unknown/extension preservation, raw message-source fidelity, UTF-16 summary bounding, fallible assembly visibility, branded ID types, nested retry shape and timer bound, attachment access bridging, standalone call-control vocabulary, and several inline tests.
- **For SDK client `u011b`, completeness cannot be decided from visible refs.** Lane is the only visible implementation but is explicitly partial. The authoritative vm1 implementation may already supersede it; its object must be obtained before integration.
- **For all non-overlapping scopes there is no reconciliation choice.** Support-llm scopes outside u085a should come from support-llm; vm1 scopes should come from vm1.

## Merge/reconciliation plan

1. Start `u085a` reconciliation from `support-llm-typert`, including its `mod.rs` wiring, `assistant_stream.rs`, `runtime.rs`, request-image helpers, provider crates, and Typert crates.
2. Do not copy lane u085a files wholesale. Cherry-pick behavior into the support structure:
   - preserve unknown content/finish/source extension data without losing typed known variants;
   - port lane's UTF-16 summary bounding;
   - make assistant-message assembly failure visible rather than empty-message-producing;
   - reconcile branded IDs with Rust cross-boundary typing while preserving oracle wire strings;
   - merge lane retry validation/timer bounds into the support-owned `retry_policy.rs` name;
   - expose lane-style call controls, `ConfigureCall`, adapter-default flags, and equality through one canonical call-config surface;
   - restore the attachment-store access bridge and wire real file/image path resolution into `prepare_call`;
   - port lane's inline tests after adapting them to the reconciled API.
3. Fix tool-history reset ordering to oracle insertion order; choose neither lane's alphabetical sort nor support's hash-order collection.
4. Treat support `runtime.rs` as scaffolding, not completion of oracle `LlmRuntime`: configurable-provider directory, retry-policy capture, discovery registration, remote discovery, call-default materialization, image pricing/targeting, and full one-shot preparation semantics still need owner implementation or explicit scope confirmation.
5. Before touching `sdk/client/u011b`, obtain the vm1 local commit `07e43aaa54b5ec803acc8f1c6e67d2ef8906c415` and perform a three-way comparison against base and lane. If vm1 has no fuller implementation, lane's files are the only visible seed but remain incomplete relative to the oracle API/client surface.
6. Let the orchestrator resolve manifest and lockfile deltas under its ownership. In particular, lane adds `dsh-attachment-attachment` to `rust/crates/llm/llm/Cargo.toml`, while support adds `async-trait` and `regex`; these are reconcilable but outside this lane's permitted edit surface.

## Artifacts

- `overlap_report.json` — machine-readable scope matrix, blob hashes, line counts, public symbols, citations, findings, visibility gaps, completeness assessment, and merge plan.
- `file_matrix.csv` — compact per-scope changed-file matrix.
- `validate_overlap.py` — self-contained read-only validator used to regenerate both outputs.

Validation performed here:

```sh
python3 -m py_compile rust/migration/vm3-support/overlap-api-model/validate_overlap.py
python3 rust/migration/vm3-support/overlap-api-model/validate_overlap.py
```

The script completed successfully and reported 24 scopes. It performs only read-only `git` inspection and file writes inside this owned directory.
