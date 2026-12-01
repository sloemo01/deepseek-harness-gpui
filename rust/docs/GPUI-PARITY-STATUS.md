# GPUI parity status

Goal: `rust/apps/dsh-gpui-web` (GPUI web client) and `rust/apps/web` (dsh-web host) are an identical clone of the TS DSH Web UI and host.

Integration branch: `gpui-rust-rewrite`. Worker branches that were stopped mid-task and may hold partial commits: `gpui-parity-titles`, `gpui-parity-voice4`. Merge them only after the checks in the last section pass.

## Done
- Sidebar (phase 1). Chat header menus and the Trajectory tab (phase 2).
- Host serves `/api/session.export` and `/api/session.markdown`.
- Archive undo toast, and Unarchive on archived rows.
- Voice input:
  - The setup dialog covers the full viewport.
  - The mic shows on the hero composer.
  - Toggling the voice bundle applies live. Any other plugin change reports restart-required (`host-module`).
- Pairing toast has the success icon.
- Settings nav uses the active fill; the picker chevron is 12px.
- The custom plugin index is enabled by default in the Rust web profile, and its test passes.
- The host parses embedded plugin bundle YAML once per process. The three Plugins page calls take about 100 ms together.
- `rust/vendor/GPUI-WASM-PLAN.md` lists the local GPUI changes.

## Partially done
- **Phase 3, chat cards** (approval, question, plan, goal, todo, edited file): not all compared side by side.
- **Phase 4:** remaining activity rows and the turn footer. "Usage 11 tok" renders about 5px narrower than TS.
- **Phase 5, settings:**
  - In dark mode the nav active fill is slightly less blue than TS.
  - The pairing code has no letter spacing, because GPUI text has none.
  - Pairing Deny and the status poll were not compared against TS.
- **Phase 6, Plugins page first paint:** about 15 s. Host calls are now about 100 ms, so the cost is in transport or in the GPUI client. Still unfound.
- **Phase 7:** animations and keyboard shortcuts.
- **Title-plane diffs:** worker `gpui-parity-titles` stopped mid-task; branch state unknown.
- **Custom plugin index default (TS side):** not verified. `packages/experimental/plugin-market-bundle/cordis.patch.yml` disables plugin-market when `!ctx.get('profileContext')`.

## Not done
- **SenseVoice speech-to-text via sherpa-onnx.**
  - `rust/crates/experimental/speech-to-text-sensevoice` is a stub, and `rust/apps/web/src/speech.rs` reports unavailable.
  - In this cloud environment the proxy blocks huggingface.co and hf-mirror.com. GitHub release assets from `k2-fsa/sherpa-onnx` (tag `asr-models`) are reachable.
  - Make the model URL configurable and default it to the GitHub release.
  - Worker `gpui-parity-voice4` started this and was stopped; check that branch.
- **Voice input "Speak your thoughts" preview:** `docs/preview.svg`, referenced from DETAIL.md, must render in GPUI plugin detail like TS.
- **Never tested:** real voice recording, the "Go to setup" target, and the model download.
- **Syntax highlighting** in chat code blocks.
- **Phase 8:** full side-by-side parity pass and comparison video.

## Build and checks (run from `rust/`, with `CARGO_INCREMENTAL=0`)
- `cargo check -p dsh-app-web`
- `cargo check -p dsh-gpui-web --target wasm32-unknown-unknown`
- `cargo check -p dsh-gpui`
- `cargo test -p dsh-boot-app-boot`
- E2E smokes: composer-e2e (all flags), failure-e2e, ptc-e2e, child-parity.
