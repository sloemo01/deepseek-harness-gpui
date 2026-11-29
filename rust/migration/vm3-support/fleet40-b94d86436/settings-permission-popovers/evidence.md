# settings-permission-popovers validation evidence

Lane: `settings-permission-popovers`  
Central commit: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`), committer date `2026-11-28T19:33:28-08:00`  
Verdict: **fail** — 8 defects, 8 pass rows. Machine-readable result: `result.json`; matrix: `pass-fail-matrix.json`.

## Authority and freshness

- Rust authority is not the dirty/behind working tree. Exact central-commit files were extracted with `git show` into `central-src/`; no branch was switched and no product source was edited.
- Oracle source copies are in `oracle-src/`; oracle checkout head was `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`2026-11-22T16:50:28+08:00`).
- Manifest appeared at `/Users/devin/dsh-fleet40-runtime/build-manifest.json` with matching `central_commit` and `binary_built_at=2026-11-29T03:47:29Z`.
- Binary verification at `2026-11-29T03:49:06Z` (`binary-verification.json`):
  - `dsh-gpui` sha256 `c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a`, size/mtime/sha matched manifest.
  - `dsh` sha256 `88e21c83a448a8bb338eefc3829670fc96866879481caa1d96ed1119c78821a0`, size/mtime/sha matched manifest.
- Relevant launches: `2026-11-29T03:54:30Z` (backend Ready after adding only a minimal isolated runtime `package.json` in temp), `2026-11-29T03:56:58Z`, `2026-11-29T04:02:34Z`. Logs in `logs/`.
- Relevant screenshots:
  - `screenshots/settings-open-frontmost.png`, `2026-11-29T03:58:46Z`: Rust settings permission row.
  - `screenshots/settings-open-cg.png`, `2026-11-29T04:00:16Z`: Rust settings permission menu open.
  - `screenshots/settings-menu-after-outside-click.png`, `2026-11-29T04:00:29Z`: same menu still open after an outside pointer.
  - `screenshots/confirmation-menu-open-frontverified.png`, `2026-11-29T04:03:41Z`: repeat crisp menu-open capture.
- UI lock: see `logs/ui-lock.log`. The lane acquired `/tmp/dsh40-ui-lock` at `2026-11-29T03:52:45Z` after confirming the prior owner pid was gone, used it only while driving the GUI, then released it after stopping the app. A different lane owned the lock on the final check and was not disturbed.
- Temp scope `/tmp/dsh40-settings-permission-popovers` was deleted. Small copied evidence remains under this artifact directory only. No binaries, node_modules, target dirs, or isolated-home payload caches were copied into the artifact directory.

## Runtime limitations and honesty notes

Oracle runtime screenshots were not captured: prior oracle launch evidence showed missing built artifacts (`lib/typert.host.js`) and a Node engine mismatch, while dependency installs/builds are forbidden in this fleet. Therefore visual oracle comparison is mechanical source/copy comparison plus Rust screenshots, not a live side-by-side.

The Rust settings permission menu was captured open and was observed remaining open after an outside pointer. The synthetic outside point also hit the Light appearance control; it was still outside the permission menu/trigger, so oracle `Menu` would close on pointerdown. This does not invalidate the menu-non-dismissal observation, but it did mutate the isolated test profile's theme setting. That unrelated mutation was not counted as permission persistence evidence.

Attempts to complete the Full-access confirmation flow with synthetic clicks/keyboard were inconclusive because of activation/focus/click-through issues. No runtime pass/fail is claimed for final confirmation submission or permission persistence. The confirmation-modal mismatch is nevertheless decisive from exact static source comparison.

## Pass evidence summary

1. **Localized copy parity:** `compare-locales.cjs` mechanically extracted oracle TypeScript locale objects and Rust locale arrays. `locale-comparison.json` reports **232 compared / 232 pass / 0 fail**.
2. **Settings mutation wire shape:** Rust `permission_mutation_args` uses namespace `permission`, op `set`, path `["defaultPreset"]`, preset value, and `expectedRevision`; oracle `settings-store.ts:119-127` sends the same mutation with `view.revision`.
3. **Settings membership:** runtime menu shows exactly `Read Only`, `Workspace Write`, `Full access`; Auto is session-only. Static `permission-mod.rs` gates Auto confirmation only when `revision.is_none()`.
4. **Settings row layout:** central `view.rs:247-333` has the corrected row padding/border and 36px rounded settings selector; runtime baseline broadly matches.
5. **Unchanged selection:** `permission-mod.rs:243-249` returns `Choice::Unchanged` for current value, matching oracle `PermissionRow.tsx:80`.
6. **Session command path:** Rust submits `/permission <preset>` at `dsh-gpui-main.rs:5192-5227`; oracle `index.ts` submits `live.command(`/permission ${preset}`)`.
7. **Catalog freshness:** Rust `Directory` has generation/epoch fencing and invalidation counters, with refresh hookup in `main.rs:5075-5118`.
8. **Binary freshness:** verified as above.

## Defects

### SPP-D1 — `/permission` popupSelect decoration is not integrated in GPUI

Oracle `packages/client/ui-permission-presets/src/client/index.ts:186-201` registers a `command.decorate` for `permission` with `ui.kind: 'popupSelect'`, async options, and `onSelect` submission. Oracle popup options include detail copy at `index.ts:88-96`.

Rust `dsh-gpui-main.rs:10243-10263` treats input-bearing slash rows as textual claims or direct command execution. The app has no production `dsh-client-ui-commands` dependency (`logs/static-grep.log`). Impact: no oracle option popover, current selection, async loading/error/retry states, or popup risk confirmation.

Reproduction: open a session composer, type `/`, choose permission. Oracle opens a popup selector; Rust uses the raw command-token path.

### SPP-D2 — Permission menus do not dismiss on outside pointer

Oracle `Menu.tsx:369-382` closes on pointerdown outside anchor/list; oracle test `permission-select.client.spec.tsx:114-120` expects menuitems to disappear after `pointerDown(document.body)`.

Rust `permission-view.rs` has no outside/blur/mouse-down dismissal listener (`logs/static-grep.log`) and renders only an inline absolute panel at `view.rs:396-477`.

Runtime confirmation: compare `screenshots/settings-open-cg.png` (`04:00:16Z`) with `screenshots/settings-menu-after-outside-click.png` (`04:00:29Z`); the same menu rows remain open after the outside click.

### SPP-D3 — Risk confirmation is not the oracle modal

Oracle `PermissionRow.tsx:105-126` and `PermissionSelect.tsx:196-218` use `RiskConfirmation`; `RiskConfirmation.tsx:34-78` renders `Modal`; `Modal.tsx:59-90` body-portals a centered `aria-modal` dialog with mask, warning treatment, close button, and footer buttons.

Rust `permission-view.rs:479-561` instead constructs an inline `.absolute().bottom_full().left_0().w(350)` panel. It has no body portal, mask, centered dialog, warning icon, close button, modal role/focus trap, or oracle button layout. In settings it is also anchored upward even though the menu opens downward.

### SPP-D4 — Composer icons are generic/missing

Oracle `PermissionSelect.tsx:30-39` maps each preset to distinct trigger/menu glyphs and `PermissionSelect.tsx:107-122` includes those icons in rows.

Rust `permission-view.rs:335-353` uses `shield-outline` for every builtin trigger; rows at `view.rs:421-468` have no leading permission icon.

### SPP-D5 — Composer menu content/width mismatch

Oracle composer `PermissionSelect.tsx:107-122` menu entries are label/icon/badge rows, not long descriptions. The shared oracle Menu width is content-based within its CSS bounds.

Rust `permission-view.rs:396-477` fixes width to 260px and `view.rs:414-420,459-464` adds a long second-line description for every session preset. That detail copy belongs to oracle slash `popupSelect` rows (`index.ts:88-96`), not the composer chip Menu rows.

### SPP-D6 — Compact narrow-composer mode is never enabled

Oracle `PermissionSelect.module.css:87-97` hides the trigger label in containers up to 460px.

Rust always constructs session pickers with `compact: false` (`dsh-gpui-main.rs:5181-5185`, also initial `4453`); no measured composer width is fed into the picker.

### SPP-D7 — Settings write label is optimistic unlike oracle

Oracle settings store sets saving state but does not change `currentValue` until the revisioned mutation response is folded back (`settings-store.ts:105-145`); `PermissionRow.tsx:58-66` labels from `state.currentValue`.

Rust `permission-view.rs:292-295` uses `pending.preset` as the displayed selection before async settlement in `dsh-gpui-main.rs:5234-5290`, so slow/failed writes can display an unaccepted value.

### SPP-D8 — Settings error placement/copy differs

Oracle `PermissionRow.tsx:58-66` uses `state.error ?? description` as the row description and exposes the error in that row (`PermissionRow.tsx:91-101`).

Rust `dsh-gpui-main.rs:15450-15489` keeps the normal row and appends `settings_error` separately below, changing vertical rhythm and potentially duplicating normal description plus error.

## Cleanup / non-mutation attestation

- No product source files were edited.
- No commits, pushes, PRs, branch switches, cargo builds, dependency installs, broad tests, or worktrees were performed by this lane.
- Runtime temp dirs and helper binaries under `/tmp/dsh40-settings-permission-popovers` were deleted.
- Artifact directory contains source extracts, screenshots, logs, and JSON only (about 2.1 MiB).
