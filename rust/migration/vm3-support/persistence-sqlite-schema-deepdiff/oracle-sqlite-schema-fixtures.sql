-- Oracle SQLite schema fixtures extracted for validation/diff review.
-- Source oracle revision: 4b399c39a6d1479cd84ca591b4d7c88e24d38a96
-- These fixtures are validation inputs, not production implementation code.

-- ============================================================================
-- session-persistence-sqlite: exact DDL extracted from sqlite.ts createSchema
-- and createAncestrySchema with constants substituted.
-- ============================================================================
CREATE TABLE segments (
      segment_uuid TEXT PRIMARY KEY, parent_segment_uuid TEXT REFERENCES segments(segment_uuid), parent_end_seq INTEGER,
      base_seq INTEGER NOT NULL CHECK(base_seq >= 0),
      CHECK((parent_segment_uuid IS NULL AND parent_end_seq IS NULL AND base_seq = 0)
        OR (parent_segment_uuid IS NOT NULL AND parent_end_seq IS NOT NULL AND parent_end_seq >= 0 AND parent_segment_uuid != segment_uuid))
    ) STRICT;
    CREATE TABLE traces (
      trace_uuid TEXT PRIMARY KEY, header TEXT NOT NULL,
      tail_segment_uuid TEXT NOT NULL REFERENCES segments(segment_uuid),
      inherited_count INTEGER NOT NULL CHECK(inherited_count >= 0)
    ) STRICT;
    CREATE UNIQUE INDEX exclusive_trace_head ON traces(tail_segment_uuid);
    CREATE TABLE frames (
      segment_uuid TEXT NOT NULL REFERENCES segments(segment_uuid),
      start_seq INTEGER NOT NULL CHECK(start_seq >= 0), end_seq INTEGER NOT NULL CHECK(end_seq > start_seq),
      codec INTEGER NOT NULL CHECK(codec IN (0, 1)), payload BLOB NOT NULL, PRIMARY KEY(segment_uuid, start_seq)
    ) STRICT;
    CREATE TRIGGER frames_no_update BEFORE UPDATE ON frames BEGIN SELECT RAISE(ABORT, 'frames are append-only'); END;
    CREATE TRIGGER frames_no_delete BEFORE DELETE ON frames BEGIN SELECT RAISE(ABORT, 'frames are append-only'); END;
    CREATE TRIGGER segments_no_reparent BEFORE UPDATE OF parent_segment_uuid, parent_end_seq, base_seq ON segments
      BEGIN SELECT RAISE(ABORT, 'segment ancestry is immutable'); END;
    PRAGMA application_id = 1146310723; PRAGMA user_version = 1;
CREATE TABLE segment_ancestors (
      segment_uuid TEXT NOT NULL REFERENCES segments(segment_uuid),
      ancestor_uuid TEXT NOT NULL REFERENCES segments(segment_uuid),
      end_seq INTEGER NOT NULL CHECK(end_seq >= 0),
      PRIMARY KEY(segment_uuid, ancestor_uuid), CHECK(segment_uuid != ancestor_uuid)
    ) STRICT, WITHOUT ROWID;
    CREATE TRIGGER segments_index_ancestors AFTER INSERT ON segments WHEN NEW.parent_segment_uuid IS NOT NULL BEGIN
      INSERT INTO segment_ancestors VALUES (NEW.segment_uuid, NEW.parent_segment_uuid, NEW.parent_end_seq);
      INSERT INTO segment_ancestors SELECT NEW.segment_uuid, ancestor_uuid, end_seq
        FROM segment_ancestors WHERE segment_uuid = NEW.parent_segment_uuid;
    END;
    CREATE TRIGGER ancestors_no_update BEFORE UPDATE ON segment_ancestors
      BEGIN SELECT RAISE(ABORT, 'segment ancestry is immutable'); END;
    CREATE TRIGGER ancestors_no_delete BEFORE DELETE ON segment_ancestors
      BEGIN SELECT RAISE(ABORT, 'segment ancestry is immutable'); END;

-- ============================================================================
-- storage-sqlite: normalized oracle fixture. The u_<unit>_<table> name is a
-- pattern illustration; real DDL validates/interpolates concrete lowercase names.
-- ============================================================================
CREATE TABLE units (
  name    TEXT PRIMARY KEY,
  version INTEGER NOT NULL
) STRICT;
CREATE TABLE unit_globals (
  unit  TEXT PRIMARY KEY REFERENCES units(name),
  value TEXT NOT NULL
) STRICT;
-- Dynamic per-unit record tables use this shape, with validated unit/table segments:
CREATE TABLE "u_<unit>_<table>" (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;
PRAGMA user_version = 1;

-- ============================================================================
-- session-query-sqlite: normalized oracle fixture including connection-local
-- temporary schema. Execute in a scratch database only.
-- ============================================================================
PRAGMA application_id = 1146308689; -- 0x44534851 / DSHQ
CREATE TABLE search_state (
  singleton         INTEGER PRIMARY KEY CHECK (singleton = 1),
  global_generation INTEGER NOT NULL
) STRICT;
INSERT OR IGNORE INTO search_state (singleton, global_generation) VALUES (1, 0);
CREATE TABLE persisted_sessions (
  id             TEXT PRIMARY KEY,
  version        INTEGER NOT NULL,
  created_at     INTEGER NOT NULL,
  cwd            TEXT,
  parent_session TEXT,
  seed_length    INTEGER,
  delegation_depth INTEGER,
  agent_preset  TEXT,
  revision       TEXT NOT NULL,
  generation     INTEGER NOT NULL
) STRICT;
CREATE VIRTUAL TABLE persisted_docs USING fts5(
  text,
  session_id UNINDEXED,
  seq UNINDEXED,
  type UNINDEXED,
  time UNINDEXED,
  surface UNINDEXED,
  codepoint_length UNINDEXED,
  tokenize = 'unicode61'
);
CREATE TEMP TABLE live_sessions (
  id             TEXT PRIMARY KEY,
  version        INTEGER NOT NULL,
  created_at     INTEGER NOT NULL,
  cwd            TEXT,
  parent_session TEXT,
  seed_length    INTEGER,
  delegation_depth INTEGER,
  agent_preset  TEXT,
  fingerprint    TEXT NOT NULL,
  persisted      INTEGER NOT NULL CHECK (persisted IN (0, 1)),
  generation     INTEGER NOT NULL
) STRICT;
CREATE VIRTUAL TABLE temp.live_docs USING fts5(
  text,
  session_id UNINDEXED,
  seq UNINDEXED,
  type UNINDEXED,
  time UNINDEXED,
  surface UNINDEXED,
  codepoint_length UNINDEXED,
  tokenize = 'unicode61'
);
PRAGMA user_version = 8;
