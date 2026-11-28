# SQLite schema deep diff — persistence lane

Lane: `persistence-sqlite-schema-deepdiff`  
Output scope: `rust/migration/vm3-support/persistence-sqlite-schema-deepdiff/` only.

## Inputs and evidence boundary

Read-only inputs inspected at these revisions:

- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Rust/GPUI target: `/Users/devin/repos/deepseek-harness-gpui` at `0d376f500048e17aebc1cd098b1e34ea8d4f93a0`

Unless explicitly labeled **inference**, every statement below is a **verified fact** from the cited file/line or from executing `validate_sqlite_schemas.py`. No production implementation directory, manifest, lockfile, test, or TypeScript file was edited. No Rust compilation was run, per the shared-VM collision rules.

## Artifacts

- `schema-inventory.json` — machine-readable inventory of the three oracle SQLite databases, their objects, versions, pragmas, payload encodings, foreign keys, migration/version behavior, corruption behavior, and current Rust status.
- `schema-diff-matrix.csv` — review-friendly parity matrix with severity and evidence columns.
- `oracle-sqlite-schema-fixtures.sql` — scratch-database schema fixture. The Session Segment section is mechanically extracted from the TypeScript DDL with constants substituted; storage/query sections are normalized representations. This is validation input, not production code.
- `validate_sqlite_schemas.py` — self-contained Python stdlib validator/differ. It materializes schemas in memory, checks constraints/triggers/foreign keys/FTS behavior, statically extracts TypeScript and Rust Segment DDL, compares object semantics, and writes a JSON report.
- `validation-report.json` — generated result from the validator run in this directory.

Run again with:

```sh
python3 validate_sqlite_schemas.py \
  --oracle-root /Users/devin/repos/deepseek-harness \
  --target-root /Users/devin/repos/deepseek-harness-gpui \
  --output validation-report.json
```

The script was syntax-checked with `python3 -m py_compile validate_sqlite_schemas.py` and executed successfully. Fixture result: all 16 Session Segment checks, all 6 storage checks, and all 7 session-query checks passed. The Session Segment TypeScript/Rust comparison found all 11 schema objects present, all normalized SQL matching, all columns matching, and all foreign keys matching; literal `sqlite_master` SQL does not match for 8 objects because of whitespace/layout differences.

## Oracle schema extraction summary

### 1. `session-persistence-sqlite`: authoritative Segment event store

Primary oracle files:

- `packages/session/session-persistence-sqlite/src/sqlite.ts`
- `packages/session/session-persistence-sqlite/src/persistence.ts`
- `packages/session/session-persistence-sqlite/src/codec.ts`
- `packages/session/session-persistence-sqlite/src/frame.ts`
- `packages/session/session-persistence-sqlite/src/migration.ts`

Verified identity and open behavior:

- Physical schema `SCHEMA_VERSION` is `1`; `APPLICATION_ID` is `0x44535043` (`DSPC`, decimal `1146310723`) (`sqlite.ts:31-33`).
- Database path is `<root>/.segments/sessions.sqlite` (`persistence.ts:38-42`).
- The file is exclusively created with mode `0600`; created directories use mode `0700` and newly created directory entries are synchronized on POSIX (`sqlite.ts:210-216`, `sqlite.ts:259-278`).
- Connection setup uses `PRAGMA foreign_keys = ON`, `PRAGMA synchronous = FULL`, and `PRAGMA journal_mode = WAL`; WAL acquisition retries only bounded `SQLITE_BUSY` failures within the 5000 ms timeout (`sqlite.ts:217-234`, constants at `sqlite.ts:35-46`).
- Initialization runs in an immediate transaction. A zero `user_version` plus zero `application_id` is accepted only if there are no tables; exact current identity is accepted; all other identity combinations reject with `SESSION_STORAGE_FORMAT` and leave the database intact (`sqlite.ts:235-244`).

Verified objects (`sqlite.ts:287-330`):

- `segments` STRICT table: `segment_uuid` primary key; self-referencing `parent_segment_uuid`; `base_seq >= 0`; root/child shape checks prevent self-parenting and malformed roots.
- `traces` STRICT table: `trace_uuid` primary key, JSON `header` text, required tail Segment foreign key, nonnegative `inherited_count`.
- `exclusive_trace_head` unique index on `traces(tail_segment_uuid)`.
- `frames` STRICT table: composite primary key `(segment_uuid,start_seq)`, parent Segment foreign key, nonnegative start, `end_seq > start_seq`, codec restricted to `0` or `1`, binary payload.
- Append-only triggers reject every frame update/delete.
- `segments_no_reparent` makes parentage and base offsets immutable.
- `segment_ancestors` is STRICT and `WITHOUT ROWID`, has foreign keys to both child and ancestor Segments, composite primary key `(segment_uuid,ancestor_uuid)`, nonnegative end, and no self-ancestry.
- `segments_index_ancestors` inserts direct and transitive ancestor rows when a child Segment is inserted; update/delete triggers make ancestor rows immutable.
- There is only one explicit index. Primary keys create SQLite automatic indexes; the frame suffix lookup is expected to use `sqlite_autoindex_frames_1` (`tests/structure.spec.ts:154-156`).

Verified foreign keys: all five `REFERENCES` edges are listed in `schema-inventory.json`. None declares `ON UPDATE` or `ON DELETE`, so SQLite's default `NO ACTION` applies. Enforcement is per-connection and the store enables it (`sqlite.ts:223`).

Verified payload formats:

- `traces.header` is strict JSON text for logical Session format v4. Required shape includes `version`, `id`, `createdAt`, `isSeeded`; optional fields include absolute `cwd`, `parentSession`, `origin: "subagent"`, `agentPreset`, and `delegationDepth`, with missing depth normalized to `0` (`codec.ts:9-22`, `codec.ts:35-61`). A stored example is asserted in `tests/structure.spec.ts:173-174`.
- `frames.payload` contains newline-joined logical event JSON objects, not JSONL range encoding. `sourceEventSeqs` remains a flat array (`codec.ts:23-33`, `codec.ts:63-72`; verified physically in `tests/structure.spec.ts:160-181`).
- Frame codec `0` is UTF-8 JSON lines. Codec `1` is one Zstandard frame at level 3, selected only when compressed bytes are strictly smaller; otherwise writes fall back to codec `0` (`frame.ts:14-27`, `frame.ts:43-50`). Node decompression is asynchronous on the libuv pool (`frame.ts:52-67`).

Verified versioning and migration behavior:

- There are no physical SQLite schema migrations. Exact version `1` plus application id is required; incompatible versions are refused and retained unchanged (`sqlite.ts:235-244`; regression test `tests/structure.spec.ts:108-126`).
- Logical Session payloads are v4. A stored header with another version raises `SessionFormatUnsupportedError`; malformed headers raise `SessionPersistenceCorruptionError` (`sqlite.ts:163-180`; tests at `tests/storage-failures.spec.ts:99-136`).
- Legacy JSONL import is a data migration, not a SQLite schema migration. Imported history commits atomically as an independent root Segment (`sqlite.ts:591-607`), and legacy open sequencing is owned by `migration.ts:39-87`.

Verified integrity/error behavior:

- Append position is recovered from indexed frame ranges; Trace/Segment rows deliberately have no `next_seq` or `revision` columns (`tests/structure.spec.ts:128-158`).
- Frame insertion is contiguous. Group commits use transactions and per-batch savepoints so one batch failure can roll back only that batch while transaction-level failure rejects the whole group (`sqlite.ts:786-844`).
- Reads validate metadata shape, chain connectivity, frame continuity, event JSON, V4 relationships, and sequence contiguity before returning events (`sqlite.ts:691-779`).
- List/scan omits rows with corrupt or unsupported headers, while direct open/stat still reject; malformed metadata and identity mismatches are not omitted (`sqlite.ts:946-976`; `tests/storage-failures.spec.ts:99-123`).
- `SESSION_STORAGE_UNKNOWN` is retained permanently when commit/rollback outcome is unknowable (`sqlite.ts:95-102`, `sqlite.ts:332-358`).
- Corruption cases include non-database bytes, invalid header JSON, missing segments/parents, cycles, holes, invalid offsets, invalid frame payloads, and identity mismatch (`sqlite.ts:248-254`; `tests/storage-failures.spec.ts:138-159`, `tests/storage-failures.spec.ts:289-316`).
- Routing markers are strict `{id,database}` JSON files named by SHA-256 Session id; mismatches raise `SESSION_STORAGE_IDENTITY` (`persistence.ts:81-94`). Publication uses a synchronized temporary file and atomic hard-link installation on POSIX (`persistence.ts:121-154`). Commit-then-publication failure raises `SESSION_STORAGE_PUBLICATION` while committed rows remain authoritative (`sqlite.ts:609-616`; tests `tests/storage-failures.spec.ts:219-270`).

### 2. `storage-sqlite`: domain KV backend

Primary oracle files:

- `packages/storage/storage-sqlite/src/schema.ts`
- `packages/storage/storage-sqlite/src/index.ts`
- `packages/storage/storage-sqlite/src/unit.ts`
- `packages/storage/storage/src/backend.ts`

Verified schema and versioning:

- Physical layout version is `1`, stored in `PRAGMA user_version`; no application id is assigned (`schema.ts:14-20`).
- New database files are mode `0600`; directories are mode `0700`; `:memory:` skips filesystem setup (`schema.ts:35-65`).
- `foreign_keys=ON`; journal mode is a validated closed union `wal/delete/truncate/persist`, defaulting to `wal`; `memory` and `off` are deliberately excluded for durability (`schema.ts:22-29`, `schema.ts:76-87`, `index.ts:44-48`).
- Base tables are STRICT: `units(name TEXT PRIMARY KEY, version INTEGER NOT NULL)` and `unit_globals(unit TEXT PRIMARY KEY REFERENCES units(name), value TEXT NOT NULL)` (`schema.ts:89-100`).
- Every declared logical table becomes dynamic STRICT table `u_<unit>_<table>(key TEXT PRIMARY KEY, value TEXT NOT NULL)` (`index.ts:116-124`, `schema.ts:109-119`). Unit/table identifiers must match `^[a-z][a-z0-9_]*$` (`backend.ts:9-10`).
- Fresh databases stamp physical `user_version=1` only after base table creation succeeds. A failed materialization remains version 0 and can be repaired/reopened (`schema.ts:101-106`; regression test `tests/sqlite-backend.spec.ts:336-378`).
- Any nonzero physical version other than `1` rejects with `StorageError version-mismatch`; there are no physical migrations (`schema.ts:80-87`; test `tests/sqlite-backend.spec.ts:165-177`).
- Logical unit versions are stored per row in `units`. Exact descriptor versions or declared `compatibleVersions` open; incompatible unit versions reject. On the first mutation that changes data, data and the current unit version are committed atomically. Missing-key deletes do not advance the stamp (`index.ts:102-133`, `unit.ts:146-176`, contract text at `backend.ts:65-75`; behavior tests `tests/sqlite-backend.spec.ts:179-244`).

Verified payloads and errors:

- Record and global values are opaque JSON text produced by `JSON.stringify`; reads parse them back (`unit.ts:24-27`, `unit.ts:74-106`).
- Unparsable stored JSON raises `StorageError malformed-medium` (`unit.ts:95-106`; test `tests/sqlite-backend.spec.ts:380-399`).
- Prototype-polluting keys such as `__proto__` round-trip as own properties because loaded records use null-prototype objects (`unit.ts:77-84`; test `tests/sqlite-backend.spec.ts:322-334`).
- Batch deletes and unit version restamps use `BEGIN IMMEDIATE` transactions. If rollback succeeds, data and stamps are preserved; if rollback fails, `unknown-state` is retained and all later reads/writes/opens reject that same failure (`unit.ts:146-176`; tests `tests/sqlite-backend.spec.ts:66-141`, `tests/sqlite-backend.spec.ts:246-296`).

### 3. `session-query-sqlite`: disposable derived FTS index

Primary oracle files:

- `packages/session-query/session-query-sqlite/src/schema.ts`
- `packages/session-query/session-query-sqlite/src/index.ts`

Verified schema and versioning:

- Derived schema version is `8`; application id is `0x44534851` (`DSHQ`, decimal `1146308689`) (`schema.ts:7-12`).
- New database files are mode `0600`; existing file modes are preserved (`schema.ts:27-53`; tests `tests/sqlite.spec.ts:1280-1301`).
- Journal mode is the same closed union `wal/delete/truncate/persist`, default `wal`, but it is applied only after foreign/unrecognized database refusal (`schema.ts:54-78`, `index.ts:204-210`).
- Persistent objects are `search_state`, `persisted_sessions`, FTS5 virtual table `persisted_docs`, and FTS shadow tables (`schema.ts:103-139`). Temporary objects are `temp.live_sessions` and `temp.live_docs` (`schema.ts:141-168`).
- `search_state` is a singleton table (`singleton=1`) holding `global_generation`.
- `persisted_sessions` and `live_sessions` store scalar projected header/index metadata, not JSON blobs.
- `persisted_docs`/`live_docs` use FTS5 `unicode61`. Only `text` is indexed; `session_id`, `seq`, `type`, `time`, `surface`, and `codepoint_length` are `UNINDEXED` metadata columns.
- No foreign keys are declared. Session deletion manually deletes documents before the session row (`schema.ts:103-168`, `index.ts:572-581`).

Verified reset/refusal policy:

- This is derived state, not canonical data. A recognized `DSHQ` database with a different `user_version` is reset in place by dropping recognized derived tables and recreating at version 8 (`schema.ts:64-71`, `schema.ts:96-101`).
- A foreign nonzero application id, an uninitialized database with user tables, or a recognized database containing unknown user tables is refused before mutation (`schema.ts:54-67`, `schema.ts:87-94`; extensive regression coverage `tests/sqlite.spec.ts:1316-1421`).
- Open/reconciliation failures are wrapped as `SESSION_QUERY_INDEX_FAILED` (`index.ts:361-381`, `index.ts:479-485`).

## Cross-database version behavior

Verified facts:

- Session Segment persistence requires exact physical `user_version=1` plus `application_id=0x44535043`. The code does not branch on older versus newer physical versions; every other nonzero identity rejects intact. Logical Session headers separately require format v4 (`sqlite.ts:235-244`, `codec.ts:9-22`).
- KV storage requires fresh zero or exact physical `user_version=1`; it does not branch on older versus newer physical versions. Unit row versions open only when exactly current or explicitly listed in `compatibleVersions`; there is no numeric range or automatic migration ladder. The first effective mutation atomically restamps the current unit version (`schema.ts:51-107`, `index.ts:102-133`, `unit.ts:146-176`, `backend.ts:65-75`).
- Session query uses exact current derived `user_version=8`, but because the database is disposable derived state, any recognized `DSHQ` database with a different version is reset rather than migrated. Foreign or unknown-table databases are refused before mutation (`schema.ts` in `session-query-sqlite`: `54-101`, `103-139`).

**Inference:** "monotonic" is therefore a forward-only authoring discipline for future physical schema constants, not runtime behavior that infers direction and migrates. At the inspected oracle revision, none of the three SQLite databases has a versioned migration chain.

## Rust target comparison

### Implemented and matching

Verified by static extraction plus fixture execution:

- `rust/crates/session/session-persistence-sqlite/src/schema.rs` contains `SQLITE_SCHEMA_VERSION=1` and `SQLITE_APPLICATION_ID=0x44535043` (`schema.rs:9-14`).
- All 11 oracle schema objects are present in Rust DDL constants: four tables, one explicit unique index, and six triggers (`schema.rs:26-75`).
- Normalized SQL, column inventories, and foreign-key inventories match the oracle. See `validation-report.json`.
- STRICT tables, `WITHOUT ROWID` ancestry storage, checks, append-only triggers, and transitive ancestor trigger behavior are represented (`schema.rs:26-75`; fixture checks confirm the oracle behavior that the Rust DDL copies).
- `codec.rs` implements camelCase Session header/event JSON encode/decode helpers with flat `sourceEventSeqs` (`codec.rs:1-100`).
- `frame.rs` implements codec constants 0/1, zstd level 3, and strict-smaller compression fallback (`frame.rs:9-67`).
- `routing.rs` implements a strict `{id,database}` routing marker codec and `SESSION_STORAGE_IDENTITY` mismatch error (`routing.rs:1-78`).

### Verified differences and gaps

1. **Critical: authoritative provider behavior is absent.** `u027b` and `u027c` are still three-line placeholders (`rust/crates/session/session-persistence-sqlite/src/units/u027b/mod.rs:1-3`, `u027c/mod.rs:1-3`). Current Rust code has schema/codec/frame/routing helpers, but not the oracle's `SqliteStore`, `SqliteSessionPersistence`, create/open/read/append/fork/import/list/scan, commit grouping, live-write batching, write leases, lifecycle, or close/flush behavior (`oracle sqlite.ts:470-1198`, `persistence.ts:24-206`).

2. **High: WAL setup is missing.** Rust `init_or_verify_schema` applies `foreign_keys`, `synchronous=FULL`, and `busy_timeout` (`rust schema.rs:81-85`), but no `journal_mode=WAL` or WAL busy retry occurs anywhere in the inspected crate. The oracle explicitly retries WAL conversion around busy locks (`oracle sqlite.ts:223-234`).

3. **High: filesystem durability and atomic routing publication are missing.** Rust has a routing JSON codec but not the oracle's `0600` exclusive database creation, `0700` directory creation/fsync, temporary routing file, hard-link publication, directory synchronization, or session lock directories (`oracle sqlite.ts:208-278`, `persistence.ts:121-154`).

4. **Medium: fresh foreign database detection differs.** Oracle fresh validation asks whether any **tables** exist (`sqlite.ts:236-240`). Rust counts `table/index/trigger/view` objects (`schema.rs:107-122`). This is stricter for a view-only database. **Inference:** because indexes and triggers normally require tables, the practical behavior difference is primarily view-only or otherwise unusual schema objects.

5. **Medium: transaction unknown-outcome handling is incomplete.** Oracle aggregates original/rollback causes and permanently poisons the whole store (`sqlite.ts:332-358`). Rust's schema initializer maps commit failure but ignores rollback failure with `let _ = conn.execute_batch("ROLLBACK");` (`schema.rs:147-158`); because the store is absent, there is no sticky provider-wide failure state yet.

6. **Medium: literal schema text differs.** `sqlite_master.sql` is not byte-identical for 8 objects due to whitespace/column-layout differences, although normalized SQL and object semantics match. Treat this as forensic/format drift rather than a semantic schema mismatch.

7. **Medium: zstd is not wired as a production codec.** Node uses `node:zlib` directly (`frame.ts:9-12`). Rust exposes a `ZstdFrameCodec` trait and encode/decode hooks (`frame.rs:32-99`), but no concrete production codec implementation was found in the inspected crate. Rust decompression is synchronous trait dispatch rather than the oracle's asynchronous libuv decompression and grouped decode scheduling (`frame.ts:52-67`, `sqlite.ts:741-766`).

8. **Critical: `storage-sqlite` is not implemented in Rust.** The target crate is a shell plus placeholder `u028c` (`rust/crates/storage/storage-sqlite/src/lib.rs:1-7`, `units/u028c/mod.rs:1-3`). None of the oracle base schema, dynamic unit tables, logical version stamping, JSON payload handling, pragmas, or rollback poisoning exists.

9. **Critical: `session-query-sqlite` is not implemented in Rust.** The target crate is a shell plus placeholder `u033b` (`rust/crates/session-query/session-query-sqlite/src/lib.rs:1-7`, `units/u033b/mod.rs:1-3`). None of the oracle FTS5 schema, derived reset/refusal policy, temp live schema, scalar projection, or query error wrapping exists.

## Validation limitations

- The validator uses Python's bundled SQLite `3.53.4` on this VM. It validates schema semantics and enforcement behavior, not Node or rusqlite runtime behavior.
- TypeScript DDL is statically extracted, not executed through Node. Rust DDL constants are statically extracted, not compiled or executed through Rust.
- The literal-SQL comparison uses SQLite `sqlite_master.sql` after executing extracted DDL in memory. It is sensitive to formatting by design.
- No conclusion is made about unimplemented Rust units beyond the inspected placeholder files and currently present helper modules.
