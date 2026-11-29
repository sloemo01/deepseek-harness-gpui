# Slash Enter execution — evidence

Lane: `slash-enter-execution`  
Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`)  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust evidence source: exact central-commit objects read with `git show`; parent checkout HEAD is stale (`57a22bc1c974...`) and was not used as product evidence.

## Scope interpreted from oracle

The slash pipeline has two distinct Enter behaviors:

1. While a completion menu owns the composer, Enter is keyboard arbitration: a ready highlighted row is picked, pending refinement is consumed, and a menu with no highlight passes through to submit.
2. After the draft itself is submitted, a leading slash line is adjudicated. A host command with `input` becomes a command claim and executes through `command.execute`; a bare host command executes detached. These paths must never enter the ordinary message sink. Unknown or malformed slash input may fall through to the default sink by oracle design.

## Mechanical oracle references

- `packages/client/ui-input-trigger/src/client/controller.ts:265-311`: menu arbitration. Enter passes when `highlight === null`, consumes pending/non-ready groups, picks a ready highlighted row.
- `packages/client/ui-conversation/src/client/input/editor/keymap.ts:318-340`: Enter arbitration runs before submit; non-`pass` is preventDefaulted and never submits.
- `packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260`: guard tier is derived from machine phase; `claimed` suppresses slash triggers and busy phases are frozen.
- `packages/client/ui-conversation/src/client/input/machine.ts:138-175`: Enter in claimed phase starts `begin-submit`; unclaimed slash drafts enter `adjudicating`; only adjudication `undefined` reaches `send`.
- `packages/client/ui-conversation/src/client/input/machine.ts:185-203`: failed command submission keeps/restores claim and draft.
- `packages/client/ui-commands/src/client/service.ts:305-367`: `matchEnter` strong-waits the command catalog, claims input commands args-tolerantly, executes only bare no-input commands, returns `undefined` for trailing text on no-input commands and unknown names.
- `packages/client/ui-commands/src/client/service.ts:390-435`: claim submit always sends the canonical catalog name through `command.execute`; unmatched lines are error outcomes.
- `packages/client/ui-commands/src/client/service.ts:460-478`: detached execution surfaces admission misses as composer errors.
- Oracle behavior tests: `packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:192-203` (claimed Enter routes to `claim.submit`, never queue sink, clears after success); `packages/client/ui-commands/tests/service.client.spec.ts:762-810` (input commands claimed, bare host executes, trailing no-input/unknown lines fall through).

Exact excerpts are stored in `excerpts/oracle-typescript-4b399c39.txt`.

## Rust central-commit implementation references

- `rust/apps/dsh-gpui/src/main.rs:3634-3686`: composer `Submit` synchronously inspects only the already-populated `command_catalog`; recognized input commands are canonicalized and sent to `execute_command_line`; everything else goes straight to `submit_composer_admission`.
- `rust/apps/dsh-gpui/src/main.rs:10150-10170`: `execute_command_line` optionally clears the draft before the RPC, awaits `session.command(line)`, reports only `Err`, and discards the returned boolean/admission result.
- `rust/apps/dsh-gpui/src/main.rs:10173-10265`: command-menu Enter/Tab picks the highlighted cached candidate. Input commands rewrite the trigger span to a textual localized token plus space; no-input commands remove the span and execute.
- `rust/apps/dsh-gpui/src/main.rs:16244-16265`: render-time trigger detection always uses `GuardTier::Plain`.
- `rust/apps/dsh-gpui/src/main.rs:16454-16456`: `command_menu_open` and `enter_claimed` are both just `slash_trigger_open || reference_trigger_open` — no highlight/ready/no-row distinction.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:521-602,712-724`: `enter_claimed` is installed as the ComposerInput overlay gate; when `command_menu_open` is true the parent consumes Enter and emits `CommandMenuKey`.
- `rust/crates/ui-prelude/src/composer_view.rs:86-115` plus `rust/crates/client/ui-core/src/composer/draft_state.rs:312-350`: a claimed overlay Enter resolves to `Consume`, so it cannot submit.
- `rust/crates/interaction/commands/src/units/u007c/runtime.rs:397-425,727-790`: the host-side command parser/executor itself closely mirrors the oracle: exact lowercase command syntax, `command/run` before handler, `command/done` on settlement, and no model turn.

Exact excerpts are stored in `excerpts/rust-main-b94d86436.txt` and `excerpts/rust-crates-b94d86436.txt`.

## Static pass/fail matrix

| Case | Oracle expectation | Rust b94d86436 static reading | Static verdict |
|---|---|---|---|
| Menu-open Enter with ready highlighted command | Enter is claimed and picks row; no ordinary submit | Enter is consumed and cached row is picked | Pass-shaped |
| Menu pick of host input command (`goal`-like) | Insert command claim/chip; do not execute yet | Rewrites trigger span to textual token + space; does not execute yet | Partial: dispatch timing matches, atomic chip/claim restoration absent |
| Menu pick of host no-input command (`compact`/`export`-like) | Consume trigger span and detached `command.execute`; no message sink | Removes trigger span and calls `session.command`; no message sink | Pass-shaped for ordinary fresh picks |
| Typed input command after warm catalog (`/goal args` + Enter) | Strong-wait catalog, adjudicate, canonical `command.execute`, never default sink | If catalog already present, canonicalizes and calls `session.command`; no default sink | Pass-shaped only in warm-catalog case |
| Typed input command before catalog warm/adjudicable | `matchEnter` strong-waits catalog; no silent downgrade | synchronous lookup misses and falls directly to prompt submission | **Fail — literal text can leak as a model prompt** |
| Catalog warmup/list failure | adjudication rejects, draft retained, composer notice; never silent downgrade | catalog is permanently populated with `Vec::new()` and future Enter falls to prompt submission | **Fail — literal text can leak after catalog failure** |
| Claimed command arguments containing another `/token` | guard tier `claimed` suppresses slash trigger; Enter still submits the command | detection is hardcoded `GuardTier::Plain`; an inline slash in arguments can reopen menu and claim Enter | **Fail — command dispatch can be hijacked** |
| Menu open but zero highlighted rows | Enter passes to normal submit adjudication | `enter_claimed` is true merely because trigger open; empty candidate list returns without action | **Fail — Enter is swallowed** |
| Command submit transport/admission failure | claimed submission failure keeps draft/claim for correction; detached admission miss notices | typed path clears draft before RPC; `Ok(false)`/matched-miss is ignored entirely | **Fail — lossy dispatch semantics** |
| Host executor lifecycle | `command/run` then handler then `command/done`, log-only no model turn | Rust interaction command runtime mirrors parser and lifecycle | Pass-shaped |

## Defects/residuals for fix lanes

### D1 — no strong-wait/adjudication before typed slash fallback

**Severity:** high; direct literal-text leakage race.

Reproduction:
1. Start or switch to a session so `commands/list` is still in flight.
2. Type `/goal race probe` and press Enter before `command_catalog` contains that session.
3. `main.rs:3636-3660` finds no command and `main.rs:3686` submits the literal text as a prompt.
4. Oracle instead strong-waits in `service.ts:344` before deciding; machine.ts keeps the attempt in `adjudicating` and never downgrades silently.

Related failure variant: `ensure_command_catalog` inserts an empty catalog on list error, permanently converting later known commands to prompts instead of preserving the draft and surfacing adjudication failure.

### D2 — claimed phase is not used for trigger guarding

**Severity:** high for command arguments containing slash-like tokens.

Reproduction:
1. Warm the catalog, type or pick `/goal `.
2. Add an argument containing a slash token, e.g. `inspect /tmp` or `use /plan`.
3. Rust render detection at `main.rs:16244-16252` always passes `GuardTier::Plain`; the inline slash can open the command menu and set `enter_claimed` at `main.rs:16454-16456`.
4. Press Enter. The menu consumes/picks instead of submitting the claimed `/goal ...` command.
5. Oracle `facade.ts:96-103` maps claimed phase to `claimed`, and `detect.ts` suppresses `/` in that tier.

### D3 — Enter arbitration ignores highlight/readiness/empty rows

**Severity:** medium; keyboard behavior parity defect.

Reproduction:
1. Warm catalog.
2. Type a slash query with no matches, e.g. `/zzzz-no-such-command`.
3. Menu-open facts remain true because the raw catalog is nonempty, but filtered candidates are empty.
4. Press Enter. Rust consumes Enter at the ComposerInput/parent layers and `handle_command_menu_key` returns because candidates are empty. Nothing submits.
5. Oracle menu reduction auto-closes all-ready-empty groups (`menu.ts:77-80,111-129`); even before settlement, controller Enter behavior is readiness/highlight-aware rather than open-only. Rust remains open/open-claimed and swallows Enter.

### D4 — typed command execution is fire-and-forget and lossy

**Severity:** medium/high; dispatch outcome and draft retention mismatch.

Reproduction:
1. Warm catalog, type `/goal keep me` and press Enter.
2. Rust clears the draft before the RPC (`main.rs:10154-10159`) and ignores `session.command`'s `Ok(false)` admission miss (`main.rs:10163` only handles `Err`).
3. A transport/admission failure cannot restore the draft; a matched miss is silent.
4. Oracle uses a submitting transaction (`machine.ts:138-175`), and failure keeps/restores the claim and draft (`machine.ts:185-203`); unmatched command execution becomes an error outcome (`service.ts:425-434`).

## Runtime evidence status

Runtime evidence is **inconclusive for live slash Enter behavior** and must not be treated as a runtime pass. The static mechanical comparison above is the primary parity evidence for this lane.

### Freshness and binary verification

- Manifest appeared at `2026-11-29T03:47:59.272607Z`; copied to `logs/build-manifest.json`.
- Manifest `central_commit` exactly matched `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`.
- Binary verification at `2026-11-29T03:48:32.015305Z` matched sha256, size, and mtime for both binaries; copied to `logs/binary-verification.json`.
- `dsh` sha256 `88e21c83a448a8bb338eefc3829670fc96866879481caa1d96ed1119c78821a0`, mtime `2026-11-29T03:47:08.329670Z`.
- `dsh-gpui` sha256 `c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a`, mtime `2026-11-29T03:47:29.457166Z`; therefore no stale binary was used as evidence.

### Runtime attempts and observed residuals

- First launch `2026-11-29T03:48:32.936109Z`, pid `94210`: backend did not become usable; process later exited `-15` during lane cleanup.
- Retry launch `2026-11-29T03:50:12.665901Z`, pid `97209`: stderr contains `backend Ready`, then `backend Error { message: "dsh desktop host stopped: ..." }` and repeated WebSocket `Connection refused (os error 61)` lines (`logs/dsh-gpui.stderr.log`).
- Cached relaunch `2026-11-29T03:54:07.609069Z`, pid `4226`: same backend-stop shape (`logs/dsh-gpui-cached.stderr.log`).
- Diagnostic relaunch `2026-11-29T03:56:02.982027Z`, pid `7336`, keeping child stdin open: backend reached Ready at `2026-11-29T03:56:06.222576Z`. This supports, but does not by itself prove, a desktop-host stdin/EOF lifecycle residual. Relevant central-commit code read during diagnosis: `rust/apps/dsh/src/runtime_boot.rs:68-91,1110-1113` creates the `AppExit` watch channel; `rust/crates/boot/cmdline/src/units/u100a/mod.rs:80-108` exits after stdin EOF once ready; `rust/apps/dsh/src/desktop.rs:124-319` owns the desktop host control lifecycle. This is recorded as runtime residual **R1**, not as a slash-parity defect.
- GUI action timestamps and screenshot hashes are in `logs/runtime-actions.jsonl`; screenshots are in `screenshots/`.

### Why live slash validation is inconclusive

The diagnostic backend was briefly ready, but this shared GUI was being driven by multiple lanes. The lane originally acquired `/tmp/dsh40-ui-lock`; during active driving the lock owner was overwritten by other lanes (`stop-click-cancel`, then `hero-session-list-geometry`), so GUI focus/screenshots were contaminated. The hero window remained at “Choose workspace”; typed slash probes did not produce any durable `user_message`, `command_run`, or `command_done` events. `logs/session-inspection-initial.json` and `logs/latest-session.jsonl` show only session-header material. Consequently there is **no valid runtime evidence** for menu Enter, claim arguments, command dispatch, or literal leakage. This lane does not infer runtime parity from static code or visual similarity.

### Disk/process cleanup

Per the disk-critical correction, the ~721 MiB isolated legacy payload/runtime tree was moved transiently to `/tmp/dsh40-slash-enter-runtime` and then deleted. The artifact `runtime-state` symlink was removed. Lane-owned GUI/host processes `7336`/`7337` were killed. The artifact now contains only screenshots, logs, JSON, driver scripts, and small source/oracle excerpts (about 16 MiB, dominated by PNG screenshots). No binaries, node_modules, payload caches, target dirs, or extraction trees remain in the artifact. At cleanup time `/tmp/dsh40-ui-lock` was actively owned by foreign lane `hero-session-list-geometry`, so this lane did not delete that active foreign lock.

## Final verdict

Static mechanical oracle comparison finds four slash/Enter parity defects (**D1-D4**) and no runtime evidence sufficient to clear them. Runtime validation is blocked/inconclusive because of desktop-host startup instability (**R1**) and foreign GUI-lock/focus interference. Overall lane status: **fail** for parity, with runtime portion inconclusive rather than passed.
