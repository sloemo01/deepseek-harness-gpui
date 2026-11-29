# system-prompt-context-composition validation evidence

Lane: `system-prompt-context-composition`  
Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`  
Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: `2026-11-29T15:47:10.047773Z`

## Verdict

**FAIL.** Exact-candidate native-host runtime evidence still shows an empty durable/model-visible `system/message` and no `runtime-context`, `skill-catalog`, or `time-context` user rows. This is a residual form of the fleet58 composition failure despite the candidate's new `scope_key`/`nativeRuntimeContexts` plumbing.

A second mechanical oracle-composition mismatch remains in the embedded web standard preset: the candidate keeps `applyPatch: true` where the live oracle has `applyPatch: false`.

## Runtime provenance

`binary-verification.json` records exact manifest agreement:

- manifest built at `2026-11-29T15:20:18.665153+00:00`
- `dsh` sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`
- `dsh-gpui` sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`
- runtime source worktree `/Users/devin/dsh-central-baea` exactly at the candidate

This lane never acquired `/tmp/dsh60-runtime-lock`: it was continuously reacquired by other fleet60 lanes. The lane-owned validator waited without stealing the lock and was terminated before acquisition; it launched no oracle or clone runtime process. Therefore this lane does **not** claim a lane-owned live same-prompt wire capture, a headless capture, or a browser-web capture.

Runtime fail evidence instead comes from machine-readable exact-candidate fleet60 artifacts already gathered under the same lock discipline by `file-rwe-tools-residual` at `2026-11-29T15:29:39Z`–`15:29:55Z`; this lane independently extracted the composition facts into `crosslane-candidate-runtime-extract.json`. That evidence is exact-candidate and hash-verified in its source lane, but it is explicitly corroborating evidence rather than a lane-owned paired capture.

Incident note: before the lock-aware validator was written, `dsh web --help` was invoked once to inspect CLI help. The binary began profile startup rather than printing help and was killed before readiness; it produced no measurement and no evidence is based on it.

## Candidate runtime facts (native desktop-host backend)

From `crosslane-candidate-runtime-extract.json`:

- first `system/message`: `content_count: 0`, `sections: []`, `chars: 0`
- user rows present: only ordinary `user` rows
- non-user context rows: `[]`
- exact missing rows: `runtime-context`, `skill-catalog`, `time-context`
- request header tool count: 41
- request-header tools JSON: 37,254 chars, estimated 9,318 tokens by the oracle heuristic
- system/context estimated tokens: 0
- observed long user rows in that probe estimated 412 tokens excluding tools; normalized fixed-prompt live wire evidence was blocked as described above

The source events also show `turn/end` errors `INVALID_RETRY_POLICY` after provider authentication failure, but the composition defect occurs before provider success: the durable system admission is already empty and context rows are absent.

## Oracle reference and exact row decomposition

`oracle-reference-summary.json` uses the live oracle repository's keyless recorded web snapshot `snapshots/web/fresh-round-trip` as a static oracle reference because the lane-owned live capture was lock-blocked. Its first-turn row order is:

1. `user`
2. `runtime-context`
3. `skill-catalog`
4. `time-context`

The static oracle-reference estimate under `packages/llm/token-meter/src/estimate.ts` is 10,398 tokens for that snapshot (system + tools + first-turn rows). This does not reproduce the user's approximate live 19.8K figure; reproducing that exact number required the blocked same-prompt live wire capture. The blocked status is reported rather than substituting an unproven number.

Exact oracle refs:

- `packages/core/system-prompt/src/index.ts:348-354` — render non-retired interpolated sections, trim/drop empties, join with blank lines
- `packages/core/system-prompt/src/index.ts:373-377` — runtime-context snapshot body and supersession preamble
- `packages/core/agent-loop/src/runtime-context.ts:76-91` — first/replacement/cleared runtime-context projection
- `packages/skill/tool-skill/src/index.ts:267-295` — skill-catalog system-reminder row
- `packages/context/time-context/src/index.ts:199-242` — prepended time-context pre-step row
- `packages/llm/token-meter/src/estimate.ts:12-18,55-78,105-112` — chars-per-token 4, block/role overhead 4, system/tools pricing

## Candidate static comparison

`candidate-static-root-cause-anchors.json` records exact candidate lines:

- `rust/crates/api/session-controller/src/units/u002/composer.rs:878` passes `scope_key` into pre-step invocation
- `rust/crates/api/session-controller/src/units/u002/composer.rs:956` merges worker prompt sections
- `rust/crates/cordis/src/js_bridge/node_worker.rs:7369` still assembles the worker mirror with `scope: agent`
- `rust/crates/cordis/src/js_bridge/node_worker.rs:7372` passes native runtime contexts
- `rust/crates/cordis/src/js_bridge/node_worker.rs:7376` captures `assembly.sections`
- `rust/crates/api/session-controller/src/units/u002/composition.rs:860` unit-test expectation includes `time-context`

These are static facts only; they do not prove runtime behavior. The exact runtime behavior above contradicts the unit-test-shaped expectation.

`embedded-oracle-file-comparison.json` records byte identity for web `cordis.patch.yml`, minimal preset, and headless patch, but not the standard preset. `standard-preset-oracle.diff` contains the exact remaining diff:

```diff
-              applyPatch: true
+              # Set false to drop the apply_patch tool beside edit.
+              applyPatch: false
```

(the sign direction is oracle-vs-candidate as stored in the diff file; semantically candidate=`true`, oracle=`false`).

## Defects and reproduction

### DEF-SPC-01 — residual, critical: empty system prompt and missing context rows

Reproduction evidence path:

1. Launch exact-candidate native desktop-host backend with an isolated home/workspace.
2. Create a session and submit any ordinary prompt.
3. Inspect durable `system/message` before provider completion: it has empty content and `source.sections=[]`.
4. Inspect durable `user/message` rows: ordinary user rows exist, but no rows whose source kind is `runtime-context`, `skill-catalog`, or `time-context`.

Exact evidence: `crosslane-candidate-runtime-extract.json` and source artifacts in the exact-candidate `file-rwe-tools-residual` lane. Classification: **residual** relative to fleet58; the candidate changed scope/native-context plumbing but did not fix the production behavior.

### DEF-SPC-02 — residual oracle drift, medium: standard preset `applyPatch` mismatch

Reproduction: compare `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:rust/crates/bundle/web-app/oracle/presets/standard.patch.yml` mechanically with `packages/bundle/web-app/presets/standard.patch.yml`; candidate enables `applyPatch` while oracle disables it. This changes model-visible tool composition and therefore wire token totals. Classification: residual oracle drift / cross-lane overlap with file-tool validation, counted here only because it affects exact model-visible composition and token parity.

## Pass/fail matrix

See `pass-fail-matrix.json`. Summary:

- oracle live headless: blocked by lock serialization; no process launched
- clone headless: blocked by lock serialization; no process launched
- clone native desktop host: **fail**, exact-candidate evidence
- clone browser web: blocked; no independent runtime claim
- embedded standard-preset oracle equivalence: **fail**

## Fleet45 overlap

No fleet45 lane/artifact matching prompt/context/system composition was found, so no fixed/stale/residual fleet45 mapping was applied. Fleet58 comparison is explicit above.

## Commands

Relevant commands are recorded in `commands-exact.log`. No product source was edited; no commits, pushes, or PRs were made.
