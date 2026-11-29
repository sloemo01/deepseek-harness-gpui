# fleet48 runtime-smoke-version-preview static evidence

Candidate inspected exclusively with `git show 95f4830e7a686e3877023d3e25579d64674e42f2:path`; the mutable checkout was not switched or edited. TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`dsh-v0.2.3-alpha.2`).

## Mechanical source identity versus fleet45 baseline

`static-analysis.json` records SHA-256 hashes of exact blob content:

- `rust/apps/dsh/src/config.rs`: byte-identical to fleet45 candidate.
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs`: byte-identical to fleet45 candidate.
- `rust/crates/client/ui-settings-models/src/units/u155c/copy.rs`: byte-identical to fleet45 candidate.
- `rust/crates/client/ui-core/src/layout/metrics.rs`: byte-identical to fleet45 candidate.
- `rust/apps/dsh-gpui/src/main.rs`: changed by integration, but the relevant Welcome mount still hardcodes `reduce_motion: false`; no shell use of `WelcomeNotice.is_visible()` was found.

## Preview copy/layout oracle comparison

Oracle refs:

- `packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:57-75`
- `packages/client/ui-settings-models/src/client/locales.ts:168-171`
- `packages/client/ui-settings-models/src/client/OnboardingModal.module.css:1-14`
- `packages/client/ui-settings-models/src/client/WelcomeNotice.module.css:22-35`

Exact candidate Rust refs:

- `rust/crates/client/ui-settings-models/src/units/u155c/copy.rs:316-325`
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:241-293`

Mechanical result: English `welcomeTitle`, `welcomeBody` (including the exact `\n\n` paragraph split), `welcomeContinue`, and `welcomeError` literals all match the oracle byte-for-semantically-decoded-string exactly (`static-analysis.json/copy_compare`). The Rust dialog structurally uses max width 600, max-height-full, hidden outer overflow, scrollable content, 28px padding at desktop width, paragraph splitting, and a right-aligned 120px-minimum primary button. Runtime rendering remains authoritative because fleet45/fleet47 showed a GPUI layout clipping defect despite this structure.

## Modal keyboard/inertness oracle comparison

Oracle refs:

- `packages/client/ui-settings-models/src/client/OnboardingModal.tsx:26-50` sets the application root `inert` while mounted.
- `packages/client/ui-primitives/src/useModalLayer.ts:49-110` owns Escape/Tab and focus restoration for the top modal.

Exact candidate Rust refs:

- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:95-101` exposes `is_visible()` specifically so the shell can make the background inert.
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:150-190` has local Tab/Enter/Escape handling and stops propagation when the overlay itself receives key events.
- `rust/apps/dsh-gpui/src/main.rs:9282-9287` `shortcut_modal()` reports account/settings overlays but omits the welcome overlay.
- `rust/apps/dsh-gpui/src/main.rs:20796-20831` keeps shell capture key handlers active at the root.
- Mechanical grep found no `WelcomeNotice.is_visible()` consumer in `rust/apps/dsh-gpui/src/main.rs`.

Static conclusion: keyboard isolation/inert-underlay mismatch remains present in source. Whether the exact integrated runtime still reproduces underlay activation is verified by fresh screenshots because wave integration can affect focus routing.

## Reduced motion oracle comparison

Oracle `packages/client/ui-primitives/src/Modal.module.css:55-57` disables mask/dialog animation under `prefers-reduced-motion: reduce`.

Exact candidate Rust `rust/apps/dsh-gpui/src/main.rs:8593-8601` constructs `WelcomeOverlay` with `reduce_motion: false`; `welcome_view.rs:300-314` therefore always chooses opacity animation. This is a static residual mismatch independent of OS runtime state.

## `dsh --version` oracle comparison

Oracle refs:

- `apps/cli/src/bin.ts:27-29` gets the runtime version before parsing.
- `apps/cli/src/args.ts:146-155` registers `-V, --version`.
- `packages/boot/app-boot/package.json:4` is version `0.2.3-alpha.2`.

Exact candidate shipped launcher refs:

- `rust/apps/dsh/Cargo.toml` names the shipped binary `dsh` at `src/main.rs`.
- `rust/apps/dsh/src/main.rs:25-48` matches only `config::Command::{Help,Serve,Plugin,DesktopHost}`.
- `rust/apps/dsh/src/config.rs:71-116` has no `--version` arm and otherwise errors with `--profile <name> is required`.

There is a separate `rust/apps/cli/src/units/u019a/args.rs:205-275` parser that does implement `--version`, but it is not the shipped `rust/apps/dsh` parser. Fresh runtime probe results are recorded separately under `logs/dsh-version.*`.
