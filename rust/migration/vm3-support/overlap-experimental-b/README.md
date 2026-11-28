# Overlap reconciliation: experimental-b

Read-only validation of `devin/lane-experimental-b` against the experimental-b scopes reassigned to support lanes. No production files were edited and no compilation was run.

## Inputs and refs

- Ownership snapshot: `rust/migration/vm3-support/ownership/dsh-ownership-report.json`, generated `2026-11-28T02:57:49.734247Z`.
- Target rewrite repository: `/Users/devin/repos/deepseek-harness-gpui`.
- Compared base: `origin/main` = `0d376f500048e17aebc1cd098b1e34ea8d4f93a0`.
- Compared lane: `origin/devin/lane-experimental-b` = `26cbb36671ab17fd21b20aa98ddc2ecfb755300c`.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness`, clean `master` checkout at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Line numbers below are in those exact refs/checkouts.

## Bottom line

`experimental-b` originally owned 49 package entries (83,472 oracle LOC). Ownership carving reassigned 36 entries (78,579 LOC) to seven support lanes and retained 13 residual entries (4,893 LOC) for the original lane.

At the compared ref, `origin/devin/lane-experimental-b`:

- replaces the placeholder in exactly **11** of the 49 scopes;
- all 11 are inside scopes now owned by **`support-test-support-util`**;
- implements none of the 13 scopes still retained by the original lane;
- leaves 25 reassigned scopes (75,980 oracle LOC) untouched;
- touches 27 files total under the relevant roots: 11 exact implementation-scope files plus 16 adjacent crate integration files.

The ownership report's `files_in_reassigned_support_scopes_count = 11` is still exact for the visible lane ref, even though the report's lane head (`796c8029...`) is not the currently pushed lane head (`26cbb366...`).

## Exact overlapping implementation files

These are the only files in the lane diff that are inside reassigned implementation `target_scope` directories. Every one is owned by `support-test-support-util`:

1. `rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs`
2. `rust/crates/util/atomic-write/src/units/u077b/mod.rs`
3. `rust/crates/util/chunked-list/src/units/u074c/mod.rs`
4. `rust/crates/util/crypto/src/units/u083b/mod.rs`
5. `rust/crates/util/error/src/units/u077b/mod.rs`
6. `rust/crates/util/launch-environment/src/units/u078a/mod.rs`
7. `rust/crates/util/package-manifest/src/units/u079b/mod.rs`
8. `rust/crates/util/ripgrep/src/units/u075b/mod.rs`
9. `rust/crates/util/text-search/src/units/u078a/mod.rs`
10. `rust/crates/util/timeout/src/units/u068c/mod.rs`
11. `rust/crates/util/workspace-path/src/units/u076c/mod.rs`

Adjacent lane files that are outside implementation scopes but are likely integration-merge collision points:

- `Cargo.toml`: `test-support/llm-mock-server`, `util/atomic-write`, `util/chunked-list`, `util/ripgrep`, `util/text-search`, `util/timeout`.
- `src/lib.rs`: `test-support/llm-mock-server`, `util/atomic-write`, `util/chunked-list`, `util/crypto`, `util/error`, `util/launch-environment`, `util/package-manifest`, `util/ripgrep`, `util/timeout`, `util/workspace-path`.
- Notably `rust/crates/util/text-search/src/lib.rs` is **not** changed and does not re-export `units::u078a::*` even though the unit implements `TextSearchIndex` (`rust/crates/util/text-search/src/units/u078a/mod.rs:329`).

## Support-scope carving and visibility

| support owner | carved experimental-b entries | oracle LOC | implementation ref visible here? | overlap with lane diff |
|---|---:|---:|---|---|
| `support-test-support-util` | 15 | 11,782 | no | 11 exact scope files |
| `support-experimental-forge-ui` | 1 | 13,224 | yes, `origin/devin/support-experimental-forge-ui` | none |
| `support-experimental-forge-backends` | 6 | 11,120 | no | unknown |
| `support-experimental-cua-voice-browser` | 9 | 8,006 | no | unknown |
| `support-experimental-liveshare` | 1 | 9,963 | no | unknown |
| `vm1-experimental-inspector` | 2 | 9,129 | no branch/ref | unknown |
| `vm1-experimental-webworker-timeline` | 2 | 15,355 | no branch/ref | unknown |

Only `origin/devin/support-experimental-forge-ui` is available as a support implementation ref in the target repository. Its 21-file diff has an empty intersection with the lane diff. The vm1 snapshot head hash `11b690809265bc02b50f6e292a51bba4e64243bd` is present only because it is the shared ownership-assignment commit (`Expand shared support lane assignments`); it is not evidence of a vm1 implementation commit. Therefore direct lane-vs-support behavioral comparison is possible only for forge-ui, where there is no file overlap.

## Verified behavioral divergences and gaps in the lane's overlapping implementation

Classification is deliberate: `verified` items have direct code evidence; `inference-risk` items are plausible parity risks that still need runtime case matrices.

### High severity

1. **Timeout watchdog misclassifies upstream cancellation — verified divergence.** The oracle says upstream cancellation reaches the iterator but “never shortens the wait” (`packages/util/timeout/src/index.ts:77`) and races only the iterator against timeout expiry (`packages/util/timeout/src/index.ts:163,174`). The lane races the work against cancellation of the fused token and returns the watchdog reason for any cancellation (`rust/crates/util/timeout/src/units/u068c/mod.rs:233,250`), while upstream cancellation is forwarded into that same token (`:304`).
2. **Ripgrep uses a forbidden PATH fallback — verified divergence.** The oracle states “No system executable or remote fallback is used” (`packages/util/ripgrep/src/index.ts:11`) and resolves `@vscode/ripgrep` (`:21`). The lane falls back to `PathBuf::from("rg")` (`rust/crates/util/ripgrep/src/units/u075b/mod.rs:82`) after documenting that fallback (`:60`).
3. **Mock forced resets are not wire-faithful — verified divergence.** The oracle destroys sockets (`packages/test-support/llm-mock-server/src/index.ts:453`) and closes all connections on shutdown (`:735`). The lane states that closing its channel is “indistinguishable … from a clean end” (`rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs:919`) and uses graceful shutdown (`:988`), so reset and stalled-close test semantics are absent.
4. **Mock route and request path behavior diverge — verified divergence.** The oracle accepts any POST path ending in `/v1/messages` (`packages/test-support/llm-mock-server/src/index.ts:672`) and records the actual path (`:667`). The lane registers only exact `/v1/messages` (`rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs:978`) and hardcodes `path` to that string (`:856`).
5. **Mock telemetry observer is absent — verified gap.** The oracle has `onEvent` (`packages/test-support/llm-mock-server/src/index.ts:153,189`) and `emit` (`:291`). The lane options struct starts at `rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs:132` but has no `on_event` field or emission path.
6. **Mock CLI is absent — verified gap.** The oracle includes `parseMockLlmCliArgs` (`packages/test-support/llm-mock-server/src/cli.ts:147`), `CONNECTION_REFUSED_BEHAVIOR` (`:16`), and a bin entry (`packages/test-support/llm-mock-server/src/bin.ts:9,28`). The lane crate contains only `Cargo.toml`, `src/lib.rs`, `src/units/mod.rs`, and the server unit file; no CLI parser, pseudo-behavior, binary target, or entrypoint exists.
7. **Text-search unit is not exported — integration gap.** `TextSearchIndex` exists at `rust/crates/util/text-search/src/units/u078a/mod.rs:329`, but `rust/crates/util/text-search/src/lib.rs` has no `pub use units::u078a::*;`, unlike the other utility crates changed by this lane.

### Medium severity

8. **`wrong_content_type` loses its distinguishing header — verified divergence.** The oracle uses `openSse(response, 'application/json')` (`packages/test-support/llm-mock-server/src/index.ts:538`). The lane groups the behavior with normal successes (`rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs:640`) and emits `text/event-stream` on the streaming response path (`:889,927`).
9. **Tool argument splitting is byte-based — verified divergence.** The oracle uses JavaScript string length/slice semantics (`packages/test-support/llm-mock-server/src/index.ts:457,460`). The lane uses byte length and byte slicing (`rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs:702,711`), which can split differently for non-ASCII valid JSON and can panic at a non-UTF-8 boundary.
10. **Atomic file-lock cancellation is absent — verified gap.** The oracle exposes `signal?: AbortSignal` (`packages/util/atomic-write/src/index.ts:203`) and checks it before/inside acquisition (`:268,288`). The lane `FileLockOptions` contains only `wait_ms` (`rust/crates/util/atomic-write/src/units/u077b/mod.rs:315,319`).
11. **Package-manifest port is skeletal — verified gap.** The oracle has stylesheet descriptor/context, bundle require, and module factory types (`packages/util/package-manifest/src/client-module.ts:10,24,34`). The lane's `DshClientModuleManifest` carries only `id`/`chunk` (`rust/crates/util/package-manifest/src/units/u079b/mod.rs:217`). Its serde defaults (`:15,52,115,133,169,178`) also weaken oracle-required manifest fields, and `LocalizedText` does not enforce the required English fallback in `packages/util/package-manifest/src/types.ts:44`.
12. **Launch-environment context integration is absent — verified gap.** The oracle exports `DSH_LAUNCH_ENVIRONMENT_KEY` and `launchEnvironmentOf` (`packages/util/launch-environment/src/index.ts:106,114`). The lane instead provides only `process_environment_snapshot` (`rust/crates/util/launch-environment/src/units/u078a/mod.rs:148`).
13. **Chunked-list validation requires an integration call — integration note.** The oracle exports schema-composed `chunkedListSchema` (`packages/util/chunked-list/src/index.ts:52`). The lane provides manual `validate_chunked_list` (`rust/crates/util/chunked-list/src/units/u074c/mod.rs:79`); serde deserialization alone does not enforce nonempty/max-64 chunks.
14. **Seeded random behavior order is a parity risk — inference-risk.** The oracle iterates `Object.entries` of an insertion-ordered object (`packages/test-support/llm-mock-server/src/index.ts:56,255`). The lane stores weights in `HashMap` (`rust/crates/test-support/llm-mock-server/src/units/u081b/mod.rs:146,195`) and iterates it (`:320`), so seed-compatible selection is not guaranteed.
15. **Fuzzy-search ordering parity is unproven — inference-risk.** The lane itself states that exact fuzzy numeric output differs (`rust/crates/util/text-search/src/units/u078a/mod.rs:13`) and implements a replacement scorer (`:220`). Tier ordering is claimed, but no oracle case matrix was run.

## Static completeness assessment of the 11 overlapping scopes

These assessments are static only; they are not compile or test results.

| scope | assessment |
|---|---|
| `test-support/llm-mock-server/u081b` | partial with material divergence: HTTP/SSE skeleton exists, but CLI, telemetry, reset, route/path, and content-type behavior are incomplete or wrong |
| `util/atomic-write/u077b` | partial/mostly core: atomic write and lock takeover substantially present; cancellation absent |
| `util/chunked-list/u074c` | mostly complete core, but checkpoint validation must be explicitly integrated |
| `util/crypto/u083b` | mostly complete by static inspection |
| `util/error/u077b` | adapted core; Rust struct cannot reproduce JavaScript subclassing shape exactly |
| `util/launch-environment/u078a` | partial; layer precedence present, composition/context seam absent |
| `util/package-manifest/u079b` | partial; schema invariants and client-module artifact surface incomplete |
| `util/ripgrep/u075b` | partial with material divergence in executable resolution |
| `util/text-search/u078a` | partial; implementation exists but crate-root export missing and ranking parity unproven |
| `util/timeout/u068c` | partial with material upstream-cancellation divergence |
| `util/workspace-path/u076c` | mostly complete by static inspection; no material oracle divergence verified |

## Merge and reconciliation guidance

1. **Do not treat `origin/devin/lane-experimental-b` as authoritative for the 11 overlapping scopes.** It is useful reference work, but it conflicts with the ownership carve-out and contains the verified divergences above.
2. **Preserve the lane branch as a comparison input; do not delete or overwrite it.** The ownership report explicitly warns that original lanes started before reassignment and overlapping work must be reconciled rather than discarded.
3. **Wait for or collect the real sparse support-lane implementation refs before final reconciliation.** In this repository only forge-ui is visible, and it has no overlap. The important `support-test-support-util` implementation is not visible here, so no support-vs-lane behavioral diff can honestly be made for the 11 overlapping files.
4. **Reconcile unit files one scope at a time against the TypeScript oracle, not by newest commit or line count.** For lane code to survive, at minimum fix or consciously re-scope: timeout upstream semantics, ripgrep packaged-resolution semantics, mock reset/shutdown transport, mock routing/path recording, mock telemetry/CLI, and text-search crate export.
5. **Merge adjacent crate integration files separately from unit logic.** Union required dependencies in the six touched `Cargo.toml` files and choose one coherent crate-root export shape for each touched `src/lib.rs`. Do not let manifest/lib merges silently select one implementation.
6. **Pay special attention to `text-search`.** If support's implementation is chosen, its crate-root export still needs deliberate integration; if lane's implementation is chosen, add the missing export and prove ordering parity.
7. **Add focused oracle parity tests before final merge.** The highest-value cases are: timeout upstream-vs-idle cancellation; ripgrep missing-sidecar behavior; mock `connection_reset`/`stream_disconnect`/`partial_disconnect`/stall close; prefixed `/v1/messages`; `wrong_content_type`; non-ASCII `toolArguments`; seeded random sequences; atomic-lock cancellation; and fuzzy-search ordering ties.
8. **Do not infer completeness from placeholder replacement.** All 49 mainline scope `mod.rs` files are placeholders. The lane replaces only 11, all in reassigned scopes, and leaves every retained residual experimental-b scope untouched.

## Artifacts and validation

- `validate_overlap.py` — read-only validator/report generator. It uses only ownership JSON, `git show`/`git diff` read operations, and oracle source reads.
- `overlap-report.json` — generated machine-readable inventory, evidence lines, findings, support visibility, and limitations.

Validation run in this directory:

```text
python3 -m py_compile validate_overlap.py
python3 validate_overlap.py
# => {"failed": [], "ok": true, "out": ".../overlap-report.json"}
```

No Rust build, `cargo check`, or broad test was run, by design. Static comparison can prove the listed divergences/gaps, but absence of additional findings is not proof of parity.
