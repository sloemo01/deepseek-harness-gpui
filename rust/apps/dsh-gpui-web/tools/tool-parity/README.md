# Tool execution parity comparator

This directory contains the first reusable goal-10.4 comparator scaffold. It is intentionally **offline, local, dependency-light, and adapter-neutral**: it compares artifacts already captured from the TypeScript oracle and the Rust/GPUI native runtime. It does not launch either application, install packages, mutate either application, or perform presentation/screenshot comparison.

The comparator answers this narrow question:

> When the same raw model tool batch is passed to both tool execution surfaces, are the canonical `ToolExecutionResult` values, batch-level additions, and selected durable session events exactly equivalent after explicitly configured normalization?

Presentation/card rendering, browser/GPUI driving, oracle/native capture adapters, network service replay, and high-fidelity workflow/compaction input handling are later work.

## Requirements

- Node.js 24 or newer. The zstd session reader uses the stable `node:zlib` zstd API; there are no package dependencies.
- Run commands from this directory or use absolute paths.
- Everything is local file I/O. No network access is required.

## Commands

```sh
# Validate one or more scenario JSONL files.
node tool-parity.mjs validate-scenarios scenarios/first-targets.jsonl

# Compare one scenario.
node tool-parity.mjs compare \
  --scenario scenarios/first-targets.jsonl \
  --scenario-id bash.echo \
  --oracle /path/to/oracle.results.jsonl \
  --native /path/to/native.results.jsonl \
  --oracle-session /path/to/oracle-session.v4.jsonl.zstd \
  --native-session /path/to/native-session.v4.jsonl.zstd

# Use already extracted event JSONL instead of session logs.
node tool-parity.mjs compare \
  --scenario fixtures/selftest/scenario-basic.jsonl \
  --oracle fixtures/selftest/pass-oracle.results.jsonl \
  --native fixtures/selftest/pass-native.results.jsonl \
  --oracle-events fixtures/selftest/pass-oracle.events.jsonl \
  --native-events fixtures/selftest/pass-native.events.jsonl

# Decode a plain JSONL or concatenated-frame zstd session artifact.
node tool-parity.mjs extract-session session.v4.jsonl.zstd --output extracted-events.jsonl

# Run the synthetic self-test suite.
node selftest.mjs
```

`compare` exits with:

- `0`: comparison passed and all input surfaces validated;
- `1`: parity mismatch, malformed capture rows, missing scenario calls, or missing selected durable evidence;
- `2`: CLI usage error, unreadable input, malformed JSONL/scenario syntax, or unreadable/corrupt session artifact.

Use `--format json` for the full machine-readable report, `--output report.json` to write it, and `--max-diffs N` to cap printed diff entries. The default report redacts credentials before diffing; `--no-redact` is available only for controlled synthetic fixtures.

## Artifact pipeline

```text
oracle app ──future adapter──> oracle results JSONL ─┐
                                                      ├─> validate ─> redact ─> normalize ─> exact diff ─> report
native app ──future adapter──> native results JSONL ─┘        ▲              ▲
                                                              │              │
oracle session .jsonl[.zstd] ─┐                               │              │
                              ├─> extract/filter durable rows ┘              │
native session .jsonl[.zstd] ─┘                                              │
                                                                              │
scenario JSONL ──fixed batch + compare configuration──────────────────────────┘
```

The comparator never tries to infer what “should” be equal. The scenario author must explicitly select comparison surfaces and normalization paths.

## Scenario format

`scenarios/first-targets.jsonl` uses schema `dsh.tool-parity.scenario/v1`, one JSON object per line. The first target rows cover:

1. `g9_good_echo.success` (`g9` plugin echo);
2. `presentation_meta.echo` (`presentationMeta`);
3. `deferred_loading.echo` (`deferLoading`);
4. `bash.echo`;
5. `read.small_file`;
6. `todo_write.replace_list` including the auxiliary `todo/write` durable event.

A scenario contains:

- `id`: stable scenario identifier;
- `setup`: adapter-facing metadata describing plugins, fixture files, target subsystem, or other prerequisites. The comparator validates that it is an object but intentionally does not execute it;
- `batch`: the exact raw batch input to pass unchanged to both runtimes;
- `compare`: surface selection, durable event selection, normalization rules, redaction policy, and diff limit.

`batch.calls[*]` uses the model-tool wire shape:

```json
{"callId":"call-fixed-1","name":"read","arguments":"{\"file_path\":\"parity-input.txt\"}"}
```

`arguments` must remain a **string**. It is not pre-parsed or schema-coerced by the comparator. Empty input and malformed JSON strings are meaningful parity inputs because both production schedulers preserve invalid raw argument JSON for downstream argument validation rather than rejecting it at batch scheduling time.

Optional batch fields are `maxParallelToolCalls` and `log: {turn, step}`. Capture adapters own runtime-only fields such as cancellation signals, agent context, and admitted tool sets; they must add those without parsing or rewriting the raw argument strings. Durable batch logging should use a positive turn/step pair so both sides emit comparable `tool/call` and `tool/result` events. Execution-mode fields are deliberately not invented here: adapters should pass only fields supported by the actual oracle/native batch contracts.

### Compare configuration

```json
{
  "results": true,
  "batch": true,
  "durableEvents": {
    "enabled": true,
    "types": ["tool/call", "tool/result"],
    "strictOrder": true,
    "onlyScenarioCallIds": true
  },
  "normalization": {
    "ids": ["$.durableEvents[*].data.message.id"],
    "timestamps": ["$.durableEvents[*].time"],
    "seqs": ["$.durableEvents[*].seq", "$.durableEvents[*].sourceEventSeqs[*]"]
  }
}
```

- `results`: compare per-call canonical results in model/commit order.
- `batch`: compare batch `additionalContexts` aggregation and `concluded`.
- `durableEvents.types`: exact event types to retain. The default is `tool/call` and `tool/result`; the todo scenario adds `todo/write`.
- `strictOrder`: when true (default), retained event array order is significant. Set it false only for a deliberately unordered projection; the comparator then sorts the filtered serialized events. This is a blunt ordering control, not implicit scheduler semantics.
- `onlyScenarioCallIds`: when true (default), retain `tool/call`/`tool/result` rows whose call id belongs to the scenario batch. Auxiliary non-tool event types such as `todo/write` are retained as selected. Turn/step matching is intentionally not hard-coded because adapters may run the fixed batch at a later turn.

At least one of results, batch, or durable events must be enabled.

## Result capture format

A capture file is JSONL. It normally has a capture metadata row, one result row per scenario call in commit order, and an optional batch row. Schemas:

```json
{"schema":"dsh.tool-parity.capture/v1","runtime":"oracle","capturedAt":"2026-01-01T00:00:00.000Z","home":"/home/oracle","workspace":"/home/oracle/worktree","session":"oracle-session.v4.jsonl.zstd"}
{"schema":"dsh.tool-parity.result/v1","callId":"call-fixed-1","result":{"isError":false,"value":{"echoed":"hello"},"content":[{"type":"text","text":"hello"}],"meta":{"card":"echo"},"additionalContexts":[],"concludesTurn":true}}
{"schema":"dsh.tool-parity.batch/v1","additionalContexts":[],"concluded":false}
```

`runtime` must be `oracle` or `native`. `session` may be absolute or relative to the capture file. Explicit `--oracle-session`/`--native-session` overrides metadata; explicit `--oracle-events`/`--native-events` takes precedence over session extraction.

The result object is the canonical camelCase `ToolExecutionResult` shape:

- `isError` is required;
- `content` is required and must be an array of content objects with a string `type`;
- `additionalContexts` is optional on the wire and, when present, must be an array;
- `value` is optional on the wire and must be omitted for errors;
- `error` is required for errors and has a string `message` plus optional structured `info`;
- `meta` is optional JSON data;
- `concludesTurn` is optional and, in the current contract, may only be `true` on a success result.

The scaffold does **not** validate tool-specific parameter or output schemas. It validates the common transport envelope and then compares exact JSON data.

## Durable event extraction

`extract-session` accepts:

- plain UTF-8 JSONL;
- concatenated zstd frames in the session persistence format.

The zstd implementation scans complete frames, decompresses each frame independently with `node:zlib`, and validates checksums through the zstd decoder. A torn final frame is reported as an error by default rather than silently ignored; `--recover-torn` emits complete frames and records a warning. Invalid magic/reserved frame structure is not treated as a torn tail.

Output rows use:

```json
{"schema":"dsh.tool-parity.session-header/v1","source":"session.v4.jsonl.zstd","header":{"type":"session","version":4},"metadata":{"compression":"zstd","frames":2,"lines":3},"warnings":[]}
{"schema":"dsh.tool-parity.session-event/v1","event":{"type":"tool/call","seq":5,"time":123,"data":{"turn":1,"step":1,"callId":"call-fixed-1","name":"read","arguments":"{}"}}}
```

The comparator also accepts raw event JSONL rows. Selected events are compared as complete raw event objects after redaction/normalization. No semantic replay or session migration is performed.

## Explicit normalization

Nothing is normalized implicitly. Supported rule groups:

- `ids`: order-preserving occurrence placeholders `<id:0001>`;
- `jobIds`/`job-ids`: `<job:0001>`;
- `timestamps`: `<time:0001>`;
- `seqs`: `<seq:0001>`;
- `homePrefixes`/`home-prefixes`: absolute home-prefix replacement, defaulting to capture metadata `home` when configured;
- `workspacePrefixes`/`workspace-prefixes`: absolute workspace-prefix replacement, defaulting to capture metadata `workspace` when configured;
- `rules`: advanced object rules using the same kinds.

Paths use exact JSONPath-like selectors such as:

```text
$.results[*].result.value.executionId
$.durableEvents[*].time
$.durableEvents[*].data.message.id
```

Only `$`, dot keys, bracket keys, numeric indexes, and `[*]` are supported. Scalar replacement is order-preserving: the first distinct value in each side becomes `<id:0001>`, the second `<id:0002>`, and repeats reuse the same placeholder. Thus value equality is checked without hard-coding execution-local identifiers. An unmatched normalization path is not an error because different tools may omit optional values; the report includes per-rule match/replacement counts.

Do not normalize away the behavior under test. For example, do not normalize `content` or `error.message` when those are the parity signal.

## Redaction before comparison

Redaction is on by default and runs before normalization/diffing. It recursively rewrites:

- authorization/proxy-authorization fields;
- cookie/set-cookie fields;
- api-key/access-key/secret-key/private-key fields;
- token/password/secret/credential/signature-shaped fields;
- sensitive URL query values such as `token`, `api_key`, `access_token`, `code`, and `sig` in strings;
- `key=value`/`key: value` credential assignments in free text;
- HTTP user-info passwords and Bearer-token-shaped text.

This is intentionally conservative. It prevents report output from depending on a credential difference, but it is not proof that arbitrary unmarked high-entropy strings are secrets. Use synthetic credentials in fixtures. The current self-test uses only synthetic secret-looking strings and verifies that they do not appear in report output.

## Diff report

The report schema is `dsh.tool-parity.report/v1`. Diff paths are exact and deterministic, for example:

```text
$.results[0].result.content[0].text
$.batch.additionalContexts[0].content[0].text
$.durableEvents[0].type
```

Diff kinds are `type`, `missing`, `array-length`, and `value`; the exact path already identifies whether the differing child is an object key or array index. Object keys are compared in sorted order so the first reported mismatch is stable. Large scalar previews are truncated in the report, but only after redaction.

`inputErrors` are parity failures with exit 1. They include missing calls, duplicate rows, malformed canonical result shape, and missing durable artifacts. Input file syntax/IO errors exit 2 instead.

## Fixture plugin

`fixtures/plugins/dsh-tool-parity-probe/` is a deliberately tiny plugin fixture skeleton with:

- `parity_presentation_meta`: echo plus `presentationMeta`;
- `parity_deferred_loading`: echo plus `deferLoading`.

It is provided as a common fixture input for future oracle/native adapters. This scaffold does not load it. Before relying on the g9 fixture, verify the current `~/dsh-test/g9/fixtures.sh` output declaration because older logs showed registration failures for output-less variants.

## Self-tests

`node selftest.mjs` currently verifies ten cases:

1. passing canonical result and durable event comparison;
2. exact content mismatch path;
3. malformed JSONL line reporting without echoing raw content;
4. malformed raw tool argument strings remaining valid fixed batch input;
5. strict durable event ordering with exact event path;
6. explicit id/time/seq/home/workspace/job normalization;
7. no implicit normalization;
8. default auth/cookie/api-key/URL redaction without synthetic secret leakage;
9. concatenated zstd frame extraction;
10. best-effort recovery of a nearly complete torn final zstd frame.

The suite is synthetic and offline. It does not prove application behavior; it proves comparator behavior.

## Current limitations / later work

- No oracle or native adapter exists here yet. The next implementation step is a minimal adapter that invokes `ctx.tools.execute(input)` in TypeScript and `ToolRegistry::execute_batch` in Rust with byte-for-byte equivalent raw batch JSON and serializes the capture contract above.
- No application launching, login, permission approval, sandbox setup, MCP setup, or network replay is included.
- No presentation/card HTML, screenshot, accessibility tree, DOM, or GPUI visual comparison is included.
- Durable comparison is raw selected events, not a semantic session replay. Session versions/migrations and unrelated lifecycle events are outside the current scope.
- Event ordering control is intentionally coarse. Modeling parallel/exclusive scheduler ordering guarantees belongs in scenario/adaptor design, not in hidden normalization.
- Workflow and compaction need purpose-built adapters because their behavior depends on additional runtime/projections and lifecycle input not represented by a plain tool batch alone.
- Bash timeouts, permission denials, background job completion, and product-tool error matrices still need scenario rows plus controlled sandbox/session setup.
- `strictOrder: false` sorts complete serialized selected events; it is not a partial-order or causal comparator.
- Prefix normalization is literal slash-aware path-prefix normalization, not a general regex engine.
- No implicit redaction can detect arbitrary secret-looking strings without a key/URL/token shape.
