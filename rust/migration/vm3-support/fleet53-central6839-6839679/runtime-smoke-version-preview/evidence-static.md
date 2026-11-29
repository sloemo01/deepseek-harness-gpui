# Static oracle comparison — exact candidate 6839679c

Candidate inspected exclusively with `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; no branch switch or product-source edit. TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` at `/Users/devin/repos/deepseek-harness`.

## Continuity from earlier fleets

`commit-metadata.txt` and `static-continuity.json` record exact blob IDs. The two files implementing the notice (`welcome_view.rs`, `copy.rs`) are byte-identical across fleet45 `94dca89`, fleet52 `c9ff5b7`, and candidate `6839679`. The shell `main.rs` is unchanged from fleet52 to candidate. `rust/apps/dsh/src/config.rs` and `rust/apps/dsh/src/main.rs` are unchanged from fleet52 but differ from fleet45 because the version remediation landed before fleet52.

## Preview-notice oracle comparison

Machine output: `static-analysis.json`; exact excerpts: `rust-refs.txt`, `oracle-refs.txt`, and `excerpts/`.

- Copy: English `welcomeTitle`, both newline-separated `welcomeBody` paragraphs, `welcomeContinue`, and `welcomeError` are exact literal matches (`static-analysis.json copy_compare`). Oracle refs: `packages/client/ui-settings-models/src/client/locales.ts:168-171`; Rust refs: `rust/crates/client/ui-settings-models/src/units/u155c/copy.rs:316-325`.
- Content structure: oracle `WelcomeNotice.tsx:57-75` splits the body on `\n\n`, renders all paragraphs, then a primary Continue button. Rust `welcome_view.rs:272-293` likewise splits and renders the paragraphs and a 120 px minimum primary action.
- Layout: oracle `OnboardingModal.module.css:1-14` is `width:min(600px,100%)`, `max-height:100%`, padded scrollable content. Rust has superficially corresponding `.max_w(px(600.))`, `.max_h_full()`, and `.overflow_y_scroll()` at `welcome_view.rs:241-260`; runtime determines whether the GPUI layout outcome actually matches.
- Blocking behavior: oracle `OnboardingModal.tsx:26-50` sets the application root `inert`; `useModalLayer.ts:73-95` owns Tab/Escape focus traversal. Rust `welcome_view.rs:95-101` explicitly exposes `is_visible()` so the shell can make the background inert, and `u155c/README.md:10` requires the shell to keep the underlay inert. Exact-candidate `main.rs` has zero uses of `is_visible()` (`static-analysis.json modal_behavior.rust_shell_is_visible_use_count=0`), `shortcut_modal` only recognizes account/settings overlays at `main.rs:9506-9511`, and the welcome entity is appended as another root child at `main.rs:20959-20968`.
- Reduced motion: oracle `packages/client/ui-primitives/src/Modal.module.css:55-57` disables mask/dialog animation under `prefers-reduced-motion: reduce`; the Rust integration contract requires the system reduced-motion setting (`u155c/README.md:10`). Exact candidate `main.rs:8822` nevertheless hardcodes `reduce_motion: false`, so `welcome_view.rs:300-314` always chooses the opacity animation path.

## `dsh --version` oracle comparison

Oracle chain: `apps/cli/src/bin.ts:27-29` obtains `getDshRuntimeVersion()` and passes it to `parseDshArgs`; `apps/cli/src/args.ts:146-155` registers `-V, --version`; `packages/boot/app-boot/src/plugin-compatibility.ts:44-48` reads `packages/boot/app-boot/package.json`, whose version is `0.2.3-alpha.2`. The oracle built-bin acceptance at `apps/cli/tests/built-bin.e2e.ts:644-652` expects exit 0, exact stdout `0.2.3-alpha.2\n` after capture normalization, empty stderr, and no project `.env` load. `apps/cli/tests/args.spec.ts:92-96` also requires `custom -V/--version` to print the launcher version while `custom task --version` remains app-forwarded.

Exact candidate Rust now has the shipped-entrypoint parse arm at `rust/apps/dsh/src/config.rs:272`, prints through `rust/apps/dsh/src/main.rs:48-50`, and defaults to exactly `0.2.3-alpha.2` at `rust/crates/boot/app-boot/src/units/u093a/compatibility.rs:184-188`. This is the mechanical fix for fleet45 RSVP-004. Exact-byte runtime probes are in `runtime-summary.json` once the serialized runtime section completes.
