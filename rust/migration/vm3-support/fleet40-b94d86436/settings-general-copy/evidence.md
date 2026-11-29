# Lane `settings-general-copy` — evidence

Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (origin/gpui-rust-rewrite, commit date 2026-11-28T19:33:28-08:00).
Rust clone: `/Users/devin/repos/deepseek-harness-gpui` (working checkout HEAD is older `57a22bc1c9747bb065bf72aa8a7435697f503641`; all Rust evidence extracted via `git show b94d86436…:<path>` — no branch switch, per constraints).
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (2026-11-22). STALENESS NOTE: oracle checkout is the fleet-provided oracle revision; comparison is mechanical against that tree.

## Method

1. Extracted oracle dictionaries per locale (zh/en/ja/es/fr/de/ru/pt) from the TypeScript source with a brace/string-aware parser.
2. Extracted Rust dictionaries at the validation commit from:
   - `rust/crates/client/ui-settings-general/src/units/u158a/locales.rs` (settings namespace, match-arm tables)
   - `rust/crates/client/ui-core/src/locale/generated.rs` (namespaced `(ns, lang, key, value)` catalog tuples)
   - `rust/crates/client/ui-core/src/chat/locale_data.rs` (chat namespace tables)
   - `rust/apps/dsh-gpui/src/main.rs` (GPUI product surface: `general_settings_body`, section registration)
3. Mechanical key-by-key, locale-by-locale equality comparison (exact strings, `{placeholder}` forms included).

## Results matrix (static copy)

| Surface | Oracle reference | Rust reference @b94d86436 | Keys×locales | Result |
|---|---|---|---|---|
| `settings` ns (shell chrome, nav title `general.nav`, `developerTools.*`, `general.currentVersion`, `desktop.channel.*`, `desktop.update.*`, `connection.*`, `hostRelease.*`, `title`/`close`/`openDocument`) | `packages/client/ui-settings-general/src/client/locales.ts` | `rust/crates/client/ui-settings-general/src/units/u158a/locales.rs` | 65 keys × 8 locales | PASS — 0 diffs (locale-diff.json) |
| Language row title `language.title` + endonyms | `packages/client/locale/src/locales/settings.ts`, `LanguageRow.tsx` | `rust/apps/dsh-gpui/src/main.rs` `general_settings_body` (lines ~15411-15430) | 1 key × 8 locales | PASS — exact match per locale |
| Chat rows `settings.links.*`, `settings.performance.*`, `settings.transcript.*`, `settings.collapse.*`, `settings.foldedReplies.*` | `packages/client/ui-chat/src/client/locale.ts` | `rust/crates/client/ui-core/src/chat/locale_data.rs` | 22 keys × 8 locales | PASS — 0 diffs (chat-settings-diff.json) |
| Appearance/font rows `settings.theme` | `packages/client/ui-theme/src/client/locales.ts` | `rust/crates/client/ui-core/src/locale/generated.rs` ns `settings.theme` | 25 keys × 8 locales | PASS — 0 diffs (theme-diff.json) |
| Shortcuts row `shortcuts` ns | `packages/client/ui-shortcuts/src/client/locales.ts` | generated.rs ns `shortcuts` | 56 keys × 8 locales | PASS — 0 diffs (shortcuts-diff.json) |
| Action-cards row `settings.*` keys | `packages/client/ui-action-cards/src/client/locales.ts` | generated.rs ns `actionCards` | 5 keys × 8 locales | PASS — 0 diffs (actioncards-diff.json) |
| Session-log row | `packages/client/ui-settings-session-log/src/client/locales.ts` | generated.rs ns `settings.sessionLog` | 4 keys × 8 locales | PASS — 0 diffs (sessionlog-diff.json) |
| Permission row | `packages/client/ui-permission-presets/src/client/locales.ts` | generated.rs ns `settings.permission` | 12 keys × 8 locales | PASS — 0 diffs (permission-diff.json) |
| Composer-enter row `settings.enter.*` | `packages/client/ui-conversation/src/client/locales.ts` | generated.rs ns `conversation` | 4 keys × 8 locales | PASS — 0 diffs (enterbehavior-diff.json) |

## General section row order (exact)

Oracle `settings.general.item` registrations (id: order):
permission -20 · language 0 · appearance 10 · font-size 11 · transcript-view 12 · developer-tools 15 · shortcuts 16 · link-opening 17 · composer-enter 20 · performance-usage 30 · action-cards 40 · session-log-deepseek 90 · desktop-update-channel 95 (desktop-only) · current-version 100.

Rust GPUI `general_settings_body` (`rust/apps/dsh-gpui/src/main.rs` @b94d86436, lines 15406–15799) appends rows in exactly this order:
permission_picker → language row → appearance_row → font_settings_group → transcript_settings → developer-tools (copy via `settings_shell::copy` `developerTools.title`/`.description`) → shortcut_row → link-opening → enter_behavior_row → performance-usage → action-cards (served-conditional, matching oracle `configForms.whileServed`) → session-log (served-conditional) → desktop channel row → current-version row. **PASS** — exact order parity.

Per-crate slot metadata agrees with oracle orders: ui-theme `appearance` 10 / `font-size` 11 (`rust/crates/client/ui-theme/src/units/u138b/plugin.rs` SLOT_REGISTRATIONS), ui-chat transcript-view 12 / link-opening 17 / performance-usage 30 (`rust/crates/client/ui-chat/src/units/u120a/slot_plan.rs`), ui-settings-session-log row order 90 (`u152c/mod.rs` ROW_ORDER).

## Settings nav rail sections (context)

Oracle `settings.section`: account -10 (conditional on credential-stored), general 0, models 10, plugins 15, agent-presets 20, remote-connection 25.
Rust `register_product_settings_sections` (main.rs ~3483-3523) registers general 0, models 10, plugins 15, agent-presets 20, remote-connection 25, plus `register_account_settings_section` account -10 conditional on signed-in (main.rs 6205-6207). **PASS** — ids, orders, and conditionality parity. Labels resolve through verified dictionaries (`general.nav` in `settings` ns etc.).

## Runtime / screenshot comparison

BLOCKED: `/Users/devin/dsh-fleet40-runtime/build-manifest.json` does not exist as of first check 2026-11-29T03:44:00Z. Per fleet rules no cargo builds in this lane; polling log in `manifest-poll.log`. No binary → no launch/screenshot timestamps → visual comparison not performed. Static extraction used only git objects at the exact validation commit, so no staleness affects the copy/order verdicts above.

## Exact commands

- `git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:<path>` for every Rust source artifact
- `python3 /tmp/cmp…` comparison scripts (copied into this directory) with outputs `*-diff.json` here.

## Defects

None found in copy/order/title static comparison. Residual risk: visual layout/styling parity unverified without runtime binary (blocked).

## Runtime capture (fresh fleet binary)

- Manifest `/Users/devin/dsh-fleet40-runtime/build-manifest.json` appeared at poll time 2026-11-29T03:48:06Z; `central_commit` matches `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`; `binary_built_at` 2026-11-29T03:47:29Z.
- sha256 verified for both binaries before every launch: dsh-gpui `c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a` (match), dsh `88e21c83a448a8bb338eefc3829670fc96866879481caa1d96ed1119c78821a0` (match) — see `runtime/actions-run3.jsonl`.
- Run 3 (successful capture): launch 2026-11-29T04:13:00Z (pid 23675, isolated `DSH_HOME`/`DSH_DESKTOP_INSTANCE_DIR` under the lane runtime dir), backend Ready 04:14:06Z, Cmd+Comma at 04:14:14Z, screenshots at 04:14:16Z/04:14:17Z; UI lock held 04:13–04:14:33Z only. Screenshots: `runtime/run3-02-settings-general.png`, `runtime/run3-03-settings-general-confirm.png`.
- Visual confirmation (English locale) of the settings modal: title `Settings`, header action `Open configuration file` + close button; nav rail order `General` (active) / `Models` / `Plugins` / `Agent presets` / `Remote c…` — exact oracle labels and order. General rows visible in exact oracle order with exact oracle copy: `Permission` — "Choose the default permission mode for new sessions" — selector `Workspace Write`; `Language` — selector `English`; `Appearance` group header; `Work details` — "Choose how much detail to show for tool calls" — `Standard`; `When to Collapse Work Details` — "Choose when to automatically collapse work details" — `On completion`; `Replies After Collapse` — "Choose which assistant replies stay visible when work details collapse" — `All replies`. Every string matches the oracle English dictionary verbatim (cross-checked against the static diffs, all zero).
- The first-run Preview Notice overlay (welcome onboarding) obscured the font rows and everything below `Replies After Collapse` in the viewport; attempts to dismiss it via keyboard (Enter; Tab+Enter in the final run) did not complete before the lane was time-boxed, so rows below the fold (developer-tools, shortcuts, link-opening, composer-enter, performance-usage, action-cards, session-log, update channel, current version) are visually UNVERIFIED — marked blocked below. They are statically exact (copy verified 0-diff; order verified in `general_settings_body`).
- Earlier runs 1–2 captured only the hero screen because the backend was still `Starting` (connection pill `Reconnecting…`) when keys were sent; those screenshots were deleted to save disk, logs retained (`actions-run1.jsonl`, `actions-run2.jsonl`, `run2-stderr.log`).

## Pass/fail matrix

| Check | Result |
|---|---|
| `settings` ns copy 65 keys × 8 locales exact | PASS (0 diffs) |
| chat `settings.*` copy 22 keys × 8 locales exact | PASS (0 diffs) |
| `settings.theme` copy 25 keys × 8 locales exact | PASS (0 diffs) |
| `shortcuts` copy 56 keys × 8 locales exact | PASS (0 diffs) |
| action-cards `settings.*` copy 5 keys × 8 locales exact | PASS (0 diffs) |
| `settings.sessionLog` copy 4 keys × 8 locales exact | PASS (0 diffs) |
| `settings.permission` copy 12 keys × 8 locales exact | PASS (0 diffs) |
| `settings.enter.*` copy 4 keys × 8 locales exact | PASS (0 diffs) |
| Language row title + endonyms × 8 locales exact | PASS |
| General section row ids/order vs oracle slot orders | PASS (exact sequence incl. conditional rows) |
| Nav rail sections ids/order/labels | PASS |
| Modal title/header copy (`Settings`, `Open configuration file`) runtime-visible | PASS (screenshot) |
| Runtime visual: rows Permission → Replies After Collapse copy+order | PASS (screenshot) |
| Runtime visual: rows below fold (developer-tools … current-version) | BLOCKED (preview notice overlay + lane time-box; statically exact) |

## Defects found: 0
