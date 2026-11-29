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
