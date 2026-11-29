# fleet44 lane commands-compact-export-feedback-residual — evidence

Candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (central26c6 integration).
TypeScript oracle: `/Users/devin/repos/deepseek-harness` @ `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
Prior baseline: fleet40 `commands-compact-export-feedback` defects D0..D3 plus unmatched-admission residual R1.
All candidate references below are exact at `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:path`; small numbered excerpts are preserved under `excerpts/`.

## Runtime freshness and serialization

- Manifest `/Users/devin/dsh-fleet44-runtime/build-manifest.json` was present and fresh: `candidate_commit=2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`, `central_commit=26c6a2164e6d1a6b3c4324738349bd3e89f5338b`, `built_at=2026-11-29T05:19:43.209565+00:00` (`logs/build-manifest.json`).
- Binary hashes/sizes verified before any contemplated launch (`logs/binary-sha256.txt`, `logs/binary-stat.txt`): `dsh` sha256 `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53`, size 59,587,392; `dsh-gpui` sha256 `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`, size 57,649,424. Both match the manifest.
- Runtime execution was **not performed**. `/tmp/dsh44-runtime-lock` was continuously held by other lanes during this lane's short window. Observed owners included `commands-goal-plan-permission-residual` pid 9394 at 05:20:15Z, `right-sidebar-panels-residual` pid 25858 at 05:23:25Z, `prompt-error-cancel-surface` pid 30854 at 05:24:55Z, and `memory-payload-node-attribution` pid 36056 at 05:26:37Z/05:27:20Z. The lock was never stolen; no `dsh`, `dsh-gpui`, or app process was launched by this lane. Consequently there is no launch time or screenshot time, and no screenshots directory payload. Classifications below are exact-commit static/mechanical evidence; the decisive defects do not depend on runtime observation.

## Fixed since fleet40

### fleet40 D0 — dynamic Remote endpoints / commands endpoints missing: FIXED statically

At candidate, `rust/apps/dsh/src/desktop_remote.rs:709-724` iterates `dispatcher_unary_endpoints` and registers each dispatcher endpoint on the desktop Host router. The regression tests in the same file now expect `commands/list` to return `compact`, `export`, `feedback`, `goal`, `permission`, and `plan` (`:820-868`) and explicitly assert that commands endpoints no longer 404 (`:2095-2150`). In the Host backend, `rust/apps/web/src/backend.rs:626-662` registers `commands/execute`, and `:3266-3300` invokes the composed native `CommandRuntime` with the session, line, submitted attachments, and cancellation signal. `:3149-3157` constructs and registers the native oracle catalog. This directly fixes the fleet40 endpoint-composition blocker.

### Command admission parsing/lifecycle core: pass-shaped

`rust/crates/interaction/commands/src/units/u007c/runtime.rs:416-444` mechanically matches the oracle slash-command parser shape in `packages/interaction/commands/src/index.ts:125-132`. Unknown names and malformed syntax return `None`/no command execution (`runtime.rs:757-770`, oracle `index.ts:392-398`). Recognized executions append `command/run` before invoking (`runtime.rs:774-785`) and append `command/done` with the settled execution (`runtime.rs:786-808`), matching oracle `index.ts:360-431`. Feedback correctly declares `record_input: Some(false)` in the catalog registration (`rust/apps/web/src/command_handlers.rs:762-828`), so its raw text is omitted from `command/run` as oracle `recordInput: false` requires.

## Defects

### CEF-01 — `/compact` is advertised but production execution falls through to the unsupported handler (major; changed residual)

- Candidate registration admits compact into the native command catalog, but `rust/apps/web/src/command_handlers.rs:596-740` matches `export`, `permission`, `plan`, `goal`, and `feedback`; there is no `compact` arm. The fallback at `:739` returns `command execution for "/{name}" is not composed in the Rust host`.
- The compact port itself exists (`rust/crates/compaction/command-compact/src/units/u037a/mod.rs:239-345,390-480`) but is not invoked by the production catalog handler.
- Mechanical oracle: `packages/compaction/command-compact/src/index.ts:16,25-80,86-108` registers `/compact` and returns exact oracle results including `No compactable history yet.` for a fresh session, exact usage for arguments, compaction success/failure text, and thrown `session compact` failures.
- Reproduction: open/create any GPUI session, type `/compact`, submit. Expected oracle result for a fresh session is `No compactable history yet.` (or real compaction output when history exists). Candidate behavior is a thrown handler error containing the unsupported text; `runtime.rs:891-896` settles `command/done` as a thrown handler error and the `commands/execute` RPC fails rather than returning the oracle `CommandResult`.
- Fleet40 overlap: fleet40's inactive pure compact port has changed into a half-composed catalog entry; this is a changed residual, not fixed.

### CEF-02 — `/feedback` production persistence does not match the oracle feedback record contract (major; residual/changed)

- Pure unit shape is close: `rust/crates/feedback/command-feedback/src/units/u004c/mod.rs:88-108` reproduces trim, exact usage, acknowledgement, and anonymous-id parameterization.
- Production composition breaks the durable contract at `rust/apps/web/src/command_handlers.rs:714-735`: it appends session event kind `"feedback"` and hard-codes `"anonymous"`, then returns `source_event_seq: Some(seq)`.
- Oracle `packages/feedback/command-feedback/src/index.ts:59-64` appends event kind **`feedback/record`**, and `:74-82` uses the configured anonymous user id while returning only the feedback text. Registration with `recordInput: false` is at `:118-127`.
- Reproduction: execute `/feedback hello`; inspect session events. Expected oracle durable event kind `feedback/record` with feedback payload and no command result `sourceEventSeq` metadata. Candidate durable event kind is `feedback`, uses literal `anonymous` rather than the composed identity, and the command result carries extra `source_event_seq` metadata.
- This corrupts consumers/projections looking for the oracle feedback event discriminator and prevents oracle-compatible feedback history interpretation.

### CEF-03 — unmatched admission is still silent on the detached/no-input command path (major; fleet40 R1 residual)

- `rust/apps/dsh-gpui/src/main.rs:12259-12280` implements `execute_command_line` as a lossy detached future: `session.command(line).await` returns `RemoteResult<bool>` and the code only handles transport/structured errors. A successful `false` (`commands/execute` returned no execution because the command was unknown or malformed) is discarded.
- `rust/crates/api/session-controller/src/units/u003/session.rs:650-657` exposes exactly that boolean (`value.is_some()`), so the shell has the information and drops it.
- `rust/apps/dsh-gpui/src/main.rs:12350-12374` uses this detached path for no-input menu commands, and `:4815-4890` uses it for bare typed no-input commands such as `/export` and `/compact`.
- The shared/platform-neutral UI command surface already implements the correct mapping at `rust/crates/client/ui-commands/src/units/u144b/surface.rs:402-424`: host `undefined`/`None` becomes `unknown or malformed command: {line}`. That correct implementation is not used by the detached GPUI path. Input-claiming commands do map missing values correctly at `main.rs:12209-12212`, so this is specifically the detached path.
- Oracle `packages/client/ui-commands/src/client/service.ts:425-428` turns host `undefined` into `unknown or malformed command: <line>`, and `:468-476` surfaces the notice when detached admission fails.
- Reproduction: race or alter command composition so a visible no-input catalog row is no longer admitted by the Host, then choose it or type its bare form. Expected: visible `unknown or malformed command: /name`. Candidate: no local notice at all; the invocation disappears unless a transport/structured error occurs.

### CEF-04 — successful `/export` does not trigger the oracle download/modal flow (major; fleet40 D2 residual)

- Candidate command result copy is correct: `rust/apps/web/src/command_handlers.rs:602-612` returns exact `Export requested. Preparing session export...` for bare `/export` and exact `The /export command does not accept arguments.` for arguments, matching oracle `packages/session-query/session-log-export/src/index.ts:70-88`.
- However the oracle also registers a local `command/executed` listener (`packages/session-query/session-log-export/src/client/index.ts:82-84`) that observes successful `/export` execution and invokes the download controller. The controller performs a HEAD against the export route with `includeDescendants=true`, then opens the browser download/modal (`packages/session-query/session-log-export/src/client/controller.ts:113-126`; host response contract `src/index.ts:173-233`).
- GPUI has no equivalent post-success download action. `main.rs:12259-12280` discards even successful no-input executions; `main.rs:12122-12256` handles only claiming-input commands and does not emit or consume a `command/executed` export hook. The native `zip_route_response`/`markdown_route_response` functions are not wired into the Rust Host composition (`git grep` finds them only inside the inactive migration crate), though the legacy TypeScript web-app bundle may still provide a compatibility route.
- Reproduction: execute `/export` in GPUI. Expected oracle: after command success, the client checks and initiates the ZIP download/save flow for the session and descendants. Candidate: at most the textual command result appears; no native download/modal action follows.

### CEF-05 — the GPUI session-menu “Download session log” action writes the wrong artifact to the wrong place (major; new/changed export-download surface defect)

- `rust/apps/dsh-gpui/src/main.rs:20157-20183` implements header-menu “Download session log” by writing a pretty-printed JSON session snapshot directly to `$HOME/Downloads/dsh-session-log.json`.
- Oracle menu/browser download uses the session-log export controller and the Host ZIP route: document-relative route resolution, HEAD for availability/content length, browser/modal save behavior, descendant inclusion, and ZIP content (`packages/session-query/session-log-export/src/client/index.ts:40-103`, `controller.ts:56-132`, `index.ts:89-115,173-233`).
- Consequences: the user receives a fixed-name JSON snapshot rather than a ZIP archive; descendant sessions/attachments are not represented in the oracle ZIP structure; overwrite/save-location behavior is not oracle modal behavior; route availability and errors are not oracle behavior.
- Reproduction: open a session in GPUI, use the session header/menu download action. Expected oracle: ZIP export flow. Candidate: writes/overwrites `$HOME/Downloads/dsh-session-log.json` as JSON.

### CEF-06 — Rust-native session export archive remains inactive and materially non-equivalent to the oracle ZIP contract (major; fleet40 D3 residual/changed)

- The migration crate has moved since fleet40 but is still not wired into production route composition. The only production-visible occurrence is inside `rust/crates/session-query/session-log-export/src/units/u030b/`; no Rust app/backend composition calls `zip_route_response` or `markdown_route_response`.
- `rust/crates/session-query/session-log-export/src/units/u030b/archive.rs:5-8` still hard-codes `session.v2.jsonl`/v2 naming rather than deriving the current session generation/filename like oracle `packages/session-query/session-log-export/src/archive.ts:100-102`.
- `archive.rs:246-305` builds an uncompressed in-memory ZIP writer. Oracle `archive.ts:1-20` explicitly requires streaming ZIP output, and `:496+` implements bounded streaming/backpressure.
- `archive.rs:308-324` still emits only root plus descendant JSONL entries. Oracle `archive.ts:347-425` includes descendants **and attachments** with deterministic ordering plus missing-entry/error report behavior. The candidate now contains helper constants/collection code for attachments, but the production entry assembly still does not use it.
- Reproduction/inspection: compare `session_log_zip_entries` output for a session with descendants/attachments against oracle archive output. Candidate omits attachment entries and missing report, uses the wrong session filename generation, and buffers/uncompressed rather than streaming. Because the Rust implementation is not wired, this is a migration completeness/parity defect rather than proven end-user archive corruption in the legacy compatibility route.

## Pass/fail matrix summary

| surface | fleet40 status | fleet44 exact-commit status |
|---|---|---|
| desktop dynamic endpoint composition / `commands/list` route | fail D0 | **PASS/FIXED** statically |
| `/compact` pure unit | partial/inactive | pure unit still present but production execution **FAIL CEF-01** |
| `/feedback` argument/ack copy | partial | pure unit pass-shaped; durable production contract **FAIL CEF-02** |
| `recordInput:false` feedback command-run privacy | unknown/not wired | **PASS** statically |
| command parse/unknown admission in Host runtime | partial | **PASS** Host returns no execution; GPUI detached surfacing **FAIL CEF-03** |
| `/export` exact command success/error copy | partial | **PASS** statically |
| `/export` post-success download flow | fail D2 | **FAIL/residual CEF-04** |
| session menu download artifact | not previously isolated | **FAIL/new-or-changed CEF-05** |
| Rust-native archive route/entries/streaming | fail D3 | **FAIL/residual CEF-06** |

## Exact-command provenance

See `commands.log` for the extraction/hash/lock commands. Numbered source/oracle excerpts are in `excerpts/`; these are small text excerpts only. No binaries, node_modules, payload caches, extraction trees, target dirs, or runtime state were copied into the artifact directory. No product source file was edited; no commit/push/PR/worktree/cargo build/test/install was performed.
