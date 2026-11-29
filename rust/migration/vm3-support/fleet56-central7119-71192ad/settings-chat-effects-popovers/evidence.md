# fleet56 settings/chat-effects/popovers validation evidence

Lane: `settings-chat-effects-popovers`  
Candidate: `71192adb8480ad4c6102f808a241edc620829e61` (`gpui-rust-rewrite` direct central snapshot)  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/settings-chat-effects-popovers`  
Generated: 2026-11-29T13:19:58Z

## Method and freshness

* Product source was not edited, committed, pushed, or branch-switched. Rust evidence was read through immutable objects of the form `git show 71192adb8480ad4c6102f808a241edc620829e61:<path>`; oracle evidence was read through `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>`. `static/oracle-identity.json` records the exact oracle object and a clean relevant working tree.
* `runtime/binary-verification.json` records the fleet56 manifest: exact candidate commit match, binary build time `2026-11-29T13:05:31.842708+00:00`, and sha256/size verification for both `dsh` and `dsh-gpui`. Both hashes and sizes match the manifest.
* Runtime GUI evidence is recorded in `runtime/runtime-observations.json`. The exact binary was launched under `/tmp/dsh56-runtime-lock` at `2026-11-29T13:22:47Z` and screenshots were captured through `2026-11-29T13:23:02Z`. That first probe used an incorrectly empty lane-private `DSH_RUNTIME_DIR`, so the backend disconnected; its screenshots are used only as visual corroboration of static Settings composition, not as persistence/keyboard proof. A corrected probe was prepared against exact runtime source `/Users/devin/dsh-central-baea` (`runtime/runtime-source-verification.json`, HEAD exactly `71192adb8480ad4c6102f808a241edc620829e61`, clean), but the heavily contended fleet lock was not reacquired before the lane cutoff; the wait loop was terminated without stealing or removing another lane's lock.
* No binaries, node_modules, payload caches, target dirs, extraction trees, or isolated-home runtime state were copied into artifacts. Full-screen PNGs, small logs, JSON, scripts, and line-bearing source excerpts only.

## fleet55-to-candidate scoped delta

`static/relevant-file-blob-equality.json` shows every scoped crate file relevant to copy/popovers/appearance/permission rows is byte-identical to fleet55 except:

* `rust/apps/dsh-gpui/src/main.rs` changed for Ask/question-reply copy feedback, session cleanup, and tests;
* `rust/crates/client/ui-chat/src/units/u115a/transcript.rs` changed only to thread question-reply copy interaction through row rendering;
* `rust/crates/client/ui-core/src/chat/browser_transcript.rs` changed for transcript failure rows.

`static/fleet55-to-candidate-scoped.diff` contains the exact diff. Its hunk headers do not touch the Settings composition (`main.rs` around 17863-18235), transcript/Enter settings writers (5852-5895), font fallback logic (7843-7875), permission modal crate, Markdown adapter, primitive Markdown, transcript preference row, Enter row, font rows, or locale/copy crates. Those areas were nevertheless re-inspected at exact candidate; conclusions are not copied from fleet55.

The post-fleet55 Ask copy-feedback change was compared with the oracle (`excerpts/oracle-question-reply-current.txt`, `oracle-use-clipboard-copy-current.txt`, `rust-question-reply-copy-current.txt`). It is a passing scoped change: clipboard text is copied, copy/check feedback is per reply for about one second, repeat clicks during active success feedback are ignored like `useClipboardCopy`, and feedback state is cleared on session close/switch. It does not repair any of the 19 settings/chat-effects/popover defects.

## Copy/order mechanical results

* `copy-diff-summary.json`: chat settings, theme, shortcuts, action cards, session log, permission settings, permission access popup, and Enter behavior all have **0 direct copy diffs** across en/zh/ja/es/fr/de/ru/pt.
* `locale-diff.json`: Settings General still has **40 direct copy diffs**. Every locale has the same five rust-only keys: `general.group.general`, `general.group.display`, `general.group.interaction`, `general.group.data`, `general.group.updates` (English: Preferences, Chat experience, Interaction and shortcuts, Data management, Version and updates).
* `row-order.json`: candidate still inserts those non-oracle headings and visually orders groups as language/appearance/font first, then permission/transcript/action-cards/developer-tools/performance, then Enter/link/shortcuts, then session log, then update rows. Oracle slot order is permission(-20), language(0), appearance(10), font(11), transcript(12), developer tools(15), shortcuts(16), link opening(17), Enter(20), performance(30), action cards(40), session log(90), update channel(95), version(100). Exact oracle slot excerpts are in `excerpts/oracle-settings-slot-order-current.txt`.

## Principal exact-candidate probes

`static/defect-probes.json` and `logs/static-grep.txt` record machine-readable probes. Key current references:

* `rust/apps/dsh-gpui/src/main.rs:7548-7583` and `7657-7684` parse transcript view/collapse/folded settings only into the Settings row. Production assembly at `19770-19810` uses browser rows/turn facts/manual process state, and `20020-20125` owns manual process/copy interactions. `main.rs:108-113` imports `u115a::transcript`; exact grep finds no production shell reference to `render_chat`/`ChatChrome`. The policy-aware library renderer exists at `rust/crates/client/ui-chat/src/units/u115a/view.rs:151-181,1803-1845` but is unwired.
* `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1967-1968,1983-1984` hardcodes user attachment/bubble text at 14/22; `2028-2030` hardcodes the assistant outer row at 14/24 and calls `markdown_document(text, None, cx)`.
* `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:45-54` gives inline code inside inline flow only a background highlight; fenced blocks partially use configured code typography at `234-260`; top-level inline code at `371-375` uses code family but no configured code size. Primitive fallback remains hardcoded monospace/fixed in `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:686-688,741-743,1041-1042`.
* `rust/apps/dsh-gpui/src/main.rs:7843-7855` uses `.split(',').next()` for configured font families, dropping fallback families; `7858-7875` and `15410-15413` apply that single family.
* `rust/apps/dsh-gpui/src/main.rs:5865-5872` and `5885-5892` transcript/Enter writes still use positional `settings/mutate` RPCs without a revision. `7693-7705` is a revisioned named helper, but those writers bypass it. Link/performance click handlers at `18092-18103` and `18130-18141` persist without oracle-optimistic shared-value publication; the composer reads authoritative `busyEnter` at `18916`.
* Exact scoped grep finds no `popupSelect` or `command.decorate` implementation for `/permission`. The candidate only has the session picker writer at `main.rs:6915-6930` and generic command execution at `12134-12154`.
* Permission compact mode remains unreachable because construction/projection pass `compact: false` at `rust/apps/dsh-gpui/src/main.rs:5928-5934,6745-6752`. Permission settings errors are appended in a separate child below the picker at `17863-17901` rather than replacing the oracle row description (`packages/client/ui-permission-presets/src/client/PermissionRow.tsx:64-71`).
* `rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:165-228` focuses the same picker handle for confirmation; `231-293,447-492` has focusable controls/menu keys, but no oracle modal focus containment/restoration equivalent to `packages/client/ui-primitives/src/useModalLayer.ts:49-115`; overlay structure is `593-799`.
* Link opening and performance rows are still click-to-cycle buttons (`rust/apps/dsh-gpui/src/main.rs:17148-17175,18073-18147`) rather than oracle option menus (`excerpts/oracle-preference-row-current.txt`, `oracle-link-row-current.txt`, `oracle-performance-row-current.txt`).
* Language is mouse-only in `rust/apps/dsh-gpui/src/main.rs:17904-17999`; transcript selectors have click/focus but no key handler in `rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs:164-263`; Enter behavior has track_focus/click but no key handler or outside-dismissal in `rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs:94-190`.
* Font-family rows remain static value/placeholder containers in `rust/crates/client/ui-theme/src/units/u138a/rows.rs:256-315` instead of editable/normalizing inputs (`packages/client/ui-theme/src/client/FontFamilyRow.tsx:35-64`).

## Defect disposition

`defects.json` contains 19 open defects (`F56-SCE-D1` through `F56-SCE-D19`), each with reproduction steps, oracle refs, exact candidate refs, severity, and classification.

* No scoped fleet45/fleet50/fleet51/fleet54/fleet55 defect is fixed at exact candidate `71192adb`.
* D1-D3, D6, D8-D10, and D12-D19 are residual.
* D4, D5, D7, and D11 remain changed-but-residual: partial prior remediation exists, but the oracle user-visible effect is still incomplete.
* The post-fleet55 Ask copy-feedback and browser-transcript failure-row changes were re-inspected. They do not repair D1-D19 and no new scoped static regression was found.

## Passing/clean checks

* Exact manifest candidate and binary sha256/size verification passed.
* Copy parity is clean for all scoped dictionaries except Settings General.
* Appearance/theme/font persistence helper is revisioned and applies the local theme snapshot (`rust/apps/dsh-gpui/src/main.rs:7693-7705,7858-7875`).
* Permission picker glyph/menu row structure and menu outside-dismissal remain present statically (`rust/crates/client/ui-permission-presets/src/units/u147b/view.rs` exact excerpt).
* Verbose mode still omits the folded-replies selector as in the oracle (`rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs:291-318`).
* Ask/question-reply copy feedback now matches the oracle's active-copy guard and per-control success presentation closely enough for this lane; see the passing probe in `static/defect-probes.json`.

See `pass-fail-matrix.json` for the machine-readable matrix, `defects.json` for exact defects, and `commands.txt` for command classes used.
