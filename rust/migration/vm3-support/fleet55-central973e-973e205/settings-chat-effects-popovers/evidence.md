# fleet55 settings/chat-effects/popovers validation evidence

Lane: `settings-chat-effects-popovers`  
Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (`gpui-rust-rewrite` direct central snapshot)  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/settings-chat-effects-popovers`  
Generated: 2026-11-29T12:40Z

## Method and freshness

* Product source was not edited, committed, pushed, or branch-switched. Rust evidence was read through immutable objects of the form `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>`; oracle evidence was read through `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>`.
* `runtime/binary-verification.json` records the fleet55 manifest: candidate commit exact match, binary build time `2026-11-29T12:16:25.255056+00:00`, and sha256/size verification for both `dsh` and `dsh-gpui`. Both hashes and sizes match the manifest. Local file mtimes are `2026-11-29T04:14:39-0800` (`dsh-gpui`) and `2026-11-29T04:14:44-0800` (`dsh`); the manifest copy time is the freshness authority.
* Runtime GUI validation was initially blocked while `/tmp/dsh55-runtime-lock` was continuously owned by other fleet55 lanes (checks 12:20:36Z-12:31:59Z). This lane did not steal or remove those locks. When the lock became free, it acquired the lock at 12:33:34Z, launched the manifest-described exact `dsh-gpui` binary at 12:35:40Z in an isolated profile, captured Settings screenshots through about 12:38Z, terminated pid 51443, removed `/tmp/dsh55-settings-chat-effects-runtime`, and released the lock at about 12:39:50Z. `runtime/runtime-observations.json`, `runtime/launch.json`, `runtime/cleanup.json`, `runtime/window-metrics.txt`, and `screenshots/00-initial.png` through `08-enter-menu-after-enter.png` record the probe.
* Runtime corroboration: `01-settings-open.png`, `03-settings-scrolled-more.png`, and `05-interaction-settings.png` visibly show the non-oracle rust-only headings/order (`Preferences`, `Chat experience`, `Interaction and shortcuts`, `Data management`). `06-after-enter-selector-click.png` shows the Enter-behavior menu open after click; `07-enter-menu-after-down.png` is byte-identical to it after ArrowDown, and `08-enter-menu-after-enter.png` shows the menu closed with `Queue` still selected. Static source remains the authority for handler absence; runtime evidence corroborates but does not replace it.
* No binaries, node_modules, payload caches, target dirs, or runtime state were copied into artifacts. Temporary generator scripts and the isolated runtime profile were removed. The only large artifact files are the requested full-screen PNG evidence captures.

## fleet54-to-candidate scoped delta

`static/fleet54-scoped-blob-equality.json` shows every scoped crate file relevant to copy/popovers/appearance/permission rows is byte-identical to fleet54 except:

* `rust/apps/dsh-gpui/src/main.rs` changed, primarily for host event brokering, live permission/model settings, plugins/browser surfaces, and user questions (`static/main-fleet54-to-candidate.diff`).
* `rust/crates/client/ui-chat/src/units/u115a/transcript.rs` changed to add answered-question reply rows/bubbles (`static/transcript-fleet54-to-candidate.diff`).

Those changes were re-inspected rather than treated as fixes. The scoped settings composition, popover controls, permission view crate, theme rows, transcript preference row, Enter row, Markdown adapter, primitive Markdown, and locale/copy crates are materially or byte-identical for the defects below. The transcript typography/link-handler defect lines moved only because question-reply rows were inserted; the same fixed typography and `markdown_document(text, None, cx)` production behavior remain at current lines 1955-1973 and 2010-2018.

## Copy/order mechanical results

* `copy-diff-summary.json`: chat settings, theme, shortcuts, action cards, session log, permission settings, permission access popup, and Enter behavior all have **0 direct copy diffs** across en/zh/ja/es/fr/de/ru/pt.
* `locale-diff.json`: Settings General still has **40 direct copy diffs**. Every locale has the same five rust-only keys: `general.group.general`, `general.group.display`, `general.group.interaction`, `general.group.data`, `general.group.updates` (English: Preferences, Chat experience, Interaction and shortcuts, Data management, Version and updates).
* `row-order.json`: candidate inserts those non-oracle headings and visually orders groups as language/appearance/font, then permission/transcript/action-cards/developer-tools/performance, then Enter/link/shortcuts, then session log, then update rows. Oracle slot order is permission(-20), language(0), appearance(10), font(11), transcript(12), developer tools(15), shortcuts(16), link opening(17), Enter(20), performance(30), action cards(40), session log(90), update channel(95), version(100).

## Principal exact-candidate probes

`static/defect-probes.json` and `logs/exact-git-grep.json` record machine-readable probes. Key current references:

* `rust/apps/dsh-gpui/src/main.rs:7540-7580` and `7654-7680` parse transcript view/collapse/folded settings only into the Settings row. Production assembly at `19740-19762` uses browser rows, turn facts, and manual process state; `20005-20041` owns manual disclosure toggles. `main.rs:108-112` imports `u115a::transcript`; exact grep finds no production shell reference to `render_chat`/`ChatChrome`. The policy-aware library renderer still exists at `rust/crates/client/ui-chat/src/units/u115a/view.rs:151-181,1803-1845` but is unwired.
* `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1955-1973` hardcodes user attachment/bubble text at 14/22; `2010-2018` hardcodes the assistant outer row at 14/24 and calls `markdown_document(text, None, cx)`. Oracle user bubble typography is variable-driven (`packages/client/ui-primitives/src/UserMessageBubble.module.css:6-7`).
* `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:45-54` gives inline code inside inline flow only a background highlight; fenced blocks partially use configured code typography at `234-260`; top-level inline code at `370-375` uses code family but no configured code size. Primitive fallback remains hardcoded monospace/fixed in `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:686-688,741-743,1041-1042`.
* `rust/apps/dsh-gpui/src/main.rs:7840-7852` uses `.split(',').next()` for configured font families, dropping fallback families; `7855-7872` and `15401-15408` apply that single family.
* `rust/apps/dsh-gpui/src/main.rs:5863-5890` transcript and Enter writes still use positional `settings/mutate` RPCs without a revision. `7690-7701` is a revisioned named helper, but those writers bypass it. Link/performance click handlers at `18087-18098` and `18125-18136` persist without oracle-optimistic shared-value publication; the composer reads authoritative `busyEnter` at `18911`.
* Exact scoped grep finds no `popupSelect` or `command.decorate` implementation for `/permission`. The candidate only has the session picker writer at `main.rs:6913-6919` and generic command execution at `12129-12149`.
* Permission compact mode remains unreachable because construction/projection pass `compact: false` at `rust/apps/dsh-gpui/src/main.rs:5926-5932,6742-6749`. Permission settings errors are appended in a separate child below the picker at `17858-17895` rather than replacing the oracle row description (`packages/client/ui-permission-presets/src/client/PermissionRow.tsx:64-71`).
* `rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:165-228` focuses the same picker handle for confirmation; `231-293,447-492` has focusable controls/menu keys, but no oracle modal focus containment/restoration equivalent to `packages/client/ui-primitives/src/useModalLayer.ts:62-110`; overlay structure is `593-799`.
* Link opening and performance rows are still click-to-cycle buttons (`rust/apps/dsh-gpui/src/main.rs:17143-17170,18068-18142`) rather than oracle option menus (`packages/client/ui-chat/src/client/settings/PreferenceRow.tsx:19-56`, `LinkOpeningRow.tsx:35-45`, `PerformanceUsageRow.tsx:37-44`).
* Language is mouse-only in `rust/apps/dsh-gpui/src/main.rs:17899-17994`; transcript selectors have click/focus but no key handler in `rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs:164-263`; Enter behavior has track_focus/click but no key handler or outside-dismissal in `rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs:95-180`.
* Font-family rows remain static value/placeholder containers in `rust/crates/client/ui-theme/src/units/u138a/rows.rs:256-315` instead of editable/normalizing inputs (`packages/client/ui-theme/src/client/FontFamilyRow.tsx:1-64`).

## Defect disposition

`defects.json` contains 19 open defects (`F55-SCE-D1` through `F55-SCE-D19`), each with reproduction steps, oracle refs, exact candidate refs, severity, and classification.

* No scoped fleet45/fleet50/fleet51/fleet54 defect is fixed at exact candidate `973e2052`.
* D1-D3, D6, D8-D10, and D12-D19 are residual.
* D4, D5, D7, and D11 remain changed-but-residual in the same sense as fleet54: partial prior remediation exists, but the oracle user-visible effect is still incomplete.
* The post-fleet54 answered-question reply bubbles are a scoped transcript change but do not repair D1-D7 and are themselves outside this lane's defect scope; no new scoped static regression was found.

## Passing/clean checks

* Exact manifest candidate and binary sha256/size verification passed.
* Copy parity is clean for all scoped dictionaries except Settings General.
* Appearance/theme/font persistence helper is revisioned and applies the local theme snapshot (`rust/apps/dsh-gpui/src/main.rs:7690-7701,7905-7942`).
* Permission picker glyph/menu row structure and menu outside-dismissal remain present statically (`rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:396-540`).
* Verbose mode still omits the folded-replies selector as in the oracle (`rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs:291-318`).

See `pass-fail-matrix.json` for the machine-readable matrix, `defects.json` for exact defects, `runtime/runtime-observations.json` for exact runtime evidence, and `commands.txt` for command classes used.
