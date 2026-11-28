# Remote reconnect/resume contract extraction

Lane: `remote-reconnect-resume-contract`  
Oracle checkout inspected read-only: `/Users/devin/repos/deepseek-harness`  
Target checkout was not edited. No production implementation directory, manifest, test, migration ownership file, or TypeScript file was modified.

## Artifact set

- `contract.json` — machine-readable normative facts, exact evidence citations, and explicitly labelled porting inferences.
- `fixtures.json` — standalone journal/snapshot/assistant/forwarded-event/backoff scenarios with complete inputs and expected publications.
- `validate_fixtures.py` — stdlib-only structural validator for the two JSON artifacts. It validates fixture internal consistency and evidence shape; it does not compile or execute TypeScript/Rust.
- `evidence-map.csv` — compact citation index.

## Verification boundary

Facts below are **verified by direct source/test inspection** at the cited lines. I did not run a broad build, `cargo check`, or the TypeScript suite on this contended VM. `validate_fixtures.py` was syntax-checked with `python3 -m py_compile` only. Statements in the final section are labelled inference/porting guidance, not oracle facts.

## 1. Layering model (verified)

The reconnect contract is split across four layers:

1. **Connection generation supervisor** — owns network availability, readiness handshake, exponential backoff, and Host-generation replacement (`packages/client/connection/src/client/connection.ts:72-76`, `164-267`).
2. **Multiplexed physical carrier** — one `/api/remote.mux` WebSocket carries independently cancellable logical streams (`packages/api/gateway/src/stream-protocol.ts:6-8`, `234-257`; `packages/api/gateway/src/client/stream-client.ts:73-98`).
3. **Logical stream supervisors** — `RemoteStream`, `RemoteSnapshotStream`, and `RemoteJournalStream` reconnect physical generations and enforce snapshot/journal ordering (`packages/api/gateway/src/client/remote-stream.ts:34-42`; `snapshot-stream.ts:25-31`; `journal-stream.ts:83-90`).
4. **Session domain adapters** — `SessionEventStream` binds the generic journal contract to Session seqs and process-local assistant revisions (`packages/api/session-controller/src/client/transport.ts:147-188`, `205-255`).

A generation source must attach incremental listeners before reporting `ready`, remain pending until loss/abort, and clean up before replacement (`packages/client/connection/src/client/connection.ts:58-70`). The Session client explicitly restarts its control snapshot stream when a new connection generation appears (`packages/api/session-controller/src/client/index.ts:137-149`), while already-open Session follow journals resume independently through API Gateway (`packages/api/session-controller/src/client/sessions/manager.ts:731-751`).

## 2. Network failure and backoff contract (verified)

### Backoff

`ConnectionController` computes the attempt cap as:

```text
min(backoffMaxMs, backoffBaseMs * backoffFactor ** max(0, attempt - 1))
```

and chooses the actual delay uniformly in `[cap / 2, cap)` (`packages/client/connection/src/client/connection.ts:139-147`). Defaults are:

- `backoffBaseMs = 500`
- `backoffFactor = 2`
- `backoffMaxMs = 10000`
- `generationReadyWarnMs = 3000`
- `generationReadyTimeoutMs = 15000`

(`packages/client/connection/src/recovery-config.ts:4-31`). Thus default caps begin `500, 1000, 2000, 4000, 8000, 10000` ms. Readiness success resets `attempt` to zero (`connection.ts:247-267`). Manual reconnect resets retry progression and requests immediate replacement (`connection.ts:112-121`). Browser offline state suspends automatic retries and resets progression; returning online restarts connection work (`connection.ts:123-137`, `164-199`).

### Carrier retry, not domain backoff

`RemoteStream` does not implement exponential backoff. When a retryable carrier failure occurs:

- if a Host generation is currently available, one immediate isolated reopen is allowed; a repeated carrier failure becomes terminal rather than tight-looping;
- if no Host generation exists, the stream waits for `connection.generation` to become defined.

This is implemented in `waitForRemoteStreamRetry` (`packages/api/gateway/src/client/remote-stream.ts:163-200`) and covered by `packages/api/gateway/tests/control-retry.client.spec.ts:101-120`, `189-243`.

### Carrier-loss classification

A retryable carrier failure is a **locally produced** non-`RemoteError` `Error` with `code === 'gateway/carrier-lost'`. A Host `RemoteError` never qualifies even if it uses that code (`packages/api/gateway/src/client/stream-client.ts:14-50`). Tests pin both directions at `packages/api/gateway/tests/control-retry.client.spec.ts:122-162`.

Terminal non-Remote failures are marked as `gateway/internal`; existing `RemoteError`s pass through unchanged (`packages/api/gateway/src/client/remote-stream.ts:202-216`).

## 3. WebSocket mux wire contract (verified)

Route: exactly `/api/remote.mux` (`packages/api/gateway/src/stream-protocol.ts:6-8`).

Client-to-Host logical-stream frames (`stream-protocol.ts:234-245`):

- `open {type,streamId,endpoint,payload}`
- `item {type,streamId,value?}`
- `end {type,streamId}`
- `cancel {type,streamId}`

Host-to-client frames (`stream-protocol.ts:253-257`):

- `item {type,streamId,value?}`
- `error {type,streamId,error:{code,message,details}}`
- `end {type,streamId}`

Both parsers require exact object keys and JSON-safe values (`stream-protocol.ts:259-315`). A duplicate `open` stream id is a protocol violation that closes the socket; `item`, `end`, and `cancel` for unknown/finished ids are dropped because terminal frames can cross in-flight client frames (`packages/api/gateway/src/stream-server.ts:222-258`).

Heartbeat: the Host pings at the configured interval (default 2000 ms) and terminates after two missed heartbeat opportunities. Pongs, incoming frames, and completion of writes that were actually buffered count as peer activity (`stream-server.ts:42-54`, `134-154`, `187-199`; defaults in `packages/api/gateway/src/index.ts:148-170`, schema at `222-228`).

Backpressure:

- Downlink frames enter one connection-wide write queue in production order. If queued unwritten bytes exceed `streamOutboxBytes` (default 1,048,576), all logical streams pause reading their sources until drain, close, or cancellation (`stream-server.ts:165-169`, `291-300`, `339-399`).
- Uplink inbox bytes are bounded per logical stream by `streamInboxBytes` (default 262,144). Overflow fails the stream with `gateway/uplink-overflow`; item-after-end fails with `gateway/protocol` (`stream-server.ts:409-452`).

## 4. Cancellation contract (verified)

Client logical-stream cancellation (`packages/api/gateway/src/client/stream-client.ts:139-185`):

- aborting the caller signal fails the local inbox;
- if the stream had opened, had not already received a terminal frame, and the carrier is open, the client sends `cancel`;
- the uplink pump is stopped and awaited before the open call unwinds, so an old generation cannot overlap its replacement's uplink pump.

Host cancellation (`packages/api/gateway/src/index.ts:1262-1345`):

- stream method signals join carrier cancellation, logical control, and Peer lifetime;
- ordinary aborts surface as `gateway/cancelled`;
- a `RemoteError` abort reason preserves that failure identity;
- cleanup closes uplink first and then returns the downlink iterator (`index.ts:1323-1330`, uplink decoder details `1347-1428`).

Scoped forwarded-event cancellation is separate: Host sends `cancel {eventId}`, Client aborts listener work, and late results are suppressed (`packages/api/gateway/src/client/remote-events.ts:139-184`).

## 5. Snapshot-stream contract (verified)

`RemoteSnapshotStream` generations have exactly one opening snapshot followed by deltas (`packages/api/gateway/src/client/snapshot-stream.ts:25-31`). The previous domain snapshot remains published while the physical stream retries. A replacement is accepted only after the domain `replace` callback succeeds and `item.accept()` runs (`snapshot-stream.ts:67-88`).

Terminal protocol violations:

- delta/update before opening snapshot;
- a second snapshot in the same physical generation.

Session control uses this contract with `type === 'baseline'` as the snapshot discriminator (`packages/api/session-controller/src/client/transport.ts:118-137`).

## 6. Durable journal reconnect/resume contract (verified)

### No incremental session-follow resume token

`SessionFollowRequest` contains `address`, optional `activate`, optional `assistantStream`, and page window fields only (`packages/api/session-controller/src/types.ts:483-490`). There is no `afterSeq`, `since`, offset, or resume token. Every physical generation starts with a full opening snapshot frame containing `header`, `cursor`, `records`, `hasMore`, `projections`, and optional assistant baseline (`types.ts:550-562`).

Therefore durable resume means **snapshot replacement plus cursor reconciliation**, not incremental catch-up from a client-supplied cursor.

### Opening validation

`RemoteJournalStream` requires the first item of a generation to be `opened {cursor,page}`. On resume, the opening cursor must not be behind the last applied durable entry. Only after these checks does it call `item.accept()` and publish a `replace` (`packages/api/gateway/src/client/journal-stream.ts:269-311`).

Pages must:

- contain contiguous ordered cursor ranges;
- have no inverted entry range;
- end exactly at the requested/opening cursor.

Validation lives at `journal-stream.ts:559-587`; malformed cases are pinned in `packages/api/gateway/tests/journal-stream.client.spec.ts:1030-1054`.

### Duplicates, partial overlap, missed events

For each live entry (`journal-stream.ts:313-344`):

1. If its final cursor is less than or equal to the last applied cursor, it is a complete duplicate/replay and is ignored.
2. If it starts at or before the last applied cursor but ends after it, it is a partial overlap and terminal.
3. If it immediately follows the last cursor, it publishes `append` and advances the cursor.
4. If it is ahead of the next cursor, it is a missed-event gap: the client reads replacement pages through the required cursor instead of appending.

During gap repair (`journal-stream.ts:346-402`, `481-500`):

- live durable entries are queued while a page read is in flight;
- notifications are buffered and published only after the replacement commits;
- queued entries are sorted and merged; complete overlap is dropped; partial overlap is terminal;
- if the first replacement page does not reach the furthest queued cursor, a second repair read is made;
- failure to produce a contiguous replacement through the target is terminal.

These behaviors are pinned in `journal-stream.client.spec.ts:227-250`, `440-473`, `523-541`.

### Replacement generation behavior

The retained window is not discarded while a carrier reconnect is in progress (`journal-stream.ts:83-89`). After carrier loss, the next generation's full opening snapshot atomically replaces it. Entries replayed after that replacement are ignored as complete duplicates. Fixture `journal-carrier-reconnect-full-snapshot-dedupes-replay` transcribes the exact tested scenario from `journal-stream.client.spec.ts:440-473`.

A regressed replacement cursor is terminal (`journal-stream.ts:277-294`; test `1056-1089`). A second opening frame in the same generation is terminal (`journal-stream.ts:255-257`; test `1056-1071`).

### Older-history prepend

`prepend` filters entries already covered by the current first cursor. The newest accepted entry must immediately precede that first cursor. A discontinuous older page publishes an empty fail-soft prepend with `hasMore:false` and then throws the discontinuity (`journal-stream.ts:183-212`; tests `379-410`, `1091-1103`).

## 7. Host snapshot-to-live race closure (verified)

The Host's `WebController.follow` constructs listeners before opening the observation (`packages/api/session-controller/src/web/controller.ts:32-46`):

1. Create the shared `ListenerBuffer`.
2. Create the durable `EventListener`.
3. Optionally bind the assistant listener.
4. Acquire the exact Session observation.
5. Build the opening snapshot.
6. Set durable listener cut to `opening.cursor`.
7. Capture assistant baseline and local ordinal synchronously, then set that ordinal cut.
8. Yield opening first, then queued increments (`web/controller.ts:47-77`).

Activation is started before the opening is delivered when requested, so even a consumer that stops after the snapshot has received the requested activation effect (`web/controller.ts:59-75`).

Durable Host ordering is dense. `EventListener` drops events older than `nextExpectedSeq` but throws `session event stream skipped seq` when an event jumps ahead. `session/created` notifications can synthesize a dense prefix from `snapshotEvents` and validate each seq (`packages/api/session-controller/src/history/listener.ts:64-79`, `100-128`).

## 8. Session wire event envelope (verified)

The client performs event-local validation without stripping or normalization (`packages/api/session-controller/src/client/session-wire-event.ts:7-46`):

- admitted keys are exactly `type`, `seq`, `time`, `data`, `ignorable`, `surfaceOp`, `sourceEventSeqs`;
- `type` must be string;
- `seq` must be a nonnegative safe integer;
- `time` must be a safe integer;
- `data` must exist and not be `undefined`;
- `ignorable`, when present, must be exactly `true`;
- then surface metadata and event data validators run.

Range membership and source existence remain Host-owned (`session-wire-event.ts:7-13`).

## 9. Assistant-stream reconnect contract (verified)

Assistant frames are process-local cursorless notifications; they do not advance the durable journal cursor. The wire shapes are in `packages/api/session-controller/src/types.ts:492-542`:

- baseline `{revision, activeAttempt?}`;
- active attempt `{attemptId, startedAfterSeq, turn, step, nextIndex, stream}`;
- frames `start`, `chunk`, `end`, each carrying a revision.

An opted-in Session follow must include the assistant baseline in the opening snapshot; omission is `gateway/internal` (`packages/api/session-controller/src/client/transport.ts:219-239`; test `packages/api/session-controller/tests/transport.client.spec.ts:338-367`).

The client transport tracks assistant revision independently of durable seq. Each live assistant frame must have revision exactly `(prior assistantRevision ?? 0) + 1`; otherwise transport throws `RemoteStreamCarrierError('session assistant stream skipped revision N')`, causing reconnect rather than terminal failure (`transport.ts:241-249`). Test `transport.client.spec.ts:392-441` pins the complete behavior: initial snapshot, live `start` revision 1, skipped chunk revision 3, then full replacement snapshot with compact baseline revision 3. No durable page read is made.

On replacement, `ClientAssistantStream.replace` reconstructs transient chunks from the compact active attempt prefix. It uses dense index ordering and fractional ordering after the durable cursor (`packages/api/session-controller/src/client/sessions/assistant-stream.ts:52-102`). Live chunk/end index mismatches, unexpected starts while state is pending, duplicate durable settlements, or inconsistent committed outcomes produce `rebaseline`; `Session` converts that into a journal `restart()` in a microtask (`assistant-stream.ts:129-197`; `session.ts:849-876`).

The Host accumulator keeps one process-local stream per live Session, materializes identity-stable baselines, resets when a replacement Agent lifecycle restarts at revision 1, and invalidates active state when trusted frames are non-dense (`packages/api/session-controller/src/history/assistant-stream.ts:11-41`; `packages/api/session-controller/src/assistant-stream.ts:21-102`).

## 10. Forwarded Remote events: duplicate/missed semantics (verified)

The Gateway-internal `$events` stream is not a durable journal. It opens with `ready {clientId, host}` and then carries volatile `emit`, scoped `waterfall`, and `cancel` frames (`packages/api/gateway/src/stream-protocol.ts:9-71`; Host opening at `packages/api/gateway/src/index.ts:521-573`).

Broadcast `emit` frames are pushed only to currently registered clients and carry no cursor/replay mechanism (`index.ts:592-614`). Correct state recovery therefore comes from baselines: Session list/query state is refreshed and projection cuts are discarded on a new connection generation (`packages/api/session-controller/src/client/sessions/manager.ts:731-751`), while control streams restart and re-baseline (`packages/api/session-controller/src/client/index.ts:137-149`).

Scoped waterfall invocations are different because they are unsettled work, not mere notifications:

- Host mints one stable `eventId`;
- pending invocations are delivered to every current owner answering client;
- when a replacement owner Client generation opens, pending invocations are replayed under the same `eventId`;
- results for completed events or superseded deliveries are idempotent no-ops;
- cancellation sends `cancel {eventId}` to clients that had deliveries.

Verified at `packages/api/gateway/src/index.ts:553-568`, `679-739` and pinned by `packages/api/gateway/tests/gateway-stream.host.spec.ts:1514-1540`.

## 11. Fixture corpus usage

`fixtures.json` is intentionally implementation-language-neutral. It uses the same cursor algebra as the TypeScript oracle:

```text
emptyCursor = -1
first(entry) = entry.seq
last(entry) = entry.lastSeq ?? entry.seq
follows(left,right) = right === left + 1
```

The key executable scenarios are:

1. `journal-duplicate-complete-entry` — duplicate replay ignored, contiguous successor appended.
2. `journal-partial-overlap-terminal` — partial overlap is terminal.
3. `journal-live-gap-repair-defers-notification` — gap repair uses replacement pages and defers notifications.
4. `journal-carrier-reconnect-full-snapshot-dedupes-replay` — reconnect is a full snapshot replacement; replay ignored.
5. `journal-regressed-resume-terminal` — backward opening cursor is terminal.
6. `journal-malformed-opening-and-pages` — strict opening/page shape.
7. `remote-stream-carrier-retry-policy` — retry classification and isolated retry behavior.
8. `snapshot-stream-generation-shape` — exactly one snapshot then deltas.
9. `assistant-revision-gap-rebaselines` — assistant revision skip reconnects to compact baseline.
10. `forwarded-events-pending-waterfall-replacement` — stable eventId replay and idempotent late results.
11. `mux-cancellation-network-failure-wire-contract` — cancellation frames, stale-frame drops, duplicate-id violation, heartbeat timeout, and byte-budget behavior.
12. `connection-backoff-schedule-defaults` — default caps/jitter ranges.

Run the artifact validator on a future port or after editing fixtures:

```sh
python3 validate_fixtures.py
```

In this extraction session it was only syntax-checked, per VM constraints:

```sh
python3 -m py_compile validate_fixtures.py
```

## 12. Explicit inference / porting guidance (not direct oracle statements)

- **INF-001:** Do not add an incremental `afterSeq` session-follow mode as a compatibility shortcut. The oracle contract is full snapshot replacement plus client cursor reconciliation; incremental-looking resume state exists only for process-local assistant revision/index reconstruction.
- **INF-002:** Treat forwarded `emit` frames as lossy edge triggers. Any correctness-critical state must recover through re-query, journal snapshot, or snapshot-stream baseline.
- **INF-003:** Keep exponential backoff centralized in the connection-generation supervisor. Domain streams should wait for Host-generation availability and use only the one immediate isolated retry while a generation remains available.

## 13. Gaps / non-findings

- I found no Session-follow wire field for client-supplied durable resume cursors; this absence is verified by `SessionFollowRequest` (`packages/api/session-controller/src/types.ts:483-490`).
- I found no durable replay journal for broadcast forwarded `emit` events; the implementation registers a fresh queue per event-stream generation (`packages/api/gateway/src/index.ts:553-568`).
- I did not inspect or modify Rust production implementation code. This artifact is an oracle extraction, not a port completeness audit.
