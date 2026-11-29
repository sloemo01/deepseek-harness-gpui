# Static oracle/source comparison — memory attribution

Lane: memory-attribution
Central commit: b94d86436aaa20a324f00ddacd43788c1bc2ffb0 (origin/gpui-rust-rewrite), committed 2026-11-28T19:33:28-08:00
Static analysis timestamp: 2026-11-29T03:43Z
Note: parent checkout working tree is at 57a22bc1c (NOT the central commit); all Rust
line references below are against exact central-commit sources extracted with
`git show b94d86436...:<path>` into ./central-src/.

## Scope

Memory attribution across interactions: transcript assembly retention, streaming
deltas, terminal scrollback, render virtualization, channel bounds, session retention.
Oracle: TypeScript/Electron at /Users/devin/repos/deepseek-harness (0.2.3-alpha.2 lineage).

## Oracle references (mechanical, file:line)

1. `packages/client/ui-conversation/src/client/conversation/assembler.ts:251-262`
   (`replaceWindow`) — oracle retains EVERY raw window event entry in
   `this.inputs` (a `Map` keyed by seq) in addition to per-context matches.
   `assembler.ts:282-301` (`append`) — live tail events are added to the same
   retained `inputs` map; the window grows unboundedly during a live session.
2. `packages/client/ui-conversation/src/client/conversation/assembler.ts:305-345`
   (`settleAssistant`) — oracle retires transient live-chunk inputs at stream
   settlement and filters their matches out of contexts; this is the compact-stream
   fix cited in fusion/oom-and-operational-issue-research.md (137.2 → 94.9 MB peak
   RSS on the synthetic 200-turn fixture).
3. `packages/terminal/terminal-bash/src/config.ts:101` — oracle terminal scrollback
   is byte-and-line bounded: `scrollbackMaxBytes` default 4 MiB,
   `scrollbackLines` bound; `types.ts:96` "Bounded scrollback page".
4. `packages/client/ui-workspace` recent-view retention (per
   fusion/oom-and-operational-issue-research.md): skips conversation folding while
   unrendered, folds a tail page when resuming; not a hard global view-byte limit.
5. `apps/desktop` oracle architecture: Electron multi-process (Chromium renderer +
   Node host + bundled dsh runtime). Baseline memory floor is structurally high
   (renderer + GPU + node helper processes); see research doc reports of multi-GB
   heap residency in production (#12021: ~6.6 GB heap across ~11 loaded sessions,
   37 min idle).

## Rust clone at central commit b94d86436

1. `rust/crates/client/ui-chat/src/browser.rs` (central-src copy):
   - line 849-851 comment: fold state is "deliberately not retained in a parallel
     event vector; the exact state machines own the fold state, which avoids
     doubling transcript memory" — the Rust assembler is strictly leaner than the
     oracle's `inputs` map design (oracle reference 1). INTENTIONAL IMPROVEMENT,
     not parity; verified in source: no `inputs` map equivalent exists.
   - line 42-51: hard byte/count budgets — MAX_PREPARING_ARGUMENT_BYTES 256 KiB,
     MAX_PREPARING_TOTAL_BYTES 1 MiB, MAX_MATCHES_PER_CONTEXT 128,
     MAX_TURN_FACTS 1024, MAX_DIAGNOSTICS 64. Long streams stay bounded
     (line 563-570 `push_context_match` evicts index 1 preserving first/last).
   - fold_preparing_args (line 891-944) enforces per-call and total byte budgets
     for streaming tool arguments with diagnostics on truncation.
   - NO `settleAssistant` equivalent: no transient-retire entry point exists.
     Transient live-chunk evidence is bounded per-context by MAX_MATCHES_PER_CONTEXT
     instead of being retired at settlement. Divergence from oracle reference 2;
     memory impact bounded but matches retain full event payloads (data.clone(),
     line 576-578) — worst case 128 matches × payload per context.
2. `rust/apps/dsh-gpui/src/main.rs` (central-src copy):
   - line 816-866 `ChatRuntime`: `pending_central_events` is a single
     `Option<Vec<CentralEvent>>` — "Superseded windows are dropped unread instead
     of retaining every raw event" (line 818-819). `turn_tail_rows` bounded;
     payload dropped after assembly (line 824-831).
   - line 843-846: `recent_session_view` retains only the LATEST left Session —
     "keeping only the latest left Session bounds native resident history".
     Matches oracle reference 4 intent (recent-view retention) with a hard bound
     of one.
   - line 17163: transcript renders through `gpui::list` — GPUI's virtualized
     list; only visible rows are laid out/painted. Row DATA for the whole loaded
     window is still resident (same as oracle; oracle research note: "A virtual
     list that retains every payload or refolds every row is insufficient" —
     rows here own folded state, not raw payloads, so the Rust side satisfies the
     stricter reading).
   - line 17176-17194: `system_prompt_open_rows` expansion set hard-capped at 128
     with oldest-evicted (line 17185-17191).
   - line 3287: terminal scroll handles keyed by (workspace, terminal) in a
     HashMap — entries are per-terminal; no eviction observed in static read,
     but bounded by terminal count which is user-bounded. LOW risk.
   - line 11084, 18192 + `launch.rs:47,67`: `tokio::sync::mpsc::unbounded_channel`
     for activations, backend states, host-event accept, session-created.
     Activation/state payloads are small and consumed in a drain loop; the
     research doc's guidance ("a native queue still needs a byte budget") is not
     met in the letter, but these channels carry control-plane messages only.
     LOW risk, no user-controlled unbounded producer identified statically.
3. `rust/apps/dsh-gpui/src/terminal.rs` (central-src copy):
   - line 137-141: vt100 parser created with `scrollback` line count from the
     host-reported terminal environment (line 285: `env.scrollback`, fallback 0).
     vt100 scrollback is line-count bounded — parity with oracle reference 3 in
     kind (count vs bytes+lines); the byte dimension is not enforced natively,
     but vt100 cells are fixed-size per line so a line bound implies a byte bound
     proportional to cols — acceptable parity.
   - line 188-214: styled capture walks the bounded retained buffer only.
4. `rust/apps/dsh-gpui/src/launch.rs` (central-src copy):
   - line 24: QUIT_DEADLINE 21 s bounding host teardown — supervised child
     lifetime, matching the research doc's supervised-child release criterion.

## Static observations / risks to verify at runtime

- R1: Live-session window growth. Neither oracle nor Rust clone evicts the loaded
  window tail during a live session; both grow with session length while open.
  Parity, not a defect — but the runtime soak should quantify per-interaction
  growth to confirm it is proportional to content, not superlinear/leaky.
- R2: Transient-match retention without settlement retire (divergence from oracle
  reference 2). Bounded per context by 128 matches but matches carry full payload
  clones. Quantify in soak with streaming if the backend produces live chunks.
- R3: `gpui::list` row data residency — whole-window row vec retained. Expected;
  verify RSS growth per added turn is sublinear/linear-small and flat across
  repeated identical interactions after warmup (no leak).
- R4: GPUI/Zed-class retention risks cited in research (glyph caches, images):
  measurable only at runtime via idle-after-interaction RSS plateaus.

## Runtime plan (executed once fleet manifest appears)

1. Verify binary sha256/mtime against /Users/devin/dsh-fleet40-runtime/build-manifest.json.
2. Serialize GUI driving through /tmp/dsh40-ui-lock; launch dsh-gpui with isolated
   DSH_DESKTOP_INSTANCE_DIR/HOME-scoped profile temp dirs.
3. Sample process-tree RSS every 2 s with timestamps (rss-sampler.sh).
4. Interaction phases: idle baseline 60 s → composer typing soak → send-message
   soak (local echo) → sidebar toggle/new-session cycles → idle cool-down 60 s.
5. Attribute growth per phase; leak = monotonic growth during idle or repeated
   identical interaction cycles after warmup; regression = compare per-interaction
   cost against oracle mechanical expectations above.
