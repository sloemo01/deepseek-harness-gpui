# Completed-baseline parity audit

Lane: `completed-baseline-parity-audit`  
Audit mode: read-only static inspection; no compilation, no Cargo test, no TypeScript test, no git mutation.

## Scope

The ownership snapshot names 18 completed abstract units at
`rust/migration/vm3-support/ownership/dsh-ownership-report.md:19-20`:
`u001`, `u002`, `u003`, `u004a`, `u152b`, `u152c`, `u153a`, `u153b`, `u153c`,
`u154a`, `u154b`, `u154c`, `u155a`, `u155b`, `u155c`, `u159a`, `u160a`, and
`u168a`.

The migration manifest expands those ids to **24 package target scopes** because
some ids cover more than one package (for example `u004a`, `u152c`, `u153c`,
`u155a`, and `u168a`). This audit covers all 24 scopes.

## Artifacts

- `inventory-audit.json` — machine-readable oracle/Rust file inventory, LOC,
  public-symbol heuristic, integration-facade inventory, static test counts, and
  placeholder-marker scan.
- `findings.json` — machine-readable verified facts, per-scope assessments,
  verified gaps, inferences, and stale-documentation notes.
- `scope-summary.csv` — compact per-scope status table.
- `audit_completed_baseline.py` — regenerates `inventory-audit.json` without
  compiling either tree.
- `validate_u159a_locale_parity.py` — exact oracle-data validator for u159a.
- `u159a-locale-parity.json` — validation result.

Regenerate the two machine-readable audits with:

```sh
python3 audit_completed_baseline.py --output inventory-audit.json
python3 validate_u159a_locale_parity.py --output u159a-locale-parity.json
```

The second command uses Node only to evaluate the oracle locale data module. It
is not a TypeScript build or test.

## Verified facts

1. Every manifest-assigned TypeScript oracle file for the 24 scopes exists in
   `/Users/devin/repos/deepseek-harness`; none is missing. Every manifest LOC
   count exactly matches the current oracle checkout. Every target scope has
   Rust implementation files. See `inventory-audit.json`.
2. No strict `TODO`, `FIXME`, `todo!`, or `unimplemented!` marker exists in the
   scoped Rust files. An earlier case-insensitive search was discarded because it
   false-positive matched localized words such as Spanish/Portuguese `todos`.
3. Static test-count heuristic finds **68 Rust tests** across all 24 scopes, but
   distribution is uneven: `u002` and `u003` have zero local tests, `u001` has
   one, and the large `u155b` Models editor scope has zero. None were run.
4. `u159a` locale data is exactly at parity: all **297 keys** in `zh` source
   order and every message in all eight dictionaries (`zh`, `en`, `ja`, `es`,
   `fr`, `de`, `ru`, `pt`) match
   `packages/client/ui-plugin-manager/src/client/locales.ts`; both install
   example constants also match. Evidence: `u159a-locale-parity.json`.
5. The trivial Host/build-only scopes are exact within their narrow native
   contract:
   - terminal `u004a` preserves `lib/types/index.js` and `hostPhase: true` in
     `rust/crates/api/terminal-controller/src/units/u004a/mod.rs:15,21`;
   - schedule `u160a` and sidebar `u168a` are empty Host `apply()` functions,
     matching `packages/client/ui-schedule/src/index.ts:6-7` and
     `packages/client/ui-sidebar/src/index.ts:3-4`.
6. Account onboarding artwork is not copied approximately: ui-prelude embeds
   the oracle bytes through `include_bytes!` in
   `rust/crates/ui-prelude/src/assets.rs:29-32,46-128`.
7. Current unit dispatchers do register the audited modules (for example
   `rust/crates/client/ui-plugin-manager/src/units/mod.rs:3-6` and
   `rust/crates/client/ui-settings-account/src/units/mod.rs:2-3`). Several unit
   READMEs still claim an older unsplit/unregistered scaffold; those statements
   are stale documentation, not current compile-graph evidence.

## Precise verified behavioral gaps

The full machine-readable versions are `findings.json` (`verified_gaps`). The
highest-impact items are:

1. **Gateway compression is absent.** Oracle configuration negotiates
   `permessage-deflate` (`packages/api/gateway/src/index.ts:168-169,227,272`;
   `stream-server.ts:52,191`). Rust represents only the option
   (`rust/crates/api/gateway/src/units/u001/stream_server.rs:41-51`) and its
   README admits the carrier does not implement compression (`README.md:43`).
2. **Gateway binary attachments are not representable.** The oracle extracts
   binary attachments at `packages/api/gateway/src/index.ts:1101-1109`; the
   current Rust `serde_json::Value` method-return facade cannot compose them
   (`rust/crates/api/gateway/src/units/u001/README.md:44`).
3. **Gateway negative-zero edge differs.** The Typert oracle rejects
   `Object.is(value, -0)` at `packages/typert/protocol/src/json-value.ts:29`;
   `serde_json` cannot preserve integer negative zero after parsing
   (`rust/crates/api/gateway/src/units/u001/README.md:45`).
4. **Session listener single-consumer enforcement is weaker.** TypeScript
   throws whenever `items()` is consumed twice
   (`packages/api/session-controller/src/history/listener.ts:254-256`). Rust
   permits another `next()` consumer while queued inputs/outputs exist because
   the error branch requires both queues empty
   (`rust/crates/api/session-controller/src/units/u002/listeners.rs:189-202`).
5. **Session timezone admission is too broad.** The oracle rejects names not
   canonicalized by the complete time library
   (`packages/api/session-controller/src/index.ts:447-454`;
   `packages/util/time/src/index.ts:33-45`). Rust validates only UTC plus
   `Area/Location` shape at
   `rust/crates/api/session-controller/src/units/u003/host.rs:502-539`, so a
   synthetic name such as `America/Fake_Zone` passes structure validation.
6. **Settings schema validation is not full Schemastery parity.** The oracle
   invokes the live schema node (`packages/client/ui-settings/src/client/schema.ts:50-66`).
   Rust cannot support all JavaScript regexp features, unresolved lazy builders,
   non-JSON instance checks, or transforms without a trusted adapter
   (`rust/crates/client/ui-settings/src/units/u155a/README.md:11`;
   `schema.rs:539-591`).
7. **Accessibility is a cross-cutting UI gap.** Examples: recommendation cards
   need details/description/status/alert adaptation
   (`ui-plugin-recommendations/.../README.md:21-23`); file-drag failure loses
   the Web toast `role="alert"` (`ui-file-drag/.../README.md:12`, oracle
   `packages/client/ui-primitives/src/Toast.tsx:75-84`); Models welcome lacks
   dialog/live-alert roles (`ui-settings-models/u155c/README.md:10`); the
   session-log switch/alert integration is incomplete
   (`ui-settings-session-log/u152c/README.md:15-17`).
8. **Session-log switch is pointer-only in the unit.** Oracle uses the shared
   `Switch` (`packages/client/ui-settings-session-log/src/client/UploadRow.tsx:34-36`).
   Rust attaches `on_click` at
   `rust/crates/client/ui-settings-session-log/src/units/u152c/mod.rs:197-222`
   and has no local key handler or role wiring.
9. **Skill UI visual behavior differs explicitly.** Native shimmer lacks the
   browser's per-glyph mask, chip underline differs, letter spacing is missing,
   and Inspect hover/focus lacks the CSS fade
   (`rust/crates/client/ui-skill/src/units/u154c/README.md:47-56`; oracle mask
   evidence `packages/client/ui-primitives/src/TextShimmer.module.css:21-53`).
10. **Plugin-manager loading motion differs.** The rotating cadence is present,
    but the breathing stroke and reduced-motion override are not reproduced
    (`rust/crates/client/ui-plugin-manager/src/units/u153c/README.md:22-25`;
    oracle `packages/client/ui-primitives/src/StateDot.module.css:35-44,59-61,86-91`).
11. **File-drag browser fallback intentionally differs.** The oracle creates a
    Blob URL and exports Chromium `DownloadURL`
    (`packages/client/ui-file-drag/src/client/transfers.ts:121,150`); the GPUI
    fallback is private/copy-only and does neither
    (`rust/crates/client/ui-file-drag/src/units/u168a/README.md:10`).

## What is inference, not verified parity

Do **not** read the substantial Rust implementations as proven exact parity.
For the large backend and UI scopes, the following remain inference:

- asynchronous races and cancellation ordering;
- transport frame ordering and repair behavior across real sockets;
- Cordis/Typert service composition behind facade traits;
- remote persistence/session/LLM/workspace behavior;
- slot registration and focus/IME/selection behavior in assembled shells;
- visual layout, motion, light/dark capture, and platform accessibility;
- actual runtime correctness of tests that exist but were not executed.

The public-symbol comparison in `inventory-audit.json` is a heuristic only.
Native Rust intentionally restructures React components and TypeScript classes
as entities, traits, free functions, and snapshot types; absence of a same-named
public symbol is not itself a finding.

## Per-scope rollup

See `scope-summary.csv` for all 24 rows. Summary by assessment:

- **Verified scoped parity:** terminal `u004a`, schedule `u160a`, sidebar
  `u168a` (narrow no-op/build-metadata scopes only).
- **Verified data parity:** plugin-manager locales `u159a`.
- **High-confidence inferred parity:** account auth `u004a`, agent-loop
  settings `u153c`, Models tiny config/copy `u155a`.
- **Partial parity with verified gaps:** gateway `u001`; session-controller
  `u002`/`u003`; session-log `u152c`; plugin-manager versions `u153c`; plugin
  recommendations `u153c`; skill `u154c`; settings schema `u155a`; Models
  client `u155c`; file drag `u168a`.
- **Integration-dependent inferred parity/partial parity:** account UI
  `u152b`/`u152c`; plugin-manager panel/state `u153a`/`u153b`; agent-preset
  `u154a`/`u154b`; Models editors `u155b`.

## Recommended next validation

1. Compile and run focused Rust tests once shared-VM resource constraints allow;
   prioritize `u001`-`u003` and `u155b` because they have little or no local
   coverage.
2. Land oracle-driven protocol replay fixtures for Gateway and session history
   before calling those backend units complete.
3. Replace structural timezone validation with the canonical time-util port and
   add alias/invalid-zone cases.
4. Close the accessibility adapter layer before UI parity sign-off.
5. Capture assembled light/dark and reduced-motion UI comparisons; static Rust
   inspection cannot establish pixel parity.
