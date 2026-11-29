# fleet45 lane commands-compact-export-feedback-residual — evidence

Exact candidate: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation` / central028 integration).  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Prior baseline revalidated: fleet44 `commands-compact-export-feedback-residual` at `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`.

All Rust product citations below are immutable exact-candidate blobs (`git show 94dca89161d346718661593dcac0d0b06be36273:path`), not the mutable parent checkout. Numbered source excerpts are under `excerpts/`; mechanical facts are in `static-analysis.json`, `fleet44-relevant-blob-comparison.json`, and `fleet44-overlap-classification.json`.

## Runtime freshness and serialization

- Manifest `/Users/devin/dsh-fleet45-runtime/build-manifest.json` is present and names `candidate_commit`/`validation_head` exactly `94dca89161d346718661593dcac0d0b06be36273`; `built_at=2026-11-29T06:01:22.763363+00:00` (`logs/build-manifest.json`).
- Verified before launch consideration (`binary-sha256.txt`, `binary-stat.txt`): `dsh` sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, size 59,586,688; `dsh-gpui` sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, size 58,362,464. Both match the manifest.
- Runtime lock owner/pid is never stolen. The lane uses `run_when_lock_free.sh`, which atomically `mkdir`s `/tmp/dsh45-runtime-lock`, writes `lane/pid/acquired_at`, holds the lock only for the measurement, kills/cleans the child tree in `validate_runtime.py`, and removes the lock afterward. Lock observations are in `lock.log` and `lock-initial-minute-poll.log`.
- Runtime executed successfully under the lock. Lock acquired `2026-11-29T06:20:03Z`, `dsh desktop-host` launched `2026-11-29T06:20:03.800188Z`, ready `2026-11-29T06:20:07.360531Z`, measurements completed and shutdown exit 0 at `2026-11-29T06:20:07.479206Z`, lock released `2026-11-29T06:20:07Z`. This is an HTTP/Remote transport lane, so no GUI screenshot was applicable; `screenshots/` is intentionally empty. Exact launch/control evidence is `runtime-evidence.jsonl`; process cleanup/temp cleanup verified. `validate_runtime.py` intentionally reports lane failure with process exit 2 after measurements, so `lock.log` recording `validate_exit=2` is the defect-oriented harness verdict, not a transport crash.
- Runtime source/install anchor note: `/Users/devin/dsh41-integrated-build` is mutable fleet infrastructure and advanced to `0cc9f4f7df2020204560d964a3a18df37cb2fbbf` during validation, but `logs/runtime-anchor-relevance.txt` records that every legacy TypeScript payload path relevant to this lane (`packages/compaction/command-compact`, `packages/feedback/command-feedback`, `packages/session-query/session-log-export`, `packages/interaction/commands`) is unchanged from the exact candidate. The actual binary under test is the hash-verified fleet45 binary, not a rebuild from that mutable anchor.

## fleet44 delta / staleness control

This lane did not copy fleet44 conclusions blindly. `fleet44-relevant-blob-comparison.json` compares exact Git blob ids:

- Byte-identical from fleet44 to fleet45: `rust/apps/web/src/command_handlers.rs`, compact command unit, feedback command unit, session-log export archive unit, client command surface, and session controller.
- `rust/apps/dsh-gpui/src/main.rs` changed, but the complete diff (`excerpts/fleet44-to-candidate-gpui-main.diff`) is a 166-line unrelated model-picker composition insertion. No command admission, export, download, feedback, or session-menu logic changed.
- Therefore fleet44 CEF-01..CEF-06 remain applicable unless independently contradicted below; none is stale. No new lane-scope defect was introduced by the central028 diff.

## Mechanical oracle comparison

### Command lifecycle and admission core

The Host command runtime is pass-shaped: `rust/crates/interaction/commands/src/units/u007c/runtime.rs:757-770` returns `Ok(None)` for parse/name admission misses, while `:774-808` appends `command/run` before handler invocation and `command/done` after settlement. This matches oracle `packages/interaction/commands/src/index.ts` behavior. Feedback is registered with `record_input: Some(false)` at `rust/apps/web/src/command_handlers.rs:784-790`, matching the oracle privacy contract.

### `/export` command copy

`rust/apps/web/src/command_handlers.rs:40-41,602-612` exactly matches oracle copy:

- bare success: `Session log download requested.`
- argument error: `The Web /export command does not accept a path.`

Oracle authority: `packages/session-query/session-log-export/src/index.ts:70-88`. This narrow copy surface passes statically.

## Defects

### CEF-01 — `/compact` is advertised but production execution falls through to unsupported (major; fleet44 residual)

Evidence:

- The catalog registers compact at `rust/apps/web/src/command_handlers.rs:768-775`.
- `CatalogCommandHandler::invoke` (`:596-740`) has arms for export, permission, plan, goal, and feedback, but no compact arm. The fallback at `:739` invokes `unsupported`; `:53-60` constructs `command execution for "/compact" is not composed in the Rust host`.
- The compact port exists and is much more complete than in fleet40 (`rust/crates/compaction/command-compact/src/units/u037a/mod.rs:297-338,426-476`), but grep evidence (`excerpts/candidate-grep.txt`) shows no production use outside that crate/tests.
- Oracle `packages/compaction/command-compact/src/index.ts:60-80` returns `No compactable history yet.` for a fresh session or exact compaction output; `:86-108` registers the real handler.

Reproduction: create/open a GPUI session and submit `/compact`. Expected oracle result for a fresh session is `No compactable history yet.` Candidate instead throws the unsupported handler error; `runtime.rs:892-895` turns that into a command execution failure after settling an error `command/done` rather than returning the oracle `CommandResult`.

### CEF-02 — `/feedback` durable production contract mismatches the oracle (major; fleet44 residual)

Evidence:

- The pure Rust unit is close (`rust/crates/feedback/command-feedback/src/units/u004c/mod.rs:88-108`): it validates blank input, formats the acknowledgement, and returns a normalized event payload for the session owner.
- Production composition breaks the contract at `rust/apps/web/src/command_handlers.rs:714-735`: it passes literal `"anonymous"` (`:722`), appends kind `"feedback"` (`:730`), and returns `source_event_seq: Some(seq)` (`:734`). `backend.rs:2624-2630` appends exactly the supplied kind; there is no translation to `feedback/record`.
- Oracle `packages/feedback/command-feedback/src/index.ts:59-64` appends **`feedback/record`**; `:74-82` uses `getOrCreateAnonymousUserId()` and returns only kind/text. Registration with `recordInput:false` is `:118-127`. The stable-id oracle implementation is `packages/identity/anonymous-user-id/src/index.ts:68-99`.

Reproduction: execute `/feedback hello` and inspect durable events. Expected kind `feedback/record` with a stable per-home anonymous user id in the acknowledgement and no feedback-append `sourceEventSeq` metadata in the command result. Candidate emits kind `feedback`, says `Anonymous user: anonymous.`, and returns the extra source sequence.

### CEF-03 — detached/no-input unmatched admission remains silent (major; fleet44 residual)

Evidence:

- `rust/crates/api/session-controller/src/units/u003/session.rs:650-657` correctly exposes admission as `RemoteResult<bool>` (`value.is_some()`).
- `rust/apps/dsh-gpui/src/main.rs:12420-12440` implements detached `execute_command_line` as `if let Err(error) = session.command(line).await`; successful `Ok(false)` is discarded.
- The detached path is used for typed bare no-input commands at `main.rs:4884-4899` and menu-picked no-input commands at `main.rs:12531-12535`.
- The correct shared mapper already exists at `rust/crates/client/ui-commands/src/units/u144b/surface.rs:402-424` (`None` -> `unknown or malformed command: {line}`), but exact grep shows it only in that unit/tests, not in GPUI production.
- Oracle `packages/client/ui-commands/src/client/service.ts:425-428` maps an undefined host result to the error outcome, and `:468-476` surfaces detached admission failures because no durable lifecycle exists.

Reproduction: race or alter composition so a visible no-input catalog row is not admitted by the Host, then choose it or type its bare form. Oracle shows `unknown or malformed command: /name`; candidate emits no local notice. The input-claiming path is not the defect: `main.rs:12358-12417` correctly maps `None` to an error.

### CEF-04 — successful `/export` does not trigger the oracle ZIP download/modal flow (major; fleet44 residual)

Evidence:

- Candidate command copy is correct (`command_handlers.rs:602-612`), but the oracle behavior is more than copy.
- Oracle client `packages/session-query/session-log-export/src/client/index.ts:82-84` listens for successful local `command/executed` acknowledgements for `export` and invokes the download controller. `controller.ts:113-126` HEADs the export route with `includeDescendants=true` and then invokes browser save/modal behavior.
- Exact grep (`excerpts/candidate-grep.txt`) finds no production Rust/GPUI `command/executed` implementation or listener. The Rust client port `rust/crates/session-query/session-log-export/src/units/u030b/client.rs:73-122` is only a Markdown-copy controller and is not used by GPUI.
- GPUI's no-input detached execution (`main.rs:12420-12440`) discards even the admission boolean and performs no post-success action.

Reproduction: submit bare `/export` in GPUI. Oracle starts the ZIP download/save modal flow after command success. Candidate at most renders/logs the textual command result; no native download/modal action follows.

### CEF-05 — session-menu download writes fixed JSON instead of oracle ZIP flow (major; fleet44 residual)

Evidence: `rust/apps/dsh-gpui/src/main.rs:20335-20349` implements `Download session log` by serializing the in-memory snapshot with `serde_json::to_string_pretty` and writing it to `$HOME/Downloads/dsh-session-log.json` (or a relative fallback), silently ignoring write failure. Oracle menu registration (`packages/session-query/session-log-export/src/client/index.ts:62-71`) invokes the same download controller as `/export`; controller/host route behavior is the ZIP flow above.

Reproduction: open a session in GPUI and use the session header/menu `Download session log`. Expected oracle: ZIP download/save flow including descendants/attachments. Candidate: overwrites a fixed JSON file in Downloads.

### CEF-06 — Rust-native archive implementation remains inactive and non-oracle-equivalent (major; fleet44 residual)

Evidence:

- `rust/crates/session-query/session-log-export/src/units/u030b/routes.rs:26-55` and `archive.rs:309-324` are not called by production Rust route composition; exact grep finds them only inside the migration crate.
- `archive.rs:5-8` hard-codes `SESSION_FORMAT_VERSION=2` and `session.v2.jsonl`. Candidate core (`rust/crates/core/src/events.rs:12`) and oracle (`packages/core/session/src/types.ts:90`) are both session format v4; oracle archive filename is generated at `packages/session-query/session-log-export/src/archive.ts:100-102`.
- `archive.rs:246-305` buffers an entire uncompressed ZIP in memory (ZIP method field 0). Oracle `archive.ts:496-620` streams bounded chunks with backpressure and configurable compression.
- `archive.rs:308-324` emits only root plus already-read descendant logs. Oracle `archive.ts:347-425` also collects attachment references, streams file/image entries, and emits `attachments-missing.txt` for unreadable references. Candidate helper code for attachment references exists at `archive.rs:116-217` but is unused.
- Fresh runtime adds a separate route-access failure (CEF-07): the legacy export route is registered enough to reach webserver authentication, but both HEAD and GET reject the valid desktop owner cookie with HTTP 401, so no runtime ZIP entries could be produced through the production owner path.

Reproduction/inspection: compare generated entries for a session with descendants/attachments. Oracle ZIP includes the current-generation logs, descendants, attachments, and missing report in streaming compressed form. Candidate Rust implementation cannot produce that contract and is inactive anyway.

### CEF-07 — export ZIP route rejects the desktop owner credential with 401 (major; new runtime-proven defect)

Evidence:

- Runtime `export-route-observation.json`: HEAD `/api/session.export?sessionId=<real-session>&includeDescendants=true` at `2026-11-29T06:20:07.373088Z` returned HTTP 401; the same GET at `:07.373387Z` returned HTTP 401 body `unauthorized`. The cookie was the same canonical desktop owner cookie that successfully authorized `session/create` and every unary `commands/execute` request in the same process.
- The 401 has `cache-control: no-store`, matching the webserver admission rejection at `rust/apps/web/src/webhost/admission.rs:277-284`, not the RPC router's simpler unauthorized response. `rust/crates/host/src/rpc.rs:181-192` delegates named plugin `/api` routes to that webserver layer, so the export route is present enough to reach authentication.
- Oracle desktop-host explicitly activates the DesktopAuthentication plugin and authenticates the private desktop cookie as the owner peer (`apps/desktop-host/src/index.ts:159-164`; provider `packages/host/authentication-desktop/src/index.ts:23-41`).
- Candidate `rust/apps/dsh/src/desktop.rs:168` uses the secret only to construct the RPC `DesktopAdmission`; `:241-249` attaches the composition webserver, but no application composition invokes the existing `dsh-host-authentication-desktop` provider (`excerpts/candidate-export-auth.txt`).

Reproduction: launch the exact desktop-host, create a session, then HEAD or GET the oracle export route with the valid `dsh-desktop-session` cookie. Expected oracle: owner-admitted ZIP route response (or a route-level export result, never authentication failure). Candidate: HTTP 401 before export generation. Thus even if CEF-04's missing client hook were repaired, the owner-credential ZIP download would still fail.

## Runtime command-execution observations

Fresh production-mode runtime evidence is in `runtime-summary.json`, `runtime-command-analysis.json`, per-request `cef45-*-response.json`, `export-route-observation.json`, and `runtime-evidence.jsonl`.

Observed at `2026-11-29T06:20:07Z` against a real newly created session:

| measurement | observed result | oracle interpretation |
|---|---|---|
| `/compact` | HTTP 200 envelope with `result.ok=false`, code `commands/execute-failed`, message `command execution for "/compact" is not composed in the Rust host`; durable `command/done` error carries the same text | **fails CEF-01**; oracle fresh session returns success `No compactable history yet.` |
| bare `/export` | success text `Session log download requested.` | exact copy pass; does not disprove missing client download hook CEF-04 |
| `/export anywhere` | error text `The Web /export command does not accept a path.` | exact copy pass |
| blank `/feedback` | error text `Feedback text is required. Usage: /feedback <text>` | exact copy pass |
| `/feedback fleet45 validation feedback` | success text ends `Anonymous user: anonymous.` and result contains `sourceEventSeq: 9`; durable event is type `feedback` at seq 9 | **fails CEF-02**; oracle durable type is `feedback/record`, anonymous id is stable/generated, and no such sourceEventSeq belongs on feedback success |
| unmatched `/cef45-unmatched-command` | HTTP 200 `result.ok=true`, `value=null`; no command/run or command/done for it | Host admission core pass; GPUI detached surfacing remains static fail CEF-03 |
| feedback privacy | both feedback `command/run` payloads omit `args` | pass; `recordInput:false` works |
| export route HEAD | HTTP 401 `unauthorized`, `cache-control: no-store` | **fails CEF-07** |
| export route GET | HTTP 401 `unauthorized`, body bytes `unauthorized` | **fails CEF-07**; no ZIP magic or entries |

The compact/feedback runtime results are not merely static inference: they exactly reproduce the two production contract failures in a fresh hash-verified candidate binary. The unmatched result confirms the Host half of admission while narrowing CEF-03 to the GPUI detached false-boolean drop, exactly as static control flow predicts.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| surface | verdict |
|---|---|
| binary freshness/hash | pass |
| exact-candidate static source discipline | pass |
| compact/export/feedback catalog metadata | pass |
| `/compact` production execution | **fail CEF-01** |
| `/feedback` blank-input copy | pass-shaped |
| `/feedback` durable event/identity/result contract | **fail CEF-02** |
| feedback `recordInput:false` privacy | pass-shaped |
| Host unmatched admission core | pass-shaped |
| GPUI detached unmatched admission surfacing | **fail CEF-03** |
| `/export` command result copy | pass |
| `/export` post-success download/modal flow | **fail CEF-04** |
| export ZIP route owner-credential availability | **fail CEF-07** |
| session-menu download artifact | **fail CEF-05** |
| Rust-native archive equivalence/composition | **fail CEF-06** |
| new central028 lane-scope defects | none identified |

## Artifact discipline and cleanup

Only small text/JSON excerpts, logs, scripts, hashes, and analysis files are present. No binaries, `node_modules`, payload caches, `.tmp` extraction trees, target directories, or large runtime state were copied. The runtime harness writes isolated state under `/tmp/dsh45-commands-catalog-*` and deletes it in `finally`. No product source file was edited; no commit, push, PR, branch switch, worktree, cargo build, dependency install, or broad test suite was performed.
