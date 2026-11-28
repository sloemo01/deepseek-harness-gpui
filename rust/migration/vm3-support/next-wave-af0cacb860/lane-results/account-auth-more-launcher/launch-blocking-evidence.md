# Account/auth/More launcher parity lane

Commit `ff4db4fad66b027650c3c5d972785f03339c963a` on `vm3rem3/account-auth-more-launcher` from baseline `af0cacb860`.

## Launch-blocking static evidence
- **account launcher never mounted** — baseline had pub fn render_menu in rust/crates/client/ui-settings-account/src/units/u152b/account.rs:185 but no call outside its definition; SettingsRoot.tsx oracle renders settings.launcher in trigger row.
- **login shell overlay never mounted** — baseline had pub fn render_shell_overlay in rust/crates/client/ui-settings-account/src/units/u152b/onboarding.rs:56 but no call outside definition, so sign-in dialog/onboarding surface could never appear.
- **sign-in start did not publish login visibility** — oracle index.ts start() publishes loginVisible:true and loginFailed:false before account.startSignIn; baseline Rust Pending::Start only emitted Command::Start.
- **authorization URL theme ignored** — oracle authorize-url.ts sets theme=light|dark on authorization URL; baseline Rust main.rs ignored Command dark and opened/copied raw URL.
- **contact action was a no-op** — oracle index.ts builds a contact URL and opens external; baseline Rust main.rs included AccountCommand::Contact in the no-op arm.
- **account settings row remained visible signed out** — oracle index.ts registers account section only when credential-stored and unregisters otherwise; baseline Rust browser_settings_manifest_rows/static rows showed account regardless.
- **account info external link incorrect** — oracle AccountSection.tsx uses new URL('/', state.links.usageUrl).href; baseline Rust stripped only literal /usage suffix.

## Validation
- rustfmt parse: PASS
- git diff --check: PASS
- static assertions: PASS (`verification.json`)
- cargo/runtime screenshots: not run because the earlier focused cargo attempt exhausted shared VM disk (`No space left on device`); broad builds were prohibited.
