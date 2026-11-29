# prompt-error-cancel-surface validation evidence

- Lane: `prompt-error-cancel-surface`
- Overall status: **fail**
- Exact candidate validated: `2af33fae601a4cfcadca2582fa313f4737286564` (`git show` / `git grep` against the commit only; no checkout switch, product edit, commit, push, or PR)
- Candidate commit timestamp: `2026-11-29 00:37:51 -0800`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Evidence generated: `2026-11-29T08:45Z` UTC window
- Machine matrix: [`pass-fail-matrix.json`](pass-fail-matrix.json)
- Exact source excerpts: [`excerpts/rust-candidate.txt`](excerpts/rust-candidate.txt), [`excerpts/oracle.txt`](excerpts/oracle.txt)

## Verdict

The fleet45 defect is **residual** at exact candidate `2af33fae601a4cfcadca2582fa313f4737286564`, but it was revalidated rather than copied: the relevant blobs are **not** byte-identical to fleet48, and `main.rs`, `session.rs`, `wire.rs`, `input_bar.rs`, and `prompt_error.rs` all changed. The changes did not fix the routing defect.

At the candidate, the object layer still records cancel failure correctly as `prompt_error` with `PromptOperation::Stop`. The GPUI application still never reads that field: exact-commit grep finds zero `prompt_error` / `PromptError` / `promptError` hits under `rust/apps`. Production composer facts still hardcode `toast: None`, so the oracle's transient composer toast cannot appear. The cancel branch instead writes the returned failure into `runtime.error`, which the transcript projection appends as a permanent `Row::Error`. The routed transcript string is also in reverse oracle order because `RemoteFailure` Display is `code: message`, while oracle toast copy is `message (code)`.

## Oracle contract mechanically extracted

1. `packages/api/session-controller/src/client/sessions/session.ts:378-388`: `cancel()` routes through `subagents.interruptByUser` for a subagent address, otherwise `session.cancel`; on failure it stores `{ op: 'stop', error }` in `promptError` and marks dirty. Tests at `session.client.spec.ts:918`, `1151`, and `1312` pin failure/success behavior.
2. `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71`: the composer subscribes to `s.promptError`.
3. `InputBar.tsx:123-141`: prompt/stop failures are transient composer failures; ordinary copy is exactly `` `${error.message} (${error.code})` ``. The comments state that the transient banner is the failure's only surface.
4. `InputBar.tsx:437-447` plus `packages/client/ui-primitives/src/Toast.tsx:7-20,46-60`: keyed `Toast` is an alert that holds 3000 ms, fades 1000 ms, then calls `onDone`; `input-bar.client.spec.tsx:2123-2134` expects `boom (session/agent-busy)` and disappearance after 4000 ms.
5. `packages/client/ui-conversation/src/client/apply.ts:262-265`: stop rejection is deliberately swallowed because "Stop failure is published through Session promptError." No transcript row is the oracle surface.

## Exact-candidate Rust/GPUI findings

### Pass: object-layer cancel failure state exists

`rust/crates/api/session-controller/src/units/u003/session.rs:608-632` mirrors the oracle object-layer transition. On `Err(error)` it stores `PromptError { op: PromptOperation::Stop, error }` and marks dirty. `SessionSnapshot` exposes `prompt_error` at line 137 and populates it at line 401.

### Fail: the GPUI app never projects promptError into the composer

Exact-commit grep output is in [`logs/static-grep.log`](logs/static-grep.log): **zero hits** for `prompt_error`, `PromptError`, or `promptError` under `rust/apps` at `2af33fae601a4cfcadca2582fa313f4737286564`.

Correct copy/helper code exists but is dead for production wiring:

- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74` formats ordinary failures as `message (code)`.
- `rust/crates/client/ui-core/src/states.rs:439-456` has another correct copy helper.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:82` accepts `facts.toast` and lines 787-805 render it.

No production caller wires these pieces. The production projection at `rust/apps/dsh-gpui/src/main.rs:18843-18844` still says `notice: None, toast: None`.

### Latent toast-lifecycle mismatch

The native renderer's `facts.toast` branch is only a static inline row (`input_bar.rs:787-805`). Exact source contains no timer/fade/dismiss logic there, while the oracle `Toast` holds, fades, and unmounts through `onDone`. Because `facts.toast` is always `None`, this remains latent behind the primary unwiring rather than a separately counted user-visible defect.

### Fail: cancellation failure is routed to transcript instead

`rust/apps/dsh-gpui/src/main.rs:13512-13525` invokes `session.cancel()`. In the failure branch (`main.rs:13518-13522`) it writes `runtime.error = Some(error.to_string())`. The transcript renderer consumes that state at `main.rs:19745-19750` and pushes `Row::Error`. That is permanent transcript content, the opposite routing from the oracle's transient composer-only publication.

Copy is also wrong on the routed path: `error.to_string()` uses `RemoteFailure` Display, which is `code: message` at `rust/crates/api/session-controller/src/units/u003/wire.rs:126-129`. Oracle copy is `message (code)`.

## Mechanical comparison against older fleet evidence

[`logs/blob-equality.txt`](logs/blob-equality.txt) compares fleet48 `95f4830e7a686e3877023d3e25579d64674e42f2` with this exact candidate:

- `rust/apps/dsh-gpui/src/main.rs`: changed
- `rust/crates/api/session-controller/src/units/u003/session.rs`: changed
- `rust/crates/api/session-controller/src/units/u003/wire.rs`: changed
- `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs`: changed
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`: changed
- `rust/crates/client/ui-core/src/states.rs`: byte-identical

Thus older runtime evidence is stale as direct proof. The verdict above rests on exact candidate source and direct oracle comparison. [`logs/focused-diff.log`](logs/focused-diff.log) shows that the large refactor retained `toast: None` and the failure-to-`runtime.error` route even while changing surrounding cancellation structure.

## Defect classification

### PE-CANCEL-1 — promptError composer surface is unwired and cancel failures are misrouted to transcript rows

- Severity: major
- fleet45 overlap: **residual**
- fleet46/fleet47/fleet48 overlap: **residual but revalidated; not byte-identical**
- Reproduction:
  1. Open a GPUI session with an active/running turn.
  2. Force `session/cancel` (or `subagents/interruptByUser` for a continuable child) to return a business/transport failure.
  3. Click the composer Stop control.
  4. Oracle expectation: transient composer toast `<message> (<code>)`; no transcript error row.
  5. Candidate exact-source behavior: no composer toast can appear because the app never reads `prompt_error` and always passes `toast: None`; failure is appended through `runtime.error` as transcript `Row::Error` with `code: message` formatting.

## Runtime freshness and serialization

Runtime validation was **blocked** by missing exact fleet50 artifacts, not by an observed pass/fail runtime result:

- `/Users/devin/dsh-fleet50-runtime/build-manifest.json` did not exist.
- `/Users/devin/dsh-fleet50-runtime` itself did not exist.
- Timed polls at `2026-11-29T08:41:50Z`, `2026-11-29T08:45:00Z`, and `2026-11-29T08:47:58Z` both found the manifest/runtime directory absent ([`logs/manifest-polls.log`](logs/manifest-polls.log)).
- No old binary was used.
- No `dsh`, `dsh-gpui`, or app process was launched, so the `/tmp/dsh50-runtime-lock` mkdir lock was not acquired. It was observed absent once; no other lane's lock was touched.
- No screenshots were captured. Runtime details are in [`runtime/not-run.json`](runtime/not-run.json) and [`logs/binary-verification.json`](logs/binary-verification.json).

The runtime block does not weaken the fail verdict because exact-source routing is direct: with zero app references to `prompt_error`, hardcoded `toast: None`, and explicit `runtime.error` → `Row::Error` routing, the oracle surface cannot occur.

## Artifact and cleanup discipline

Only small logs, JSON, commands, and source excerpts are in this artifact directory. No binaries, node_modules, target directories, payload caches, isolated-home payload caches, or extraction trees were copied. No product source was edited, committed, pushed, or branch-switched. No runtime process tree was launched, so no runtime cleanup was required.
