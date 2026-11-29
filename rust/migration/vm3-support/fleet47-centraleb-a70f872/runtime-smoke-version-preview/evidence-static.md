# Static oracle comparison — runtime-smoke-version-preview

Candidate under test: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (all Rust excerpts below use `git show <candidate>:<path>`).
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Preview notice content/layout

Mechanical matches:

- Copy is exact. Rust `rust/crates/client/ui-settings-models/src/units/u155c/copy.rs:316-325` and oracle `packages/client/ui-settings-models/src/client/locales.ts:168-171` carry the same title, two `\n\n`-separated body paragraphs, Continue label, and error label (`static-analysis.json` `welcome_copy_exact=true`).
- Oracle renders every paragraph and then the primary Continue action (`WelcomeNotice.tsx:57-75`). Rust splits `body.split("\n\n")`, renders every paragraph, and appends the button row (`welcome_view.rs:272-293`).
- Oracle dialog width/max-height/padding contract is width `min(600px,100%)`, max-height 100%, scrollable content with 28px padding/24px narrow (`OnboardingModal.module.css:1-33`). Rust uses `.max_w(px(600.))`, `.max_h_full()`, `.overflow_y_scroll()`, and `.p(px(if narrow { 24. } else { 28. }))` (`welcome_view.rs:241-261`).
- Oracle action row is end-aligned with 24px top margin and a minimum 120px primary (`WelcomeNotice.module.css:22-35`). Rust uses `.justify_end().mt(px(24.))` and `.min_w(px(120.))` (`welcome_view.rs:218,293`).

Important caveat: `welcome_view.rs` is byte-identical to fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273`. Therefore fleet45 RSVP-001/RSVP-002 cannot be closed from source alone; only fresh exact-candidate runtime evidence can distinguish a fixed host/layout integration from a residual defect.

## Blocking/atomic modal semantics

Oracle:

- `OnboardingModal.tsx:26-32` sets the application root inert while mounted and restores the prior value on unmount.
- `useModalLayer.ts:37-110` owns Tab/Escape traversal in the top modal and restores prior focus.
- `WelcomeNotice.tsx:59-75` uses that blocking modal with title focus.

Rust exact candidate:

- `welcome_view.rs:95-101` exposes `is_visible()` with a comment that the shell can make the background inert.
- Mechanical grep of exact-candidate `rust/apps/dsh-gpui/src/main.rs` finds no use of `WelcomeNotice::is_visible()` (`static-analysis.json` `shell_uses_welcome_is_visible=false`).
- `main.rs:9282-9287` computes shell shortcut modal exclusion only for account overlays and settings; it does not treat the welcome onboarding overlay as modal.
- The root captures all key input before normal bubble dispatch at `main.rs:20830` and dispatches shortcuts at `main.rs:9316-9378`.
- The overlay itself occludes pointer input and prevents Escape/Tab default handling (`welcome_view.rs:150-190,316-329`), but this is not the oracle's complete application-root inertness/modal-layer contract.

## Reduced motion

Oracle `packages/client/ui-primitives/src/Modal.module.css:55-57` removes mask/dialog animation under `prefers-reduced-motion: reduce`.

Rust exact candidate still passes `reduce_motion: false` unconditionally at `rust/apps/dsh-gpui/src/main.rs:8593-8601`; `welcome_view.rs:300-314` therefore always selects the opacity animation path in the shipped shell. This is a static residual mismatch independent of runtime sampling.

## `dsh --version`

Oracle:

- `apps/cli/src/bin.ts:27-29` obtains the runtime version and parses argv.
- `apps/cli/src/args.ts:146-155` registers `-V, --version` to output the version.
- `packages/boot/app-boot/package.json:4` is `0.2.3-alpha.2`.
- `packages/boot/app-boot/src/plugin-compatibility.ts:44-48` reads that exact package version.

Rust exact candidate:

- The shipped `rust/apps/dsh` binary package is version `0.0.0` (`rust/apps/dsh/Cargo.toml:1-10`).
- `rust/apps/dsh/src/main.rs:25-49` dispatches only Help/Serve/Plugin/DesktopHost.
- `rust/apps/dsh/src/config.rs:71-116` has no `--version` arm and otherwise requires a profile.
- A separate unshipped parser `rust/apps/cli/src/units/u019a/args.rs:205-275` does recognize `--version`, but the shipped `rust/apps/dsh` parser does not use it.
