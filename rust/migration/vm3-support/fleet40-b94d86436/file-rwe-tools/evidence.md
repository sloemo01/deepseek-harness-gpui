# Lane `file-rwe-tools` — file tools read/write/edit: events, results, UI, durable state

- Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (origin/gpui-rust-rewrite)
- Rust clone checkout HEAD at analysis time: `57a22bc1c9747bb065bf72aa8a7435697f503641` — **the working tree is NOT the central commit** (constraint: no branch switching), so every central-commit fact below was read mechanically through `git show b94d86436…:<path>` / `git grep … b94d86436…`. Key analyzed files (`u107a/executor.rs`, `u107a/window.rs`, `u107a/text.rs`, `fs-local/local.rs`, `fs-observation-policy/u112a/mod.rs`) are byte-identical between HEAD and the central commit (verified with `git diff HEAD b94d86436… --stat`); `u107a/mod.rs` differs only in schema-construction plumbing.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` @ `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Analysis mode: **static only**. `/Users/devin/dsh-fleet40-runtime/build-manifest.json` never appeared (polled 03:28Z–03:46Z; builder lane log shows the `-j 4` release build started 03:38:30Z and was still compiling). binary_built_at: empty. No GUI was driven; no UI lock taken.
- Static analysis window: 2026-11-29T03:28Z–03:47Z.

## Runtime wiring verdict (dominant finding)

At the central commit the production backend (`rust/apps/web/src/backend.rs`) registers exactly one builtin tool: native `bash` (`register_native_bash_tool`, backend.rs:1625, 2090, 2152). `read`/`write`/`edit` exist at runtime **only** through the legacy-oracle JS mirror (`LegacyToolingConfig`, backend.rs:1468), which:

1. defaults to `None` (backend.rs:1452) and is only populated by test code (backend.rs:5064ff) — no production launch path in `rust/apps/{dsh,dsh-gpui,desktop,desktop-host,cli}` passes it (verified by `git grep` at the central commit), and
2. activates the **oracle TypeScript plugins themselves** (`@deepseek-ai/dsh-fs-local`, `@deepseek-ai/dsh-tool-fs`) through a Node bridge — i.e. where the tools do run, behavior is oracle-exact by construction but not a Rust rewrite.

The native Rust port (`rust/crates/fs/tool-fs`, crate `dsh-fs-tool-fs`) is **not a dependency of any runtime/boot/app crate** at the central commit — `git grep -l "dsh-fs-tool-fs" b94d86436… -- '**/Cargo.toml'` matches only the crate itself and `tool-fs-search`. Its two parallel implementations (`u107a/mod.rs`+`window.rs` `FsTool`, and `u107a/executor.rs`+`text.rs`) are dead code from the product's perspective so far.

## Confirmed defects

### D1 — read/write/edit absent from the shipped runtime (critical integration gap)
Evidence: `backend.rs:1443-1452` (`legacy_tools: None` default), `backend.rs:2090-2093` (only bash registered), `backend.rs:2152` (`_builtin_tool_registrations: vec![bash_registration]`). `git grep` at the central commit finds no production `LegacyToolingConfig` construction outside tests.
Reproduction: launch the backend with default options and enumerate the tool registry / inspect a session's request header `tools` — no `read`, `write`, or `edit` schema is present, so the model can never emit these calls; no `tool/call`/`tool/result` events, diff cards, or durable meta can exist for them.
Oracle reference: `packages/fs/tool-fs/src/index.ts` registers all three (plus read_image/apply_patch) in every real profile.

### D2 — session-cwd resolution gap in the legacy mirror (self-documented)
Even when legacy tooling is activated, per-session working-directory resolution does not cross the JS bridge: relative `file_path` arguments resolve against the **process/activation cwd**, not the session cwd. Evidence: backend.rs:5105-5114 comment ("per-session working-directory resolution is a documented JS-interop gap … the oracle fs-local backend can only fall back to its activation cwd (the process cwd) for relative paths") and the `LegacyToolsPresence` comment (backend.rs:1771-1776, "agent-ful working-directory resolution is a documented interop gap"). Oracle behavior: `packages/fs/tool-fs/src/session-cwd.ts` + `ctx.fs.resolve(path, { cwd })` resolve per-session. Impact: with a relative path the tool reads/writes a different file than the oracle — a wrong-file mutation hazard, not just a cosmetic difference.

### D3 — persisted read-card `lang` hints diverge wholesale (durable state)
`rust/crates/fs/tool-fs/src/units/u107a/executor.rs:67-93` (`language_hint_for_path`) vs oracle `packages/util/code-language/src/index.ts:30-135` (`LANGUAGE_EXTENSIONS`, `SHORT_BY_LANGUAGE`, `READ_LANG_BY_EXTENSION`, `readLangHintForPath`). Concrete mismatches (oracle → Rust): `py`→`python`, `rs`→`rust`, `md`→`markdown`, `sh`/`bash`/`zsh`→`bash` (oracle `sh`), `rb`→`ruby` (oracle `rb`), `tsx`→`ts` (oracle `tsx`), `jsx`→`js` (oracle `jsx`), `mts`/`cts`→`ts` (oracle `ts` — matches), plus dozens of missing suffixes the oracle recognizes (`jsonc`, `csv`, `fish`, `ini`, `env`, `ps1`→`ps1`, `tf`→`tf`, `vue`, `svelte`, `tex`→`tex`, …). Since `lang` is persisted in `tool/result` meta and replayed by the UI, recorded sessions diverge byte-for-byte from oracle-recorded sessions. Also note the oracle treats a leading dot as the extension separator (`.env` → `dotenv`) and both path separators; the Rust version uses `Path::extension`, which yields **no** extension for dotfiles like `.env` — a second, independent divergence in the same function.

### D4 — model-facing envelope `<path>` uses the display spelling instead of the canonical key
Oracle: `read.ts:155-160` sets `path: ctx.fs.processPath(target)` (the canonical target key — `fs-local/src/index.ts:155-157`) and the envelope render uses `value.path` (`read.ts:114`, `write.ts:103`, `edit.ts:112`). Rust `executor.rs`: `read_file` renders `format_read_output(&display, …)` where `display = target.display_path` (executor.rs:133,149), and `write_file`/`edit_file` do the same (executor.rs:188, 217). On any path with a symlinked ancestor — `/tmp` → `/private/tmp` on macOS, ubiquitous in practice — the oracle emits `<path>/private/tmp/x</path>` while the Rust port emits `<path>/tmp/x</path>`. Model-visible text and (for the read card) the regex-validated envelope in `presentResult` diverge. Note the Rust `meta.path`/`value.path` correctly use the key, so text and meta are also *internally inconsistent* in the Rust port.

### D5 — read structured output carries a schema-violating extra field
`executor.rs:52-53` serializes `truncatedByBytes` into `ReadToolValue` whenever true. The oracle output object is exactly `{path, offset, lines, totalLines}` (`read.ts:155-160`) and its output schema is `additionalProperties: false` (`read.ts:87-107`); the Rust port's own `output_schema` (`u107a/mod.rs:283-291`) likewise omits the field, so the value violates even the Rust schema. Durable/wire shape divergence.

### D6 — read size behavior diverges from the oracle in both native implementations
Oracle `read.ts:144-148`: files at/above 10 MB stream (`STREAM_MIN_SIZE`); there is **no file-size limit** — any size reads successfully. Native `u107a/mod.rs:154` reads through `read_bytes(target, caps.max_file_bytes)`, so a large file fails with `FS_TOO_LARGE` (`fs-local/local.rs:370-388`) where the oracle succeeds. Conversely `executor.rs:121` reads the whole file with `fs.read_text` (unbounded, no streaming), so the two native implementations disagree with each other and each disagrees with the oracle in opposite directions. Model-visible for large files.

### D7 — two divergent native read implementations, both divergent from the oracle at the UTF-16 truncation edge
Oracle (`read-render.ts:69-71`) truncates by JavaScript UTF-16 semantics; a cut inside an astral pair yields a lone surrogate in the output string. `text.rs:42-64` (`utf16_prefix`) keeps the whole scalar (documented deviation). `window.rs:53-63` cuts by UTF-16 units then lossy-decodes, yielding U+FFFD. Three different model-visible outputs for the same input line. The duplication itself (two read-window implementations in one crate) is a parity hazard beyond this edge case.

### D8 — system-prompt guidance for read/write/edit absent in the native tree
Oracle registers three scope-aware sections: `read.ts:69-76` ("Use the read tool — not shell commands like cat, sed, head, or tail — …"), `write.ts:63-72` ("Read an existing file before overwriting it with write and prefer edit for targeted changes."), `edit.ts:77-84` ("Read a file before editing it unless you just created or edited it in this session."). `git grep` at the central commit finds none of these strings anywhere in `rust/`. Where the legacy mirror runs, the oracle plugins supply them; the native composition path has neither the tools nor the guidance.

## Risks (not proven with a test vector)

- R1 — `u107a/diff.rs` re-implements hunking with a hand-rolled LCS instead of jsdiff `structuredPatch` (oracle `diff.ts:34-60`). Hunk boundaries/context in repeated-line or tie-broken inputs will diverge in some cases; the applied-diff hunks are persisted in `tool/result` meta, so this is durable-state risk. Not confirmed with a specific vector in this lane.
- R2 — CRLF detection window: oracle `detectLineEndings` samples the first 4096 UTF-16 units; Rust samples the first 4096 `char`s (`fs-local/local.rs:225-231`). Diverges only for astral-heavy prefixes — negligible.
- R3 — GPUI card rendering for read/write/edit (ui-chat u115a, ui-action-cards) could not be compared visually without a runtime; oracle presenters are `presentCall`/`presentResult` in read.ts/write.ts/edit.ts and the React card components. Static inspection shows the GPUI projection keys activity kinds off tool names correctly (`ui-chat/u115a/projection.rs:592-602`), but pixel/card parity is unverified.

## Confirmed parity (exact matches verified statically)

- Args validation strings: `file_path must be a non-empty string`, `old_string must be a non-empty string`, `old_string and new_string must differ`, `{name} must be a positive integer`, `limit must be less than or equal to {max}` — `text.rs`/`mod.rs` vs `read.ts:42-61`, `write.ts:25-28`, `edit.ts:47-57`.
- Error strings: `cannot read "P": not found` / `not a regular file` / `binary file` / `invalid UTF-8 text` (`operations.rs:58-63` `FsError::at` shape vs `read-target.ts:28-31`, `fsio.ts:400-401`); NUL binary sample of 8192 bytes both sides (`fs-local/local.rs:11` vs `fsio.ts` BINARY_SAMPLE_BYTES).
- Guarded-mutation remediation: `cannot modify "P": file has not been read — read the file, then retry` and `{msg} — re-read the file, then retry` (`text.rs:409-423`/`mod.rs:75-85` vs `error.ts:29-42`) — byte-exact.
- Edit literals: `old_string was not found in "P"`, `old_string matched N times in "P"; provide a more specific old_string or set replace_all to true` (`operations.rs:194-204` vs `fsio.ts:863-867`) — byte-exact; CRLF normalization of old/new strings both sides.
- Edit missing/stale target: `cannot edit "P": file changed since it was read` FS_STALE_VERSION both sides (`fs-local/local.rs:213-220` vs `index.ts:259-268`).
- CRLF round trip: LF-normalized diff basis + line-ending restoration on write-back, sampled detection, `restoreLineEndings` semantics (`fs-local/local.rs:222-235` vs `fsio.ts:718-770`); write stores content verbatim while `after` is LF-normalized (`local.rs:197-203` vs `index.ts:235-246`).
- Read envelope/footer formats incl. `(Output capped. …)`, `(Showing lines A-B of N. Use offset=K to continue.)`, `(End of file - total N lines)`, line format `N: text`, and the truncation suffix `... (line truncated to N chars)` (`text.rs:245-283` vs `read-render.ts:69-71,172-190`) — byte-exact.
- Offset-out-of-range: `offset N is out of range for "P" (T lines)` FS_NOT_FOUND with the same empty-file exception (`text.rs:224-235` vs `read-render.ts:100-105`).
- Byte-cap accounting counts UTF-8 bytes of the truncated line plus a newline separator per kept line — same algorithm both sides.
- Writes create missing parent directories and commit atomically through a synced staging file in the same directory (`local.rs:419-486` vs `fsio.ts:607-680`); `createIfAbsent` no-clobber publish maps to FS_NOT_OBSERVED both sides.
- Observation policy semantics: unseen/confirmed-absent → createIfAbsent on write; unseen → FS_NOT_OBSERVED on edit/delete; confirmed-absent → FS_NOT_FOUND; keyed by canonical target key per session (`fs-observation-policy/u112a/mod.rs` vs `fs-observation-policy/src/index.ts:62-101`); agentless write → createIfAbsent, agentless edit → FS_NOT_OBSERVED in both.
- Write outcome shape `{path, operation: create|update, before, after}` and edit outcome `{path, before, after}` match the oracle output schemas.
- Empty-file edge: empty content reads as `totalLines 0`, no phantom final line for newline-terminated files — same line-splitting semantics (`text.rs:144-241` comment-verified against `read-render.ts`).

## UI / visual parity

Not verifiable: requires the runtime binary (blocked, see header) driving real sessions. Static only: GPUI activity-kind mapping includes read/write/edit (`projection.rs:592-602`); no defects claimed or cleared.
