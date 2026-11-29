# boot-paint-regression — evidence

Lane: `boot-paint-regression`
Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (origin/gpui-rust-rewrite)
Artifact dir: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/boot-paint-regression`

## Freshness chain (verified)

| fact | value |
|---|---|
| central_commit (manifest) | b94d86436aaa20a324f00ddacd43788c1bc2ffb0 — matches target exactly |
| binary_built_at (manifest) | 2026-11-29T03:47:29Z |
| dsh-gpui sha256 measured | c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a — **exact match** with manifest |
| dsh-gpui mtime | 2026-11-29T03:47:29Z (Nov 28 19:47:29 local) — matches manifest |
| round-1 launch | 2026-11-29T04:06:00Z (19 min after build — fresh) |
| round-2 launch | 2026-11-29T04:18:31Z |
| screenshots | timestamps in timestamps.log, all within seconds of the driving events |
| staleness | none — binary built from the exact central commit, used < 35 min after build |

Exact commands: `run-validation.sh` / `run-validation2.sh` / `lock-and-run*.sh` in this directory
(argv: `/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui`, env `DSH_DESKTOP_INSTANCE_DIR` + `HOME` pointed
at isolated `/tmp/dsh40-boot-paint-profile`, since deleted). UI input driven by `ui-driver.swift`
(CoreGraphics CGEvents); window identity verified by `winid.swift` (window id 1383, bounds
x=160 y=190 w=1280 h=820 matching the launched process pid 29237).

## Verdict matrix

| # | check | result | evidence |
|---|---|---|---|
| 1 | Fresh binary == central commit | PASS | sha256/mtime match above |
| 2 | Launch of fresh binary, no crash at boot | PASS | both rounds, process alive through soak; `process-state.txt` |
| 3 | First paint fully composed, no blank/unpainted flash, no prepaint-before-paint of shell chrome | PASS | `r2-paint-early-3.png` (t≈1s): hero fully painted — sidebar, nav, workspaces, composer, traffic lights; round-1 `paint-early-2..5.png` identical. Oracle contract: `apps/desktop/src/main.ts:264-270` creates hidden, `:1385` shows only after composed — the Rust clone's first visible frame is equivalently complete |
| 4 | Window geometry / chrome parity | PASS | 1280×820 centered, traffic lights (16,18), sidebar vibrancy visible; oracle `main.ts:266-287`; Rust `ui-prelude/src/window.rs` (central-src extract) lines 63-74 |
| 5 | Panics during launch + hover/navigation soak | PASS — none | `gpui-stderr.log`, `gpui-stderr2.log` clean; only `backend Starting`/`backend Ready` lines |
| 6 | Hover soak over full window interior (10×10 grid sweep) | PASS | no crash, no visual corruption; `r2-after-hover.png` correct render |
| 7 | Preview notice (first-run modal) renders complete per oracle | **FAIL — defect D1** | `crop-r2-modal-full.png`: card clips after paragraph 1; second paragraph and the Continue button missing. Oracle `packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:56-77` renders both paragraphs (`welcomeBody` split on `\n\n`, locales.ts:169) + primary Continue button (`welcomeContinue`, locales.ts:170). Rust source implements both (`rust/crates/client/ui-settings-models/src/units/u155b/onboarding.rs:715-751`) but the painted card at 1280×820 clips them |
| 8 | Modal first paint compositing | **FAIL — defect D2** | `r2-settled.png` + `crop-settled-modal.png` (t≈5s, before any input): modal text at partial alpha interleaved with full-opacity composer placeholder text and workspace chip — overlapping garbled paint. t+11s (`r2-after-hover.png`) correct. Oracle `OnboardingModal.tsx`/`WelcomeNotice.module.css` has **no** fade/transition — modal appears atomically |
| 9 | Click/type navigation into composer | BLOCKED (inconclusive) | round-1 clicks targeted wrong coordinates (missed window); round-2 input correctly blocked by the blocking modal (oracle-consistent inert behavior), but because of D1 the modal could not be dismissed, so composer typing never became reachable |
| 10 | Backend boot reachability | PASS w/ observation | round 2 (warm home): `backend Starting` → `backend Ready` in stderr; workspace list populated reactively. Round 1 (cold isolated home): backend still `Starting` after 26 s — first-boot legacy-payload npm install (~720 MB node_modules) dominates; `Reconnecting…` badge visible meanwhile. Observation O1, owned as evidence for follow-up lanes |

## Defects

### D1 — Preview notice modal clips body and the acknowledge (Continue) button — no visible dismissal path
- Repro: launch fresh `dsh-gpui` with a profile whose welcome notice is unacknowledged, default 1280×820 window.
- Observed: modal card shows title + first paragraph only; card bottom edge closes immediately after
  `…gradually stabilize over time.` — second paragraph (`We look forward to exploring…`) and the primary
  Continue button are not painted within the card. See `crop-r2-modal-full.png` (full-resolution crop of
  `r2-after-hover.png`). The modal persisted through the entire soak (clicks on sidebar/composer correctly
  blocked); no visible way to acknowledge.
- Expected per oracle: full two-paragraph body and primary Continue button visible
  (`packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:56-77`,
  `OnboardingModal.module.css` `.content` padding 28px, width min(600px,100%)).
- Rust implementation note: `u155b/onboarding.rs:707-763` builds both paragraphs and the button in one
  flex-col body, so the defect is in modal layout/height constraint or scroll clipping inside
  `onboarding_modal(...)`, not missing content. Follow-up fix lane should check the modal container's
  max-height/overflow handling at 820 px window height.

### D2 — First paint of the preview notice composites incorrectly (partial-alpha text overlapping crisp hero content)
- Repro: same as D1; screenshot ~5 s after launch, before input.
- Observed: `crop-settled-modal.png` — the "Preview Notice" title/body render at low uniform alpha while
  the composer placeholder `Describe what you want to build…` and the workspace chip under it remain at
  full contrast; the texts interleave illegibly. By t+11 s the modal is correct (opaque card + dimmed
  backdrop). The oracle modal has no enter animation at all (no `transition`/`animation`/`@keyframes` in
  `WelcomeNotice.module.css`/`OnboardingModal.module.css`), so any multi-frame garbled overlap is a parity
  defect: either the Rust clone animates the modal in (oracle deviation) or it paints modal text before
  its card/backdrop (paint-ordering/prepaint defect).
- Note: uniform alpha suggests genuine runtime compositing, not a capture tearing artifact.

## Observations (not counted as defects)

- O1: cold-profile first boot: Host backend not ready within 26 s because legacy-plugin payload
  materialization runs npm install of ~720 MB into the fresh home (npm log exit 0 at ~04:06:05+,
  `backend Ready` never printed in round 1). Warm boot reaches Ready. UI shows `Reconnecting…` meanwhile.
  Belongs to boot-performance/first-run lanes; recorded here for completeness.
- O2: round-1 early screenshots (`paint-early-1.png`) show a frontmost window with `default-workspace`
  already populated while later frames show `Choose workspace`; most plausible explanation is fleet screen
  contention (another lane's warm-profile window was frontmost in that frame — windows are visually
  identical). Not evidence of a state regression; round-2 window identity was verified by pid-owned
  window id 1383.
- O3: fleet noise — during round 1 one mis-aimed click (screen coords 60,60) landed near another lane's
  window traffic-light area; no lane processes were harmed (all kept running). Round-2 coordinates were
  computed from the pid-verified window geometry.

## Cleanup status

- `/tmp/dsh40-boot-paint-profile` (isolated home incl. ~1 GB payload/node_modules) deleted after validation.
- No binaries, node_modules, or caches copied into the artifact dir (14 MB total, screenshots/logs/JSON/scripts only).
- My gpui processes (pids 18695, 29237) terminated; host children reaped (`pkill -f boot-paint-profile` — no survivors).
- UI lock `/tmp/dsh40-ui-lock` acquired only while driving, released after each round (round-1 release needed a
  manual fix at 04:06:35 because the owner file blocked `rmdir`; round-2 wrapper removes the owner file first).
- Two `dsh-gpui` pids (30152/30155) visible at cleanup time belong to lane `memory-base-light` — not mine, untouched.
