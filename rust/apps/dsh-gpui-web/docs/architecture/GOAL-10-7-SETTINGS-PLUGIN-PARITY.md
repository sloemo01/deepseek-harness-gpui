# Goal 10.7 settings and plugin-manager parity

Status as of 2026-12-09.

The comparison covers the oracle TypeScript web host from `/Users/devin/repos/dsh-oracle-node` and the native `dsh-web` host built from this branch. Backend probe captures are `/tmp/settings-oracle.json`, `/tmp/settings-native.json`, `/tmp/plugin-oracle.json`, and `/tmp/plugin-native.json`. Browser evidence is under `/tmp/oracle-*.png` and `/tmp/native-*.png`.

## Settings

| Scenario | Verdict | Evidence or cause |
|---|---|---|
| Every settings section opens | pass | General, Models, Plugins, Agent presets, and Remote connection open in both clients while signed out. Account is hidden in both while signed out. Evidence: `/tmp/oracle-settings-general.png`, `/tmp/oracle-settings-models.png`, `/tmp/oracle-plugins-loaded.png`, `/tmp/oracle-settings-presets.png`, `/tmp/oracle-settings-remote.png`, `/tmp/native-gpui-settings-general.png`, `/tmp/native-gpui-settings-models.png`, `/tmp/native-gpui-plugins.png`, `/tmp/native-gpui-settings-presets.png`, and `/tmp/native-gpui-settings-remote.png`. |
| A plugin `settings.section` slot renders | pass | The oracle fixture `apps/web/tests/fixtures/plugins/fixture-settings-section` shows the `Fixture settings` navigation row and `Settings content from the fixture` in both clients. Evidence: `/tmp/oracle-settings-fixture-section.png` and `/tmp/native-settings-fixture-section.png`. The native evidence was captured after restarting the host with the fixture installed; live-install navigation refresh was not isolated as a separate scenario. |
| Change a setting, restart, still set | pass | Dark appearance survived a browser client and host restart in both implementations. Evidence: `/tmp/oracle-after-restart-dark.png` and `/tmp/native-gpui-after-restart-dark.png`. The backend probes also wrote `bash-sandbox.timeoutMs=61000` and `ui-theme.fontSize=17`; both hosts still served those user values after restart. |

### Settings known gaps

- Native `settings/describe` does not yet reproduce the oracle's namespace revision shape exactly. In the restart probes the oracle reported revision `0` for `bash-sandbox` and `ui-theme` while still serving the user values; native reported revision `1` for both. The user-visible setting values and restart persistence match.
- Native persists a compact `state/settings.json`; the oracle alpha.2 runtime did not expose the same file shape in the probe home. The parity claim is therefore the served user value and visible persistence, not byte-level storage equality.
- `G10-TOOL-AND-CLIENT-PARITY.md` still lists market-plugin `configForms` and `settings.section` client-half gaps for `dsh-icon-switch`, `dsh-sound-notify`, `dsh-web-search-tavily-relay`, and the locale-visible `dsh-session-trash-90d` case. The simple oracle fixture proves the slot path only; it does not close those market-plugin rows.

## Plugin manager

The backend probe used local file fixtures because they are deterministic and exercise the same `pluginManager/*` mutation endpoints. Volatile paths, pnpm store locations, operation ids, timings, and object key order are not parity signals.

| Scenario | Verdict | Evidence or cause |
|---|---|---|
| Install from market | pass | A loopback market index and npm registry serving `pm-market-fixture@0.0.1` produced the same market search result, accepted registry inspect result, applied install, enabled active plugin row, and package `meta.title`/`meta.description` in both implementations. Evidence: `/tmp/market-oracle-result.json` and `/tmp/market-native-result.json`. |
| Install a bundle | pass | `pluginManager/installBundle` for `pm-fixture-addon` returned `stage=enable`, `target=pm-fixture-addon`, `enabled=true`, `changed=true`, `application=applied`, and `warnings=[]` in both implementations. The following bundle list row matched after path normalization. |
| Remove | pass | `pluginManager/removeBundle` returned `stage=remove`, `target=pm-fixture-addon`, `changed=true`, `application=applied`, and `warnings=[]` in both implementations; the following list was empty in both. |
| Disable and enable | pass | `pluginManager/setBundleEnabled` returned the same `enabled=false` and `enabled=true` applied results in both implementations, and the list rows carried the same enabled state. |
| Version-gated plugin shows the reason | pass | `pm-fixture-gated` failed with `error.code=incompatible-version`; both implementations returned the same runtime version `0.2.3-alpha.2`, requirement `{"engines.dsh":">=99.0.0"}`, rollback result `changed=false`, and empty following bundle list. |
| A plugin that throws in `apply` shows failed | pass | `pm-fixture-throw` returned `application=failed` with the same diagnostic `dsh: warning: 1 entry did not activate\npm-fixture-throw (pm-fixture-throw): Error: fixture apply exploded` in both implementations. Commit `df88f0244` fixed native inventory exposure: `pluginManager/listPlugins` now returns `fiberPhase="failed"` and `diagnostic="fixture apply exploded"`, and the Plugins page shows the oracle-style `Problem` tag (`/tmp/native-plugin-problem-fixed.png`). |

### Plugin-manager known gaps

- The market-install proof uses a loopback market index and registry fixture. It proves the market search/install/inventory path without claiming compatibility with every public registry or Git-sourced market package.
- Native plugin enablement proof uses local file fixtures. It does not prove update eligibility, Git-sourced market packages, or a market plugin's client configuration form.
- Two market wire shape differences remain without user-visible effect in the fixture: native `pluginMarket/setIndexes` returns explicit `value: null` where oracle omits `value`, and native omits empty market metadata maps (`labels`, `sortKeys`, `categories`) that oracle emits as empty objects.

## Focused checks run

- `cargo check --release --locked -p dsh-vendor-loader` passed after the loader inventory fix.
- `cargo test --release --locked -p dsh-vendor-loader inventory_failure_keeps_the_oracle_apply_error` passed.
- `cargo check --release --locked -p dsh-app-web` passed after the plugin-manager facade fix.
- `cargo build --release --locked -p dsh-app-web --bin dsh-web` passed after the package-metadata and credential persistence fixes.
- The loopback market probe proved `pm-market-fixture` active with oracle-matching `meta.title` through `pluginManager/listPlugins` in the native host.
