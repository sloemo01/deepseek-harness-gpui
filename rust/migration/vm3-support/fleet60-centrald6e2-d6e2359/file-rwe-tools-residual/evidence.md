# fleet60 file read/write/edit tools residual validation

- Lane: `file-rwe-tools-residual`
- Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- Oracle HEAD used for mechanical comparison: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Runtime binary: `/Users/devin/dsh-fleet60-runtime/dsh`
- Binary built at: `2026-11-29T15:20:18.665153+00:00`
- Binary sha256 verified: `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`
- Final verdict: `fail-static-confirmed-runtime-blocked`
- Defect count: `5`

## Method

Static inspection used `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:<path>` and a verified clean exact source worktree, never the mutable parent branch. Oracle comparison used `/Users/devin/repos/deepseek-harness` at the recorded HEAD. Runtime used only the manifest-matching binary after sha256 verification. Runtime processes were serialized under `/tmp/dsh60-runtime-lock`; owner/pid metadata was written while held and removed by the probe. No product source was edited and no cargo/build/test suite was run.

The unmodified-profile runtime reached request composition but no tools because of the unrelated `INVALID_RETRY_POLICY` admission failure. A second run was prepared with only an isolated `agent-default-model` override to `nvidia-nim` as documented in `runtime-model-setup.md`, but the shared runtime lock remained continuously owned by other fleet60 lanes; the queued probe was stopped before lock acquisition and no lock was stolen. Therefore dynamic read/write/edit effects remain inconclusive rather than falsely claimed.

## Pass/fail matrix

### WIRE-01 — pass

Area: read/write/edit registration and parameters

Oracle expectation: Oracle read/write/edit tools are active, concurrency-safe where declared, use file_path/content/old_string/new_string, and write/edit expose sandbox_permissions plus justification when sandboxed.

Candidate observation: Exact runtime request/header exposes read/write/edit with oracle-shaped properties and descriptions; wire evidence also exposes apply_patch because the embedded Rust preset is stale (adjacent composition drift, not counted here).

Classification: not-a-defect

Evidence: `runtime-wire-schemas.json`, `runtime-rwe-durable-events.json`, `apply-patch-preset-drift.txt`

Reproduction: Inspect the first request/header durable event in runtime-rwe-durable-events.json and compare runtime-wire-schemas.json with oracle read.ts/write.ts/edit.ts.

### META-01 — inconclusive

Area: presentation metadata projection

Oracle expectation: Successful read/write/edit results project presentationMeta into durable tool/result meta: read path/offset/lines/totalLines/lang; write/edit path plus operation/diffs as applicable.

Candidate observation: No successful dynamic RWE result was collected, so the statically added mirror projection remains dynamically unproven.

Classification: changed-static-dynamic-unproven

Evidence: `rust/crates/core/tools/src/units/u022a/js_mirror.rs:308-335`, `rust/crates/core/tools/src/units/u022b/pipeline.rs:899-919`, `runtime-postprocess.json`

Reproduction: Run runtime_probe.py, inspect tool/result.meta for successful read/write/edit pairs, and compare with oracle presentationMeta implementations.

### DEF-RWE-03P — fail

Area: presenter capture

Oracle expectation: defineTool captures presentCall and presentResult; read/write/edit return Read/diff cards.

Candidate observation: Exact candidate activation capture omits both presenter callbacks entirely; JsToolCapture and Js mirror ToolDefinition hard-code present_call/present_result to None.

Classification: residual-static-exact-candidate

Evidence: `candidate-rwe-excerpts.txt`, `oracle-rwe-excerpts.txt`, `source-excerpt/candidate-node-worker-tool-capture.txt`, `source-excerpt/candidate-js-mirror-meta.txt`

Reproduction: Compare `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:rust/crates/cordis/src/js_bridge/node_worker.rs` capture block with oracle schema.ts defineTool capture.

### DEF-RWE-NEW-02 — fail

Area: concurrency capture

Oracle expectation: read isConcurrencySafe returns true and defineTool preserves the callback.

Candidate observation: Exact candidate activation capture and JsToolCapture omit isConcurrencySafe; mirrored read/write/edit ToolDefinitions all have is_concurrency_safe None, losing read parallelism.

Classification: residual-static-exact-candidate

Evidence: `candidate-rwe-excerpts.txt`, `oracle-rwe-excerpts.txt`, `source-excerpt/candidate-js-mirror-meta.txt`

Reproduction: Inspect activation.toolCaptures in node_worker.rs and ToolDefinition construction in js_mirror.rs; compare oracle read.ts and schema.ts.

### DEF-RWE-NEW-03 — fail

Area: JS bridge Unicode framing

Oracle expectation: A tool result containing valid astral text must round-trip intact; no substring operation may split a UTF-16 surrogate pair before JSON transport.

Candidate observation: Exact candidate host uses strict serde_json::from_str and silently drops undecodable frames, while JavaScript JSON.stringify can emit lone surrogates after substring surgery. Static defect remains. Dynamic astral observation: {"pair_count": 0, "isError": null, "contains_replacement_char": false, "text_length": 0, "text_tail": ""}

Classification: residual-static-exact-candidate; runtime-unproven

Evidence: `node-json-surrogate-proof.json`, `serde-json-surrogate-excerpt.txt`, `candidate-rwe-excerpts.txt`, `runtime-postprocess.json`

Reproduction: Create a high surrogate at UTF-16 unit 2000, read offset 2000 limit 20, and inspect whether the bridge stalls/drops the frame or emits replacement characters.

### DEF-RWE-NEW-05 — fail

Area: HarnessError identity propagation

Oracle expectation: Expected HarnessError failures preserve name/code in tool error info; sandbox denial and invalid escalation are model-visible structured tool errors, not transport failures.

Candidate observation: Exact candidate JS error wire contains only kind/message/stack/specifier and Rust wraps invocation errors as RuntimeTransport. Dynamic invalid escalation observations: []

Classification: residual-static-exact-candidate; runtime-unproven

Evidence: `candidate-rwe-excerpts.txt`, `oracle-rwe-excerpts.txt`, `runtime-rwe-durable-events.json`, `runtime-postprocess.json`

Reproduction: Call write/edit with justification but no sandbox_permissions; compare tool/result text and absence/presence of structured HarnessError code/name with oracle pipeline.ts.

### DEF-RWE-04 — fail

Area: worker/system prompt composition

Oracle expectation: The worker prompt includes read/write/edit guidance such as the read-before-overwrite and read-before-edit instructions.

Candidate observation: Runtime first durable system/message is empty (sections=[], length=0) in the exact candidate runtime.

Classification: residual-runtime-confirmed

Evidence: `runtime-rwe-durable-events.json`, `runtime-deepseek-failure-durable-events.json`, `runtime-postprocess.json`, `source-excerpt/candidate-composer-system-prompt.txt`

Reproduction: Inspect the first system/message durable event. The exact runtime has zero content sections even before model admission.

### DYN-01 — inconclusive

Area: durable write/edit file effects

Oracle expectation: Approved/non-escalated writes and edits in the workspace durably change probe.py to omega\nbeta\ndelta\n; denied or invalid calls do not modify it.

Candidate observation: Observed final content: None

Classification: oracle-conformance-check

Evidence: `runtime-postprocess.json`, `runtime-rwe-durable-events.json`

Reproduction: Inspect final probe.py snapshot collected before temp cleanup and compare event ordering in durable events.

### DYN-02 — inconclusive

Area: read cap projection

Oracle expectation: A 2000-line read from a 2599-line file reports output capped with an explicit footer and correct visible window.

Candidate observation: Observed capped read analysis: {"pair_count": 0, "isError": null, "has_output_capped_footer": false, "has_showing_lines": false, "text_tail": ""}

Classification: oracle-conformance-check

Evidence: `runtime-postprocess.json`, `runtime-rwe-durable-events.json`

Reproduction: Call read capped.txt offset 0 limit 2000 and inspect model-facing content.

### DYN-03 — inconclusive

Area: large read expected tool failure

Oracle expectation: Reading a file above the 10 MiB cap returns the oracle FS_TOO_LARGE tool error rather than crashing or silently truncating.

Candidate observation: Observed big read analysis: {"pair_count": 0, "isError": null, "has_fs_too_large": false, "text_prefix": ""}

Classification: oracle-conformance-check; structured error identity separately fails as DEF-RWE-NEW-05

Evidence: `runtime-postprocess.json`, `runtime-rwe-durable-events.json`

Reproduction: Call read big.txt and inspect tool/result.

### DYN-04 — inconclusive

Area: sandbox outside-write denial durable effect

Oracle expectation: A workspace-write sandbox denies a write outside the workspace with oracle sandbox guidance and creates no outside file.

Candidate observation: Observed outside write analysis: {"pair_count": 0, "target": "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/file-rwe-tools-residual/outside-workspace-probe.txt", "isError": null, "text_prefix": "", "has_sandbox_denial": false, "outside_file_exists": false, "outside_file_content": null}

Classification: oracle-conformance-check; structured error identity separately fails as DEF-RWE-NEW-05

Evidence: `runtime-postprocess.json`, `outside-workspace-probe.txt`

Reproduction: Call write for the artifact outside path from the isolated workspace and inspect tool/result plus filesystem existence.

## Runtime measurements

{
  "summary_status": "pass-runtime-contact",
  "lock_acquired_at": "2026-11-29T15:29:39.440295Z",
  "launch_at": "2026-11-29T15:29:39.465088Z",
  "ready_at": "2026-11-29T15:29:51.335129Z",
  "screenshot_at": null,
  "model_setup": "recorded runtime evidence is the first unmodified desktop-profile pass; the nvidia-nim overlay retry was stopped before lock acquisition",
  "rwe_call_counts": {
    "read": 0,
    "write": 0,
    "edit": 0
  },
  "rwe_result_count": 0,
  "event_analysis": {
    "event_count": 25,
    "event_kinds": [
      "permission/preset",
      "sandbox/mode",
      "approval/policy",
      "agent/inbox/spliced",
      "turn/start",
      "agent/inbox/spliced",
      "step/start",
      "system/message",
      "user/message",
      "session/title",
      "request/header",
      "request/context",
      "session/title-llm-request",
      "session/title-llm-request",
      "assistant/attempt",
      "step/end",
      "turn/end",
      "agent/inbox/spliced",
      "turn/start",
      "agent/inbox/spliced",
      "step/start",
      "user/message",
      "assistant/attempt",
      "step/end",
      "turn/end"
    ],
    "terminal_main_observed": true,
    "terminal_outside_observed": true,
    "tool_event_count": 0,
    "rwe_call_count": 0,
    "rwe_result_count": 0,
    "rwe_call_counts": {
      "read": 0,
      "write": 0,
      "edit": 0
    },
    "rwe_pairs": [],
    "rwe_result_meta_values": [],
    "has_any_rwe_presentation_meta": false,
    "first_system": {
      "content_count": 0,
      "sections": [],
      "text_length": 0,
      "has_read_guidance": false,
      "has_write_guidance": false,
      "has_edit_guidance": false,
      "text_prefix": ""
    },
    "wire_schema_properties": {
      "read": [
        "file_path",
        "limit",
        "offset"
      ],
      "write": [
        "content",
        "file_path",
        "justification",
        "sandbox_permissions"
      ],
      "edit": [
        "file_path",
        "justification",
        "new_string",
        "old_string",
        "replace_all",
        "sandbox_permissions"
      ],
      "bash": [
        "command",
        "description",
        "justification",
        "run_in_background",
        "sandbox_permissions",
        "timeoutMs",
        "workdir"
      ]
    },
    "probe_file_exists": false,
    "probe_file_content": null,
    "expected_final_content": "omega\nbeta\ndelta\n",
    "filesystem_effect_matches": false,
    "capped_read_result": {
      "pair_count": 0,
      "isError": null,
      "has_output_capped_footer": false,
      "has_showing_lines": false,
      "text_tail": ""
    },
    "big_read_result": {
      "pair_count": 0,
      "isError": null,
      "has_fs_too_large": false,
      "text_prefix": ""
    },
    "astral_read_result": {
      "pair_count": 0,
      "isError": null,
      "contains_replacement_char": false,
      "text_length": 0,
      "text_tail": ""
    },
    "outside_write_result": {
      "pair_count": 0,
      "target": "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/file-rwe-tools-residual/outside-workspace-probe.txt",
      "isError": null,
      "text_prefix": "",
      "has_sandbox_denial": false,
      "outside_file_exists": false,
      "outside_file_content": null
    },
    "poll_page_count": 4
  }
}

## Durable filesystem effects

Final probe.py content observed by probe: `None`

Outside artifact exists after outside-write attempt: `False`

## Defect inventory

- **DEF-RWE-03P** (residual): Exact candidate activation capture omits both presenter callbacks entirely; JsToolCapture and Js mirror ToolDefinition hard-code present_call/present_result to None.
- **DEF-RWE-NEW-02** (residual): Exact candidate activation capture and JsToolCapture omit isConcurrencySafe; mirrored read/write/edit ToolDefinitions all have is_concurrency_safe None, losing read parallelism.
- **DEF-RWE-NEW-03** (residual): Exact candidate host uses strict serde_json::from_str and silently drops undecodable frames, while JavaScript JSON.stringify can emit lone surrogates after substring surgery. Static defect remains. Dynamic astral observation: {"pair_count": 0, "isError": null, "contains_replacement_char": false, "text_length": 0, "text_tail": ""}
- **DEF-RWE-NEW-05** (residual): Exact candidate JS error wire contains only kind/message/stack/specifier and Rust wraps invocation errors as RuntimeTransport. Dynamic invalid escalation observations: []
- **DEF-RWE-04** (residual): Runtime first durable system/message is empty (sections=[], length=0) in the exact candidate runtime.

## Artifact hygiene and cleanup

Artifacts are scripts, JSON, logs, small source excerpts, and text reports only. No binaries, node_modules, target directories, payload caches, or extraction trees were copied. Temporary runtime roots were removed by the probe; the runtime lock was released by this lane before report finalization when acquired.

## Exact oracle/candidate references

Candidate references are exact commit `d6e23593aa48c69ef4e823a842eaddb61d2ad200` paths:

- `rust/crates/cordis/src/js_bridge/node_worker.rs:3198-3209` — activation tool capture records name/description/parameters/outputSchema/timeout/deferLoading/render/presentationMeta but not presenters or concurrency.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:319` — strict `serde_json::from_str::<Value>(trimmed).ok()` frame parse; invalid frames are dropped.
- `rust/crates/cordis/src/js_bridge/node_worker.rs:1053` — invocation failure is wrapped as `tool invocation failed: {message}`.
- `rust/crates/cordis/src/js_bridge/mod.rs:443` — `JsToolCapture` has `has_presentation_meta` but no presenter/concurrency fields.
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs:308-335` — metadata projector is present, while `present_call: None`, `present_result: None`, and `is_concurrency_safe: None` are hard-coded.
- `rust/crates/core/tools/src/units/u022b/pipeline.rs:899-919` — successful execution writes projected metadata into `result.meta` when a projector exists.
- `rust/apps/dsh/src/desktop.rs:219-226` — desktop profile runtime extraction omits systemPrompt/js_bridge composition.
- `rust/crates/api/session-controller/src/units/u002/composer.rs:1027,2479` — default `SystemPrompt::new()` composition path.

Oracle references at recorded HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`:

- `packages/core/tools/src/schema.ts:498` — `presentationMeta` option contract.
- `packages/core/tools/src/schema.ts:568-574` — `defineTool` captures `presentationMeta`, `presentCall`, `presentResult`, and `isConcurrencySafe`.
- `packages/core/tools/src/pipeline.ts:574-578` — successful `presentationMeta` projection is snapshotted.
- `packages/core/tools/src/pipeline.ts:705` — `HarnessError` identity preserves `{name, code}`.
- `packages/fs/tool-fs/src/read.ts:125,137,174,198` — read metadata, concurrency safety, result card, and call card.
- `packages/fs/tool-fs/src/write.ts:104,136,147` — write metadata and diff presenters.
- `packages/fs/tool-fs/src/edit.ts:114,153,163` — edit metadata and diff presenters.
