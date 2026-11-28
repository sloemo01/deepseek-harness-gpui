# Session format migration matrix

Lane: `session-format-migration-matrix`. This directory is an oracle artifact for the Rust/GPUI rewrite. It does not audit or modify production Rust implementation code.

## Artifacts

- `session-format-migration-matrix.json` — self-contained machine-readable matrix: versions, physical framing, event inventories, migration ordering, edge transformations, directionality, compatibility rules, discriminators, validation modes, failure behavior, publication contract, and citations.
- `event-presence-matrix.csv` — event-presence matrix for the selected V0–V3 checkpoint schemas and the current V4 schema.
- `migration-edges.csv` — compact edge summary for implementation planning.
- `build_matrix.py` — reproducible artifact generator. It reads only the TypeScript oracle checkout.
- `validate_matrix.py` — self-contained internal consistency validator. Run: `python3 validate_matrix.py` from this directory.

Validation run in this worktree: `python3 -m py_compile build_matrix.py validate_matrix.py`, `python3 build_matrix.py`, and `python3 validate_matrix.py`; the final result was `matrix validation passed`.

## Evidence status

Facts in the JSON cite exact files under `/Users/devin/repos/deepseek-harness`. `verified` means directly stated or implemented there. `derived` is reserved for pure set arithmetic over those inventories. The JSON has an `explicit_non_inferences` section; in particular, this is not a Rust parity audit and it does not claim downgrade or fallback support.

One important evidence distinction: the historical schema inventories are checkpoint inventories, not complete proof of every legal same-version variant. `/Users/devin/repos/deepseek-harness/docs/persistence-changes/historical-formats/README.md` lines 42–46 states that a format number does not identify every event payload revision and that same-version additions can produce other valid inventories.

## Writer and chain authority

- Current checkout writer: **Session format V4**, from `/Users/devin/repos/deepseek-harness/packages/core/session/src/types.ts` lines 68–90.
- Latest finalized version: **V4**; latest released version: **V4**, evidence tag `dsh-v0.2.0-rc.2`, from `/Users/devin/repos/deepseek-harness/docs/session-format-status.md` lines 31–49.
- Static catalog order is exactly codecs V0,V1,V2,V3,V4 and migrations `0->1`, `1->2`, `2->3`, `3->4`, from `/Users/devin/repos/deepseek-harness/packages/session/session-format-catalog/src/generated.ts` lines 15–48.
- The low-level constructor requires exactly one codec for every integer 0..4 and exactly one adjacent migration for every integer edge 0→1 through 3→4. Duplicates, gaps, and nonleading extras fail construction. Source version `v` plans only the contiguous suffix `v->v+1 … 3->4`; V4 slices to an empty chain and bypasses migration. See `/Users/devin/repos/deepseek-harness/packages/session/session-format/src/chain.ts` lines 24–87 and `/Users/devin/repos/deepseek-harness/packages/session/session-format/src/catalog.ts` lines 29–43.
- Stage state is per artifact. Events flow synchronously upstream to downstream; `finish()` settles upstream before downstream. See `/Users/devin/repos/deepseek-harness/packages/session/session-format/src/chain.ts` lines 94–126 and 208–241.

## Version matrix

| Version | Canonical raw basename | Physical inherited cut | Physical event framing | Selected schema event count | Defining representation |
|---|---|---|---|---:|---|
| V0 | `session.jsonl` | optional numeric header `seedLength`; presence means seeded | ordinary rows plus packed `text-chunks`, `reasoning-chunks`, `tool-call-chunks`; compressed source ranges | 51 | top-level `assistant/chunk`; no embedded assistant stream |
| V1 | `session.v1.jsonl` | same `seedLength` layout | same shared V0/V1 layout | 51 | top-level `assistant/chunk`; no `assistant/attempt` |
| V2 | `session.v2.jsonl` | last `session/end-seed` with `data.inherited:true`; header has boolean `isSeeded` and no numeric cut | one event per row; compressed source ranges | 53 | embedded assistant streams in `assistant/message` / `assistant/attempt`; replacement endpoints `start/end` |
| V3 | `session.v3.jsonl` | same marker-derived cut | V2 framing plus V3 admission | 57 | `system/message`, explicit `surfaceOp`, `startSeq/endSeq`, PTC event tags |
| V4 | `session.v4.jsonl` | same marker-derived cut | V2 framing plus native V4 admission | 65 in current checkout | tool-role results, producer-owned sources, developer messages, current same-version family |

Exact source references:

- V0: `/Users/devin/repos/deepseek-harness/docs/persistence-changes/historical-formats/v0.md` lines 10–43.
- V1: `/Users/devin/repos/deepseek-harness/docs/persistence-changes/historical-formats/v1.md` lines 10–43.
- V2: `/Users/devin/repos/deepseek-harness/docs/persistence-changes/historical-formats/v2.md` lines 10–43 and `/Users/devin/repos/deepseek-harness/packages/session/session-format-v1-to-v2/src/codec.ts` lines 19–183.
- V3: `/Users/devin/repos/deepseek-harness/docs/persistence-changes/historical-formats/v3.md` lines 10–43 and `/Users/devin/repos/deepseek-harness/packages/session/session-format-v2-to-v3/src/codec.ts` lines 14–76.
- V4: `/Users/devin/repos/deepseek-harness/packages/session/session-format-v3-to-v4/README.md` lines 214–285 and `/Users/devin/repos/deepseek-harness/packages/session/session-format-v3-to-v4/src/codec.ts` lines 19–75.
- Filename rule: `/Users/devin/repos/deepseek-harness/packages/session/session-format/src/filename.ts` lines 7–32.

Compression is orthogonal to logical format version. JSONL persistence supports configured `zstd` (the default) or `none`; zstd appends `.zstd` to the same canonical generation basename. Generation discovery parses the configured encoding and rejects canonical artifacts in the opposite encoding as an encoding mismatch rather than transcoding or falling back. See `/Users/devin/repos/deepseek-harness/packages/session/session-persistence-jsonl/src/format.ts` lines 34–77 and `/Users/devin/repos/deepseek-harness/packages/session/session-persistence-jsonl/src/index.ts` lines 1665–1687.

## Migration edge summary

| Edge | Cardinality | Required core transformations | Closed/open source policy |
|---|---|---|---|
| 0→1 | logical-event count preserving | version-only header advancement plus bounded legacy normalization: compact event names, steering messages, retired turn reasons, request `messagePrefix`, deterministic retry/compaction/message ids, legacy message wrappers | closed alpha inventory; unknown events refuse even when `ignorable:true` |
| 1→2 | cardinality-changing, densely renumbered | consume top-level assistant chunks into embedded streams; emit `assistant/attempt` for unclaimed settled attempts; insert bounded interrupted turn ending; split legacy embedded goal change; convert `seedLength` to inherited end-seed marker | closed V1 inventory; unknown events refuse even when ignorable |
| 2→3 | cardinality-changing when system messages are inserted | promote system prompt text to protected `system/message` nodes; rename exact preset `code` to `ptc`; rename code-dispatch tags and attribution; canonicalize replacement endpoints and empty request-header optionals | closed audited V2 inventory plus `feedback/message-put/delete`; unknown or unaudited input refuses |
| 3→4 | usually coordinate-preserving; can insert interruption endings and append catalog facts | lift tool results to role `tool`; rewrite plugin source wrappers; namespace unknown ignorable events/content; close evidenced interrupted turns; append evidenced missing subagent catalog facts | fixed `RELEASED_V3_EVENT_TYPES`; unknown required events refuse, unknown ignorable events become `plugin:<original>` |

The JSON contains exact transformation order, remapped reference fields, delivery-generation guards, audited payload positions, refusal lists, and citations for every edge. The authoritative prose specifications are:

- `/Users/devin/repos/deepseek-harness/packages/session/session-format-v0-to-v1/README.md` lines 43–48.
- `/Users/devin/repos/deepseek-harness/packages/session/session-format-v1-to-v2/README.md` lines 44–53.
- `/Users/devin/repos/deepseek-harness/packages/session/session-format-v2-to-v3/README.md` lines 53–137.
- `/Users/devin/repos/deepseek-harness/packages/session/session-format-v3-to-v4/README.md` lines 43–202.

## Directionality and compatibility

| Stored header version | Current V4 reader action | Chain |
|---|---|---|
| malformed / absent / invalid integer | malformed; no codec dispatch | none |
| 0 | migration-required | `0->1`, `1->2`, `2->3`, `3->4` |
| 1 | migration-required | `1->2`, `2->3`, `3->4` |
| 2 | migration-required | `2->3`, `3->4` |
| 3 | migration-required | `3->4` |
| 4 | current; no migration runs | empty |
| 5 or newer | unsupported newer format | none; refuse before body interpretation |

There is **no downgrade operation** and no inverse migration chain. The V4 acknowledgement explicitly records that V3 readers refuse the newer generation: `/Users/devin/repos/deepseek-harness/docs/persistence-changes/2026-09-16-session-format-v4.md` lines 94–99.

Same-version files do not normalize through migrations. A version integer identifies a family of retained representations. Safe same-version evolution includes optional property additions, required-to-optional relaxation, ordinary event additions, and certain higher `data.version` alternatives. Required-property additions, type changes, removals/renames, and header/envelope changes require compatibility review or a version bump. A bump is justified only when an effective discriminator cannot prevent unsafe interpretation. See `/Users/devin/repos/deepseek-harness/docs/persistence-changes/README.md` lines 48–73 and `/Users/devin/repos/deepseek-harness/docs/cookbook/adding-a-session-format-version.md` lines 29–33.

The event-type compatibility discriminator is explicit: unknown required events must refuse reconstruction; `ignorable:true` marks only information whose omission cannot affect reconstruction. See `/Users/devin/repos/deepseek-harness/packages/core/session/src/types.ts` lines 521–531 and `/Users/devin/repos/deepseek-harness/packages/core/session/src/known-event-types.ts` lines 8–22.

## Failure and publication behavior

Critical behavior to reproduce in Rust:

1. Header-only reads return `current`, `migration-required`, `unsupported`, or `malformed` without reading event bodies (`/Users/devin/repos/deepseek-harness/packages/session/session-format/src/catalog.ts` lines 45–90).
2. A future version is **unsupported, not corruption**. The JSONL scanner checks that direction before applying current structural validation (`/Users/devin/repos/deepseek-harness/packages/session/session-persistence-jsonl/src/format.ts` lines 333–346).
3. Strict recovery fails at the first bad row. Recoverable mode may drop one malformed/gapped row and its uncommitted suffix, but a later decoded `turn/end` makes the original issue fatal (`/Users/devin/repos/deepseek-harness/packages/session/session-format/README.md` lines 44–49).
4. `validation:'current'` applies installed current validation. `validation:'transformed'` validates a migrated artifact under released current rules but gives already-current input only codec validation (`/Users/devin/repos/deepseek-harness/packages/session/session-format/README.md` lines 44–49).
5. Partial emissions are not success. Only `finish()` returning a fully validated artifact is authoritative.
6. Historical body restoration requires explicit V3→V4 child evidence, including an explicitly empty array for no children. The unbound edge refuses in `createStage` (`/Users/devin/repos/deepseek-harness/packages/session/session-format-v3-to-v4/src/migration.ts` lines 16–41).
7. Unsupported conversion is distinct from corruption. Persistence reports that the source artifact remains unchanged and publishes no partial successor (`/Users/devin/repos/deepseek-harness/packages/session/session-persistence-jsonl/src/index.ts` lines 854–875).
8. Read-only historical opens prepare in memory without writing. Write opens verify and publish only the final current successor before append. The source path, bytes, and inode remain unchanged; no predecessor is rewritten or deleted (`/Users/devin/repos/deepseek-harness/docs/cookbook/adding-a-session-format-version.md` lines 73–81).
9. Publication writes and syncs a temporary successor, verifies the complete stage in isolation, revalidates source/related evidence, then exclusively links or renames it. A competing target is accepted only when it carries the exact already-verified migrated byte prefix; bytes after that prefix may be an append tail and are not revalidated by that prefix comparison. Otherwise it is a target conflict, never an overwrite (`/Users/devin/repos/deepseek-harness/packages/session/session-persistence-jsonl/src/generation.ts` lines 483–521 and 883–999).
10. Generation selection chooses the numerically highest canonical generation. A corrupt, unsupported, or newer selected generation does not fall back to an older predecessor (`/Users/devin/repos/deepseek-harness/packages/session/session-persistence-jsonl/src/index.ts` lines 1678–1687; cookbook lines 73–81).
11. Duplicate session ids across project directories fail loudly rather than selecting one copy (`/Users/devin/repos/deepseek-harness/packages/session/session-persistence-jsonl/src/index.ts` lines 1690–1706).

## Implementation cautions

- Do not treat the CSV schema-inventory diff as the migration mapping. For example, `feedback/message-put/delete` appear in the selected V2 schema inventory but are same-version inventory entries audited by V2→V3, not events synthesized by V1→V2. Similarly, the fixed released V3 reader vocabulary has 58 names while the selected V3 checkpoint schema has 57 events: `workspace/changes` is a same-version V3 addition absent from that checkpoint (`/Users/devin/repos/deepseek-harness/packages/session/session-format-v3-to-v4/src/extension-identities.ts` lines 5–68). The JSON marks inventory diffs as `derived` and gives this warning in each row.
- Do not flatten all compatibility into the version integer. Event type, `ignorable`, `surfaceOp`, `session/end-seed.data.inherited`, delivery `sessionFormatVersion`, message `role`/`source.kind`, content block `type`, payload `version`, and assistant stream record `type` are active discriminators.
- Do not invent zero for an unknown inherited cut. The exact cut is logical event count, not physical row count; marker-based edges derive it at EOF when necessary.
- Do not recursively rewrite arbitrary numbers or strings. Each edge remaps only enumerated same-artifact reference fields; captured coordinates, ids, turn/step numbers, stream indexes, tool arguments, replay state, and opaque JSON retain their values.
