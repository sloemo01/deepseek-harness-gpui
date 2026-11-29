# fleet54 settings/chat-effects/popovers validation evidence

Lane: `settings-chat-effects-popovers`  
Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (`gpui-rust-rewrite` direct central snapshot)  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T11:38:18Z  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/settings-chat-effects-popovers`

## Method and freshness

* Product source was not edited. Rust evidence was read through immutable objects of the form `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>`; oracle evidence was read through `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>`.
* `runtime/binary-verification.json` records `/Users/devin/dsh-fleet54-runtime/build-manifest.json`, exact candidate match, binary build time `2026-11-29T11:33:17.537254+00:00`, and sha256/size verification for both binaries. Both hashes match the manifest.
* Runtime GUI validation was **blocked**, not skipped silently: `runtime/runtime-observations.json` records that `/tmp/dsh54-runtime-lock` was owned by another fleet54 lane at the validation attempt. This lane never launched `dsh`/`dsh-gpui`, never drove the GUI, and took no screenshots. All behavioral conclusions below are exact-candidate static evidence.
* Temporary extraction `/tmp/dsh54-settings-main.rs` was used only for line inspection and is outside artifacts; it is removed at cleanup.

## Copy/order mechanical results

* `copy-diff-summary.json`: chat settings, theme, shortcuts, action cards, session log, permission settings, permission access popup, and Enter behavior all have **0 direct copy diffs** across en/zh/ja/es/fr/de/ru/pt.
* `locale-diff.json`: Settings General still has **40 direct copy diffs**. Every locale has the same five rust-only keys: `general.group.general`, `general.group.display`, `general.group.interaction`, `general.group.data`, `general.group.updates` (example English values: Preferences, Chat experience, Interaction and shortcuts, Data management, Version and updates).
* `row-order.json`: candidate inserts those non-oracle headings and visually orders groups as language/appearance/font, then permission/transcript/action-cards/developer-tools/performance, then Enter/link/shortcuts, then session log/update rows. Oracle slot order is permission(-20), language(0), appearance(10), font(11), transcript(12), developer tools(15), shortcuts(16), link opening(17), Enter(20), performance(30), action cards(40), session log(90), update channel(95), version(100).

## Principal exact-candidate probes

`static/defect-probes.json` records all true/false probes. Key exact references:

* `rust/apps/dsh-gpui/src/main.rs:7600-7618` and `7712-7735` parse transcript view/collapse/folded settings only into the Settings row entity.
* `rust/apps/dsh-gpui/src/main.rs:19785-19830` builds production transcript rows without those settings; `20009-20090` disclosure state is manual/turn-fact based. `rust/crates/client/ui-chat/src/units/u115a/view.rs:151-181,1803-1845` contains a policy-aware renderer, but exact scoped grep (`logs/exact-git-grep.json`) finds no production shell reference to `render_chat`/`ChatChrome`.
* `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1879-1880` hardcodes user text at 14/22; `1924-1926` hardcodes the assistant outer row at 14/24 and calls `markdown_document(text, None, cx)`.
* `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:45-54` gives inline code only a background highlight; fenced blocks partially use configured code typography at `234-260`. Primitive fallback remains hardcoded monospace in `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:686,741,1041`.
* `rust/apps/dsh-gpui/src/main.rs:7895-7908` uses `.split(',').next()` for configured font families, dropping fallback families.
* `rust/apps/dsh-gpui/src/main.rs:5912-5950` transcript and Enter writes still use positional `settings/mutate` RPCs without a revision. `7745-7757` is a revisioned named helper, but those writers bypass it. Link/performance click handlers at `18138-18148` and `18175-18186` persist immediately without optimistic shared-value publication; the composer reads authoritative `busyEnter` at `18956`.
* Exact scoped grep finds no `popupSelect` or `command.decorate` implementation for `/permission`.
* Permission compact mode remains unreachable because construction/projection pass `compact: false` at `rust/apps/dsh-gpui/src/main.rs:5987-5991,6803-6810`. Permission settings errors are appended in a separate child below the picker at `17908-17946` rather than replacing the oracle row description (`packages/client/ui-permission-presets/src/client/PermissionRow.tsx:58-72`).
* `rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:165-228` focuses the same picker handle for the confirmation; `447-540` has menu key handling/outside dismissal, but no oracle modal focus containment/restoration equivalent to `packages/client/ui-primitives/src/useModalLayer.ts:62-110`.
* Link opening and performance rows are still click-to-cycle buttons (`rust/apps/dsh-gpui/src/main.rs:17192-17218,18118-18190`) rather than oracle option menus (`packages/client/ui-chat/src/client/settings/PreferenceRow.tsx:19-56`, `LinkOpeningRow.tsx:35-45`, `PerformanceUsageRow.tsx:37-44`).
* Language is mouse-only in `rust/apps/dsh-gpui/src/main.rs:17949-18043`; transcript selectors have click/focus but no key handler in `rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs:164-263`; Enter behavior has track_focus/click but no key handler or outside-dismissal in `rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs:95-180`.
* Font-family rows remain static value/placeholder containers in `rust/crates/client/ui-theme/src/units/u138a/rows.rs:256-315` instead of editable/normalizing inputs (`packages/client/ui-theme/src/client/FontFamilyRow.tsx:35-64`).

## Defect disposition

`defects.json` contains 19 open defects (`F54-SCE-D1` through `F54-SCE-D19`), each with reproduction steps, oracle refs, exact candidate refs, and severity. Disposition relative to fleet53:

* No scoped fleet45/fleet50/fleet51 defect is fixed at exact candidate `4e9cc501`.
* Most scoped crate blobs are byte-identical to fleet53 (`static/scoped-blob-equality.json`). `rust/apps/dsh-gpui/src/main.rs` changed for other post-fleet53 product surfaces, but the scoped settings/chat/popover semantics above remain materially unchanged; line anchors were therefore reverified rather than copied.
* D4/D5/D7/D11 remain “changed-but-residual” in the same sense as fleet53: partial prior remediation exists, but the user-visible oracle effect is still incomplete.
* No new scoped static regression was found in this lane.

## Passing/clean checks

* Exact manifest candidate and binary sha256/size verification passed.
* Copy parity is clean for all scoped dictionaries except Settings General.
* Appearance/theme/font persistence helper is revisioned and applies the local theme snapshot (`rust/apps/dsh-gpui/src/main.rs:7745-7757,7987-7995`).
* Permission picker glyph/menu row structure and menu outside-dismissal remain present statically.
* Verbose mode still omits the folded-replies selector as in the oracle.

See `pass-fail-matrix.json` for the machine-readable matrix and `commands.txt` for exact command classes used.
