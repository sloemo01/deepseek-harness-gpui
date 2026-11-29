# fleet55 runtime-smoke-version-preview evidence

Lane: `runtime-smoke-version-preview`  
Candidate/central commit: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
Oracle commit: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Status: **fail** — 4 classified open defects (`RSVP-001`, `RSVP-002`, `RSVP-003`, `RSVP-005`); `RSVP-004` remains fixed.

## Provenance and freshness

`build-manifest-copy.json` exact-matches the candidate. The final serialized runtime used only the manifest binaries:

- `dsh` sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`
- `dsh-gpui` sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`
- binary build time: `2026-11-29T12:16:25.255056+00:00`
- runtime lock owner: `logs/lock-owner.txt`, acquired `2026-11-29T12:50:32.862629Z`
- CLI probe: `2026-11-29T12:50:32.927855Z`
- GUI launch: `2026-11-29T12:50:32.940537Z`
- backend Ready: `2026-11-29T12:50:35.061545Z`
- settled capture after the 45s modal wait: `2026-11-29T12:51:23.956693Z`
- final capture: `2026-11-29T12:51:34.956265Z`
- lock released: `2026-11-29T12:51:36.020989Z`

The runtime window was exactly 1280x820 (`window-2268`). The process was alive after evidence collection and was then terminated under the harness cleanup path; no panic appeared in `logs/dsh-gpui.stderr.log`.

## Clean boot/paint

Pass for the narrow boot/paint row. `screenshots/00a-paint-early-aa.png` through `03-paint-early-d.png` show a stable painted shell and hero rather than a black frame, crash, or exception. Backend readiness occurred about 2.12s after launch. This pass does **not** offset the Preview Notice integration failure below.

## Preview Notice: current runtime result

**Fail — the Preview Notice never mounts.** Every `04w-*` capture through `04w-45s-waiting-preview-modal.png`, plus `04-settled-preview-modal.png`, shows the ordinary hero with “No sessions yet”. `modal-button-detection.json` records zero modal-mask fraction and no primary Continue control. Because no modal exists, there is no atomic modal layer, no visible notice content, no Continue acknowledgement path, and no meaningful Escape/backdrop dismissal path.

This is not a visual-heuristic-only claim: the same runtime left the sidebar at “No sessions yet” even at `screenshots/11-after-composer-probe.png`, and the small state excerpts in `runtime-state-excerpts/` record that automatic default-Workspace initialization did occur while the sessions directory still contained zero files. The transcribed workspace record shows initialization at `2026-11-29T12:50:34.430Z`; the UI was still sessionless roughly one minute later.

### Exact mechanical cause/oracle mismatch

Oracle `packages/client/ui-settings-general/src/client/SettingsRoot.tsx:145-153` activates onboarding when the session list is ready and the retained main Session is absent or blank (`main === undefined || main.blank`). It does not gate onboarding on successful creation/adoption of a startup Session.

Candidate `rust/apps/dsh-gpui/src/main.rs:8793-8804` first requires `runtime.sessions` to be `Some` before evaluating blank-hero onboarding. Candidate `main.rs:21347-21380` waits for workspace/session readiness, initializes a default Workspace, then creates/adopts a startup Session; only after that whole future succeeds does `main.rs:21429-21437` install `runtime.sessions`. Therefore a startup Session creation hang/failure completely suppresses the unacknowledged Preview Notice, unlike the oracle. Exact excerpts are in `excerpts/rust-main-onboarding-gating.txt`, `excerpts/rust-main-startup-session-gating.txt`, and `excerpts/oracle-SettingsRoot-onboarding.txt`.

This is **RSVP-005**, severity critical, classification **new** for fleet55 runtime. fleet54 evidence is used only as baseline; the current proof is the fresh exact-candidate run above.

## Prior-defect dispositions

- **RSVP-001 — residual, latent in this runtime.** The modal cannot be visually reached because RSVP-005 is worse. However `welcome_view.rs` and `copy.rs` are byte-identical to fleet54, and the relevant diff file is empty for those files. The same 1280x820 layout implementation that fleet54 showed clipping the second paragraph/Continue remains present. This is exact continuity evidence, not a copied runtime conclusion.
- **RSVP-002 — residual, latent in this runtime.** Exact static evidence still shows zero shell uses of `WelcomeNotice.is_visible()`, and `shortcut_modal` at `main.rs:9340-9345` omits the welcome notice. Oracle `OnboardingModal.tsx:26-50` uses root inertness and `useModalLayer.ts:73-95` owns modal keyboard traversal. Tab/Enter could not be executed inside a modal because RSVP-005 prevents mounting.
- **RSVP-003 — residual.** Exact candidate `main.rs:8650` hardcodes `reduce_motion: false`; oracle `Modal.module.css:55-57` disables animation under reduced motion.
- **RSVP-004 — fixed.** The fleet54 baseline said this shorthand/version issue was already fixed; the fresh exact candidate probes below continue to pass.
- **RSVP-005 — new.** First-boot Preview Notice absence due the onboarding/session-install gate described above.

## `dsh --version` oracle behavior

All fresh serialized CLI probes passed byte-exactly:

| probe | exit | stdout | stderr |
|---|---:|---|---|
| `dsh --version` | 0 | `0.2.3-alpha.2\n` | empty |
| `dsh -V` | 0 | `0.2.3-alpha.2\n` | empty |
| `dsh custom --version` | 0 | `0.2.3-alpha.2\n` | empty |
| `dsh --version` in a project with conflicting `.env` | 0 | `0.2.3-alpha.2\n` | empty |

Static oracle/candidate matching is in `static-analysis.json`: oracle Commander exposes `-V, --version`; candidate `rust/apps/dsh/src/config.rs:272` recognizes the flags before the app boundary and `rust/apps/dsh/src/main.rs:50` prints the runtime version.

## Harness validity notes

See `harness-corrections.md`. Directly relevant final facts:

1. The first artifact-path attempt produced valid exact CLI probes and a useful full-screen modal-absence observation, but its interaction coordinates were harness-invalid. It is quarantined under `invalid-attempt1-wrong-artifact-path/` and is not needed for the final conclusion.
2. Attempts to seed workspaces under the oracle storage-json envelope or the wrong state root were harness-invalid and are quarantined; they are not product evidence.
3. The final reported runtime was a true unseeded first boot using exact manifest binaries and the exact central source runtime layout. It acquired and released the fleet lock normally.
4. `DSH_WEB_STATE_DIR` was present in the final driver environment experimentally, but desktop backend state in this architecture was still observed under `project/desktop-backend`; the final product conclusion does not depend on the unused web-state seed. No seeded state is required for the true first-boot result.

## Machine-readable index

- `result.json` — final structured lane result
- `defects.json` — exact defect records and reproduction steps
- `pass-fail-matrix.json` — row-level pass/fail matrix
- `runtime-summary.json` — fresh binary, CLI, GUI, timing, hash evidence
- `runtime-capture-analysis.json` — capture hashes/timing groups
- `modal-button-detection.json` — modal/button heuristics
- `static-analysis.json` — exact static oracle comparison
- `logs/runtime-actions.jsonl` — exact runtime action/screenshot timeline
- `logs/lock-owner.txt` — lock ownership
- `runtime-state-excerpts/` — small observed workspace/session-state excerpts
- `screenshots/` — final exact-window runtime captures
