# fleet57 settings/chat-effects/popovers validation evidence

Lane: `settings-chat-effects-popovers`  
Candidate: `4265dcaee0524760e053106a80a1dab890e3831f` (`gpui-rust-rewrite` direct central snapshot)  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/settings-chat-effects-popovers`  
Static evidence generated: 2026-11-29T13:47-13:56Z

## Method and freshness

* Product source was not edited, committed, pushed, or branch-switched. Rust evidence was read through immutable objects of the form `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>`; oracle evidence was read through `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>`. `static/oracle-identity.json` records the exact oracle object and a clean relevant working tree.
* `runtime/binary-verification.json` records the fleet57 manifest: exact candidate match, manifest build time `2026-11-29T13:44:49.602918+00:00`, and sha256/size verification for both `dsh` and `dsh-gpui`. Both hashes and sizes match the manifest. Manifest `mtime` metadata is also recorded; actual file mtimes are included in the same JSON.
* `runtime/runtime-source-verification.json` records `/Users/devin/dsh-central-baea` HEAD exactly `4265dcaee0524760e053106a80a1dab890e3831f` and clean status.
* Runtime GUI probing is serialized only through `mkdir /tmp/dsh57-runtime-lock`. See `runtime/lock-acquisition.json` and `runtime/runtime-observations.json` when present; no process was launched outside that lock protocol.
* No binaries, node_modules, payload caches, target dirs, extraction trees, or isolated-home runtime state were copied into artifacts. Small logs, JSON, scripts, screenshots when available, and line-bearing source excerpts only.

## fleet56-to-candidate scoped delta

`static/relevant-file-blob-equality.json` compares exact git blobs for 22 scoped implementation/copy files. 21 are byte-identical between fleet56 `71192adb8480ad4c6102f808a241edc620829e61` and fleet57 `4265dcaee0524760e053106a80a1dab890e3831f`. The only scoped changed path is:

* `rust/crates/client/ui-core/src/chat/browser_transcript.rs`: +5 lines adding a turn/error ordering tie-break and a test assertion (`static/fleet56-to-candidate-scoped.diff`).

`static/fleet56-to-candidate-rust-diffstat.txt` shows the wider candidate delta is concentrated in Web failed-turn/error layout support, remote connection/pairing, workspace path, boot, and approval plumbing. The GPUI settings/composition file `rust/apps/dsh-gpui/src/main.rs`, transcript rows, markdown adapter, primitive markdown, permission crate, transcript/Enter rows, theme font rows, and all scoped copy crates are byte-identical to fleet56. Those files were nevertheless re-read and mechanically compared at exact fleet57 candidate; conclusions are not copied from fleet56.

The post-fleet56 browser failed-turn context/error ordering change was inspected. It changes ordering of turn vs turn-error rows in `project_browser_transcript`; it does not consume transcript-view, collapse-timing, folded-replies, link-opening, or performance settings and does not repair the settings/popover defects.

## Copy/order mechanical results

* `copy-diff-summary.json`: chat settings, theme, shortcuts, action cards, session log, permission settings, permission access popup, and Enter behavior all have **0 direct copy diffs** across en/zh/ja/es/fr/de/ru/pt.
* `locale-diff.json`: Settings General still has **40 direct copy diffs**. Every locale has the same five rust-only keys: `general.group.general`, `general.group.display`, `general.group.interaction`, `general.group.data`, `general.group.updates` (English: Preferences, Chat experience, Interaction and shortcuts, Data management, Version and updates).
* `row-order.json`: candidate still inserts those non-oracle headings and visually orders groups as language/appearance/font first, then permission/transcript/action-cards/developer-tools/performance, then Enter/link/shortcuts, then session log, then update rows. Oracle slot order is permission(-20), language(0), appearance(10), font(11), transcript(12), developer tools(15), shortcuts(16), link opening(17), Enter(20), performance(30), action cards(40), session log(90), update channel(95), version(100). Exact oracle slot excerpts are in `excerpts/oracle-settings-slot-order-current.txt`; exact candidate composition is in `excerpts/rust-main-scoped-current.txt` lines 17863-18235.

## Principal exact-candidate probes

`static/defect-probes.json`, `logs/static-grep.txt`, and `logs/main-policy-grep.txt` record machine-readable probes. Key current references:

* `rust/apps/dsh-gpui/src/main.rs:7548-7583` and `7657-7684` parse transcript view/collapse/folded settings only into the Settings row. Production assembly at `19770-19810` uses browser rows/turn facts/manual process state, and `20020-20125` owns manual process/copy interactions. `main.rs:108-113` imports `u115a::transcript`; exact grep finds no production shell reference to `render_chat`/`ChatChrome`/presentation policy. The policy-aware library renderer exists at `rust/crates/client/ui-chat/src/units/u115a/view.rs:151-181,1803-1845` but is unwired (`excerpts/rust-policy-renderer-unwired.txt`).
* `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:1967-1968,1983-1984` hardcodes user attachment/bubble text at 14/22; `2028-2030` hardcodes the assistant outer row at 14/24 and calls `markdown_document(text, None, cx)`.
* `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:45-54` gives inline code inside inline flow only a background highlight; fenced blocks partially use configured code typography at `234-260`; top-level inline code at `371-375` uses code family but no configured code size. Primitive fallback remains hardcoded monospace/fixed in `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:686-688,741-743,1041-1042`.
* `rust/apps/dsh-gpui/src/main.rs:7843-7855` uses `.split(',').next()` for configured font families, dropping fallback families; `7858-7875` and `15406-15413` apply that single family/scaling.
* `rust/apps/dsh-gpui/src/main.rs:5865-5872` and `5885-5892` transcript/Enter writes still use positional `settings/mutate` RPCs without a revision. `3314-3319` shows `settings_mutate_args` can carry `expectedRevision`; `7693-7705` is the revisioned named helper, but those writers bypass it. Link/performance click handlers at `18092-18103` and `18130-18141` persist without oracle-optimistic shared-value publication; the composer reads authoritative `busyEnter` at `18916`.
* Exact scoped grep finds no `popupSelect` or `command.decorate` implementation for `/permission`. The candidate only has the session picker writer at `main.rs:6915-6930` and generic command execution at `12134-12154`; oracle popupSelect proof is `excerpts/oracle-permission-index.txt` lines 186-201.
* Permission compact mode remains unreachable because construction/projection pass `compact: false` at `rust/apps/dsh-gpui/src/main.rs:5930-5934,6748-6752`. Permission settings errors are appended in a separate child below the picker at `17863-17901` rather than replacing the oracle row description (`excerpts/oracle-permission-row-current.txt`).
* `rust/crates/client/ui-permission-presets/src/units/u147b/view.rs:165-228` focuses the same picker handle for confirmation; `231-293,447-492` has focusable controls/menu keys, but no oracle modal focus containment/restoration equivalent to `packages/client/ui-primitives/src/useModalLayer.ts:49-115`; overlay structure is `593-799`.
* Link opening and performance rows are still click-to-cycle buttons (`rust/apps/dsh-gpui/src/main.rs:17148-17175,18073-18147`) rather than oracle option menus (`excerpts/oracle-preference-row-current.txt`, `oracle-link-row-current.txt`, `oracle-performance-row-current.txt`).
* Language is mouse-only in `rust/apps/dsh-gpui/src/main.rs:17904-17999`; transcript selectors have click/focus but no key handler in `rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs:164-263`; Enter behavior has track_focus/click but no key handler or outside-dismissal in `rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs:94-190`.
* Font-family rows remain static value/placeholder containers in `rust/crates/client/ui-theme/src/units/u138a/rows.rs:256-315` instead of editable/normalizing inputs (`excerpts/oracle-font-family-row-current.txt`).

## Defect disposition

`defects.json` contains 19 open defects (`F57-SCE-D1` through `F57-SCE-D19`), each with reproduction steps, oracle refs, exact candidate refs, severity, fleet56 mapping, and classification.

* No scoped fleet45/fleet50/fleet51/fleet54/fleet55/fleet56 defect is fixed at exact candidate `4265dcae`.
* D1-D3, D6, D8-D10, and D12-D19 are residual.
* D4, D5, D7, and D11 remain changed-but-residual: partial prior remediation exists, but the oracle user-visible effect is still incomplete.
* The post-fleet56 browser turn/error ordering change was re-inspected. It does not repair D1-D19 and no new scoped static regression was found.

## Passing/clean checks

* Exact manifest candidate and binary sha256/size verification passed.
* Copy parity is clean for all scoped dictionaries except Settings General.
* Appearance/theme/font persistence helper is revisioned and applies the local theme snapshot (`rust/apps/dsh-gpui/src/main.rs:7693-7705,7858-7875`; `excerpts/rust-settings-mutate-args-current.txt`).
* Permission picker glyph/menu-row structure and menu outside-dismissal remain present statically (`rust/crates/client/ui-permission-presets/src/units/u147b/view.rs` exact excerpt).
* Verbose mode still omits the folded-replies selector as in the oracle (`rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs:291-318`).
* Ask/question-reply copy feedback still matches the oracle active-copy guard/per-reply success model in static comparison (`rust/apps/dsh-gpui/src/main.rs:19233-19246,20171-20190`; `rust/crates/client/ui-user-questions/src/units/u123b/view.rs:1008-1112`; oracle `use-clipboard-copy` excerpt).

## Runtime note

Runtime GUI probing was **blocked before launch** by the serialization lock: `/tmp/dsh57-runtime-lock` remained continuously owned by other fleet lanes during the bounded probe window. This lane used mkdir-only acquisition, never stole or removed another lane lock, never launched `dsh`/`dsh-gpui`, and therefore has no launch time or screenshot time. See `runtime/runtime-observations.json` and `runtime/lock-acquisition.json`. The exact binary itself was hash/size verified before the probe. Static exact-candidate evidence is authoritative for the 19 defects regardless of GUI corroboration.

See `pass-fail-matrix.json` for the machine-readable matrix, `defects.json` for exact defects, and `commands.txt` for command classes used.
