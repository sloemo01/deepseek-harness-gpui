# fleet47 file-rwe-tools-residual evidence

## Scope and method

Lane `file-rwe-tools-residual`; exact candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (`central_commit` required by the lane). Oracle HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Static inspection used `git show <exact-candidate>:<path>` only, never the mutable parent checkout. Fleet45 conclusions were not copied: the five production file-tool functions in `rust/apps/web/src/backend.rs` were compared byte-for-byte against fleet45 and are unchanged (`backend-filetool-function-identity.txt`); the underlying `u107a` read/write/edit implementation, `fs-local/local.rs`, and GPUI `ui-tool/u127a/cards.rs` are also byte-identical (`source-identity-fleet45-vs-candidate.txt`). The overall backend/desktop files changed, so composition was rechecked explicitly.

## Binary freshness

`build-manifest-copy.json` names candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28`; `binary-verification.txt` records matching sha256 values and mtimes. Manifest build time: `2026-11-29T06:54:46.166035+00:00`. Runtime section below records whether the serialized exact-candidate binary launch completed.

## Mechanical pass/fail matrix

| Check | Result | Evidence |
|---|---:|---|
| binary manifest exact candidate and sha256/mtime | PASS | build-manifest-copy.json candidate_commit and validation_head exactly a70f8725f89a66a9ba425bb05e98adaf4003fe28; actual sha256 values match manifest in binary-verification.txt |
| file-tool implementation changed since fleet45 | NO CHANGE | backend-filetool-function-identity.txt: native_observations/fs_context/native_fs_tool/register_fs_operation/register_native_file_tools function bodies byte-identical; u107a/mod.rs, window.rs, text.rs, fs-local/local.rs and ui-tool/u127a/cards.rs byte-identical |
| base read input wire schema | PASS-static | candidate backend.rs:1889 matches oracle read.ts:80 for file_path/offset/limit |
| production write/edit escalation wire fields | FAIL | candidate backend.rs:1931-1955 omit sandbox_permissions/justification; oracle write.ts:84 and edit schema include sandbox.schemaFields(); sandbox.ts:29 defines both fields |
| sandbox policy resolution/enforcement in write/edit execute | FAIL | candidate native_fs_tool backend.rs:1860 constructs plain LocalFileSystem and execution backend.rs:2024 invokes it directly; oracle write.ts:118 and edit.ts:124 resolve policy before mutation |
| file-tool system-prompt guidance | FAIL | candidate composer.rs:2084 creates an empty SystemPrompt and backend registration adds no sections; oracle read.ts:69, write.ts:63, edit.ts:77 register TOOL_READ/TOOL_WRITE/TOOL_EDIT guidance |
| native direct registration and cwd basis | PASS-static | backend.rs:1802 uses agent header cwd; backend.rs:3219 registers native tools |
| canonical structured output paths and before/after mutation values | PASS-static | u107a/mod.rs:184 and 230 emit canonical path plus before/after, matching oracle mutation-result schema shape |
| normal successful read/write/edit model-facing result envelope | PASS-static | backend.rs:1918,1944,1971 invoke oracle-ported formatters in u107a/text.rs |
| read of file >=10 MiB streams bounded window | FAIL | candidate u107a/mod.rs:156 reads through a hard byte cap; fs-local/local.rs:376 returns TooLarge; oracle read.ts:21 and 147 stream large files |
| read byte-cap footer | FAIL | candidate window.rs:15 has no truncated_by_bytes field even though backend.rs:1912 can render it; oracle read.ts:111 infers it and read-render.ts:176 emits the footer |
| durable read metadata | FAIL | candidate backend.rs presentation_meta:1992 copies path/operation/offset/lines/totalLines only; no lang insertion; oracle read.ts:126-132 persists lang |
| durable write/edit metadata | FAIL | candidate backend.rs:1992 has no diffs key or compute_hunk_diffs call; oracle write.ts:107 and edit.ts:116 persist diffs |
| GPUI client card derivation shape | PASS-static | u127a/cards.rs:153-236 mirrors oracle diff/read card narrowing and supports optional read lang; producer metadata omission remains user-visible |
| mutation ordering/freshness serialization | FAIL | candidate fs-local/local.rs:15 keeps one Mutex inside each provider while backend.rs:1866 constructs a fresh provider per execution; oracle fs-local/src/index.ts:111 owns provider-level per-target promise locks |
| session-wide observation ownership | FAIL | candidate backend.rs:1831 keys observations by agent id; oracle fs-observation-policy/src/index.ts:40 keys by actor.agent.session |
| long-line astral-boundary truncation | FAIL | candidate production window.rs:61 lossily replaces a split surrogate pair; oracle read-render.ts:70 uses JavaScript substring semantics |
| desktop production composition sandbox seam | FAIL | desktop_remote.rs:690 opens direct BrowserBackend; permission service is only a catalog endpoint at desktop_remote.rs:632 and does not confine filesystem execution |

## Defect revalidation at exact candidate

### RWE-08 — critical, residual: Write/edit bypass the oracle sandbox policy/approval seam and omit escalation wire fields

Evidence: backend.rs exact file-tool registration is unchanged from fleet45; no sandbox_permissions/justification; plain LocalFileSystem; no resolvePolicy/mapError.

Reproduction: In a workspace-write session, write/edit a harmless probe in user home outside workspace. Oracle denies or follows approved escalation; candidate accepts base schema and mutates through unfenced filesystem. Do not run outside assigned temp scope.

### RWE-01 — major, residual: Large-file read hard-fails instead of streaming

Evidence: u107a/mod.rs uses read_bytes(max_file_bytes); local.rs returns TooLarge over 10 MiB; oracle streams files at/above 10 MiB.

Reproduction: Create big.txt at 10 MiB+1 in workspace and call read offset=1 limit=1. Candidate returns FS_TOO_LARGE; oracle returns one bounded line.

### RWE-02 — major, residual: Byte-cap continuation footer is dropped

Evidence: production window.rs detects a local capped bool but ReadResult has no truncated_by_bytes; backend renderer receives false; oracle emits Output capped footer.

Reproduction: Read a >50 KiB text file with limit=2000. Candidate footer is ordinary Showing lines; oracle footer starts Output capped.

### RWE-03 — major, residual: Durable presentation metadata omits read lang and write/edit diffs

Evidence: backend presentation_meta copies only path/operation/offset/lines/totalLines; oracle persists lang and computed diffs; GPUI card derivation requires meta.diffs.

Reproduction: Write/edit/read a .py file, inspect durable tool/result meta. Candidate lacks lang/diffs; cards lose highlighting or disappear.

### RWE-04 — major, residual: No file-tool system-prompt guidance reaches the model

Evidence: TurnCompositionServices creates empty SystemPrompt; native registration adds no read/write/edit sections; oracle registers three scope-aware sections.

Reproduction: Inspect durable system/message or request composition for a file-tool turn: sections/content are empty instead of TOOL_READ/WRITE/EDIT guidance.

### RWE-05 — major, residual: Mutation serialization is per-call rather than shared provider-level per-target ordering

Evidence: LocalFileSystem mutex is instance-local; backend constructs a fresh provider for every execution; oracle uses shared per-target promise locks.

Reproduction: Issue overlapping writes/edits to one canonical target from concurrent agents after observation. Oracle serializes guard+mutation; candidate can interleave independent provider instances.

### RWE-06 — moderate, residual: Observation state keyed by agent id instead of shared session

Evidence: native_observations uses agent.id; oracle owner is actor.agent.session.

Reproduction: Read in parent agent then edit through a same-session subagent. Oracle shares observation; candidate reports not-observed/stale.

### RWE-07 — minor, residual: Long-line truncation corrupts an astral boundary

Evidence: production window.rs uses String::from_utf16_lossy over UTF-16 units; split surrogate becomes U+FFFD instead of exact JavaScript substring units.

Reproduction: Create a line whose 2000th UTF-16 code unit is the high surrogate of an astral character and invoke read.

## Fleet45 overlap classification

All eight fleet45 defects are **residual** at exact candidate a70f8725f89a66a9ba425bb05e98adaf4003fe28. None are fixed, stale, or newly introduced. Wave26/central visual-parity changes did not alter `ui-tool/u127a/cards.rs` or the production file-tool functions; the changed `ui-deliverables/u167a/cards.rs` is not the read/write/edit tool-card derivation path.

## Runtime evidence

RUNTIME_PENDING_OR_BLOCKED — update before final.

## Artifact index

- `result.json`
- `static-analysis.json`
- `pass-fail-matrix.json`
- `pass-fail-matrix.md`
- `candidate-file-tools-excerpts.txt`
- `oracle-file-tools-excerpts.txt`
- `oracle-presentation-search.txt`
- `backend-filetool-function-identity.txt`
- `source-identity-fleet45-vs-candidate.txt`
- `binary-verification.txt`
- `build-manifest-copy.json`
- `commit-identity.txt`
- `commands.log`
- `run_locked.sh`
- `drive_desktop_host.py`
- `analyze_runtime.py`
- `runtime-events.jsonl`
- `runtime-analysis.json`
- `runtime-rwe-durable-events.json`
- `durable-session-tool-events.jsonl`
- `host-stderr.log`
- `host-stdout.log`
- `lock-wait.log`

No binaries, node_modules, payload caches, target directories, or large runtime state are intentionally copied into this artifact directory.
