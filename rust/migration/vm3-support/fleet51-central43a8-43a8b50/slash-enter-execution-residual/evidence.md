# Slash Enter execution residual — fleet51 central43a8 validation

Lane: `slash-enter-execution-residual`  
Exact Rust/GPUI candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 5 defect classes**. This is an exact-candidate reread, not a fleet45 copy. central43a8 materially changed the dispatch shape: the old `execute_claimed_command` path is gone, all typed command execution now shares the detached `execute_command_line` path, and the menu Enter fact no longer depends on the previous row cache.

## Evidence discipline

- Rust evidence used `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>` only.
- Oracle evidence used `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>` only.
- Mechanical extraction: `static-analysis.json`.
- Exact source excerpts: `candidate-main-excerpts.txt`, `candidate-crates-excerpts.txt`, `oracle-typescript-excerpts.txt`.
- Behavior matrix: `pass-fail-matrix.json`.
- fleet48 continuity extraction: `logs/function-continuity.json`; it confirms `execute_claimed_command` existed at fleet48 candidate `95f4830e` and is absent at central43a8.
- No product source, branch, commit, PR, cargo build, dependency install, or extra worktree was touched.

## Runtime freshness, serialization, and outcome

Manifest and hashes are in `logs/build-manifest.json` and `logs/binary-verification.json`:

- Manifest candidate: exact match `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`.
- Binary build time: `2026-11-29T09:24:01.185045+00:00`.
- `dsh-gpui` sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, size 59,335,840, exact match.
- `dsh` sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, size 58,126,752, exact match.
- First verification occurred at `2026-11-29T09:29Z`; runtime-script verification occurred at `2026-11-29T09:40:16.770071Z`.

Runtime serialization was honored. `/tmp/dsh51-runtime-lock` was never stolen. This lane acquired it only for two short probes (`runtime-lock-observations.json`):

1. Launch pid 86061 at `2026-11-29T09:35:19.813679Z`; backend ready `09:35:20.326169Z`; screenshots through `09:35:33.048222Z`; lock released `09:35:34.082320Z`.
2. Launch pid 865 at `2026-11-29T09:40:30.267510Z`; backend ready `09:40:30.523505Z`; screenshots through `09:40:45.560063Z`; lock released `09:40:46.629257Z`.

Those probes are **not treated as behavior pass/fail evidence**. The first had no model-selected/oracle-comparable submit path and no skill/menu fixture; the second seeded a default model route but the composer was not editable in practice (pasted text never appeared). A skill-fixture retry did not acquire the shared lock before the evidence window and was stopped before launch. The independent fleet51 `commands-catalog-residual` lane also found the exact runtime command catalog is empty because of a backend registry split, so these probes could not exercise real host command rows. Static exact-control-flow evidence below is decisive; no runtime inference is used to create or clear a defect.

## Mechanical oracle references

- `packages/client/ui-commands/src/client/service.ts:321-345`: Enter adjudication strong-waits `directory.ensureReady` before resolving typed slash text.
- `packages/client/ui-commands/src/client/directory.ts:95-147`: failed directories are retried by warm/ensure paths; `ensureReady` rejects when the awaited pull fails.
- `packages/client/ui-conversation/src/client/input/machine.ts:1-9,138-153,178-203`: claimed commands occupy the single frozen in-flight slot; busy Enter is ignored; failure restores/retains claim state.
- `packages/client/ui-conversation/src/client/input/facade.ts:96-108,245-260`: machine phase maps to plain/claimed/frozen trigger guard and feeds trigger tracking.
- `packages/client/ui-input-trigger/src/core/menu.ts:77-128`: all-ready-empty groups auto-close.
- `packages/client/ui-input-trigger/src/client/controller.ts:287-295`: Enter passes with no highlight, is consumed for pending highlighted rows, and picks only ready highlighted rows.
- `packages/client/ui-commands/src/client/service.ts:420-435,460-478`: `commands.execute` undefined admission is an error outcome; detached execution surfaces error outcomes as notices.
- Oracle behavior tests: `packages/client/ui-commands/tests/service.client.spec.ts:762-810,821-868`; `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:192-203,218-276`.

## Defects

### D1 — residual: cold/failed catalog can leak known slash command text as an ordinary prompt

Candidate evidence:

- `rust/apps/dsh-gpui/src/main.rs:5171-5223`: submit resolution synchronously reads only `this.command_catalog.get(session_id.as_str())`; a miss reaches `submit_composer_admission` at line 5223.
- `main.rs:12200-12238`: catalog loading is asynchronous. On `commands/list` error, line 12227 caches `Vec::new()`.
- `main.rs:12209`: `contains_key` prevents a later retry, so one failure permanently looks like an empty catalog for that session.

Reproduction:

1. Open or switch to a session and type a known command such as `/goal investigate regression` before `commands/list` resolves.
2. Press Enter. The candidate does not strong-wait; cache miss falls through to prompt admission.
3. Alternatively force one `commands/list` failure. Because empty is cached, later known commands continue to miss and can be sent as literal prompts.

Oracle expectation: Enter adjudication waits for the catalog; warmup failure rejects and surfaces an error instead of silently downgrading known command text to a prompt.

Classification: **fleet45 residual**. The exact central43a8 code still has the same synchronous-cache/failure-cache control flow.

### D2 — residual: claimed command arguments are not protected by the claimed trigger guard

Candidate evidence:

- `main.rs:18851-18856` passes `TriggerGuard { tier: GuardTier::Plain }` to composer trigger detection.
- `main.rs:13715-13721` does the same in the toggle path.
- `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:472-515` suppresses slash detection only for `GuardTier::Claimed` (line 499).
- `main.rs:19012-19041` can derive a visual/input command claim, but that claim is not fed back into trigger detection.

Reproduction:

1. With a warm catalog containing input commands, enter `/goal ` and then an argument containing a slash token at a trigger boundary, for example `/goal use /comp`.
2. Oracle behavior: phase `claimed` maps to guard tier `claimed`, so no slash completion opens inside the arguments.
3. Candidate behavior: detection remains Plain. A slash token can open menu state and Enter/navigation can be captured or a bare inline candidate can replace/remove the token rather than submitting the intended `/goal` line.

Classification: **fleet45 residual**. central43a8 still hardcodes Plain.

### D3 — residual, narrowed: empty/no-highlight menus still swallow Enter and navigation; stale-cache fresh-menu Enter is fixed

What changed and is fixed:

- fleet45/fleet48 computed `enter_claimed` from the previous `command_menu_candidates` cache. central43a8 now sets `enter_claimed: slash_trigger_open || reference_trigger_open` at `main.rs:19071-19072`.
- Because the first ready menu no longer depends on last render's cache, the fresh nonempty-menu Enter-pick half of the old defect is **fixed statically**.

What remains failing:

- `main.rs:18877-18898` makes `slash_trigger_open` true when catalogs are merely loading or nonempty; it is not filtered-row/highlight aware.
- `main.rs:19071-19072` publishes that raw state as both `command_menu_open` and `enter_claimed`.
- `main.rs:12957-12987` can filter the current query to zero rows and writes an empty candidate vector.
- `main.rs:12355-12358` immediately returns for empty candidates.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:753-764` captures up/down/home/end/enter/tab/escape whenever raw `command_menu_open` is true.
- `rust/crates/client/ui-core/src/composer/draft_state.rs:343-345` consumes Enter when the overlay claim is true.

Reproduction shapes:

1. Type `/` while catalog rows are still loading. Oracle's initial pending menu has no highlight, so Enter passes into slash adjudication (which strong-waits). Candidate treats raw loading state as overlay-claimed; the empty row cache drops Enter.
2. Warm the menu, then refine to a query with no rows such as `/z`. Oracle auto-closes all-ready-empty groups; Enter passes. Candidate keeps raw menu state open, filters to zero rows, captures Enter, and drops it.
3. In the same empty-result state press arrows/escape/tab. Oracle either closes or applies explicit highlight-aware arbitration; candidate captures and drops them in the empty handler.

Classification: **fleet45 residual but narrowed**. The stale-render fresh nonempty Enter subpart is fixed; empty/no-highlight keyboard ownership remains residual and the loading/no-highlight Enter shape is explicitly broadened.

### D4 — residual: `commands.execute` admission misses remain silent

Candidate evidence:

- `rust/crates/api/session-controller/src/units/u003/session.rs:650-670`: `session.command` maps the remote optional value to `bool` with `value.is_some()`.
- `rust/apps/dsh-gpui/src/remote.rs:376-382`: absent/null `value` becomes `None`.
- `main.rs:12295-12315`: `execute_command_line` handles only `Err(error)` from `session.command(line).await`; the `Ok(false)` admission miss is discarded.

Reproduction:

1. Type or pick a bare no-input command whose catalog snapshot is stale or whose backend admission returns no value.
2. `commands.execute` resolves successfully but with no admission value.
3. Oracle `runDetached` converts that outcome to an error notice because no command lifecycle was logged.
4. Candidate does nothing: no lifecycle, no error, no composer feedback.

Classification: **fleet45 residual**.

### D5 — new regression broadening the old D4 transaction defect: input commands are now optimistically detached, clear before admission, lose failure retention, and drop attachment semantics

fleet48 still had `execute_claimed_command`; central43a8 removes it entirely (`logs/function-continuity.json`). At central43a8:

- `main.rs:5198-5219` sends both bare commands and input commands to `execute_command_line(line, true, cx)`.
- `main.rs:12299-12305` clears the draft **before** the RPC when `clear_draft` is true.
- `main.rs:12307-12315` then spawns detached execution with no `composer_submitting`, no `composer_submit_gate`, no in-flight attempt/generation, and no restoration path.
- `session.command` (`session.rs:652-654`) always sends `Vec::new()` attachments; the typed dispatch never serializes composer attachments and never refuses an input command that does not declare attachment acceptance.

Oracle mismatch:

- Claimed commands must occupy the frozen in-flight submitting slot (`machine.ts:1-9,138-153`).
- Failure must retain/restore claim and draft (`machine.ts:185-203`).
- Attachment-accepting claims forward serialized attachments; non-accepting claims refuse before submit (`service.ts:359-361,397-405`; tests `input-matrix.client.spec.tsx:218-276`).

Reproduction shapes:

1. Warm catalog; type `/goal investigate` and press Enter. If transport/admission fails, the candidate has already erased the draft. Transport errors may surface as runtime error text, but the user's command text is not restored; `Ok(false)` is silent.
2. Attach a file/image and enter an input command. Oracle either refuses unsupported attachments or forwards accepted serialized attachments. Candidate silently sends no attachments at all.
3. During the RPC there is no oracle-equivalent frozen read-only transaction because execution is detached.

Classification: **new regression at central43a8**, broadening the old fleet45 D4 class. The previous narrow improvement (settled input-claim failure retention) is no longer present; detached input execution is now the root transaction mismatch.

## Pass/fail summary

Machine-readable matrix: `pass-fail-matrix.json`.

| Area | Verdict |
|---|---|
| Warm typed input-command canonical name/args construction | narrow static pass-shaped |
| Warm bare command dispatch shape | narrow static pass-shaped |
| Cold typed known command | **fail D1** |
| Catalog failure caching/retry | **fail D1** |
| Claimed-argument slash trigger suppression | **fail D2** |
| Fresh nonempty menu Enter pick | **fixed subpart of D3, static pass-shaped** |
| Loading/no-highlight menu Enter | **fail D3** |
| Query-filtered empty menu Enter/arrows/escape | **fail D3** |
| Detached admission-miss notice | **fail D4** |
| Input-command frozen transaction/failure retention/attachments | **fail D5** |
| Runtime GUI behavior confirmation | inconclusive; not counted |

## fleet45/fleet48 overlap classification

- Fixed: the stale-cache fresh nonempty menu Enter subpart of old D3.
- Stale/no-longer-applicable: none of the primary defect classes.
- Residual: D1, D2, D3 (narrowed), D4.
- New/regressed: D5. central43a8 removed the dedicated input-claim execution path and regressed draft retention/attachment handling while still lacking transaction ownership.
- Defect count: **5**.
