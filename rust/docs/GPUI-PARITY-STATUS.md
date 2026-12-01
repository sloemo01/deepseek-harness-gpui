# GPUI parity status

Goal: `rust/apps/dsh-gpui-web` (GPUI web client) and `rust/apps/web` (dsh-web host) are an identical clone of the TS DSH Web UI and host.

Integration branch: `gpui-rust-rewrite`.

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
- **Title-plane diffs:** the Rust host logs a bare UUID for the title request's user message and selects the model's first supported reasoning effort, matching the TypeScript request. The full title-plane comparison remains open.
- **SenseVoice speech-to-text via sherpa-onnx:** the Rust host uses the GitHub `asr-models` release by default. Set `modelArchiveUrl` under the SenseVoice entry's `config` in the web backend profile's `cordis.patch.yml` to use a mirror of the pinned archive; this takes precedence over `DSH_SENSEVOICE_MODEL_ARCHIVE_URL`. The runtime selects the macOS universal2 or Linux x86-64 release. On Apple Silicon, preparation reported all 1,047,870,769 model archive bytes and transcribed the release's 7.15-second English fixture. Linux inference remains unverified.
- **Custom plugin index default (TS side):** not verified. `packages/experimental/plugin-market-bundle/cordis.patch.yml` disables plugin-market when `!ctx.get('profileContext')`.

## Not done
- **Voice input "Speak your thoughts" preview:** `docs/preview.svg`, referenced from DETAIL.md, must render in GPUI plugin detail like TS.
- **Voice input:** “Go to setup” opens the installed voice bundle's details in GPUI and TypeScript. Browser comparison and real microphone recording remain unverified.
- **Syntax highlighting** in chat code blocks.
- **Phase 8:** full side-by-side parity pass and comparison video.

## Build and checks (run from `rust/`, with `CARGO_INCREMENTAL=0`)
- `cargo check -p dsh-app-web`
- `cargo check -p dsh-gpui-web --target wasm32-unknown-unknown`
- `cargo check -p dsh-gpui`
- `cargo test -p dsh-boot-app-boot`
- E2E smokes: composer-e2e (all flags), failure-e2e, ptc-e2e, child-parity.
