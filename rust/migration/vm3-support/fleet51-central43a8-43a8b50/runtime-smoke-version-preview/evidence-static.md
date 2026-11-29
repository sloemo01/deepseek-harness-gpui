# fleet51 runtime-smoke-version-preview static evidence

Exact candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: see `static-analysis.json`.

## Mechanical oracle comparison

- Preview copy: exact title/body/Continue/error literals match between `packages/client/ui-settings-models/src/client/locales.ts` and exact candidate `rust/crates/client/ui-settings-models/src/units/u155c/copy.rs` (`static-analysis.json copy_compare`).
- Layout: oracle `OnboardingModal.module.css` uses width `min(600px,100%)`, `max-height:100%`, and scrollable content. Exact candidate `welcome_view.rs:241-294` uses `.max_w(px(600.))`, `.max_h_full()`, `.overflow_hidden()`, and an inner `.overflow_y_scroll()` (`static-analysis.json layout`). This is structurally comparable on paper; runtime decides whether GPUI actually lays out the complete content.
- Keyboard/mouse: oracle `OnboardingModal.tsx:26-50` makes the app root inert and `useModalLayer.ts:45-112` owns Tab/Escape. Exact candidate `welcome_view.rs:150-190` handles Tab/Enter/Space/Escape and stops propagation, `welcome_view.rs:316-329` uses `.occlude()` and `.on_key_down(...)`, but `rust/apps/dsh-gpui/src/main.rs` has zero `is_visible()` consumers (`static-analysis.json modal_behavior.rust_shell_is_visible_use_count=0`) and `shortcut_modal` at `main.rs:9506-9511` still reports only account/settings overlays, not the welcome notice.
- Reduced motion: oracle `Modal.module.css:55-57` disables modal animation under `prefers-reduced-motion: reduce`. Exact candidate `welcome_view.rs:300-314` implements a conditional, but `rust/apps/dsh-gpui/src/main.rs:8822` still hardcodes `reduce_motion: false`; the unit integration contract at `u155c/README.md:10` explicitly requires the system reduced-motion setting. This remains a mechanically decisive residual mismatch independent of OS runtime state.
- Version: oracle `apps/cli/src/bin.ts:27-29` reads `getDshRuntimeVersion()` and `args.ts:154` registers `-V, --version`; `packages/boot/app-boot/package.json:4` is `0.2.3-alpha.2`. Exact candidate shipped binary path `rust/apps/dsh/src/config.rs:272` now parses `-V`/`--version` in launcher position and `rust/apps/dsh/src/main.rs:48-50` prints `dsh_runtime_version()`. Static mismatch from fleet45/fleet47 is therefore fixed in source; runtime verifies exact stdout/exit.
- Blob continuity: `welcome_view.rs` and `copy.rs` are byte-identical to fleet45; `main.rs`, `dsh/src/config.rs`, and `dsh/src/main.rs` changed (`commit-metadata.txt`, `static-analysis.json blob_continuity`). Therefore older runtime conclusions are not copied forward without fresh runtime evidence.
