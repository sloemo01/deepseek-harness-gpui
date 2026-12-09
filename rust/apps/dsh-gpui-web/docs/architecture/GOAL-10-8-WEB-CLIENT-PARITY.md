# Goal 10.8 web-client parity

Status as of 2026-12-09.

The comparison uses the oracle React web client served by the alpha.2 oracle host and the native Rust/GPUI browser client served by `dsh-web` at `/gpui/`. The native root `/` is not the parity surface: `dsh-web` serves oracle React assets there when they are present, while `/gpui/` is the native client. The strict native application CSP is intentional and blocks the eval-dependent oracle client at `/`.

Build evidence:

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 cargo build --release --locked -p dsh-app-web --bin dsh-web
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 cargo run --release --locked -p dsh-gpui-web --bin dsh-gpui-web-build -- --profile dev --dist /tmp/dsh-web-real-dist
```

The wasm build completed and wrote `/tmp/dsh-web-real-dist/gpui` with a 171,853,884-byte dev wasm artifact. It reported `no plugin runtime at rust/../apps/web/dist-gpui-bridge; skipped`. The updated `gpui` files were copied over the packaged app's `Contents/Resources/web-dist/gpui` tree, deliberately preserving the packaged `plugin-runtime.html` and `plugin-surface.html` files that the wasm builder does not currently produce. A clean packaged dist therefore still needs an explicit plugin-runtime artifact check.

## Scenario table

| Scenario | Verdict | Evidence or cause |
|---|---|---|
| Home shell | pass with a declared native extension | The native GPUI home renders the same workspace/session shell as oracle. Native also shows Trash in an empty home; oracle alpha.2 does not because Trash/delete is a native-only product extension. Evidence: `/tmp/native-gpui-home-authed.png` and the oracle home captures. |
| Sessions list | pass | Both clients show the seeded `Ungrouped`/`Untitled` synthetic session row. Evidence: `/tmp/oracle-session-list-seeded.png` and `/tmp/native-session-list-seeded.png`. |
| Open a cold session | pass | Both clients open the same seeded two-turn transcript. Evidence: `/tmp/oracle-session-open.png` and `/tmp/native-session-open.png`. The exact host wire comparison for cold open is the passing `sessions.open.cold` row in `GOAL-10-6-SESSION-PARITY.md`. |
| Chat without a configured model credential | pass | Both clients show the missing-credential failure rather than a generic crash or blank composer. Evidence: `/tmp/oracle-chat-missing-key.png` and `/tmp/native-chat-missing-key.png`. |
| Settings sections in the web client | pass | The native GPUI web client renders the same visible signed-out settings sections as oracle; detailed evidence and revision caveats are in `GOAL-10-7-SETTINGS-PLUGIN-PARITY.md`. |
| Plugin `settings.section` in the web client | pass | The same oracle fixture renders `Fixture settings` and `Settings content from the fixture` in both browser clients. Evidence: `/tmp/oracle-settings-fixture-section.png` and `/tmp/native-settings-fixture-section.png`. |
| Plain prompt and streamed answer | pass | Both credentialed clients completed `Reply exactly: web-parity-ok` with the exact visible answer `web-parity-ok`; oracle also streamed through its visible `Deep diving` state before completion. Evidence: `/tmp/web10-plain-oracle-fixed-final.png` and `/tmp/web10-plain-native-fixed.png`. |
| Markdown | pass | Both clients visibly render the same bullets `alpha`/`beta`, a two-column table, and a fenced Rust code block containing `fn main() { println!("ok"); }`. Evidence: `/tmp/web10-markdown-oracle.png` and `/tmp/web10-markdown-native.png`. |
| Thinking block | pass | Both clients expose a visible `Think` row and live `Deep diving` state during a reasoning prompt. Evidence: `/tmp/oracle-thinking-expanded.png` and `/tmp/web10-native-stream-10.png`. |
| Model error and retry | pass | Both clients show `API key is invalid` for the bad-key turn, then complete the same-session retry with exact answer `retry-row-visible` after the host restarts with the corrected key. Native proof required durable browser-cookie signing credentials plus reopening the session-follow stream after Host reconnect; the probe captured two `session/prompt` requests in one session. Evidence: `/tmp/web10-retry-oracle-good.png` and `/tmp/web10-retry-native-good.png`. |
| Interrupt mid-stream | pass with input-method caveat | Both clients stop a running turn and show the stopped state. Oracle used its stop control; native required the documented Escape-Escape keyboard sequence because canvas mouse hit testing remains suspect. Evidence: `/tmp/oracle-interrupt-after-6000.png` and `/tmp/native-interrupt-esc-after-6000.png`. |
| Queue a second prompt while one runs | pass | Both clients show the queued row `Then reply exactly: queue-row-visible` while the first generation is still running. Evidence: `/tmp/web10-queue-oracle.png` and `/tmp/native-queue-noclick-after.png`. |
| Attachment | pass | Both clients upload `web10-attachment.txt`, read the content-addressed attachment copy with the file tool, and answer exactly `attachment-oracle-native-48271`. Evidence: `/tmp/web10-attachment-oracle.png` and `/tmp/web10-attachment-native-fixed.png`. |
| Product read tool success | pass | The direct read-tool prompt produced the same visible read-tool row and exact file contents in both clients. Evidence: `/tmp/web10-tool-oracle.png` and `/tmp/web10-tool-native.png`. |
| Tool error, timeout, permission, market tool, presentationMeta, and deferred-loading rows | backend verdict-covered | The packaged canonical tool matrix in `G10-TOOL-AND-CLIENT-PARITY.md` passes read error, bash timeout, bash approval allow/deny, todo write, `g9_good_echo`, `presentationMeta`, and deferred loading. Its one remaining mismatch is orchestrator-owned: market-plugin approval deny does not prompt in the mirrored JS path. |

## Known gaps and boundaries

- The native Trash row is a native-only extension, matching the native delete row documented as not comparable in goal 10.6.
- The browser evidence uses a dev-profile wasm artifact because that is the documented goal-10.8 build path, copied into the packaged web-dist tree before the live probes.
- The plugin runtime artifact was preserved from the packaged dist rather than copied afresh by the latest wasm build. This must be checked explicitly during goal-13 packaging.
- Native canvas mouse hit testing remains suspect: stop/session/plus clicks do not reliably activate visible controls even though keyboard input and the Escape-Escape interrupt path work. Queue evidence therefore preserves composer focus instead of clicking the canvas.
- The canonical backend tool matrix is not itself a rendered-card comparison; rendered detail panels remain only partially automated.
