# commands-compact-export-feedback validation evidence

Lane: `commands-compact-export-feedback`  
Central commit: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`)  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Static analysis timestamp: `static-analysis-timestamp.txt`  
Runtime status: manifest absent when static analysis began; polling is in `manifest-poll.log`.

## Exact command classes used

- `git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:<path>` to extract exact central-commit Rust sources into this artifact directory.
- `git -C /Users/devin/repos/deepseek-harness-gpui grep ... b94d86436aaa20a324f00ddacd43788c1bc2ffb0 -- rust/apps rust/crates` to verify integration/absence mechanically.
- `rg`/`nl` over the TypeScript oracle files copied here (`oracle-*.ts`).
- No product source edits, commits, pushes, PRs, branch switches, cargo builds, broad tests, or dependency installs.

## Oracle behavior mechanically established

1. Host command admission (`oracle-commands-index.ts`): lowercase slash syntax is parsed at lines 125-132; resolved commands append `command/run` before invocation and `command/done` after settlement; syntax/unknown misses return `undefined` and log nothing (lines 333-343, 360-430).
2. Browser command client (`oracle-ui-commands-service.ts`): host `undefined` becomes visible error `unknown or malformed command: <line>` (lines 425-428); detached execution surfaces admission failure as an error notice (lines 468-476); successful execution publishes local `command/executed` with the full result (lines 425-451).
3. `/compact` (`oracle-command-compact-index.ts`): arguments are `Usage: /compact (no arguments)`; no history is `No compactable history yet.`; success is `Compacted N history items (~T tokens).` with `sourceEventSeq`; busy/cancelled/changed/summary/commit/persistence map to exact human text (lines 25-80).
4. `/feedback` (`oracle-command-feedback-index.ts`): blank input is `Feedback text is required. Usage: /feedback <text>`; nonblank input appends log-only `feedback/record` and acknowledges session + anonymous user (lines 53-83). Registration uses `recordInput: false`, so `command/run` must not duplicate feedback text in `args` (lines 118-127).
5. `/export` (`oracle-session-log-export-index.ts`, client files): host success says `Session log download requested.`; arguments are an error (lines 70-88). Browser local `command/executed` for successful `export` starts the download controller (`oracle-session-log-export-client-index.ts:82-84`). The controller HEADs the export route with `includeDescendants=true`, shows HTTP failures, then hands the route to browser download (`oracle-session-log-export-controller.ts:113-126`).

## Rust/GPUI static findings at b94d86436aaa20a324f00ddacd43788c1bc2ffb0

### Pure command ports

- `rust-command-compact-u037a.rs` is a close mechanical port of the oracle command: exact usage/no-history/success/failure strings and `source_event_seq` behavior at lines 259-337; registration metadata at lines 426-476.
- `rust-command-feedback-u004c.rs` implements trim/payload and acknowledgement semantics at lines 43-108, but only as a pure function; it has no integrated `SessionFeedbackService` or command registration factory.
- Central boot inventory explicitly classifies all three product packages as legacy compatibility admissions pending native factories: `rust-app-boot-inventory-b94.rs:343-349` (`command-compact`, `command-feedback`) and `:519-520` (`session-log-export`). Thus these Rust units are not the active product implementation in the central runtime composition.

### Defect D0 — desktop Host has no `commands/execute` endpoint, so none of the three commands can execute

`rust-desktop-remote-b94.rs:707-749` is the complete central desktop unary endpoint allowlist. It contains no `commands/list` and no `commands/execute` row. `rust-remote-b94.rs` nevertheless posts `/api/commands/execute` for command execution; the Host RPC router returns HTTP 404 for unregistered endpoints (adjacent lane evidence: `rust/crates/host/src/rpc.rs:214-221`). Therefore `/compact`, `/feedback`, and `/export` cannot reach the legacy TypeScript command implementations at all through the central Rust desktop host. This is a blocking execution defect independent of the composer/UI issues below.

### Defect D1 — unsupported/missing commands are silent in GPUI

`rust-main-b94.rs:10150-10170` calls `session.command(line).await` and handles only `Err`. The API wrapper (`rust/crates/api/session-controller/src/units/u003/session.rs:651-656`, excerpted in `critical-line-excerpts.txt`) maps the host's optional execution value to a bare boolean and discards the full result. `Ok(false)` — unknown/malformed command — is ignored: no runtime error, notice, composer restoration, or transcript row. This mechanically diverges from oracle `service.ts:425-428` and `:468-476`. If `compact`, `feedback`, or `export` is absent/unsupported in a composition, the native UI gives no loud residual.

### Defect D2 — `/export` success has no native download action

The central GPUI shell has no `command/executed` listener, no `SessionLogExportController` usage, no export-route HEAD/download flow, and no export modal. A mechanical `git grep` over `rust/apps`, `rust/crates/client`, and `rust/crates/session-query` found the shell's only `export` hit as the command-menu icon (`rust-main-b94.rs:10899`); the only controller hits are inside the inactive migration crate. Even if the legacy host plugin executes `/export` and appends successful `command/done`, the native client never performs the oracle-required ZIP download.

### Defect D3 — Rust-native export implementation is not oracle-equivalent

`rust-session-log-export-archive.rs` is inactive today but cannot be wired as-is:

- hard-codes `SESSION_FORMAT_VERSION = 2` / `session.v2.jsonl` (lines 5-8), while oracle `packages/core/session/src/types.ts:90` and central Rust `rust/crates/core/src/events.rs:12` are v4;
- buffers every entry as `Vec<u8>` (lines 10-15) rather than streaming text/data/file chunks with oracle backpressure;
- writes uncompressed ZIP entries despite the compression-level constant (writer implementation lines 246-305; exact excerpt in `critical-line-excerpts.txt`);
- `session_log_zip_entries` emits only root and already-read descendant logs (lines 308-324), omitting referenced media/file objects and `attachments-missing.txt` required by oracle archive behavior.

### Residual R1 — legacy compatibility is explicit/loud in host diagnostics

`rust-runtime-boot-b94.rs:129-140` formats `dsh: plugin <id> (<name>) has no native implementation; running legacy module <specifier>`; lines 1178-1180 print those reports to stderr; line 313 rejects first-party plugins with neither native factory nor explicit admission; lines 1181-1195 fail boot if unadmitted first-party rows resolve through Node. Host-side legacy fallback is therefore loud in process diagnostics. The remaining loudness failure is user-visible command admission (D1).

## Static pass/fail matrix

| Surface | Oracle expectation | Central Rust/GPUI evidence | Result |
|---|---|---|---|
| `/compact` pure command result text/correlation | exact strings + `sourceEventSeq` | close port in `u037a` | PASS, but inactive native residual |
| `/feedback` pure result/payload semantics | trim, append `feedback/record`, exact acknowledgement | close pure port in `u004c` | PASS, but inactive native residual |
| Native factory integration | native implementation or explicit loud fallback | all three are admitted legacy rows; stderr warning exists | RESIDUAL, loud in host diagnostics |
| Desktop Host command execution endpoint | host routes `commands/execute` to registered command service | endpoint absent from complete `ENDPOINTS` allowlist; request would 404 before any command plugin | FAIL (D0, blocking) |
| Unknown/unsupported command admission | visible error/notice | `Ok(false)` discarded in GPUI | FAIL (D1) |
| `/export` post-success behavior | `command/executed` starts ZIP download/modal | no listener/controller/download path in GPUI | FAIL (D2) |
| Rust-native export archive | v4 canonical logs + descendants + attachments + streaming compression | v2 hard-coded, no attachments, buffered uncompressed ZIP | FAIL (D3) |

## Runtime validation

No fresh runtime evidence was used. `/Users/devin/dsh-fleet40-runtime/build-manifest.json` was absent in polls from 2026-11-29T03:43:40Z through 2026-11-29T03:46:41Z. Polling was stopped early because static control-flow evidence is decisive: the complete desktop Host endpoint allowlist omits `commands/execute`, so execution of all three commands is impossible in the central binary even once built. No GUI lock was acquired, no process was launched, no screenshot was captured, and `binary_built_at` is empty. Runtime validation remains necessary only to measure additional symptoms after endpoint registration is fixed.
