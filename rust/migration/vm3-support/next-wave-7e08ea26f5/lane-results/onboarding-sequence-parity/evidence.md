# Evidence notes

## Oracle anchors

- `packages/client/ui-settings-general/src/client/SettingsRoot.tsx`: explicit requested step wins; automatic blank-Hero step is first incomplete ordered step; completions reset when onboarding activation ends; first appearance closes the settings panel.
- `packages/client/ui-settings-models/src/client/index.ts`: native shell disables automatic credential onboarding and does not register the web-only welcome notice; `deepseek-official` remains order `0`.
- `packages/client/ui-settings-models/src/client/DeepSeekOnboardingDialog.tsx`: neither automatic nor explicit completes immediately; adapter-absent/unavailable completes; provider-ready completes unless explicit.
- `packages/client/ui-settings-account/src/client/DesktopOnboarding.tsx`: desktop page order is welcome, credit, purpose, process, done; office purpose completes directly, otherwise process is shown; back and skip are footer actions.
- `packages/client/ui-settings-account/src/client/onboarding-state.ts`: durable progress, serialized writes, completion writes chat preferences and developer tools before the progress done marker.
- `apps/desktop/src/welcome-backend.ts`: pre-workspace welcome reads login state and credential presence across official/configurable providers.

## Pre-fix Rust anchors

- `rust/apps/dsh-gpui/src/main.rs` at base `7e08ea26f5`: settings gestures fell through `_ => {}` for `OpenOnboarding`; no registry/coordinator/mounted onboarding entity existed; `UseApiKey` only opened Models settings; `render_shell_overlay` was absent.
- `rust/crates/client/ui-settings-general/src/units/u158a/stores.rs`: state machine and ordered registry existed and were unit-tested but unused by production.
- `rust/crates/client/ui-settings-models/src/units/u155c/onboarding.rs`: native credential step existed but was unused and had no completion event consumable by the shell.
- `rust/crates/client/ui-settings-account/src/units/u152c/onboarding.rs`: durable desktop onboarding controller exists but no production host bridge/effect driver exists in central main.

## Validation output summary

- settings-models check: finished successfully in 6.54s after dependency reuse.
- dsh-gpui check: finished successfully in 33.50s; warnings were pre-existing dead-code/unused/cfg warnings.
- settings-general onboarding tests: `onboarding_registry_projects_order_and_stable_equal_order_ties` and `shell_state_resolves_fallback_section_and_onboarding`, 2 passed.
