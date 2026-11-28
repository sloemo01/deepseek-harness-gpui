# Harness: session persistence diff

Standalone validation/support harness for comparing the TypeScript session-persistence oracle with the Rust/GPUI rewrite. It is read-only for both source checkouts, uses only the Python standard library, does not build either repository, and writes only beside this README.

Inputs inspected for the generated report:

- TypeScript oracle `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Rust rewrite `/Users/devin/repos/deepseek-harness-gpui` at `0d376f500048e17aebc1cd098b1e34ea8d4f93a0`

## Files

- `session_persistence_diff.py` — executable stdlib-only diff harness.
- `fixtures/session-v4-golden.json` — logical v4 header/event fixture used by the independent JSONL reference probe.
- `session-persistence-diff-report.json` — generated machine-readable report with per-check evidence paths, symbols, and line numbers.

Run:

```sh
python3 session_persistence_diff.py
```

Optional arguments are `--ts-root`, `--rust-root`, `--fixture`, and `--out`. Exit status is `1` only for a hard comparison `fail`; `gap` means the checkout does not expose enough implemented Rust behavior to prove parity. The script was syntax-checked with `python3 -m py_compile` and executed successfully.

## Method and evidence boundary

The harness combines three kinds of evidence, kept separate in the JSON report:

1. **Verified static facts** extracted from exact source locations: constants, serialized field sets, event vocabularies, scanner features, migration declarations, ownership-unit placeholder state, and storage-contract ordering rules.
2. **Direct local probes of extracted text**: the TypeScript and Rust SQLite DDL are normalized, compared object-by-object, and executed into in-memory `sqlite3` databases; insert/update/delete trigger behavior is probed. This validates the extracted DDL text, not the implementations' runtime connection management.
3. **Independent Python reference model**: a golden JSONL v4 log is encoded, range-compressed, scanned, round-tripped, given a torn tail, and given a recoverable corrupt row. This model is derived from the cited TypeScript/Rust algorithms but does not execute either implementation; its check has `verified: false` in the report.

The report's `inferences` array is the only place where consequences beyond those direct observations are stated.

## Generated report result

Current summary: **22 checks — 18 pass, 0 fail, 4 gaps, 4 critical findings**.

Verified matching behavior includes:

- Session format v4: TypeScript `packages/core/session/src/types.ts:90` and Rust `rust/crates/core/src/events.rs:12`.
- SQLite schema identity `user_version=1`, `application_id=0x44535043`: TypeScript `packages/session/session-persistence-sqlite/src/sqlite.ts:32-33` and Rust `rust/crates/session/session-persistence-sqlite/src/schema.rs:10-12`.
- Frame codec constants UTF-8 `0`, Zstd `1`, level `3`: TypeScript `packages/session/session-persistence-sqlite/src/frame.ts:18-26` and Rust `rust/crates/session/session-persistence-sqlite/src/frame.rs:10-14`.
- Exact ordered 65-entry known-event vocabulary: TypeScript `packages/core/session/src/known-event-types.ts:22-88` and Rust `rust/crates/core/src/events.rs:16-82`.
- Exact five-event surface vocabulary: TypeScript `packages/core/session/src/types.ts:454-459` and Rust `rust/crates/core/src/events.rs:159-168`.
- JSONL physical header field names/optionality: TypeScript `packages/session/session-persistence-jsonl/src/format.ts:83-94` and Rust `rust/crates/session/session-persistence-jsonl/src/codec.rs:99-115`.
- SQLite logical header and event-envelope serialized field sets: TypeScript `packages/session/session-persistence-sqlite/src/codec.ts:12-33`; Rust `rust/crates/core/src/session_header.rs:35-50` and `rust/crates/core/src/events.rs:88-112`. The comparison accounts for both sides normalizing omitted `delegationDepth` to zero in SQLite codecs.
- Normalized SQLite DDL for `segments`, `traces`, `frames`, `segment_ancestors`, the unique head index, and immutability/ancestor triggers: TypeScript `packages/session/session-persistence-sqlite/src/sqlite.ts:287-330` and Rust `rust/crates/session/session-persistence-sqlite/src/schema.rs:27-75`. Both extracted DDL forms execute in Python SQLite and reject frame update/delete in the probe.
- JSONL scanner static semantics: torn-tail retention, committed-byte advancement, recoverable-tail suppression with `turn/end` failure, strict mode, and V4 admission before suppression: TypeScript `packages/session/session-persistence-jsonl/src/format.ts:386-538` and Rust `rust/crates/session/session-persistence-jsonl/src/codec.rs:297-502`.
- `sourceEventSeqs` profitable-run encoding (runs of at least three) and bounded expansion: TypeScript `packages/core/session/src/seq-ranges.ts:18-73` and Rust `rust/crates/core/src/seq_ranges.rs:41-118`.
- Generation filename and path-encoding rules: TypeScript `packages/session/session-format/src/filename.ts:14-30`, `packages/session/session-persistence-jsonl/src/format.ts:199-270`; Rust `rust/crates/session/session-format/src/filename.rs:12-42`, `rust/crates/session/session-persistence-jsonl/src/paths.rs:20-88`.
- Contiguous append ordering (`cursor + index`) and fail-closed unknown required event vocabulary: TypeScript `packages/session/session-persistence/src/storage-contract.ts:69-104,145-151` and Rust `rust/crates/session/session-persistence/src/contract.rs:47-95,120-141`.
- Generic migration-chain planner rejection of non-adjacent, duplicate, missing, and orphan edges: TypeScript `packages/session/session-format/src/chain.ts:41-77` and Rust `rust/crates/session/session-format/src/generation.rs:114-196`.

## Critical gaps and risks

1. **Concrete Rust format migrations are absent in the inspected checkout.** TypeScript declares the complete adjacent inventory at:
   - `packages/session/session-format-v0-to-v1/src/migration.ts:27-30`
   - `packages/session/session-format-v1-to-v2/src/migration.ts:43-46`
   - `packages/session/session-format-v2-to-v3/src/migration.ts:12-15`
   - `packages/session/session-format-v3-to-v4/src/migration.ts:15-18`
   - catalog assembly `packages/session/session-format-catalog/src/generated.ts:26-39`

   The corresponding Rust unit files are three-line placeholders ending in “Replace this placeholder…”: `rust/crates/session/session-format-v0-to-v1/src/units/u025a/mod.rs:3`, `u025b/mod.rs:3`, `u025c/mod.rs:3`, `rust/crates/session/session-format-v1-to-v2/src/units/u042c/mod.rs:3`, `rust/crates/session/session-format-v2-to-v3/src/units/u027a/mod.rs:3`, `rust/crates/session/session-format-v3-to-v4/src/units/u034b/mod.rs:3`, and catalog unit `rust/crates/session/session-format-catalog/src/units/u030c/mod.rs:3`. Real historical-format migration round-trips therefore cannot yet be validated.

2. **Rust backend implementation units are placeholders.** JSONL units `rust/crates/session/session-persistence-jsonl/src/units/u020a/mod.rs:3`, `u020b/mod.rs:3`, `u020c/mod.rs:3` and SQLite units `rust/crates/session/session-persistence-sqlite/src/units/u027b/mod.rs:3`, `u027c/mod.rs:3` expose no end-to-end create/open/append/import/lease implementation to compare with TypeScript `SqliteStore` (`packages/session/session-persistence-sqlite/src/sqlite.ts:123`) or `LegacySessionMigration` (`packages/session/session-persistence-sqlite/src/migration.ts:14`).

3. **Rust event decoding is broader at the codec boundary.** TypeScript SQLite `decodeEvent` uses a strict zod envelope (`ignorable` literal `true`, typed `surfaceOp`, numeric array `sourceEventSeqs`) at `packages/session/session-persistence-sqlite/src/codec.ts:23-33,69-72`. Rust `EventEnvelope` stores `Option<bool>` and `serde_json::Value` at `rust/crates/core/src/events.rs:88-112`, while `decode_event_json` at `rust/crates/session/session-persistence-sqlite/src/codec.rs:55-70` performs V4 admission plus serde decoding. Stricter `EventEnvelope::validate_at` exists at `rust/crates/core/src/events.rs:373-450`, but because the Rust SQLite backend is absent, the harness cannot verify that every production read path invokes it before use.

4. **Payload/surface validation depth is not yet proven in Rust.** TypeScript stored-event validation reaches `adoptSessionEvent` (`packages/core/session/src/index.ts:112-134`), which invokes message and surface validation; envelope/payload validation begins at `packages/core/session/src/validation.ts:94-135`. Rust `validate_stored_events` reaches envelope-level `validate_event_sequence` (`rust/crates/session/session-persistence/src/contract.rs:83-92`; `rust/crates/core/src/events.rs:345-365`). No Rust `SurfaceManager` equivalent was found in the inspected core/session-persistence sources. This is a scoped negative search, not proof that no equivalent exists elsewhere.

## Explicit inference, not verified fact

Rust frame compression accepts an optional `ZstdFrameCodec` (`rust/crates/session/session-persistence-sqlite/src/frame.rs:32-47`), while TypeScript directly uses `node:zlib` (`packages/session/session-persistence-sqlite/src/frame.ts:9,43-50`). If production Rust wiring passes `None` while configured for Zstd, writes degrade to UTF-8 and existing Zstd frames fail closed. The wiring was not present in the inspected implementation, so this is only a medium-confidence integration risk recorded in the report.
