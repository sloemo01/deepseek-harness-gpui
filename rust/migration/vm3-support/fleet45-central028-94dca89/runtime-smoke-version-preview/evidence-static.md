# Static oracle comparison — exact candidate

Candidate: `94dca89161d346718661593dcac0d0b06be36273`. Its parents are exactly the fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` and visual-parity merge `028c2cb85b1ba5c96cf2d330b1a6189f4fbe397d` (`commit-metadata.txt`). All Rust source inspection used `git show 94dca89161d346718661593dcac0d0b06be36273:<path>` without switching branches. TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Mechanical drift check against fleet44

`static-analysis.json` records SHA-256 hashes of exact candidate files:

- `rust/apps/dsh/src/config.rs`: byte-identical to fleet44 candidate.
- `rust/apps/cli/src/units/u019a/args.rs`: byte-identical.
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs`: byte-identical.
- `rust/crates/client/ui-settings-models/src/units/u155c/copy.rs`: byte-identical.
- `rust/apps/dsh-gpui/src/main.rs` and `rust/crates/client/ui-core/src/layout/metrics.rs` changed, but their zero-context diff contains only additions (zero deletion lines). The additions are model-picker and empty/error-state support, not welcome layout/focus/version logic.
- `rust/Cargo.lock` has only six dependency-name additions; no GPUI dependency/version changed (`excerpts/cargo-lock-fleet44-to-fleet45.diff`).

Therefore the visual parity merge did not mechanically alter the implementation paths implicated by fleet44 RSVP-001 through RSVP-004.

## Copy/content oracle match

Machine comparison in `static-analysis.json` shows exact literal matches for English `welcomeTitle`, `welcomeBody` (including the embedded `\n\n` paragraph separator), `welcomeContinue`, and `welcomeError`.

Oracle refs:

- `packages/client/ui-settings-models/src/client/locales.ts:168-170` — Preview Notice title/body/Continue copy.
- `packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:57-75` — split body on `\n\n`, render every paragraph, then render primary Continue.
- `packages/client/ui-settings-models/src/client/OnboardingModal.module.css:1-33` — width `min(600px,100%)`, max-height 100%, padded content.
- `packages/client/ui-settings-models/src/client/WelcomeNotice.module.css:22-35` — right-aligned 120 px-minimum primary action.

Rust refs:

- `rust/crates/client/ui-settings-models/src/units/u155c/copy.rs:316-325` — exact copy.
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:241-293` — card max width 600, scroll container, paragraph split, primary button min width 120.

The source copy/render structure is present; the fleet44 defect concerns the GPUI layout/viewport result, not absent copy.

## Modal isolation oracle

Oracle refs:

- `packages/client/ui-settings-models/src/client/OnboardingModal.tsx:26-50` — application root is made inert and title can receive initial focus.
- `packages/client/ui-primitives/src/useModalLayer.ts:37-110` — top modal owns Tab/Escape, wraps focus within the dialog, and restores prior focus.
- `packages/client/ui-primitives/src/Modal.tsx:50-72` — body-portaled `role="dialog" aria-modal="true"` layer; backdrop/Escape route to the supplied close callback. `OnboardingModal` supplies a no-op close callback for implicit dismissal.

Rust refs:

- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:110-190` — intended focus save/title focus, Tab focuses the button, Enter/Space activates only when focused, Escape is prevented.
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:316-330` — overlay uses `.occlude()` and `.on_key_down(...)`.
- `rust/apps/dsh-gpui/src/main.rs:20877-20885` — the welcome entity is merely appended as another root child; no root-wide inert/disabling equivalent appears at the mount point. `welcome_view.rs:95-100` explicitly exposes `is_visible()` so the shell can make the background inert, but exact-candidate `git grep` finds no shell call to it (`excerpts/rust-welcome-inert-integration-grep.txt`).

## Motion oracle

Oracle `packages/client/ui-primitives/src/Modal.module.css:29-57` uses a normal 200 ms opacity enter animation and disables it under `@media (prefers-reduced-motion: reduce)`.

Rust matches normal motion constants (`rust/crates/client/ui-core/src/layout/metrics.rs:1-31`; `welcome_view.rs:300-314`) but the shell hardcodes `reduce_motion: false` at `rust/apps/dsh-gpui/src/main.rs:8400`. Thus reduced-motion users still receive the animation. This is a mechanical static oracle mismatch independent of runtime OS setting.

## `dsh --version` oracle

Oracle chain:

- `apps/cli/src/bin.ts:27-29` — obtains runtime version and passes it to `parseDshArgs`.
- `apps/cli/src/args.ts:146-155` — registers `.version(version, '-V, --version', 'output the version number')`.
- `packages/boot/app-boot/src/plugin-compatibility.ts:44-48` — reads app-boot package version.
- `packages/boot/app-boot/package.json:4` — exact version `0.2.3-alpha.2`.

Expected: exit 0 and stdout exactly `0.2.3-alpha.2\n`.

Exact candidate Rust:

- `rust/apps/dsh/Cargo.toml:1-10` — shipped binary package/path is `rust/apps/dsh`.
- `rust/apps/dsh/src/main.rs:25-49` — dispatch handles only Help/Serve/Plugin/DesktopHost.
- `rust/apps/dsh/src/config.rs:71-103` — no `-V`/`--version` arm; unknown leading flag falls through to `--profile <name> is required`.
- `rust/apps/cli/src/units/u019a/args.rs:208-262` contains correct version parsing, but `rust/apps/cli/Cargo.toml:1-8` is library package `dsh-app-cli`, not the shipped `dsh` binary.
