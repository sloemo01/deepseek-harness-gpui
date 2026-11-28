# Settings/More parity validation — complete inventory support

Baseline inspected: `gpui-rust-rewrite` at `4e26708c6b` in `/Users/devin/repos/deepseek-harness-gpui`; oracle inventoried first from `/Users/devin/repos/deepseek-harness`. This is read-only validation support: no production scope, manifest, ownership file, tool, or oracle file was edited.

## Executive summary

Inventory contains 118 oracle surfaces across 9 categories; every row is defective or unvalidated in the shipped native runtime. Coverage statuses: divergent-unintegrated=13, library-partial-unintegrated=52, missing-placeholder=19, missing-runtime=34. Defect register: 33 defects (15 critical, 17 high, 1 medium).

The decisive finding is not subtle partial drift: **`rust/apps/dsh-gpui` has no Settings or More product surface wired at all**. Its manifest (`rust/apps/dsh-gpui/Cargo.toml:12-16`) depends only on `dsh-ui-prelude`, `gpui`, `dsh-host`, and `tokio`; `main.rs:23-33` declares only sidebar/session/composer actions and `main.rs:873-879` binds no `settings.open` key. Several substantial feature libraries exist under `rust/crates/client`, but they are unmounted, often adapter-only, and sometimes explicitly placeholders. Consequently user-visible parity is effectively zero even where conversion units are strong.

## Counts by inventory category

- `cross-cutting`: 8 rows
- `more`: 20 rows
- `settings-account`: 12 rows
- `settings-agent-presets`: 8 rows
- `settings-general`: 19 rows
- `settings-models`: 15 rows
- `settings-plugins`: 18 rows
- `settings-remote-connection`: 6 rows
- `settings-shell`: 12 rows

## Coverage status counts

- `divergent-unintegrated`: 13 rows
- `library-partial-unintegrated`: 52 rows
- `missing-placeholder`: 19 rows
- `missing-runtime`: 34 rows

## Highest-risk defects

1. **DSH-PAR-001 — critical runtime absence.** No native dependency or mount path reaches Settings, account, models, presets, plugins, remote connection, automation, or dynamic More composition.
2. **DSH-PAR-011/013/016/019/024 — assigned production scopes are placeholders.** Exact placeholder evidence includes `ui-settings-models/u150a/mod.rs:3`, `ui-settings-account/u152a/mod.rs:3`, `ui-plugin-manager/u151a/mod.rs:3`, `remote-connection/u134a/mod.rs:3`, and `ui-schedule/u148a/mod.rs:3`.
3. **DSH-PAR-012 — Models is not a page.** `u155b`/`u155c` contain significant editor/controller pieces, but their own READMEs make Host bindings, schema/credential adapters, overlays and composition integration external; the assigned target is placeholder.
4. **DSH-PAR-017 — Plugins page is unassembled.** `u153b/README.md` explicitly states that page/More routes and renderer still need the layout owner, filtering, highlight, artwork, install-dialog focus/IME/Escape and visual states.
5. **DSH-PAR-020/021/022/024 — More surfaces are missing or visibly divergent.** Sidebar More iterates all panels rather than oracle unpinned rows and omits Browse/Create footer composition; conversation and automation scopes are placeholders.
6. **DSH-PAR-028/029/030 — cross-cutting interaction guarantees are absent end to end.** Keyboard/focus/accessibility, revision-fenced persistence, destructive close locking, empty/loading/error states, and toast survival cannot currently be validated in the native product because there is no reachable surface.

## Artifact guide

- `parity-matrix.json` / `parity-matrix.csv`: 118 row-per-surface inventory. Each row includes oracle path/line/symbol, expected behavior, ownership, Rust evidence, coverage status, defect ids and TS2RUST relevance.
- `parity-defects.json`: 33 defects with severity, oracle/Rust evidence, crate, declared target scope, lane, validation oracle, and missing/placeholder/divergent classification.
- `ownership-map.json`: package-level migration lanes, support lanes, crates, declared target scopes, generated unit placeholder status and key oracle files used.
- `conversion-quality-notes.md`: TS2RUST/IR implications and conversion constructs that remain unhandled or risky.

## Method and limitations

Oracle inventory came first from shipped TypeScript package registrations and components. Rust evidence came from static reads of the baseline; no broad compile, workspace-wide cargo check, git mutation, or production edit was performed. A `library-partial-unintegrated` row means meaningful Rust code exists but does not constitute product parity because it is unreachable or missing required adapters/composition. The matrix intentionally includes dynamic extension points; static enumeration cannot prove future third-party forms, so parity must preserve the slot/factory/configForms machinery rather than hard-code today's list.
