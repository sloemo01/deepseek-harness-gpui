# Exact static oracle comparison — central973e

Candidate source was read only through `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:path`; the mutable parent checkout was not used as evidence. Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Preview Notice copy/layout

- Oracle `packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:52-75` splits `welcomeBody` on `\n\n`, renders both paragraphs, and places a primary Continue action in the modal.
- Oracle `packages/client/ui-settings-models/src/client/OnboardingModal.module.css:1-14` uses `width: min(600px, 100%)`, `max-height: 100%`, and `overflow-y: auto` on content.
- Candidate `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:241-293` mechanically has `.max_w(px(600.))`, `.max_h_full()`, `.overflow_y_scroll()`, paragraph splitting, and the primary action. Exact copy literals all match (`static-analysis.json copy_compare`).
- The relevant candidate files `welcome_view.rs`, `copy.rs`, and `rust/apps/dsh/src/config.rs` are byte-identical to fleet54 central4e9c; `relevant-diff-fleet54-to-candidate.txt` is empty for those paths and for modal-integration matches in `main.rs`.

## Blocking modal keyboard/inert contract

- Oracle `OnboardingModal.tsx:26-50` sets the application root inert while mounted.
- Oracle `useModalLayer.ts:73-95` owns Escape/Tab traversal at the document modal layer.
- Candidate `welcome_view.rs:95-101` exposes `is_visible()` specifically so the shell can make the background inert, but exact candidate `main.rs` uses that method zero times (`static-analysis.json modal_behavior.rust_shell_is_visible_use_count = 0`).
- Candidate `main.rs:9340-9345` `shortcut_modal` reports account overlay/settings only and omits the welcome notice.
- Candidate `welcome_view.rs:110-115` attempts to focus the title during render; key handling is at `150-190`. This is unchanged from fleet54.

## Reduced motion

- Oracle `packages/client/ui-primitives/src/Modal.module.css:55-57` disables mask/dialog animation under `prefers-reduced-motion: reduce`.
- Candidate `welcome_view.rs:300-314` implements a conditional reduced-motion path, but exact candidate `rust/apps/dsh-gpui/src/main.rs:8650` hardcodes `reduce_motion: false`, so the conditional cannot follow the system preference.

## CLI version oracle

- Oracle `apps/cli/src/bin.ts:24-35` reads the runtime version before parsing; `apps/cli/src/args.ts:154` binds Commander `-V, --version`.
- Oracle tests: `apps/cli/tests/args.spec.ts:92-93` require shorthand `custom -V/--version` to print launcher version while tokens after the app boundary remain app args; `apps/cli/tests/built-bin.e2e.ts:644-652` requires project `.env` isolation.
- Candidate `rust/apps/dsh/src/config.rs:272` returns `Command::Version` for `-V|--version` before the app boundary and `rust/apps/dsh/src/main.rs:50` prints `dsh_runtime_version()`. The default runtime version implementation is `0.2.3-alpha.2` (`rust/crates/boot/app-boot/src/units/u093a/compatibility.rs:184-189`).
