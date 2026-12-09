# Goal 10.8 web-client parity

Status as of 2026-12-09.

The comparison uses the oracle React web client served by the alpha.2 oracle host and the native Rust/GPUI browser client served by `dsh-web` at `/gpui/`. The native root `/` is not the parity surface: `dsh-web` serves oracle React assets there when they are present, while `/gpui/` is the native client. The strict native application CSP is intentional and blocks the eval-dependent oracle client at `/`.

Build evidence:

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 cargo build --release --locked -p dsh-app-web --bin dsh-web
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 cargo run --release --locked -p dsh-gpui-web --bin dsh-gpui-web-build -- --profile dev --dist /tmp/dsh-web-real-dist
```

The wasm build completed and wrote `/tmp/dsh-web-real-dist/gpui` with a 171,920,077-byte dev wasm artifact. It reported `no plugin runtime at rust/../apps/web/dist-gpui-bridge; skipped`; the existing `plugin-runtime.html` already present in the dist directory remained in use. A clean packaged dist therefore still needs an explicit plugin-runtime artifact check.

## Scenario table

| Scenario | Verdict | Evidence or cause |
|---|---|---|
| Home shell | pass with a declared native extension | The native GPUI home renders the same workspace/session shell as oracle. Native also shows Trash in an empty home; oracle alpha.2 does not because Trash/delete is a native-only product extension. Evidence: `/tmp/native-gpui-home-authed.png` and the oracle home captures. |
| Sessions list | pass | Both clients show the seeded `Ungrouped`/`Untitled` synthetic session row. Evidence: `/tmp/oracle-session-list-seeded.png` and `/tmp/native-session-list-seeded.png`. |
| Open a cold session | pass | Both clients open the same seeded two-turn transcript. Evidence: `/tmp/oracle-session-open.png` and `/tmp/native-session-open.png`. The exact host wire comparison for cold open is the passing `sessions.open.cold` row in `GOAL-10-6-SESSION-PARITY.md`. |
| Chat without a configured model credential | pass | Both clients show the missing-credential failure rather than a generic crash or blank composer. Evidence: `/tmp/oracle-chat-missing-key.png` and `/tmp/native-chat-missing-key.png`. |
| Settings sections in the web client | pass | The native GPUI web client renders the same visible signed-out settings sections as oracle; detailed evidence and revision caveats are in `GOAL-10-7-SETTINGS-PLUGIN-PARITY.md`. |
| Plugin `settings.section` in the web client | pass | The same oracle fixture renders `Fixture settings` and `Settings content from the fixture` in both browser clients. Evidence: `/tmp/oracle-settings-fixture-section.png` and `/tmp/native-settings-fixture-section.png`. |
| Successful streaming chat, markdown, thinking, retry, interrupt, queue, and attachment rows | not proven | Neither comparison home has the default web-profile DeepSeek credential configured. `CMD_API_KEY` in the measurement tooling is a custom provider variable, not the default `DEEPSEEK_API_KEY` path, so the missing-credential row is the only chat row claimed here. |

## Known gaps and boundaries

- The native Trash row is a native-only extension, matching the native delete row documented as not comparable in goal 10.6.
- The browser evidence uses a dev-profile wasm artifact because that is the documented goal-10.8 build path. It is not a packaged proof by itself.
- The plugin runtime artifact was preserved in the existing dist rather than copied afresh by the latest wasm build. This must be checked explicitly during goal-13 packaging.
- No successful model streaming row is claimed. Claims about markdown, thinking, retry, interrupt, queueing, attachments, or live token rendering require a default-profile credential or a written fixture that drives the same client path.
