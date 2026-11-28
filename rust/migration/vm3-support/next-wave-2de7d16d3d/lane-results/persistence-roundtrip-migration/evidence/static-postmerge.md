# Static post-merge evidence (3e49246a50)

## Composition present

- `rust/crates/boot/app-boot/src/units/u093a/persistence.rs:45-54`: registers JSONL and SQLite backend factories with the loader registry.
- `rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs:2779-2808`: `JsonlSessionPersistencePlugin`; `apply` constructs u020b and calls `runtime::install_in_context`.
- `rust/crates/session/session-persistence-sqlite/src/units/u027c/sqlite.rs:2557-2566`: `SqliteSessionPersistencePlugin`; `apply` starts the store and calls `runtime::install_in_context`.
- `packages/bundle/base/cordis.patch.yml:142-145`: base profile includes `@deepseek-ai/dsh-session-persistence-jsonl` with root `!!js dshHomePath('sessions')`.

## WTB-011 unresolved

`rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs:1235-1243`:

```rust
if selected.source_version < u64::from(SESSION_FORMAT_VERSION) {
    return Err(unsupported(
        format!(
            "{}; historical migration requires the Session format catalog integration hook (raw log: {})",
            session_format_version_refusal(id.as_str(), selected.source_version),
            selected.source_path.display()
        ),
        Some(selected.source_path),
    ));
}
```

`rust/crates/session/session-persistence-jsonl/Cargo.toml` dependencies include `dsh-session-session-format` and `dsh-session-session-persistence`, but not `dsh-session-session-format-catalog`.

Oracle integration for comparison:

- `packages/session/session-persistence-jsonl/src/index.ts:522-529`: prepares/publishes stored migration before write handle adoption.
- `packages/session/session-persistence-jsonl/src/index.ts:762-827`: prepares historical migration, child facts, worker verification, identity checks.
- `packages/session/session-persistence-jsonl/src/index.ts:829-840`: publishes the immutable successor.
- `packages/session/session-persistence-jsonl/src/catalog-migration.ts:31-92`: `prepareCatalogFacts` and physical validation.

## WTB-012 unresolved

`rust/crates/session/session-persistence-jsonl/src/units/mod.rs:1-3` publicly exports u020a/u020b/u020c.

`rust/crates/session/session-persistence-jsonl/src/units/u020a/mod.rs:116-129` writes a whole buffer using `std::fs::write` after optional whole-buffer compression.

`u020a/mod.rs:319-339` reads the entire existing log into memory, appends rows, and rewrites the whole file in place.

## SQLite legacy import not integrated

`rust/crates/session/session-persistence-sqlite/src/units/u027c/sqlite.rs:1109-1113` returns `NotFound` when the SQLite database file does not exist; `1115-1118` returns `NotFound` when no row exists.

`sqlite.rs:1154-1187` exposes `acquire_session_lease` and `import_legacy`; recursive search found no production caller.

`sqlite.rs:2562-2566` installs `SqliteStore` directly through `runtime::install_in_context`; no legacy migration wrapper exists.

`rust/crates/session/session-persistence-sqlite/Cargo.toml` has no `dsh-session-session-persistence-jsonl` dependency.

Oracle integration for comparison:

- `packages/session/session-persistence-sqlite/src/index.ts:50-51`: constructs JSONL backend and passes it into SQLite persistence.
- `packages/session/session-persistence-sqlite/src/migration.ts`: serialized `LegacySessionMigration` uses `jsonl.prepare`, lease acquisition, `sqlite.importLegacy`, publication, write ownership handoff, and close admission control.

## Probe/test artifacts

- `focused-probe-main.log`: original baseline direct JSONL/SQLite roundtrips and v3 migration refusal.
- `focused-probe-postmerge.log`: post-merge direct roundtrips, v3 migration refusal, and passing runtime create/fork/close/resume probe.
- `cargo-test-jsonl-main.log`: 33/33 passed.
- `cargo-test-sqlite-main.log`: 15/15 passed.
- `cargo-test-format-catalog-main.log`: 5/5 passed.
- `cargo-test-persistence-postmerge.log`: post-merge JSONL 33/33 and SQLite 15/15 passed.
