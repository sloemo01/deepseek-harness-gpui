#!/usr/bin/env python3
"""Build the session-format migration matrix artifacts from verified oracle facts.

The generated JSON is self-contained. This builder reads the TypeScript oracle only
for the verbatim event inventories already captured in its generated persistence
references; it does not inspect or modify production Rust implementation code.
"""

from __future__ import annotations

import csv
import json
import re
from pathlib import Path

ORACLE = Path("/Users/devin/repos/deepseek-harness")
OUT = Path("/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/session-format-migration-matrix")


def cite(path: str, lines: str, note: str) -> dict[str, str]:
    return {
        "path": str(ORACLE / path),
        "lines": lines,
        "note": note,
    }


def selected_events(version: int) -> list[str]:
    doc = (ORACLE / f"docs/persistence-changes/historical-formats/v{version}.md").read_text()
    block = re.search(r"```yaml persistence-format\n(.*?)```", doc, re.S)
    if block is None:
        raise RuntimeError(f"missing persistence-format declaration for v{version}")
    return sorted(re.findall(r'^  "event:([^"]+)":', block.group(1), re.M))


def current_events() -> list[str]:
    schema = json.loads((ORACLE / "docs/persistence-schema.json").read_text())
    return sorted(root["event"] for root in schema["roots"] if root.get("kind") == "event")


inventories = [selected_events(v) for v in range(4)] + [current_events()]
inventory_sets = [set(events) for events in inventories]
all_events = sorted(set().union(*inventory_sets))


def ts_object_keys(relative_path: str, const_name: str) -> list[str]:
    source = (ORACLE / relative_path).read_text()
    block = re.search(rf"export const {re.escape(const_name)}[\s\S]*?= Object\.freeze\(\{{([\s\S]*?)\}}\)", source)
    if block is None:
        raise RuntimeError(f"missing {const_name}")
    return sorted(re.findall(r"^  '([^']+)':", block.group(1), re.M))


def ts_string_set(relative_path: str, const_name: str) -> list[str]:
    source = (ORACLE / relative_path).read_text()
    block = re.search(rf"export const {re.escape(const_name)}[\s\S]*?= new Set\(\[([\s\S]*?)\]\)", source)
    if block is None:
        raise RuntimeError(f"missing {const_name}")
    return sorted(set(re.findall(r"'([^']+)'", block.group(1))))


v0_dispositions = ts_object_keys("packages/session/session-format-v0-to-v1/src/dispositions.ts", "RELEASED_V0_EVENT_DISPOSITIONS")
if v0_dispositions != inventories[0] or v0_dispositions != inventories[1]:
    raise RuntimeError("released V0/V1 dispositions differ from their selected checkpoint inventories")
v2_edge_input_inventory = sorted(
    (set(v0_dispositions) - {"assistant/chunk", "assistant/message", "session-log-deepseek/delivery-accepted", "session/end-seed"})
    | {"assistant/attempt", "assistant/message", "session-log-deepseek/delivery-accepted", "session/end-seed", "feedback/message-put", "feedback/message-delete"}
)
if v2_edge_input_inventory != inventories[2]:
    raise RuntimeError("V2 selected checkpoint inventory no longer matches the audited V2->V3 input inventory")
v3_released_reader_inventory = ts_string_set("packages/session/session-format-v3-to-v4/src/extension-identities.ts", "RELEASED_V3_EVENT_TYPES")
current_known_inventory = ts_string_set("packages/core/session/src/known-event-types.ts", "KNOWN_SESSION_EVENT_TYPES")
if current_known_inventory != inventories[4]:
    raise RuntimeError("current schema event inventory differs from KNOWN_SESSION_EVENT_TYPES")

COMMON = {
    "writer": [
        cite("packages/core/session/src/types.ts", "68-90", "SESSION_FORMAT_VERSION is 4 and carries the compatibility contract"),
        cite("docs/session-format-status.md", "17-27", "writer, finalization, release, and historical references authority"),
    ],
    "catalog": [
        cite("packages/session/session-format-catalog/src/generated.ts", "15-48", "static codec and edge assembly, current version 4"),
        cite("packages/session/session-format-catalog/README.md", "44-50", "read policies and child-bound historical restoration"),
    ],
    "chain": [
        cite("packages/session/session-format/src/chain.ts", "24-33", "adjacent migration declaration validation"),
        cite("packages/session/session-format/src/chain.ts", "53-76", "unique gap-free chain construction"),
        cite("packages/session/session-format/src/chain.ts", "79-87", "future-version refusal and source-version suffix planning"),
        cite("packages/session/session-format/src/chain.ts", "94-126", "stage construction in ascending edge order"),
        cite("packages/session/session-format/src/chain.ts", "208-241", "stage piping and upstream-to-downstream finish"),
    ],
    "restore": [
        cite("packages/session/session-format/src/catalog.ts", "45-90", "header-only current/migration-required/unsupported/malformed classification"),
        cite("packages/session/session-format/src/catalog.ts", "124-157", "current bypass versus historical migration restore construction"),
        cite("packages/session/session-format/src/catalog.ts", "231-250", "finish validation and transformed-artifact error classification"),
        cite("packages/session/session-format/README.md", "44-49", "recovery and validation mode contract"),
    ],
    "same_version": [
        cite("docs/persistence-changes/README.md", "48-73", "compatibility rules and change classification"),
        cite("docs/cookbook/adding-a-session-format-version.md", "29-33", "same-version families, retained variants, and no same-version migration"),
        cite("packages/core/session/src/types.ts", "521-531", "ignorable marker refusal/preservation semantics"),
    ],
    "persistence_failure": [
        cite("packages/session/session-persistence-jsonl/src/index.ts", "854-875", "unsupported migration remains unchanged; other failures classified"),
        cite("packages/session/session-persistence-jsonl/src/generation.ts", "945-999", "prepare migration without writing and explicit publication"),
        cite("packages/session/session-persistence-jsonl/src/generation.ts", "883-943", "verified exclusive publication, conflict handling, and source-change checks"),
        cite("packages/session/session-persistence-jsonl/src/index.ts", "1678-1687", "highest numerical generation selection"),
        cite("docs/cookbook/adding-a-session-format-version.md", "73-81", "read/write publication rule and no fallback"),
    ],
}

VERSIONS = [
    {
        "version": 0,
        "writer_status": "historical",
        "selected_checkpoint": {
            "source": "published tag dsh-v0.1.2-rc.1; last V0 tag in captured prerelease archive",
            "schema": str(ORACLE / "docs/persistence-changes/historical-formats/v0.schema.json"),
            "reference": str(ORACLE / "docs/persistence-changes/historical-formats/v0.md"),
        },
        "canonical_uncompressed_basename": "session.jsonl",
        "physical_header": {
            "declared_version_type_at_checkpoint": "broad number in the historical declaration; writer constant establishes 0 and the frozen reader requires exact 0",
            "required_keys": ["type", "version", "id", "createdAt", "delegationDepth"],
            "optional_keys": ["cwd", "parentSession", "seedLength", "origin", "agentPreset"],
            "inherited_cut_encoding": "optional numeric seedLength; presence implies logical isSeeded and supplies the inherited count",
            "logical_isSeeded_encoding": "derived from presence of seedLength, not stored as isSeeded",
        },
        "physical_event_encoding": {
            "ordinary_events": "JSON event rows; sourceEventSeqs may use compressed ranges",
            "packed_assistant_rows": ["text-chunks", "reasoning-chunks", "tool-call-chunks"],
            "packed_row_shape": "seq0/time0/data.turn/data.step/data.index/dt; text and reasoning use texts; tool-call uses id, optional name, and args; member k has seq0+k and cumulative time gaps",
            "assistant_representation": "top-level assistant/chunk events; assistant/message has no embedded stream; assistant/attempt is absent",
        },
        "event_inventory": {
            "basis": "selected checkpoint schema roots, not the complete family of every same-version variant",
            "count": len(inventories[0]),
            "events": inventories[0],
        },
        "citations": [
            cite("docs/persistence-changes/historical-formats/v0.md", "10-13", "summary and checkpoint"),
            cite("docs/persistence-changes/historical-formats/v0.md", "25-43", "source, header, assistant, and packed-row characteristics"),
            cite("packages/session/session-format-v0-to-v1/src/codec.ts", "21-23", "physical header keys and packed row tags"),
            cite("packages/session/session-format/src/filename.ts", "7-17", "version-zero filename exception"),
        ],
    },
    {
        "version": 1,
        "writer_status": "historical intermediate; no captured alpha/RC tag writes it",
        "selected_checkpoint": {
            "source": "PR #3349 intermediate source tree",
            "schema": str(ORACLE / "docs/persistence-changes/historical-formats/v1.schema.json"),
            "reference": str(ORACLE / "docs/persistence-changes/historical-formats/v1.md"),
        },
        "canonical_uncompressed_basename": "session.v1.jsonl",
        "physical_header": {
            "declared_version_type_at_checkpoint": "logical SessionHeader version is literal 1; physical JsonlHeaderLine version remains broad number in the historical declaration, while the frozen reader requires exact 1",
            "required_keys": ["type", "version", "id", "createdAt", "delegationDepth"],
            "optional_keys": ["cwd", "parentSession", "seedLength", "origin", "agentPreset"],
            "inherited_cut_encoding": "same optional numeric seedLength layout as V0",
            "logical_isSeeded_encoding": "derived from presence of seedLength",
        },
        "physical_event_encoding": {
            "ordinary_events": "same shared V0/V1 row layout, including compressed sourceEventSeqs ranges",
            "packed_assistant_rows": ["text-chunks", "reasoning-chunks", "tool-call-chunks"],
            "assistant_representation": "top-level assistant/chunk remains; assistant/message has no embedded stream and assistant/attempt is absent",
        },
        "event_inventory": {
            "basis": "selected checkpoint schema roots, not the complete family of every same-version variant",
            "count": len(inventories[1]),
            "events": inventories[1],
        },
        "citations": [
            cite("docs/persistence-changes/historical-formats/v1.md", "10-13", "summary and intermediate status"),
            cite("docs/persistence-changes/historical-formats/v1.md", "32-43", "V1 physical/logical characteristics"),
            cite("packages/session/session-format-v0-to-v1/src/codec.ts", "44-68", "one codec factory owns released V0 and V1 framing"),
        ],
    },
    {
        "version": 2,
        "writer_status": "historical",
        "selected_checkpoint": {
            "source": "published tag dsh-v0.1.3-alpha.2",
            "schema": str(ORACLE / "docs/persistence-changes/historical-formats/v2.schema.json"),
            "reference": str(ORACLE / "docs/persistence-changes/historical-formats/v2.md"),
        },
        "canonical_uncompressed_basename": "session.v2.jsonl",
        "physical_header": {
            "declared_version_type_at_checkpoint": "literal 2",
            "required_keys": ["type", "version", "id", "createdAt", "isSeeded", "delegationDepth"],
            "optional_keys": ["cwd", "parentSession", "origin", "agentPreset"],
            "inherited_cut_encoding": "no header number; last session/end-seed with data.inherited:true supplies the cut by sequence position",
            "logical_isSeeded_encoding": "required boolean in physical and logical headers",
        },
        "physical_event_encoding": {
            "ordinary_events": "one event per row; required envelope keys type/seq/time/data; optional ignorable/sourceEventSeqs/surfaceOp",
            "source_references": "sourceEventSeqs may use compressed [start,end] ranges and must decode to unique earlier increasing sequence numbers",
            "assistant_representation": "assistant/chunk absent; assistant/message and log-only assistant/attempt embed stream arrays",
            "surface_representation": "surface replacement endpoints retain start/end; system prompt text remains in request/header.data.header.system; system/message absent",
        },
        "event_inventory": {
            "basis": "selected checkpoint schema roots; by exact set comparison this checkpoint inventory equals the audited V2->V3 input inventory (the frozen V2 target inventory plus same-version feedback additions), but schema presence is not itself the migration rule",
            "count": len(inventories[2]),
            "events": inventories[2],
        },
        "audited_v2_to_v3_input_inventory": {
            "basis": "RELEASED_V2_EVENT_DISPOSITIONS plus the explicit feedback/message-put and feedback/message-delete branches in the V2->V3 auditor",
            "count": len(v2_edge_input_inventory),
            "events": v2_edge_input_inventory,
        },
        "citations": [
            cite("docs/persistence-changes/historical-formats/v2.md", "10-13", "summary and checkpoint"),
            cite("docs/persistence-changes/historical-formats/v2.md", "32-43", "V2 header, event, and inherited-cut characteristics"),
            cite("packages/session/session-format-v1-to-v2/src/codec.ts", "19-39", "V2 physical keys and codec"),
            cite("packages/session/session-format-v1-to-v2/src/codec.ts", "75-130", "row decoder and inherited marker handling"),
            cite("packages/session/session-format-v1-to-v2/src/codec.ts", "132-183", "event envelope, range decoding, and header encoding"),
        ],
    },
    {
        "version": 3,
        "writer_status": "historical",
        "selected_checkpoint": {
            "source": "verified inventory before the V4 writer change in PR #4320",
            "schema": str(ORACLE / "docs/persistence-changes/historical-formats/v3.schema.json"),
            "reference": str(ORACLE / "docs/persistence-changes/historical-formats/v3.md"),
        },
        "canonical_uncompressed_basename": "session.v3.jsonl",
        "physical_header": {
            "declared_version_type_at_checkpoint": "literal 3",
            "required_keys": ["type", "version", "id", "createdAt", "isSeeded", "delegationDepth"],
            "optional_keys": ["cwd", "parentSession", "origin", "agentPreset"],
            "inherited_cut_encoding": "same marker-derived cut as V2",
            "logical_isSeeded_encoding": "required boolean in physical and logical headers",
        },
        "physical_event_encoding": {
            "framing": "released V2 framing reused, with the header version changed to 3 and V3 admission added",
            "surface_representation": "system/message, user/message, assistant/message, and tool/result require surfaceOp; replacement endpoints are startSeq/endSeq; assistant/message omits sourceEventSeqs",
            "system_prompt": "system prompt text is a system/message surface node rather than request header text",
            "ptc_events": ["tool/ptc-dispatch-start", "tool/ptc-dispatch"],
        },
        "event_inventory": {
            "basis": "selected checkpoint schema roots; this is not identical to the released V3 reader vocabulary because workspace/changes is a same-version V3 addition absent from the selected checkpoint",
            "count": len(inventories[3]),
            "events": inventories[3],
        },
        "released_v3_reader_event_inventory": {
            "basis": "fixed RELEASED_V3_EVENT_TYPES used by the V3->V4 migration to distinguish known required events from opaque ignorable extensions",
            "count": len(v3_released_reader_inventory),
            "events": v3_released_reader_inventory,
        },
        "citations": [
            cite("docs/persistence-changes/historical-formats/v3.md", "10-13", "summary and checkpoint"),
            cite("docs/persistence-changes/historical-formats/v3.md", "32-43", "V3 surface, PTC, and inherited-cut characteristics"),
            cite("packages/session/session-format-v2-to-v3/src/codec.ts", "14-76", "V3 codec reuses V2 framing and applies V3 admission"),
            cite("packages/session/session-format-v3-to-v4/src/extension-identities.ts", "5-68", "fixed released V3 event vocabulary"),
        ],
    },
    {
        "version": 4,
        "writer_status": "checkout writer, latest finalized format, and latest released format; evidence tag dsh-v0.2.0-rc.2",
        "selected_checkpoint": {
            "source": "current oracle checkout",
            "schema": str(ORACLE / "docs/persistence-schema.json"),
            "reference": str(ORACLE / "docs/persistence-catalog.md"),
        },
        "canonical_uncompressed_basename": "session.v4.jsonl",
        "physical_header": {
            "declared_version_type_at_checkpoint": "literal 4 in the current writer",
            "required_keys": ["type", "version", "id", "createdAt", "isSeeded", "delegationDepth"],
            "optional_keys": ["cwd", "parentSession", "origin", "agentPreset"],
            "logical_exact_keys": "version/id/createdAt/isSeeded/delegationDepth plus optional cwd/parentSession/origin/agentPreset; no other keys",
            "inherited_cut_encoding": "same marker-derived cut as V2/V3",
        },
        "physical_event_encoding": {
            "framing": "released V2 row framing reused, with version 4 and native V4 row admission",
            "event_envelope": "required type/seq/time/data; only optional surfaceOp/sourceEventSeqs/ignorable; dense nonnegative sequence numbers; ignorable is exactly true when present",
            "surface_event_types": ["system/message", "developer/message", "user/message", "assistant/message", "tool/result"],
            "tool_result_representation": "role tool, direct content array, top-level toolCallId, optional isError, no retired tool-result wrapper",
            "initial_v4_version_bump_changes": [
                "SessionHeader.version 3 becomes 4",
                "first-class tool-role tool results replace wrapper representation",
                "producer-owned message source kinds replace released plugin wrappers",
                "turn/end.reason adds forked",
                "developer/message and developer tool mutations are added",
                "request tool schemas gain the optional deferLoading:true marker",
                "request/header.header.system is a forbidden retired key in native V4",
            ],
        },
        "event_inventory": {
            "basis": "current installed writer schema/known vocabulary; V4 is a same-version family, so this inventory is the current checkout inventory rather than a frozen initial-V4-only list",
            "count": len(inventories[4]),
            "events": inventories[4],
        },
        "citations": [
            cite("docs/session-format-status.md", "31-49", "finalized/released V4 record and evidence tag"),
            cite("docs/persistence-changes/2026-09-16-session-format-v4.md", "10-13", "initial V4 version-bump summary"),
            cite("packages/session/session-format-v3-to-v4/README.md", "214-231", "native V4 header, envelope, surface, and tool-result rules"),
            cite("packages/session/session-format-v3-to-v4/src/codec.ts", "19-54", "V4 codec framing and encoder"),
            cite("packages/core/session/src/known-event-types.ts", "8-22", "installed event vocabulary authority and compatibility rationale"),
        ],
    },
]

EDGES = [
    {
        "from": 0,
        "to": 1,
        "package": "@deepseek-ai/dsh-session-format-v0-to-v1",
        "migration_export": "sessionFormatV0ToV1",
        "source_codec_export": "releasedV0SessionFormatCodec",
        "target_codec_export": "releasedV1SessionFormatCodec",
        "cardinality": "logical-event count preserving; packed physical rows may decode as compact multi-event runs, but their represented assistant/chunk events retain their logical sequence positions",
        "header_mapping": ["version 0 becomes 1", "all other validated logical header fields are preserved"],
        "input_event_vocabulary": {
            "released_inventory_after_bounded_legacy_normalization": v0_dispositions,
            "bounded_legacy_input_spellings": ["compact/start", "compact/summary", "compact/end", "compact/prune", "steering/message"],
            "unknown_type_policy": "any other type, including an unknown ignorable type, refuses migration",
        },
        "event_type_mapping_scope": "renamed entries include bounded pre-react-loop legacy spellings accepted by the normalizer; they are not all members of the selected V0 checkpoint inventory",
        "event_type_mapping": {
            "renamed": {
                "compact/start": "compaction/start",
                "compact/summary": "compaction/summary",
                "compact/end": "compaction/end",
                "compact/prune": "compaction/prune",
                "steering/message": "user/message",
            },
            "removed_types": [],
            "added_types": [],
        },
        "semantic_transformations": [
            "legacy steering/message either unwraps data.message or becomes a user/message with deterministic legacy-message id and role user",
            "legacy user/message, assistant/message, and tool/result forms receive current message wrappers and deterministic or inherited ids",
            "a missing retryId receives legacy-retry:<sessionId>:<seq>, reused for the same exact turn/step/provider/policyKey chain; an empty or null existing retryId is not repaired",
            "a missing compaction/start compactionId receives legacy-compaction:<sessionId>:<seq>; summary/end inherit the active id, compact plugin message sources receive it, compaction/end clears it, and session/end-seed also clears that open state",
            "legacy user/message shapes with content/source but no id/role/message receive id legacy-message:<sessionId>:<seq> and role user",
            "legacy assistant/message content plus provenance becomes a nested assistant message with deterministic id, role assistant, source kind model, and other provenance properties retained",
            "legacy flat tool/result callId/content/isError becomes a user-role message containing one tool-result block and source {kind:tool,callId}; a replacement may inherit the cited prior message id, otherwise it uses the deterministic legacy id",
            "turn/start.trigger is removed after validating the bounded legacy shape",
            "retired turn/end reasons are converted: disposed becomes aborted/disposed, bare aborted becomes aborted/legacy, and legacy error shapes become structured error",
            "obsolete request/header.header.messagePrefix is removed; non-array malformed values fail",
            "physical packed assistant runs pass through unchanged as compact runs",
        ],
        "transformation_order": [
            "normalize compact/* event type names",
            "reject unsupported legacy event/reason forms",
            "normalize turn/start then turn/end",
            "normalize request/header",
            "convert steering/message",
            "normalize retry identity then compaction identity",
            "normalize legacy message wrappers and ids",
            "validate the resulting released payload, except packed assistant/chunk runs",
            "apply the delivery-accepted guard and emit",
        ],
        "reference_remapping": "none; the edge does not renumber events",
        "delivery_generation_rules": [
            "an omitted sessionFormatVersion is treated as generation 0",
            "a generation-0 marker naming another Session is allowed only in the inherited prefix of a Session with parentSession; otherwise it refuses migration",
            "other generations are outside this edge's target activation check and retain their payload coordinates",
        ],
        "inherited_cut": "physical seedLength is carried as the same logical count; the stage requires it at construction and returns it unchanged",
        "extension_policy": "closed alpha inventory: every unknown event type, including one marked ignorable:true, and unexpected audited payload members refuse migration; nested owner-opaque fields remain opaque JSON",
        "explicit_refusals": [
            "request/header-delta and mode/set",
            "request/header reason fallback",
            "malformed bounded legacy forms",
            "a current-generation V0 delivery marker naming another Session outside the inherited prefix",
        ],
        "citations": [
            cite("packages/session/session-format-v0-to-v1/README.md", "10-13", "edge scope and failure posture"),
            cite("packages/session/session-format-v0-to-v1/README.md", "43-48", "codec, closed inventory, and bounded normalizers"),
            cite("packages/session/session-format-v0-to-v1/src/migration.ts", "26-73", "migration declaration, stage, and inherited count"),
            cite("packages/session/session-format-v0-to-v1/src/migration.ts", "85-103", "normalization pipeline"),
            cite("packages/session/session-format-v0-to-v1/src/migration.ts", "105-238", "compaction rename, delivery guard, retry/compaction/request normalization, and explicit legacy refusal"),
            cite("packages/session/session-format-v0-to-v1/src/migration.ts", "240-448", "steering, turn, message wrappers, deterministic ids, and malformed diagnostics"),
        ],
    },
    {
        "from": 1,
        "to": 2,
        "package": "@deepseek-ai/dsh-session-format-v1-to-v2",
        "migration_export": "sessionFormatV1ToV2",
        "source_codec_export": "releasedV1SessionFormatCodec",
        "target_codec_export": "releasedV2SessionFormatCodec",
        "cardinality": "cardinality-changing and densely renumbering: chunk events are consumed, assistant/attempt or embedded assistant/message streams are emitted, and bounded synthetic events can be inserted",
        "header_mapping": ["version 1 becomes 2", "all other validated logical header fields are preserved"],
        "input_event_vocabulary": {
            "released_inventory": v0_dispositions,
            "unknown_type_policy": "any unknown type, including an unknown ignorable type, refuses migration",
        },
        "event_type_mapping": {
            "renamed": {},
            "removed_types": ["assistant/chunk"],
            "added_types": ["assistant/attempt"],
        },
        "semantic_transformations": [
            "a successful assistant/message must cite its complete ordered top-level chunk attempt when chunks are pending; cited chunks are removed and their exact compact timed stream is embedded in data.stream without joining token boundaries",
            "assistant/message citation behavior depends on turn/step and sourceEventSeqs exactly as enumerated in assistant_message_citation_cases below",
            "compact stream runs merge only adjacent same-type records with the same stream index and a safe integer time gap; tool-call runs additionally require the same id and name, while raw chunk bytes and token boundaries remain unjoined",
            "interleaved non-closing events after a chunk are buffered until the attempt finishes so chunk consumption does not reorder unrelated survivors",
            "an unclaimed settled failed, retried, cancelled, or stream-error attempt becomes log-only assistant/attempt at its final chunk sequence/time",
            "obsolete chunk source references on assistant/message are removed with the chunk envelopes",
            "a bounded legacy restart pattern — nonempty next-turn inbox insertion followed by the next turn/start without prior turn/end — inserts turn/end interrupted before the start",
            "a legacy round-zero user/message source.kind goal with embedded change splits into goal/change followed by the original model-visible message with plugin goal attribution",
            "the physical seedLength cut becomes a session/end-seed marker carrying inherited:true; a marker is inserted at the mapped cut when the source does not already supply one, including at EOF when necessary",
        ],
        "assistant_message_citation_cases": [
            "if a pending attempt has a different turn/step, it settles as assistant/attempt before the message and the message receives an empty stream without interpreting its citation list",
            "with no pending attempt, missing or empty sourceEventSeqs yields an empty stream",
            "with a same-turn/step pending attempt, missing sourceEventSeqs refuses",
            "with a same-turn/step pending attempt, an empty source list settles that attempt as unclaimed and the message receives an empty stream",
            "with a same-turn/step pending attempt, a nonempty list must exactly equal the complete ordered source chunk sequence list; any mismatch or missing member refuses",
        ],
        "transformation_order": [
            "validate the assistant/chunk envelope when present, then reject any type outside the frozen first-party inventory",
            "detect the bounded interrupted-turn repair, reject other unclosed turn/start transitions, validate delivery ownership, and observe turn state/time",
            "when interrupted, settle any pending attempt, emit generated turn/end interrupted, then continue with the triggering event",
            "split a legacy embedded goal change before ordinary event handling, emitting goal/change then the original model-visible message",
            "collect assistant chunks into one attempt, buffering interleaved non-closing events and compacting adjacent stream records without joining token boundaries",
            "consume chunks into a cited successful assistant/message, or emit assistant/attempt when a lifecycle closer, different attempt/message, restart repair, or finish settles the pending attempt",
            "emit source/generated events in target order while inserting the inherited end-seed marker at the cut or EOF when needed",
            "densely assign target seq values and remap audited references at emission; references to consumed chunks have no mapping and refuse",
        ],
        "reference_remapping": {
            "envelope": ["sourceEventSeqs[]", "surfaceOp.start/end"],
            "payload": [
                "command/done.data.sourceEventSeq",
                "compaction/summary.data.shadowedRange.start/end and shadowedSeqs[]",
                "compaction/prune.data.shadowedRange.start/end and shadowedSeqs[]",
                "session/title.data.messageSeqs[]",
                "session/title-llm-request.data.messageSeqs[]",
            ],
            "not_rewritten": "captured delivery coordinates, session references, workflow-local seq values, turn/step numbers, stream indices, ids, token counts, and title-request prompt text",
        },
        "delivery_generation_rules": [
            "a generation-1 marker naming another Session is allowed only in the inherited prefix of a Session with parentSession; otherwise it refuses migration",
            "the marker's event envelope is renumbered normally, while captured delivery coordinates are not rewritten",
        ],
        "inherited_cut": "target cut is the mapped inherited event count excluding the inherited marker; the inherited marker is a logical target event, and a cut splitting one Assistant attempt is refused",
        "extension_policy": "closed first-party V1 source inventory: unknown events refuse migration even when marked ignorable:true",
        "explicit_refusals": [
            "assistant/message that does not cite exactly one complete ordered chunk attempt",
            "any surviving reference to a consumed assistant/chunk",
            "an inherited cut splitting an Assistant attempt",
            "a current-generation V1 delivery marker naming another Session outside the inherited prefix",
            "a next turn/start that does not close the prior turn and does not match the bounded interruption repair",
        ],
        "citations": [
            cite("packages/session/session-format-v1-to-v2/README.md", "10-13", "edge summary"),
            cite("packages/session/session-format-v1-to-v2/README.md", "44-53", "stream embedding, repair, remap, inherited cut, and codec contract"),
            cite("packages/session/session-format-v1-to-v2/src/migration.ts", "42-57", "migration declaration and stage selection"),
            cite("packages/session/session-format-v1-to-v2/src/migration.ts", "124-168", "event dispatch, unknown-type refusal, interruption, and goal splitting"),
            cite("packages/session/session-format-v1-to-v2/src/migration.ts", "219-235", "finish and end-seed insertion"),
            cite("packages/session/session-format-v1-to-v2/src/migration.ts", "265-381", "assistant message/attempt conversion and split-cut refusal"),
            cite("packages/session/session-format-v1-to-v2/src/migration.ts", "566-679", "dense sequence and reference remapping"),
        ],
    },
    {
        "from": 2,
        "to": 3,
        "package": "@deepseek-ai/dsh-session-format-v2-to-v3",
        "migration_export": "sessionFormatV2ToV3",
        "source_codec_export": "releasedV2SessionFormatCodec",
        "target_codec_export": "releasedV3SessionFormatCodec",
        "cardinality": "cardinality-changing when synthetic system messages are inserted; all target events are densely renumbered after insertions",
        "header_mapping": [
            "version 2 becomes 3",
            "id, createdAt, isSeeded, delegationDepth, and admitted optional cwd/parentSession/origin are retained",
            "exact agentPreset value code becomes ptc in the header",
        ],
        "input_event_vocabulary": {
            "released_inventory": v2_edge_input_inventory,
            "unknown_type_policy": "any unaudited type, including an unknown ignorable type or reserved target PTC spelling, refuses migration",
        },
        "event_type_mapping": {
            "renamed": {
                "tool/code-dispatch-start": "tool/ptc-dispatch-start",
                "tool/code-dispatch": "tool/ptc-dispatch",
            },
            "removed_types": ["tool/code-dispatch-start", "tool/code-dispatch"],
            "added_types": ["system/message", "tool/ptc-dispatch-start", "tool/ptc-dispatch"],
        },
        "semantic_transformations": [
            "the first step/start is followed immediately by an empty system/message append, even if the step aborts without a request; logs with no step and no surface receive no invented head",
            "every request/header loses data.header.system; a changed prompt inserts a replacement system/message immediately before that request header, while an unchanged prompt inserts nothing",
            "synthetic system ids are v2-to-v3-system- plus SHA-256 of JSON [session-format-v2-to-v3, source session id, anchor seq, anchor type]; collisions in either encounter order are refused",
            "exact agent-preset/selected data.agentPreset value code becomes ptc; other strings and settings.yaml are unchanged",
            "PTC plugin attribution exactly tools-code-mode becomes tools-ptc in user/message, inbox inserted messages, and title-request messages",
            "envelope replacements {op:replace,start,end} become {op:replace,startSeq,endSeq}; exactly empty tools:[] and adapterDefaults:{} are omitted from request headers",
        ],
        "transformation_order": [
            "require dense source sequences and run the exact V2 source audit",
            "observe existing message ids before generating system ids",
            "for request/header, remove header.system and emit a system head/replacement first when the exact prompt changed",
            "track the inherited end-seed cut and delivery guard",
            "remap audited references against source events already emitted",
            "rename PTC event tags and exact preset/plugin attribution",
            "canonicalize replacement endpoints and empty request-header optionals, then emit",
            "after emitting step/start, open step state and emit the initial empty system head immediately after the first step/start",
        ],
        "audited_content_positions": [
            "user/message.data.content",
            "assistant/message.data.message.content",
            "tool/result.data.message.content",
            "agent/inbox/spliced.data.inserted[].content",
            "session/title-llm-request.data.messages[].content",
            "team/message/queued.data.message.content",
            "compaction/summary.data.summary and optional rawOutput",
            "tool/code-dispatch.data.content",
            "assistant/message.data.stream[] and assistant/attempt.data.stream[] raw chunk block/blockType positions",
        ],
        "synthetic_system_message_contract": {
            "initial_head": "the first step/start emits normally, then an empty append system/message immediately follows it; later steps do not create another head",
            "replacement": "at a request/header, absent data.header.system means the empty prompt; exact prompt changes insert before that header a system/message replacing exactly the current head, with surfaceOp replace start=end=the head target seq and sourceEventSeqs [head target seq]",
            "payload": "turn/step come from the open step; time comes from the anchor; source is exactly {kind:plugin,plugin:@deepseek-ai/dsh-system-prompt}; empty prompts use content [], nonempty prompts use one exact text block",
            "id": "v2-to-v3-system- plus lowercase hexadecimal SHA-256 of JSON.stringify(['session-format-v2-to-v3', source session id, anchor seq, anchor type]); collisions in either encounter order refuse migration",
            "header_mutation": "every request/header loses data.header.system, whether or not a replacement is inserted",
        },
        "v3_envelope_contract_after_migration": [
            "all four V3 surface types require surfaceOp; assistant/message forbids sourceEventSeqs while other surface source lists must be nonempty, unique, and earlier",
            "replacement endpoints are inclusive in current surface order, use exact startSeq/endSeq keys, and permit no aliases or extras",
            "a tool/result with data.error requires its single tool-result block to carry isError:true; contradictory outcomes refuse rather than being repaired",
        ],
        "reference_remapping": {
            "envelope": ["sourceEventSeqs[]", "surfaceOp start/end before canonical rename"],
            "payload": [
                "command/done.data.sourceEventSeq",
                "compaction/summary.data.shadowedRange.start/end and shadowedSeqs[]",
                "compaction/prune.data.shadowedRange.start/end and shadowedSeqs[]",
                "session/title.data.messageSeqs[]",
                "session/title-llm-request.data.messageSeqs[]",
            ],
            "not_rewritten": "delivery throughSeq/sessionFormatVersion, session-reference captured coordinates, workflow-local seq, stream block indices, turn/step numbers, inbox indices, token/byte counts, ids, embedded streams, replay state, tool arguments/results, and title input text",
        },
        "delivery_generation_rules": [
            "a V2 marker claiming generation 3 is refused rather than promoted into a target-generation watermark",
            "a generation-2 marker requires valid earlier throughSeq; a foreign id is permitted only before the inherited cut in a Session with parentSession",
            "markers for absent or other generations retain payload coordinates and remain inactive for V3",
        ],
        "inherited_cut": "last tagged inherited end-seed marker defines the source cut excluding the marker; its mapped target position is the target cut, including synthetic events before it; unseeded sessions expose zero before EOF",
        "extension_policy": "closed audited input inventory consisting of the released V2 inventory plus feedback/message-put and feedback/message-delete; unknown events, even ignorable ones, and unaudited checked payload members refuse migration",
        "explicit_refusals": [
            "V2 events already using reserved V3 PTC tags, even when ignorable",
            "a V2 delivery marker claiming target generation 3",
            "a foreign or invalid current-generation V2 delivery marker outside permitted inherited-prefix ownership",
            "surface event before first step, changed prompt outside an open step, or generated-id collision",
            "inconsistent/missing inherited markers or cuts, invalid references, missing placement, contradictory tool results, and malformed audited content",
        ],
        "citations": [
            cite("packages/session/session-format-v2-to-v3/README.md", "53-64", "edge scope and header/preset mapping"),
            cite("packages/session/session-format-v2-to-v3/README.md", "65-75", "system-head insertion and deterministic ids"),
            cite("packages/session/session-format-v2-to-v3/README.md", "76-91", "reference remapping and inheritance"),
            cite("packages/session/session-format-v2-to-v3/README.md", "92-110", "PTC and canonical envelope conversion"),
            cite("packages/session/session-format-v2-to-v3/README.md", "112-137", "delivery guards, source audit, content inventory, and failure behavior"),
        ],
    },
    {
        "from": 3,
        "to": 4,
        "package": "@deepseek-ai/dsh-session-format-v3-to-v4",
        "migration_export": "sessionFormatV3ToV4; createSessionFormatV3ToV4(childFacts) is required for bodies",
        "source_codec_export": "releasedV3SessionFormatCodec",
        "target_codec_export": "releasedV4SessionFormatCodec",
        "cardinality": "usually coordinate-preserving; can insert interrupted turn/end events and append missing subagent/catalog facts, causing dense suffix renumbering and extension",
        "header_mapping": ["version 3 becomes 4", "all other validated logical header fields are unchanged", "no preset id, PTC tag, file attachment, or physical filename is renamed"],
        "input_event_vocabulary": {
            "fixed_released_v3_inventory": v3_released_reader_inventory,
            "extension_policy": "a type outside the fixed inventory is namespaced only when ignorable is exactly true; otherwise it refuses even if the current V4 writer knows that type",
        },
        "event_type_mapping": {
            "renamed": {},
            "removed_types": [],
            "added_types": [],
            "unknown_ignorable_namespacing": "an event outside fixed RELEASED_V3_EVENT_TYPES with ignorable:true becomes plugin:<original-type>; payload and uninterpreted surface metadata remain opaque while only envelope seq is renumbered",
        },
        "semantic_transformations": [
            "canonical V3 user-role tool/result messages lift to V4 role tool messages: exactly one wrapper tool-result block must match source.callId; wrapper toolCallId/content/isError become direct fields; wrapper type is removed; ids and source are retained",
            "unknown own fields on the lifted outer message become plugin:message:<original-field>; unknown own fields on the lifted result wrapper become plugin:result:<original-field>, preserving complete names and collisions rather than merging owners",
            "unknown V3 content block tags become plugin:<original-type>, including stream blockType tags; fields otherwise remain unchanged and opaque; existing prefixes are prefixed again",
            "legacy plugin source wrappers convert to producer-owned source kinds according to the exact mapping table below; direct and unknown kinds retain all own JSON properties",
            "a V3 tool schema carrying its own top-level deferLoading field refuses migration because that field has meaning only in V4",
            "the bounded restart pattern closes an open turn with no open step by inserting turn/end interrupted immediately before the next turn/start",
            "missing available parent subagent/catalog facts are appended after all source events, sorted by child creation time then child id; existing entries are retained or validated",
            "catalog candidates count only after the final inherited cut; every inherited end-seed marker discards earlier candidates, and appended facts use the final source event time or header creation time for an empty log",
        ],
        "transformation_order": [
            "require dense source sequences and observe the bounded restart pattern, inserting interrupted turn/end before the next turn/start when evidenced",
            "assign the target sequence, track inherited markers/catalog candidates, and validate delivery generation ownership",
            "namespace unknown ignorable events or reject unknown required events before payload interpretation",
            "remap audited same-artifact references",
            "rewrite only enumerated message source positions",
            "lift canonical user-role tool/result wrappers",
            "prefix unknown content tags and emit the V4 event",
            "at finish, validate cuts/delivery/catalog evidence and append missing catalog facts in sorted order",
        ],
        "message_positions_walked": [
            "user/message.data",
            "system/message.data.message",
            "assistant/message.data.message",
            "tool/result.data.message",
            "agent/inbox/spliced.data.inserted[]",
            "session/title-llm-request.data.messages[]",
        ],
        "retired_tool_result_content_positions": [
            "user/message.data.content[]",
            "system/message, developer/message, assistant/message, tool/result data.message.content[]",
            "agent/inbox/spliced data.inserted[].content[] and session/title-llm-request data.messages[].content[]",
            "team/message/queued.data.message.content[]",
            "compaction/summary.data.summary[] and optional rawOutput[]",
            "tool/ptc-dispatch.data.content[]",
            "assistant/message.data.stream[] and assistant/attempt.data.stream[] entries of type chunk: chunk.block.type for block-end and chunk.blockType for block-start",
        ],
        "message_source_exact_mappings": {
            "compact": "compact-checkpoint",
            "tools-code-mode": "ptc-mode",
            "tools-ptc": "ptc-mode",
            "dsh-compaction-basic": "compact-basic",
            "@deepseek-ai/dsh-system-prompt on system role": "system-prompt",
            "@deepseek-ai/dsh-system-prompt on another role": "runtime-context",
            "same-name first-party producers": "exact plugin string retained as kind",
            "any other plugin name": "plugin:<complete original plugin name>",
        },
        "same_name_first_party_producers": [
            "agent-instructions", "session-reference", "team-message", "goal", "skill-invocation",
            "skill-catalog", "coordinator", "subagent-report", "subagent-settled", "webhook",
            "agent-message", "model-selection", "plan-mode", "time-context", "tmux-context",
            "user-approval", "repeat-tool-reminder", "tool-cordis", "cordis-host-runner", "tool-goal",
            "tool-jobs", "hooks-codex", "hooks-claude-code", "schedule", "dsh-session-title-llm",
        ],
        "child_evidence_prerequisite": {
            "required_for_historical_body": True,
            "empty_array_meaning": "explicit declaration that no direct children are available",
            "fields": ["childId", "childCreatedAt", "descriptorCount", "descriptor object or null", "optional sourcePath"],
            "collection_scope": "recognizable direct subagent children in the same persistence root; descriptorCount counts the child's own subagent/descriptor events after its inherited cut",
            "descriptor_rules": [
                "one descriptor version 1 requires string provider and label and derives continuable mode",
                "one descriptor version 2 or 3 requires string provider and mode continuable or one-shot; its mode and optional label feed the version-0 catalog fact under catalog rules",
                "zero, multiple, or unsupported descriptors do not invent mode or label; missing entries use mode unknown",
                "conflicting existing membership, creation time, or supported mode/label refuses migration",
            ],
        },
        "delivery_generation_rules": [
            "an omitted sessionFormatVersion identifies generation 0",
            "a V3 source marker claiming generation 4 is refused rather than activated by header promotion",
            "a generation-3 marker requires nonempty sessionId and earlier nonnegative throughSeq; foreign identity is permitted only before the inherited cut and requires parentSession for this historical conversion",
            "other source generations, including values above 4, retain type and coordinates and remain inactive in V4",
        ],
        "tool_result_lift_contract": {
            "source_shape": "tool/result data.message role user, nonempty id, source exactly kind tool with nonempty callId, and exactly one content block of type tool-result whose toolCallId equals callId",
            "target_shape": "message role tool with retained id/source, direct toolCallId, direct content array, optional boolean isError, and no wrapper type",
            "extension_fields": "outer-message extension keys become plugin:message:<key>; wrapper extension keys become plugin:result:<key>; existing prefixes are retained inside the suffix",
            "error_relationship": "target validation requires data.error to appear only when direct isError is true",
        },
        "reference_remapping": {
            "envelope": ["sourceEventSeqs", "replacement startSeq/endSeq"],
            "payload": [
                "command completion sourceEventSeq",
                "title messageSeqs",
                "compaction shadowedRange and shadowedSeqs",
                "image-offload target seq",
            ],
            "not_rewritten": "captured Session references, generation-qualified delivery coordinates, turn/step numbers, stream/image indexes, ids, and arbitrary JSON",
        },
        "inherited_cut": "last tagged inherited end-seed marker defines the target count including inserted events before it; source and supplied cuts must agree; untagged markers do not establish inheritance",
        "extension_policy": "fixed RELEASED_V3_EVENT_TYPES separates known required events from extensions; unknown required names refuse even if current V4 recognizes them, while unknown ignorable names are namespaced rather than interpreted",
        "explicit_refusals": [
            "calling the unbound migration createStage without explicit child facts",
            "delivery marker claiming target generation 4 in V3 input",
            "foreign or invalid generation-3 delivery ownership outside the inherited exception",
            "malformed canonical tool-result wrapper or nested historical tool-result wrapper",
            "retired tool-result block in interpreted non-canonical positions",
            "duplicate own catalog child ids or conflicting child evidence",
            "missing tagged cut in seeded input, inherited marker in unseeded input, cut outside events, or inconsistent supplied cut",
        ],
        "citations": [
            cite("packages/session/session-format-v3-to-v4/README.md", "43-62", "child-bound catalog requirement and partial-emission warning"),
            cite("packages/session/session-format-v3-to-v4/README.md", "66-107", "edge scope, header/framing, tool-result lifting, and extension data"),
            cite("packages/session/session-format-v3-to-v4/README.md", "108-137", "message-source conversion table and walked positions"),
            cite("packages/session/session-format-v3-to-v4/README.md", "138-157", "child evidence and parent catalog prerequisites"),
            cite("packages/session/session-format-v3-to-v4/README.md", "159-180", "interrupted-turn insertion, reference remapping, inheritance, and delivery guards"),
            cite("packages/session/session-format-v3-to-v4/README.md", "182-202", "source audit, retired syntax, error classification, and no partial successor"),
            cite("packages/session/session-format-v3-to-v4/src/migration.ts", "16-41", "unbound stage refusal and child-bound migration factory"),
        ],
    },
]

DIRECTIONALITY = [
    {
        "stored_version": "malformed or absent",
        "reader_action": "header-only classification malformed; body restore raises SessionFormatError before codec dispatch",
        "migration_chain": [],
        "artifact_result": "no migration or publication",
        "evidence_status": "verified",
    },
    *[
        {
            "stored_version": v,
            "reader_action": "migration-required" if v < 4 else "current",
            "migration_chain": [f"{n}->{n + 1}" for n in range(v, 4)],
            "artifact_result": "decode physical rows once, run the ordered suffix chain, validate the V4 artifact, then return it; publication is a separate explicit persistence operation",
            "evidence_status": "verified",
        }
        for v in range(5)
    ],
    {
        "stored_version": ">=5",
        "reader_action": "unsupported newer format; exact diagnostic says the stored Session uses a newer format and identifies this build's writer",
        "migration_chain": [],
        "artifact_result": "refuse before event-body interpretation, mutation, fallback, or tail repair",
        "evidence_status": "verified",
    },
]

def schema_stats(version: int) -> dict[str, int]:
    path = ORACLE / ("docs/persistence-schema.json" if version == 4 else f"docs/persistence-changes/historical-formats/v{version}.schema.json")
    schema = json.loads(path.read_text())
    return {"schema_root_count": len(schema["roots"]), "schema_type_count": len(schema["types"])}


for version_row in VERSIONS:
    version_row["event_inventory"].update(schema_stats(version_row["version"]))


EDGE_TYPE_EFFECTS = [
    {"added": [], "removed": []},
    {"added": ["assistant/attempt"], "removed": ["assistant/chunk"]},
    {"added": ["system/message", "tool/ptc-dispatch", "tool/ptc-dispatch-start"], "removed": ["tool/code-dispatch", "tool/code-dispatch-start"]},
    {"added": [], "removed": []},
]

selected_inventory_diffs = []
for i in range(4):
    added = sorted(inventory_sets[i + 1] - inventory_sets[i])
    removed = sorted(inventory_sets[i] - inventory_sets[i + 1])
    effects = EDGE_TYPE_EFFECTS[i]
    selected_inventory_diffs.append({
        "transition": f"v{i}->v{i + 1}",
        "added_in_selected_checkpoint_inventory": added,
        "removed_in_selected_checkpoint_inventory": removed,
        "verified_edge_type_effects": effects,
        "diff_members_not_produced_by_the_edge": {
            "added": sorted(set(added) - set(effects["added"])),
            "removed": sorted(set(removed) - set(effects["removed"])),
        },
        "interpretation": "derived schema-inventory difference only; it mixes edge transformations with same-version additions and checkpoint timing, and is not by itself a migration mapping",
        "evidence_status": "derived",
    })


matrix = {
    "schema_version": 1,
    "lane": "session-format-migration-matrix",
    "oracle_checkout": str(ORACLE),
    "evidence_model": {
        "verified": "directly stated or implemented in the cited oracle file and line range",
        "derived": "pure set arithmetic or direct composition of verified rows in this artifact",
        "inference": "interpretive guidance explicitly marked as inference; no unmarked guesses are present",
    },
    "current_writer": {
        "version": 4,
        "latest_finalized_version": 4,
        "latest_released_version": 4,
        "release_evidence_tag": "dsh-v0.2.0-rc.2",
        "integer_model": "single monotonic integer with no major/minor split; each integer is a family of supported same-version representations, not one fixed schema",
        "citations": COMMON["writer"] + [cite("docs/cookbook/adding-a-session-format-version.md", "29-33", "same-version family rule")],
    },
    "static_catalog": {
        "current_version": 4,
        "codecs_in_order": [
            "releasedV0SessionFormatCodec",
            "releasedV1SessionFormatCodec",
            "releasedV2SessionFormatCodec",
            "releasedV3SessionFormatCodec",
            "releasedV4SessionFormatCodec",
        ],
        "migrations_in_order": [f"{edge['from']}->{edge['to']}" for edge in EDGES],
        "composition": "build-static; mounted feature plugins cannot add, remove, or reorder historical readers",
        "historical_body_prerequisite": "the root static catalog supports headers and native current reads; historical body restoration uses createSessionFormatCatalogWithChildren(childFacts), with an explicitly empty array when no children are available",
        "historical_child_prerequisite_catalog": "historicalSessionFormatCatalog is a separate current-version-3 assembly using codecs V0..V3 and migrations 0->1,1->2,2->3 with the fixed released-V3 vocabulary; it collects child descriptors without recursively completing child catalogs or publishing child successors",
        "citations": COMMON["catalog"] + [cite("packages/session/session-format-catalog/src/historical.ts", "1-21", "child-prerequisite historical catalog assembly")],
    },
    "versions": VERSIONS,
    "physical_storage_encoding": {
        "compression_modes": ["zstd", "none"],
        "default_mode": "zstd",
        "filename_rule": "generationLogFilename appends .zstd to the canonical generation basename only for the zstd mode; version 0 remains session.jsonl[.zstd] and vN remains session.vN.jsonl[.zstd]",
        "encoding_selection_rule": "generation discovery parses the backend's configured compression suffix; a canonical artifact in the opposite encoding is an encoding mismatch, not a migration input or fallback artifact",
        "zstd_framing_rule": "the first compressed frame must decode to exactly one header line; later frames carry JSONL rows. Compression is orthogonal to the logical format version and does not create another migration version",
        "citations": [
            cite("packages/session/session-persistence-jsonl/src/format.ts", "34-77", "compression modes and canonical generation filenames"),
            cite("packages/session/session-persistence-jsonl/src/index.ts", "82-99", "zstd default and compression config"),
            cite("packages/session/session-persistence-jsonl/src/index.ts", "1665-1687", "configured-encoding generation selection and opposite-encoding mismatch"),
            cite("packages/session/session-persistence-jsonl/src/generation.ts", "626-645", "independent zstd header frame requirement"),
        ],
    },
    "migration_ordering_and_composition": {
        "ordering": [f"{edge['from']}->{edge['to']}" for edge in EDGES],
        "construction_rules": [
            "each migration must declare exactly adjacent versions to=from+1 and a nonempty unique name",
            "exactly one migration is required for every integer edge 0->1 through 3->4; duplicates, gaps, and extra nonleading edges fail catalog construction",
            "exactly one codec is required for every integer 0 through 4; duplicates, gaps, and codecs newer than current fail catalog construction",
            "a source at version v plans the contiguous suffix v->v+1 ... 3->4; version 4 slices to an empty chain and bypasses migration",
            "headers are migrated and target-validated one edge at a time before stage creation; final current header restoration must return version 4",
            "events flow synchronously upstream to downstream through independent per-artifact stage state; finish settles upstream stages before downstream stages",
            "a compact run may pass through an edge with a direct handler or expand incrementally; no whole source-artifact array is required by the migration interface",
        ],
        "inherited_cut_rules": [
            "the cut is a logical event count, not a physical row count",
            "a stage may expose a predeclared target cut only when exactly known; finish returns the authoritative exact target cut and disagreement is an error",
            "a seeded V2/V3/V4 cut is the sequence position of the last session/end-seed whose data.inherited is exactly true, excluding that marker",
            "never substitute zero when the cut is unknown",
        ],
        "citations": COMMON["chain"] + [cite("docs/cookbook/adding-a-session-format-version.md", "50-72", "stage, cut, admission, oracle, and validation requirements")],
    },
    "migration_edges": EDGES,
    "reader_directionality_matrix": DIRECTIONALITY,
    "compatibility_rules": {
        "upgrade_direction_old_artifact_to_current_reader": "supported only through the complete adjacent chain; no span or skip migration API exists",
        "same_version": {
            "rule": "stored version equal to the writer bypasses all adjacent migrations; same-version files may mix older and newer record representations, so readers retain variants rather than normalizing through a same-version migration",
            "established_same_version_changes": [
                "add an optional event-body property",
                "make a required event-body property optional",
                "add an ordinary event type",
                "add a higher numeric data.version alternative while retaining every old payload alternative under the same rules",
                "add an explicitly qualified attribution kind under a compatible recorded policy",
            ],
            "requires_review_or_bump": [
                "make an optional property required or add a required property",
                "change an existing type or remove/rename a property or event",
                "change the Session header or event envelope",
            ],
            "version_bump_rule": "bump only when an effective existing discriminator cannot prevent unsafe interpretation; a structural difference alone is insufficient",
            "older_reader_rule": "older readers must preserve accepted meaning, safely ignore only dispensable/ignorable features while retaining opaque records, or refuse required unsupported features before execution, mutation, or recovery truncation",
        },
        "downgrade_direction_new_artifact_to_old_format": {
            "current_build_support": "none; the catalog contains no inverse migrations and exposes no downgrade operation",
            "older_reader_evidence": "the V4 acknowledgement states V3 readers refuse the newer generation; do not generalize unverified behavior of every historical reader",
            "citations": [cite("docs/persistence-changes/2026-09-16-session-format-v4.md", "94-99", "V3 readers refuse newer generation and existing V4 files do not rerun migration")],
        },
        "unknown_event_discriminator": {
            "type": "event.type is the closed-union/log discriminant",
            "ignorable": "ignorable absent means required; ignorable:true means a reader that does not know the type may skip it only because omission cannot affect reconstruction",
            "unknown_required_behavior": "refuse reconstruction rather than silently dropping the event",
            "plugin_namespace": "experimental plugin records use plugin:<type>; V3->V4 also namespaces unknown ignorable historical events into that namespace",
        },
        "citations": COMMON["same_version"],
    },
    "event_discriminators": {
        "physical_header_discriminators": [
            {"field": "type", "meaning": "must be session for a physical header"},
            {"field": "version", "meaning": "nonnegative safe integer selecting physical codec and migration plan"},
        ],
        "logical_envelope_discriminators": [
            {"field": "type", "meaning": "event type; narrows data in the SessionEvent union"},
            {"field": "ignorable", "meaning": "optional literal true unknown-event omission-safety marker"},
            {"field": "surfaceOp", "meaning": "surface events only; literal append or object op:replace"},
            {"field": "surfaceOp.op", "meaning": "replace selects inclusive startSeq/endSeq surface span in V3/V4; V2 historical spelling is start/end"},
            {"field": "sourceEventSeqs", "meaning": "complete earlier-source sequence references on non-assistant surface events; physically range-compressed since V2"},
        ],
        "important_payload_discriminators": [
            {"owner": "session/end-seed", "field": "data.inherited", "meaning": "literal true marks fork-inheritance cut; untagged markers do not establish the current cut"},
            {"owner": "session-log-deepseek/delivery-accepted", "field": "data.sessionFormatVersion", "meaning": "generation-qualified upload watermark; omission identifies V0 in migration guards"},
            {"owner": "request/header", "field": "data.reason", "meaning": "initial, resume, change, or series; optional startsSeries is literal true"},
            {"owner": "turn/end", "field": "data.reason.kind", "meaning": "terminal reason discriminant; V4 adds forked to the accepted native set"},
            {"owner": "message", "field": "role", "meaning": "system/user/developer/assistant/tool role; V4 tool results use role tool"},
            {"owner": "message", "field": "source.kind", "meaning": "producer attribution discriminant; unknown producer metadata is preserved without gaining authority"},
            {"owner": "content block", "field": "type", "meaning": "content-kind discriminant; retired tool-result wrappers are refused in native V4 interpreted positions"},
            {"owner": "subagent/catalog", "field": "data.version", "meaning": "catalog payload versions 0 through 3 have distinct native membership rules"},
            {"owner": "subagent/descriptor", "field": "data.version", "meaning": "descriptor versions 1 through 3 drive historical child-evidence conversion"},
            {"owner": "assistant stream record", "field": "type", "meaning": "chunk or packed text-chunks/reasoning-chunks/tool-call-chunks representation"},
        ],
        "citations": [
            cite("packages/core/session/src/types.ts", "448-536", "surface/event envelope and ignorable discriminator contract"),
            cite("packages/core/session/src/types.ts", "418-442", "session/end-seed inherited marker contract"),
            cite("packages/session/session-format-v3-to-v4/README.md", "168-180", "delivery-generation discriminator rules"),
            cite("packages/session/session-format-v3-to-v4/README.md", "138-153", "catalog and descriptor versions"),
        ],
    },
    "selected_inventory_diffs": selected_inventory_diffs,
    "validation_and_recovery_matrix": [
        {
            "mode": "recovery strict",
            "behavior": "first malformed physical row or sequence gap fails immediately",
        },
        {
            "mode": "recovery recoverable",
            "behavior": "decoder may drop one malformed or sequence-gapped row and its uncommitted suffix and return the accepted logical prefix; a later decoded turn/end proves commitment and makes the original issue fatal",
        },
        {
            "mode": "validation current",
            "behavior": "applies all installed current-format validation after decoding/migration; fixture and publication verification use this with strict recovery",
        },
        {
            "mode": "validation transformed",
            "behavior": "historical migration applies released current-format validation after transformation; input already current receives only codec validation and deliberately skips artifact restoration",
        },
        {
            "mode": "production historical read",
            "behavior": "recoverable + transformed; prepares in memory and does not by itself write a successor",
        },
        {
            "mode": "write open/publication verification",
            "behavior": "strict + current verification of the complete staged successor, including embedded assistant-stream replay",
        },
        {
            "mode": "native V3/V4 canonical row admission",
            "behavior": "owned structural violations are checked before recoverable suffix suppression, so a retired system header, malformed protected system payload, predecessor PTC tag, retired tool-result syntax, invalid source shape, or malformed native tool result cannot be hidden as an uncommitted tail; unknown required events remain vocabulary failures rather than corruption",
            "citations": [
                cite("packages/session/session-format-v2-to-v3/src/codec.ts", "14-61", "V3 admission before recovery suppression"),
                cite("packages/session/session-format-v3-to-v4/src/codec.ts", "56-75", "V4 admission before recovery suppression"),
            ],
        },
    ],
    "failure_matrix": [
        {
            "failure": "catalog construction has duplicate/missing/extra migration or codec",
            "classification": "SessionFormatError or SessionFormatUnsupportedMigrationError during module/catalog construction before reads",
            "effect": "no reader is constructed",
            "citations": COMMON["chain"][:2],
        },
        {
            "failure": "header is not an object or version is absent, negative, fractional, unsafe, or -0",
            "classification": "malformed header-only result or SessionFormatError in body restore",
            "effect": "no codec dispatch",
            "citations": [cite("packages/session/session-format/src/json.ts", "17-63", "integer and version inspection"), cite("packages/session/session-format/src/catalog.ts", "45-90", "header classification")],
        },
        {
            "failure": "stored version exceeds current writer",
            "classification": "unsupported, never corruption",
            "effect": "refuse before event-body structural interpretation or fallback",
            "citations": [cite("packages/session/session-format/src/catalog.ts", "52-59", "header-only newer-version result"), cite("packages/session/session-persistence-jsonl/src/format.ts", "333-346", "foreign version refusal before current header validation")],
        },
        {
            "failure": "physical row malformed or sequence gap under strict recovery",
            "classification": "SessionFormatError / corruption in persistence seam",
            "effect": "read fails immediately",
            "citations": [cite("packages/session/session-format/README.md", "46-49", "strict/recoverable contract")],
        },
        {
            "failure": "physical row malformed or sequence gap under recoverable recovery",
            "classification": "accepted-prefix recovery unless later turn/end proves the faulty region committed",
            "effect": "uncommitted suffix can be dropped; committed corruption fails",
            "citations": [cite("packages/session/session-format-v1-to-v2/src/codec.ts", "86-130", "representative V2 decoder recovery"), cite("packages/session/session-format/README.md", "46-49", "shared recovery contract")],
        },
        {
            "failure": "source event or payload has no supported preserving conversion",
            "classification": "SessionFormatUnsupportedMigrationError, wrapped across migration stages with edge identity",
            "effect": "no completed artifact; persistence reports unsupported migration and leaves source bytes unchanged with no partial successor",
            "citations": [cite("packages/session/session-format/src/chain.ts", "244-255", "unsupported-refusal wrapping"), cite("packages/session/session-persistence-jsonl/src/index.ts", "854-875", "persistence error translation")],
        },
        {
            "failure": "partial stream emissions exist but a later row or finish fails",
            "classification": "no successful restore",
            "effect": "callers must discard partial emissions; only finish returns an authoritative artifact",
            "citations": [cite("packages/session/session-format-v2-to-v3/README.md", "43-50", "partial stage emission warning"), cite("packages/session/session-format-v3-to-v4/README.md", "51-62", "same warning for V3->V4")],
        },
        {
            "failure": "V3->V4 body restoration lacks explicit child facts",
            "classification": "SessionFormatUnsupportedMigrationError at createStage",
            "effect": "historical body migration cannot start; empty array is the explicit no-children declaration",
            "citations": [cite("packages/session/session-format-v3-to-v4/src/migration.ts", "16-41", "unbound refusal and child-bound factory")],
        },
        {
            "failure": "historical source or related child evidence changes during preparation/publication",
            "classification": "JsonlGenerationSourceChangedError",
            "effect": "publication stops; temporary successor is removed",
            "citations": [cite("packages/session/session-persistence-jsonl/src/generation.ts", "111-119", "source-changed error"), cite("packages/session/session-persistence-jsonl/src/generation.ts", "904-942", "source revalidation and cleanup")],
        },
        {
            "failure": "current target already exists",
            "classification": "exclusive publication collision; a winner is accepted only when it contains the exact already-verified migrated byte prefix and is not shorter, otherwise JsonlGenerationTargetConflictError; bytes after that prefix may be an append tail and are not revalidated by the prefix check",
            "effect": "no overwrite; loser temporary file removed",
            "citations": [cite("packages/session/session-persistence-jsonl/src/generation.ts", "145-159", "target conflict error"), cite("packages/session/session-persistence-jsonl/src/generation.ts", "483-521", "verified-prefix conflict comparison semantics"), cite("packages/session/session-persistence-jsonl/src/generation.ts", "910-938", "exclusive publication and winner comparison")],
        },
        {
            "failure": "highest selected generation is newer, unsupported, or corrupt while an older generation exists",
            "classification": "selected-generation failure",
            "effect": "no fallback to predecessor; selection uses the numerically highest canonical generation",
            "citations": COMMON["persistence_failure"][3:],
        },
        {
            "failure": "duplicate session id appears in multiple project directories",
            "classification": "storage error",
            "effect": "read/list operation fails loudly rather than choosing one copy",
            "citations": [cite("packages/session/session-persistence-jsonl/src/index.ts", "1690-1706", "duplicate-id refusal")],
        },
        {
            "failure": "filename generation and header generation disagree",
            "classification": "corruption error",
            "effect": "migration preparation refuses before body decoding",
            "citations": [cite("packages/session/session-persistence-jsonl/src/generation.ts", "375-390", "filename/header version comparison")],
        },
        {
            "failure": "canonical artifact uses the opposite configured compression suffix",
            "classification": "physical encoding mismatch error",
            "effect": "discovery/open fails loudly; the backend neither transcodes compression nor falls back to the other encoding",
            "citations": [cite("packages/session/session-persistence-jsonl/src/index.ts", "1665-1677", "opposite suffix rejection during generation discovery"), cite("packages/session/session-persistence-jsonl/src/index.ts", "1862-1871", "encoding mismatch diagnostic")],
        },
    ],
    "publication_contract": {
        "read_only_historical_open": "decode and migrate in memory without writing",
        "write_open": "verify and publish only the final current successor before append",
        "source_preservation": "source path, bytes, and inode stay unchanged; predecessor generations are never moved, overwritten, or deleted by migration",
        "atomicity": "write a synced temporary successor, verify the complete stage in isolation, revalidate source and related evidence, exclusively link/rename it, and remove temporary residue; a conflicting winner must carry the exact verified migrated prefix, while any suffix after that prefix is treated as an append tail; publication promise is idempotent per prepared artifact",
        "no_fallback": "a newer or invalid selected generation does not fall back to a predecessor",
        "citations": COMMON["persistence_failure"],
    },
    "explicit_non_inferences": [
        "This matrix does not claim that every event present in a checkpoint schema was produced by the adjacent migration; schema differences are labeled derived inventory differences.",
        "This matrix does not claim downgrade support or fallback support; neither exists in the current oracle contract.",
        "This matrix does not audit the Rust/GPUI implementation. It is an oracle for implementers, not a parity result.",
    ],
}

# Validate adjacent edges before writing.
if [edge["from"] for edge in EDGES] != [0, 1, 2, 3] or any(edge["to"] != edge["from"] + 1 for edge in EDGES):
    raise RuntimeError("migration edges are not contiguous")

json_path = OUT / "session-format-migration-matrix.json"
json_path.write_text(json.dumps(matrix, indent=2, sort_keys=False) + "\n")

with (OUT / "event-presence-matrix.csv").open("w", newline="") as handle:
    writer = csv.writer(handle)
    writer.writerow(["event", "v0", "v1", "v2", "v3", "v4", "first_selected_version", "note"])
    for event in all_events:
        presence = [event in inventory_sets[v] for v in range(5)]
        first = next(str(v) for v in range(5) if presence[v])
        writer.writerow([event, *("1" if present else "0" for present in presence), first, "selected checkpoint/current schema presence; not a complete same-version variant proof"])

with (OUT / "migration-edges.csv").open("w", newline="") as handle:
    writer = csv.writer(handle)
    writer.writerow(["edge", "package", "cardinality", "renamed_types", "removed_types", "added_types", "extension_policy", "body_prerequisite"])
    for edge in EDGES:
        writer.writerow([
            f"{edge['from']}->{edge['to']}",
            edge["package"],
            edge["cardinality"],
            json.dumps(edge["event_type_mapping"].get("renamed", {}), sort_keys=True),
            json.dumps(edge["event_type_mapping"].get("removed_types", []), sort_keys=True),
            json.dumps(edge["event_type_mapping"].get("added_types", []), sort_keys=True),
            edge["extension_policy"] if isinstance(edge["extension_policy"], str) else json.dumps(edge["extension_policy"], sort_keys=True),
            edge.get("child_evidence_prerequisite", {}).get("required_for_historical_body", "none beyond source artifact"),
        ])

print(f"wrote {json_path}")
print("wrote event-presence-matrix.csv and migration-edges.csv")
