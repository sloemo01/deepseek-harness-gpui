# WEB-UI-011 launch-blocking evidence

## account launcher unreachable
- Baseline: git grep HEAD render_menu finds only rust/crates/client/ui-settings-account/src/units/u152b/account.rs:185 definition; no shell call site
- Oracle/impact: SettingsRoot.tsx renders settings.launcher in the trigger row
## account shell overlay unreachable
- Baseline: git grep HEAD render_shell_overlay finds only README mention and rust/crates/client/ui-settings-account/src/units/u152b/onboarding.rs:56 definition; no root mount
- Oracle/impact: sign-in, sign-out, quota, platform and onboarding layers cannot appear
## Settings open edge never reaches AccountUi
- Baseline: git grep HEAD set_settings_open finds only rust/crates/client/ui-settings-account/src/units/u152b/mod.rs:168 definition
- Oracle/impact: AccountMenu.tsx lines 38-42 refreshes on false-to-true settingsOpen edge

Viewport: no runtime viewport was launched; evidence is exact static reachability at af0cacb860. f8938518b0 unavailable locally, so central-baseline status is stale-risk.
