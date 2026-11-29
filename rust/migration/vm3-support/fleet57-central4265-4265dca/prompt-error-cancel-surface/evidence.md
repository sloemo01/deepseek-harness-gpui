# Lane prompt-error-cancel-surface — fleet57 central 4265dcae

## Verdict

**PE-CANCEL-1 is RESIDUAL and byte-substantively unchanged at exact candidate
4265dcaee0524760e053106a80a1dab890e3831f.** The promptError composer surface is
still unwired in the GPUI app and cancel failures are still misrouted to
transcript error rows. Classification vs fleet45/fleet56: residual, not fixed,
not new.

## Binary freshness (verified 2026-11-29, this lane)

- Manifest `/Users/devin/dsh-fleet57-runtime/build-manifest.json`:
  candidate_commit `4265dcaee0524760e053106a80a1dab890e3831f`,
  built_at `2026-11-29T13:44:49.602918+00:00`, build_exit 0.
- `/tmp/dshcentralrel-target/release/dsh-gpui` sha256
  `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`
  — exact match with manifest; size 60595840 matches.
- `/tmp/dshcentralrel-target/release/dsh` size 60634464 matches manifest.
- Source evidence read from read-only checkout `/Users/devin/dsh-central-baea`,
  whose HEAD was verified as exactly `4265dcaee0524760e053106a80a1dab890e3831f`.

## Runtime status

Runtime GUI driving was **not performed**: the serialized lock
`/tmp/dsh57-runtime-lock` was legitimately held by lane
`file-rwe-tools-residual` (pid 91684, acquired 2026-11-29T13:45:42Z) during
this lane's measurement window, and the lock was never stolen. This does not
weaken the verdict: the defect is structural. Production composer facts hardcode
`notice: None, toast: None` and no code path in `rust/apps` ever reads
`prompt_error`, so a composer toast for a cancel failure is *impossible* in the
shipped binary regardless of runtime conditions; the cancel-failure string is
unconditionally written to `runtime.error`, which the transcript renders as
`Row::Error`. Runtime execution cannot contradict a wiring absence.

## Exact-candidate evidence (all line numbers at 4265dcae)

1. **Zero consumption of prompt_error in the app shell.**
   `grep -rn -E "prompt_error|PromptError|promptError" rust/apps/` → zero hits.
   The only Rust hits are the dead-but-correct helper and the controller object
   layer (below) plus unrelated `SystemPromptError` types.

2. **Object layer is correct (unchanged, passing half).**
   `rust/crates/api/session-controller/src/units/u003/session.rs`:
   - L112 `pub struct PromptError`, L137 snapshot field `prompt_error`,
     L401 projection pass-through.
   - L608-633 `cancel()`: on `Err`, sets `state.prompt_error = Some(PromptError {
     op: PromptOperation::Stop, ... })` and `mark_dirty()` — matches oracle
     `packages/api/session-controller/src/client/sessions/session.ts:378-388`
     (`this.promptError = { op: 'stop', error: result.error }`).

3. **Composer projection omits promptError.**
   `rust/apps/dsh-gpui/src/main.rs` `ComposerProjectionValues` (L929-957) carries
   only session_stats / token_usage / context_pressure / context_breakdown;
   promptError is never projected into composer facts.

4. **Production facts hardcode the toast off.**
   `rust/apps/dsh-gpui/src/main.rs:18925-18926`: inside the per-frame
   `InputBarFacts` construction, `notice: None,` / `toast: None,` are literals.
   The initial construction at L4979-4986 uses `..InputBarFacts::default()`
   (toast defaults to None). No site in rust/apps ever produces `toast: Some(_)`
   for prompt errors.

5. **Dead correct helper.**
   `rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs` implements
   exact oracle copy (`format!("{} ({})", error.message, error.code)`,
   writer-held recovery copy, attachment-reason product copy) and
   `input_bar.rs:82,787-790` implements the toast renderer — but the only
   reference to `prompt_error_text`/`PromptErrorSurface` outside that module is
   the re-export in `u119c/mod.rs:22`. Nothing in rust/apps calls it.

6. **Cancel failure misrouted to transcript.**
   `rust/apps/dsh-gpui/src/main.rs:13532-13544` `stop_composer`:
   `session.cancel().await` failure → `runtime.error = Some(error.to_string())`.
   `main.rs:19935-19940`: `if let Some(error) = runtime_error {
   transcript_rows.push(Row::Error { seq: 0, text: error }) }` — a persistent
   transcript error row, which the oracle never produces for stop failures.

7. **Wrong copy order in the misrouted row.**
   `rust/crates/api/session-controller/src/units/u003/wire.rs:126-129`
   `Display for RemoteFailure` writes `"{code}: {message}"`, so the transcript
   row reads e.g. `session/…: <message>`, whereas the oracle composer toast
   copy is `<message> (<code>)`
   (`packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:139`).

## Oracle comparison (oracle HEAD 4b399c39a6d1479cd84ca591b4d7c88e24d38a96)

- `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71`
  subscribes `useSession(s => s.promptError)`; L123-141 effect shows a transient
  composer toast: writer-held → localized recovery copy; attachment-invalid →
  product reason copy; otherwise `` `${error.message} (${error.code})` ``.
- `packages/client/ui-conversation/src/client/apply.ts:262-265` `stop()`:
  `.catch()` deliberately swallows because "Stop failure is published through
  Session promptError" — i.e. stop/cancel failure surfaces ONLY as the composer
  toast, never as a transcript row.
- Rust candidate inverts both halves: nothing publishes to a composer toast,
  and the failure is published to the transcript.

## Reproduction (unchanged from fleet56)

1. Open a GPUI session with a running turn.
2. Force `session/cancel` or `subagents/interruptByUser` to return a
   business/transport failure (e.g. disconnect the host mid-cancel).
3. Press the composer Stop control.
4. Oracle: transient composer toast `<message> (<code>)`; no transcript error row.
5. Candidate exact-source behavior: no composer toast can appear (facts hardcode
   `toast: None`; prompt_error never read); failure string `code: message` is
   written to `runtime.error` and rendered as transcript `Row::Error`.

## Fleet classification

- fleet45 overlap: residual
- fleet56 (central 71192adb) overlap: residual — all cited defect sites
  re-verified present with identical logic at 4265dcae; line numbers shifted
  slightly (cancel misroute 13530-13543 → 13532-13544 region; facts hardcode
  unchanged at 18925-18926; transcript row now at 19935-19940) but no semantic
  change. None of the post-fleet56 central changes listed for this candidate
  (failed-turn context/error layout, time zone prompts, session-title
  projection, etc.) touch the promptError composer surface.

## Commands run

See `commands.log`. No product source edited, no commits, no branches switched,
no builds, no files copied into artifacts beyond small text evidence.
