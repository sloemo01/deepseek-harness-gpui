# Harness wire-protocol fixture and diff harness

Lane: `harness-wire-protocol` — validation/support tooling only. This directory does not contain production implementation code and does not edit any `src/units` implementation directory.

## What is here

- `wire_protocol_harness.py` — dependency-free Python 3 static extractor and differ.
- `protocol-fixtures.json` — 21 positive wire fixtures with dummy, non-secret values.
- `validate_harness.py` — self-contained validation entry point using the two fixed read-only checkouts.
- `oracle-facts.json` — facts extracted from `/Users/devin/repos/deepseek-harness`.
- `rust-facts.json` — facts extracted from `/Users/devin/repos/deepseek-harness-gpui`.
- `wire-diff.json`, `wire-diff.md`, `wire-diff.csv` — full baseline diff in machine, review, and spreadsheet forms.
- `baseline-summary.json` — compact baseline summary.

The copied ownership snapshot was read first. It says implementation scopes are fully owned and identifies harness/diff tooling as safe disjoint work; the snapshot predates this ad-hoc lane name, so this lane writes only this directory.

## Run

```sh
cd /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/harness-wire-protocol
python3 validate_harness.py

python3 wire_protocol_harness.py extract \
  --kind oracle --root /Users/devin/repos/deepseek-harness \
  --output oracle-facts.json
python3 wire_protocol_harness.py extract \
  --kind rust --root /Users/devin/repos/deepseek-harness-gpui \
  --output rust-facts.json
python3 wire_protocol_harness.py diff \
  --oracle oracle-facts.json --rust rust-facts.json \
  --json wire-diff.json --markdown wire-diff.md
python3 wire_protocol_harness.py csv --diff wire-diff.json --output wire-diff.csv
```

Validation performed for this baseline:

```text
python3 -m py_compile wire_protocol_harness.py validate_harness.py
python3 validate_harness.py
# wire protocol harness validation passed
```

No compilation, cargo invocation, git mutation, or repository write was performed.

## Extraction model

Every emitted fact has:

- `canonical`: normalized value used by the diff.
- `evidence`: source path, line, symbol, and line snippet.
- `confidence`: `verified-static` unless explicitly marked partial/inferred.
- `extraction`: currently `static-pattern`.

The harness is intentionally conservative. It does not execute either implementation. Rust `#[cfg(test)]` suffixes are blanked before scanning so test fixtures inside implementation files are not mistaken for production routes or error codes. The HTTP route comparison compares route presence, not inferred authentication parity; authentication/method metadata remains under `observed` because the Rust scanner often sees only an axum literal rather than a complete route object.

## Verified baseline facts

These are facts extracted from both trees with matching canonical values in `wire-diff.json`:

1. **WebSocket mux constants and stream envelopes match.**
   - Oracle: `packages/api/gateway/src/stream-protocol.ts:6-16`, stream types at `:234-257`, validators at `:264-315`.
   - Rust: `rust/crates/api/gateway/src/units/u001/protocol.rs:13-18`, stream model at `:268-309`, validators/serializers at `:311-456`.
   - Matching frames: client `open`, `item`, `end`, `cancel`; server `item`, `error`, `end`. Exact-key behavior and optional `value` presence are represented in the canonical schema.

2. **Forwarded Remote event frames match.**
   - Oracle client-side validation: `packages/api/gateway/src/client/remote-events.ts:264-314`.
   - Oracle result/rejection validation: `packages/api/gateway/src/stream-protocol.ts:88-138` and `:349-365`.
   - Rust: `rust/crates/api/gateway/src/units/u001/protocol.rs:80-199` and `:489-603`.
   - Matching frames: `ready`, `emit`, `waterfall`, `cancel`; result envelope and rejection shape also match.

3. **Unary Connection RPC core envelopes match.**
   - Oracle types: `packages/client/connection/src/rpc.ts:18-95`; zod transport schema: `packages/client/connection/src/rpc-schema.ts:9-53`.
   - Oracle HTTP behavior and multipart attachments: `packages/client/connection/src/rpc-host.ts:250-325`.
   - Rust: `rust/crates/api/gateway/src/unary.rs:102-182`, `:219-341`.
   - Matching facts: `client-request`, `server-response`, failure fields, optional successful `value`, multipart attachment metadata, endpoint path rules.

4. **Typert Remote call payload shape matches.**
   - Oracle: `packages/api/gateway/src/index.ts:1238-1260` requires endpoint `<namespace>/<method>` and payload exactly one plain-object `args` field.
   - Rust: `rust/crates/api/gateway/src/unary.rs:344-386` implements the same split and exact `{ args: {...} }` requirement.

5. **The 25 universal/gateway error codes extracted in both trees match**, including `gateway/bad-request`, `gateway/cancelled`, `gateway/internal`, `gateway/carrier-lost`, and the `gateway/*` infrastructure list.
   - Oracle declarations: `packages/typert/protocol/src/types.ts:98-113`, `packages/api/gateway/src/remote-error-codes.ts:15-39`; carrier-local code: `packages/api/gateway/src/client/stream-client.ts:16-24`.
   - Rust declarations/uses: `rust/crates/api/gateway/src/units/u001/error.rs:23-69`, `:226-245`; carrier constant: `rust/crates/api/gateway/src/units/u001/remote_stream.rs:21`.

6. **Route inventory overlap is currently small but exact where present**: `/api` and `/api/remote.mux`.
   - Oracle `/api`: `packages/client/connection/src/index.ts:124-134`; mux route: `packages/api/gateway/src/index.ts:279-287`.
   - Rust axum wildcard `/api/{*endpoint}`: `rust/crates/host/src/lib.rs:95-99` (normalized as an inference to prefix `/api`); mux constant: `rust/crates/host/src/rpc.rs:19`.

## Baseline gaps

`baseline-summary.json` and `wire-diff.json` report:

- **257 compared facts**
- **51 matches**
- **0 canonical differences**
- **206 missing-in-rust**
- **0 missing-in-oracle**

Missing-in-rust by broad category:

- **142 error codes**, primarily domain-level `RemoteErrorDetailsMap` entries from unimplemented feature packages.
- **24 SDK JSON-RPC facts**: the entire newline-delimited SDK protocol surface is absent.
- **18 feature HTTP routes** extracted from the oracle but absent in the Rust scan.
- **15 authentication facts**: browser/API/remote cookies and pairing payload shapes are absent.
- **4 constants**, **3 Connection RPC validator/fallback facts**.

Important placeholders proving the gaps:

- SDK protocol migration unit is only a placeholder: `rust/crates/sdk/protocol/src/units/u004c/mod.rs:1-3`.
- Remote connection migration units are placeholders: `rust/crates/client/remote-connection/src/units/u134a/mod.rs:1-3`, `u134b/mod.rs:1-3`, `u134c/mod.rs:1-3`.
- Token authentication migration unit is a placeholder: `rust/crates/host/authentication-token/src/units/u010c/mod.rs:1-3`.
- WebServer migration unit is a placeholder: `rust/crates/host/webserver/src/units/u007c/mod.rs:1-3`.

## Authentication payload shape captured in fixtures

`protocol-fixtures.json` separates unsigned payload JSON from signed cookie transport. It never contains real credentials.

Verified oracle facts:

- Local browser cookie payload v1 fields are `version`, `authority`, `issuedAt`, `expiresAt`; v2 adds `id` (`packages/host/authentication-token/src/browser-auth.ts:41-53`).
- Local cookie value format is `v<version>.<base64url-json-payload>.<base64url-hmac-sha256>`, with HMAC input equal to the payload body (`browser-auth.ts:201-234`).
- `/connect` accepts query `token` and optional single `interactions=answer|none`, then redirects to `./api/remote.mux` with a v2 cookie (`browser-auth.ts:375-409`).
- Remote browser cookie payload has exactly `version`, `authority`, `issuedAt`, `expiresAt`; value format is `v1.<base64url-json-payload>.<base64url-hmac-sha256>`, with HMAC input `v1.<base64url-json-payload>` (`packages/client/remote-connection/src/remote-auth.ts:29-34`, `:160-199`).
- Pairing operations are `request`, `status`, `cancel`; input is strict `{ id: uuid, secret: base64url-43 }`, maximum body 1024 bytes (`packages/client/remote-connection/src/pairing-routes.ts:12-15`, `:26-48`, `:59-120`).

## Inference and limitations

Separate these from verified facts:

- `/api/{*endpoint}` in axum is normalized to route presence `/api`. That normalization is marked `verified-static-literal-route-inference`; the harness does not prove axum wildcard edge semantics or auth parity.
- Schema canonicalization encodes the protocol grammar after locating exact-key parser branches. It detects structural drift in known fields, but it is not a parser differential-test execution harness.
- The SDK method extraction inventories method names and shapes from type maps, not every nested TypeScript type. Full nested type parity still needs a type projector.
- HTTP route scanning is static and intentionally broad across production packages. Dynamic route construction can be missed; route absence means “not found by this scanner,” not proof of absence.
- Error-code extraction distinguishes declared `RemoteErrorDetailsMap` entries in TypeScript from string literals in Rust because Rust does not yet expose a merged declarative map. The 25 matches are strong; the 142 missing entries are mostly legitimate implementation gaps but should be triaged by owning lanes.
- Fixtures are positive examples, not a fuzz corpus. They are suitable for snapshot/parser implementers and as review fixtures, not as proof of runtime behavior.
