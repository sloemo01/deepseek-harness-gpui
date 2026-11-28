# onboarding-sequence-parity lane (SMP-003)

Branch: `vm3rem2/onboarding-sequence-parity`  
Commit: `c3d63f5a720101fdd35f288a0af0e1fb6c8678ef`  
Base: clean central `7e08ea26f5`  
Status: **partial production fix, validated**

## Verification result

SMP-003 is still present in clean central Rust. The ordered onboarding state machine and registry existed in `rust/crates/client/ui-settings-general/src/units/u158a/stores.rs`, but production GPUI did not own a registry, did not call `coordinate_onboarding`, did not handle `Gesture::OpenOnboarding`, did not mount `NativeDeepSeekOnboarding`, and did not mount the account shell overlay. The old defect therefore was not assumed; it was confirmed by static inspection against the TypeScript oracle.

Important oracle distinctions preserved by the fix:

1. Web `settings.onboarding` is an ordered coordinator. Explicit requests win over blank-Hero automatic selection; appearing onboarding closes the settings panel; completed automatic steps are remembered only while blank-Hero activation remains true and reset when it becomes inactive.
2. On native desktop the oracle suppresses the web-only welcome notice and automatic credential onboarding (`nativeShell` makes `automatic` false). Consequently this lane registers only the `deepseek-official` settings step in GPUI; automatic activation resolves it without showing a web-only step, while explicit API-key onboarding opens the credential editor.
3. Desktop account onboarding (`welcome -> credit -> purpose -> process -> done`) is a separate `shell.overlay` flow with durable resumable progress. It is not the same as the settings step registry.
4. Startup welcome before workspace is a third flow controlled by login/API-key presence.

## Production changes

- `rust/apps/dsh-gpui/src/main.rs`
  - added a production `SettingsOnboardingRegistry` and registered `deepseek-official` at order `0` (`main.rs:816`, `main.rs:1173-1174`);
  - derived blank-Hero activation from the ready session-list snapshot and the `mainView` retention record (`main.rs:5788-5808`);
  - called `SettingsShellState::coordinate_onboarding` during render and mounted `NativeDeepSeekOnboarding` for the selected step (`main.rs:5810-5845`);
  - handled `Gesture::OpenOnboarding` (`main.rs:1918-1921`);
  - routed non-model-onboarding `AccountCommand::UseApiKey` to explicit `deepseek-official` onboarding instead of merely opening Models settings (`main.rs:1768-1775`);
  - mounted `AccountUi::render_shell_overlay` at the shell root (`main.rs:5976-5978`).
- `rust/apps/dsh-gpui/src/settings_integrations.rs`
  - added `NativeModelListHost` (`settings_integrations.rs:385-431`), sharing the existing Models RPC adapter for discovery and using the workspace `TextSearchIndex` over model id/name for candidate search.
- `rust/crates/client/ui-settings-models/src/units/u155c/onboarding.rs`
  - added `NativeDeepSeekOnboardingComplete` event emission (`onboarding.rs:30`, `onboarding.rs:49`, `onboarding.rs:126-136`);
  - made native non-automatic/non-explicit mounting finish instead of hanging invisible (`onboarding.rs:150-157`);
  - exposed `finished()` so the shell can consume terminal decisions emitted before subscription attachment (`onboarding.rs:126-129`; consumed at `main.rs:5836-5843`).

## Validation

All validation used `CARGO_TARGET_DIR=/tmp/dsh2-onboarding-sequence-parity-target` and `CARGO_INCREMENTAL=0` for the successful runs:

- `cargo check -p dsh-client-ui-settings-models --manifest-path rust/Cargo.toml` — **passed**
- `cargo check -p dsh-gpui --manifest-path rust/Cargo.toml` — **passed** (31 pre-existing warnings)
- `cargo test -p dsh-client-ui-settings-general onboarding --manifest-path rust/Cargo.toml` — **passed**, 2 passed / 0 failed
- `rustfmt --edition 2024 --check` on the three touched files — **passed**
- `git diff --check` — **passed**
- `/tmp/dsh2-onboarding-sequence-parity-target` was removed after validation.

Earlier validation attempts without `CARGO_INCREMENTAL=0` failed only because the shared VM filled the disk before rustc could write rmeta/incremental artifacts. The successful final commands above are the validation signal.

## Residual seam / not claimed complete

This lane does **not** claim full SMP-003 parity for every onboarding surface. The remaining exact seam is central integration of the already implemented account onboarding persistence controller:

- instantiate and drive `rust/crates/client/ui-settings-account/src/units/u152c/onboarding.rs::Controller` in the GPUI shell;
- bridge `ReadApiKeyPresence`, `EnsureSettings`, `SaveChat`, `SetDeveloperTools`, and `SaveProgress` effects to Host credential/settings RPCs with revision-checked mutations;
- feed controller snapshots into `AccountUi::set_onboarding`, including retry/rollback and account-change reset behavior;
- implement or integrate the pre-workspace startup welcome gate using login state plus credential presence.

Until that seam is integrated, desktop skip/back/continue ordering and restart/resume persistence for `welcome -> credit -> purpose -> process -> done` remain incomplete. This lane intentionally did not invent a parallel persistence owner or copy the first-wave lane.
