# Fleet40 central validation defect register

Central `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`. 40 lanes, 217 embedded defects, 224 reported defect count sum. Results are central-baseline evidence and must be rechecked against validation `93fbcdf13e5acf07d9afcc1c5343293f495083da` before implementation.

| Lane | Status | Defects | Runtime | Summary |
|---|---:|---:|---:|---|
| `attachment-paste-drop` | fail | 7 | static |  |
| `attachment-picker` | fail | 4 | static | Static exact-commit validation proves the GPUI composer cannot pick files or render attachment chips: no picker binding exists, file intake/upload state is hard-disabled, the attac |
| `bash-jobs` | fail | 9 | yes | Static mechanical oracle comparison at the exact central commit found 9 actionable parity defects. Core registry lifecycle is substantially implemented, but bash cwd/environment/sp |
| `boot-paint-regression` | fail | 2 | yes |  |
| `build-runtime-freshness` | fail | 1 | yes | Exact commit b94d86436aaa20a324f00ddacd43788c1bc2ffb0 built once in release mode; fresh dsh/dsh-gpui binaries and manifest installed under /Users/devin/dsh-fleet40-runtime; target  |
| `commands-catalog` | fail | 1 | static |  |
| `commands-compact-export-feedback` | fail | 4 | static | Static exact-central validation found four defects: desktop Host omits commands/execute so /compact, /export, and /feedback cannot execute; GPUI drops unmatched command admission;  |
| `commands-goal-plan-permission` | fail | 3 | static | Static oracle comparison at the exact central commit found 3 defects: production command endpoints/native handlers are unwired, goal activation commit semantics are incomplete, and |
| `composer-icons-geometry` | fail | 13 | static |  |
| `composer-submit-draft` | fail | 2 | yes | Mechanical oracle comparison and focused 16/16 oracle tests establish the contract. Rust static comparison found two high-severity parity defects: the integrated composer is not tr |
| `double-escape-cancel` | fail | 3 | static | Static exact-commit oracle comparison proves failure: GPUI plain Escape is wired only to drawer close, no production double-Escape cancellation path exists; timing/config and fixed |
| `file-glob-grep-tools` | fail | 8 | yes | Fail: mechanical oracle comparison confirms 8 parity defects. Critical findings: mirrored legacy glob/grep tools drop presentationMeta/presenters; worker-local tools/post-execute l |
| `file-rwe-tools` | fail | 8 | static | Static parity validation of read/write/edit against the TypeScript oracle at the central commit: 8 confirmed defects, dominated by D1 — the tools are entirely absent from the shipp |
| `hero-session-list-geometry` | fail | 6 | yes | FAIL: 6 mechanical parity defects. Criticals: agent preset seat is outside the horizontal hero workspace row; session rows lack oracle resting/hover trailing composition and visibl |
| `memory-attribution` | fail | 4 | yes | Validated b94d86436 with fresh fleet binary (sha256-verified, built 03:47:29Z, launched 04:15:22Z, UI-lock serialized). Native dsh-gpui shell showed NO leak across typing/send/hove |
| `memory-base-light` | fail | 0 | yes |  |
| `plugin-activate-matrix` | fail | 6 | static |  |
| `plugin-install-matrix` | fail | 10 | static | Static exact-commit oracle comparison found 10 confirmed defects across Discover integration, install progress/cancellation/target resolution, registry error classification, remova |
| `plugin-invoke-matrix` | fail | 5 | static | Static-only validation found five blocking/major defects: slash-command endpoints/registry are absent, JS plugin command registrations are not mirrored, installed/legacy plugin too |
| `right-sidebar-panels` | fail | 4 | yes |  |
| `right-sidebar-start-cards` | fail | 4 | yes |  |
| `settings-appearance-effects` | fail | 8 | static |  |
| `settings-general-copy` | pass | 0 | yes | Settings General copy/order/title verified mechanically against the TypeScript oracle at exact commit b94d86436: zero diffs across all 8 locales for every contributing namespace (s |
| `settings-permission-popovers` | fail | 8 | static |  |
| `slash-catalog` | fail | 11 | static | Static exact-commit oracle validation failed the slash catalog with 11 defects: missing client contributions (/file,/model), no popupSelect integration, stale/failure-poisoned cata |
| `slash-enter-execution` | fail | 4 | yes | Static exact-commit comparison against the TypeScript oracle found four slash Enter/claim/dispatch parity defects: cold-catalog typed slash lines can fall through as literal prompt |
| `stats-pills-elapsed` | completed_static_mechanical; runtime_popover_blocked_by_ui_lock_contention | 4 | yes | Static/mechanical oracle comparison completed: exact labels/duration/cache-hit formatting and normal context accounting pass; 4 counted defects in fallback decode/tool accounting a |
| `stop-click-cancel` | fail | 1 | yes | Static mechanical parity holds for the stop-click chain (button derivation, event wiring, cancel routing, queue preservation, object-layer promptError). One major defect: the compo |
| `stop-render-oracle` | fail | 6 | static | Fail: pure primary-stop formulas and localized stop copy match, but exact SVG rendering, stop tooltip/shortcut keys, accessibility semantics, double-Escape wiring, Escape reset/gen |
| `streaming-autoscroll` | fail | 4 | yes | Static oracle comparison proves four streaming/autoscroll parity defects: reasoning running state dropped, assistant streaming state ignored, transcript ListState reset re-pins aft |
| `sync-session-multiclient` | fail | 6 | yes | FAIL: runtime confirmed cross-client duplicate session/title delivery, projection frames for a prompt in session A mislabeled as session B on two control clients, and desktop sessi |
| `sync-terminal-settings` | fail | 7 | static | Static oracle comparison at the exact central commit found 7 decisive synchronization/stale-client defects: dead session-stream reconnect/restart and journal validation, unanswered |
| `terminal-basic` | fail | 6 | yes | End-to-end terminal lifecycle validated at runtime against the exact central-commit binary (headless wire-level drive of dsh desktop-host: discovery, create, attach, input/output,  |
| `terminal-lifecycle` | fail | 9 | yes |  |
| `thinking-rows-oracle` | fail | 9 | yes | Fresh b94d86436 binaries were verified and launched. Pure reasoning/paragraph/duration helpers match the TS oracle mechanically over 5,911 paragraph cases with zero mismatches, but |
| `tool-rows-oracle` | fail | 9 | static |  |
| `upload-gates-retry` | fail | 6 | static | Exact-commit static validation proves upload parity failure: the integrated GPUI composer hard-codes attachment state absent/denied, never mounts the attachment slot or upload cont |
| `usage-panel-dismiss` | fail | 4 | yes |  |
| `workspace-rows-icons` | fail | 9 | yes | Exact central-commit static/mechanical comparison found 9 parity defects in workspace/project/session rows, chevrons, folders, hover action geometry, indentation, resting/action st |
| `workspace-search-locale` | fail | 9 | yes | Static oracle parity validation at exact central commit b94d86436. PASS: all 8 sidebarFiles locale dictionaries (53 keys each) byte-verbatim identical to TypeScript oracle; no raw  |

## Defects

### attachment-paste-drop — D1

- Severity/status: blocker
- Surface: 
- Defect: GPUI composer integration for attachments is absent
- Evidence: ['rust/apps/dsh-gpui/src/main.rs:16431', 'rust/apps/dsh-gpui/src/main.rs:16461-16462', 'rust/apps/dsh-gpui/src/main.rs:16533-16555', 'rust/apps/dsh-gpui/Cargo.toml:12-75']

### attachment-paste-drop — D2

- Severity/status: blocker
- Surface: 
- Defect: Paste path discards clipboard files and reads only text
- Evidence: ['rust/crates/ui-prelude/src/composer_view.rs:203-206', 'oracle packages/client/ui-conversation/src/client/input/file-intake.ts:21-34', 'oracle packages/client/ui-conversation/src/client/input/editor/keymap.ts:123-139']

### attachment-paste-drop — D3

- Severity/status: blocker
- Surface: 
- Defect: No composer drag/drop adapter reaches attachment intake
- Evidence: ['rust/apps/dsh-gpui/src/main.rs:16152-16156', 'rust/crates/client/ui-attachment/src/units/u146a/view.rs:227-269', 'integration-grep.txt']

### attachment-paste-drop — D4

- Severity/status: blocker
- Surface: 
- Defect: Prompt submission/admission is hard-coded text-only
- Evidence: ['rust/apps/dsh-gpui/src/main.rs:963-982', 'rust/apps/dsh-gpui/src/main.rs:1000-1016', 'oracle packages/client/ui-conversation/src/client/service.ts:233-318']

### attachment-paste-drop — D5

- Severity/status: major-latent
- Surface: 
- Defect: Indeterminate upload progress is a static 35% bar
- Evidence: ['rust/crates/client/ui-attachment/src/units/u146a/view.rs:635-638', 'oracle packages/client/ui-attachment/src/client/ComposerAttachments.module.css:44-66']

### attachment-paste-drop — D6

- Severity/status: major-latent
- Surface: 
- Defect: Host-refusal explanation cannot be click/tap pinned
- Evidence: ['rust/crates/client/ui-attachment/src/units/u146a/view.rs:654-667', 'oracle packages/client/ui-attachment/src/client/ComposerAttachments.tsx:97-109']

### attachment-paste-drop — D7

- Severity/status: major
- Surface: 
- Defect: Generic-file dedup storage misses alias/integrity/durability parity
- Evidence: ['rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs:95-145', 'rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs:370-520', 'oracle packages/attachment/attachment-local/src/file-store.ts:88-133', 'oracle packages/attachment/attachment-local/src/store.ts:349-381']

### attachment-picker — D1

- Severity/status: blocker
- Surface: 
- Defect: File picker action absent/misrouted

### attachment-picker — D2

- Severity/status: blocker
- Surface: 
- Defect: Attachment intake/state hard-disabled

### attachment-picker — D3

- Severity/status: blocker
- Surface: 
- Defect: Attachment rail/chips/preview/removal UI never mounted

### attachment-picker — D4

- Severity/status: blocker
- Surface: 
- Defect: Upload outcomes unreachable

### bash-jobs — BASH-SCHEMA-BACKGROUND

- Severity/status: major
- Surface: 
- Defect: bash background schema is not oracle-composition-aware and exact text differs
- Evidence: ['key-refs.txt', 'source-oracle/tool-bash-index.ts', 'source-rust-b94d/app-boot/sandbox_factories.rs']

### bash-jobs — BASH-BG-ACK-TEXT

- Severity/status: major
- Surface: 
- Defect: background start acknowledgement text is wrong
- Evidence: ['source-oracle/tool-bash-index.ts', 'source-rust-b94d/app-boot/sandbox_factories.rs']

### bash-jobs — BASH-CWD-PROJECTION

- Severity/status: critical
- Surface: 
- Defect: bash ignores workingDirectory.ensure/current working-directory projection and workspace-root changes
- Evidence: ['source-oracle/tool-bash-index.ts', 'source-rust-b94d/app-boot/sandbox_factories.rs']

### bash-jobs — BASH-ENV-BUILTINS

- Severity/status: major
- Surface: 
- Defect: bash managed environment omits profile/install/node facts
- Evidence: ['source-rust-b94d/app-boot/sandbox_factories.rs']

### bash-jobs — BASH-SPILL-LOSS

- Severity/status: critical
- Surface: 
- Defect: sandboxed bash loses complete-output spill paths for truncated foreground and job output
- Evidence: ['source-oracle/tool-bash-render.ts', 'source-rust-b94d/subprocess-local.rs', 'source-rust-b94d/app-boot/sandbox_factories.rs']

### bash-jobs — JOBS-OUTPUT-CONCURRENCY

- Severity/status: major
- Surface: 
- Defect: job_output is incorrectly marked concurrency-safe
- Evidence: ['source-oracle/tool-jobs-index.ts', 'source-rust-b94d/app-boot/jobs_factories.rs']

### bash-jobs — JOBS-WAITER-LEAK

- Severity/status: critical
- Surface: 
- Defect: user-steered job_output wait leaks its waiter registration and can suppress completion notices
- Evidence: ['source-rust-b94d/tool-jobs/execute.rs', 'source-rust-b94d/jobs-local/registry.rs', 'source-rust-b94d/app-boot/jobs_factories.rs']

### bash-jobs — JOBS-ERROR-IDENTITY

- Severity/status: major
- Surface: 
- Defect: job tool boundary erases coded job errors and swallow kill failures
- Evidence: ['source-rust-b94d/app-boot/jobs_factories.rs']

### bash-jobs — PROC-KILL-ESCALATION

- Severity/status: critical
- Surface: 
- Defect: process kill path immediately SIGKILLs instead of SIGTERM then SIGKILL after grace
- Evidence: ['source-oracle/subprocess-local-spawn.ts', 'source-oracle/subprocess-types.ts', 'source-rust-b94d/subprocess-local.rs']

### boot-paint-regression — D1

- Severity/status: high
- Surface: 
- Defect: Preview notice modal clips second paragraph and Continue button; no visible acknowledge path
- Evidence: crop-r2-modal-full.png, r2-after-hover.png

### boot-paint-regression — D2

- Severity/status: medium
- Surface: 
- Defect: Preview notice first paint composites at partial alpha overlapping crisp hero/composer text (oracle renders modal atomically, no animation)
- Evidence: r2-settled.png, crop-settled-modal.png

### build-runtime-freshness — BRF-001

- Severity/status: parity-defect
- Surface: 
- Defect: Rust dsh does not implement oracle -V/--version launcher behavior
- Evidence: ['dsh-version.stdout', 'dsh-version.stderr', 'smoke-cli.log', 'oracle-cli-args-excerpt.txt', 'oracle-cli-bin-excerpt.txt', 'oracle-runtime-version-excerpt.txt', 'oracle-app-boot-version.txt', 'rust-config-excerpt.txt']

### commands-catalog — commands-list-unregistered-desktop-host

- Severity/status: blocking
- Surface: 
- Defect: commands/list is not registered in the central Rust desktop host, so the GPUI catalog request necessarily receives HTTP 404
- Evidence: ['rust/apps/dsh/src/desktop_remote.rs:707-756 — central ENDPOINTS contains 41 rows and zero commands/* rows', 'rust/crates/host/src/rpc.rs:214-221 — missing endpoint returns StatusCode::NOT_FOUND with body not found', 'rust/apps/dsh-gpui/src/main.rs:10069-10082 — shell invokes commands/list and inserts Vec::new() on error', 'rust/apps/dsh-gpui/src/remote.rs:115-132 — shell posts /api/commands/list and treats non-success HTTP as failure']

### commands-compact-export-feedback — D0-commands-execute-endpoint-absent

- Severity/status: blocking
- Surface: 
- Defect: Desktop Host endpoint allowlist omits commands/execute, so compact/export/feedback cannot execute
- Evidence: ['rust-desktop-remote-b94.rs:707-749 complete ENDPOINTS array has no commands/* row', 'rust-remote-b94.rs:339-381 GPUI remote posts /api/commands/execute', 'oracle-ui-commands-service.ts:425-428 expects remote commands.execute to return optional command result']

### commands-compact-export-feedback — D1-unmatched-command-admission-dropped

- Severity/status: major-latent-after-D0
- Surface: 
- Defect: GPUI discards unmatched command admission instead of surfacing it
- Evidence: ['rust-main-b94.rs:10150-10170 handles only Err from session.command', 'rust/crates/api/session-controller/src/units/u003/session.rs:651-656 reduces optional result to bool', 'oracle-ui-commands-service.ts:425-428 turns undefined into visible unknown or malformed command error']

### commands-compact-export-feedback — D2-export-success-has-no-download-action

- Severity/status: major
- Surface: 
- Defect: Successful /export cannot trigger the oracle-required ZIP download/modal in native GPUI
- Evidence: ['oracle-session-log-export-client-index.ts:82-84 listens to local command/executed', 'oracle-session-log-export-controller.ts:113-126 HEADs route then saves ZIP', 'central git grep found no GPUI command/executed or SessionLogExportController integration; only icon mapping rust-main-b94.rs:10899']

### commands-compact-export-feedback — D3-native-export-archive-incomplete

- Severity/status: major-integration-blocker
- Surface: 
- Defect: Inactive Rust-native session-log-export archive is not oracle-equivalent
- Evidence: ['rust-session-log-export-archive.rs:5-8 hard-codes v2/session.v2.jsonl while oracle/core and Rust core are v4', 'rust-session-log-export-archive.rs:10-15 buffers complete Vec<u8> entries', 'rust-session-log-export-archive.rs writer stores uncompressed entries despite compression constant', 'rust-session-log-export-archive.rs:308-324 emits only root/descendant logs, no attachments or attachments-missing.txt']

### commands-goal-plan-permission — GPP-001-production-command-endpoints-and-native-handlers-unwired

- Severity/status: critical
- Surface: 
- Defect: The GPUI desktop client calls commands/list and commands/execute, but the desktop unary router registers neither endpoint; it also does not register permissionPresets/set. Independently, the native goal/plan/permission command handlers have no production caller, and the profile inventory still admits the TypeScript command/goal/plan/permission plugins as legacy modules pending native factories.
- Evidence: ['logs/integration-excerpts.log', 'logs/integration-grep.log', 'logs/rpc-router-excerpt.log']

### commands-goal-plan-permission — GPP-002-goal-activation-commit-boundary-not-ported

- Severity/status: high
- Surface: 
- Defect: The Rust goal service omits the oracle pendingActivation/session-event boundary and models goal-change append as infallible. Activation is set unconditionally after append rather than being correlated with the appended event seq and disarmed for externally observed goal/change events.
- Evidence: ['oracle-src/goal-index.ts', 'rust-src/goal-u039b-service.rs']

### commands-goal-plan-permission — GPP-003-javascript-whitespace-semantics-not-preserved-in-goal-and-permission-parsing

- Severity/status: medium
- Surface: 
- Defect: Goal and permission use Rust Unicode White_Space trim/is_whitespace, while the oracle uses JavaScript String.trim/regex \s semantics that include U+FEFF. Plan mode has an explicit JS-compatible helper, making the asymmetry visible.
- Evidence: ['logs/js-whitespace-check.log', 'rust-src/command-goal-u035b.rs', 'rust-src/permission-presets-u006b-service.rs', 'rust-src/plan-mode-u032b-controller.rs']

### composer-icons-geometry — defect-primary-fill-token

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-primary-fill-token', 'status': 'fail', 'oracle_ref': 'InputBar.module.css:392-408,415-419; packages/client/ui-theme/src/styles/design-platform.cs
- Impact: Send/stop circular buttons render the wrong fill color in both themes.

### composer-icons-geometry — defect-disabled-and-sending-opacity

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-disabled-and-sending-opacity', 'status': 'fail', 'oracle_ref': 'InputBar.module.css:353-356,421-431', 'rust_ref': 'input_bar.rs:654 and absence o
- Impact: Disabled and sending button brightness/state diverge; sending can look inactive instead of full-strength busy.

### composer-icons-geometry — defect-continue-icon-scale

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-continue-icon-scale', 'status': 'fail', 'oracle_ref': 'InputBar.tsx:585-587; InputBar.module.css:410-413', 'rust_ref': 'input_bar.rs:944-946', 'o
- Impact: Continue-generation primary icon is visibly too small.

### composer-icons-geometry — defect-spinner-motion

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-spinner-motion', 'status': 'fail', 'oracle_ref': 'InputBar.module.css:433-445', 'rust_ref': 'input_bar.rs:934-942', 'oracle_expected': 'sending s
- Impact: Busy send animation speed and accessibility behavior diverge.

### composer-icons-geometry — defect-toolbar-layout-algorithm

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-toolbar-layout-algorithm', 'status': 'fail', 'oracle_ref': 'InputBar.module.css:273-286,312-321,458-463; InputBar.tsx:538-544', 'rust_ref': 'inpu
- Impact: Narrow or crowded composers overflow/align differently instead of wrapping and re-anchoring like the oracle.

### composer-icons-geometry — defect-compact-row-gap

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-compact-row-gap', 'status': 'fail', 'oracle_ref': 'InputBar.module.css:323-330', 'rust_ref': 'input_bar.rs:883,900,967', 'oracle_expected': 'with
- Impact: Narrow cards lose 4px per inter-control gap and overflow earlier.

### composer-icons-geometry — defect-input-scrollport-cap

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-input-scrollport-cap', 'status': 'fail', 'oracle_ref': 'InputBar.module.css:142-151,182-202', 'rust_ref': 'input_bar.rs:774-800; metrics.rs:130-1
- Impact: Long drafts can make the total text surface 340px high rather than the oracle's 336px cap, changing card geometry and scroll extent.

### composer-icons-geometry — defect-accessory-row-missing

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-accessory-row-missing', 'status': 'fail', 'oracle_ref': 'InputBar.tsx:470; InputBar.module.css:127-132', 'rust_ref': 'input_bar.rs:498-503,764-76
- Impact: Hero/workspace accessory content cannot appear, deleting its row spacing and shifting the editor/button row upward.

### composer-icons-geometry — defect-activity-expanded-layout

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-activity-expanded-layout', 'status': 'fail', 'oracle_ref': 'InputBar.tsx:506-547; InputBar.module.css:458-463', 'rust_ref': 'input_bar.rs:878-910
- Impact: Expanded activity controls are compressed/misaligned rather than owning the composer row.

### composer-icons-geometry — defect-notice-width-alignment

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-notice-width-alignment', 'status': 'fail', 'oracle_ref': 'InputBar.module.css:2-11,42-52', 'rust_ref': 'input_bar.rs:703-742', 'oracle_expected':
- Impact: Info notices extend to the full padded composer width rather than aligning to the card width and oracle inset.

### composer-icons-geometry — defect-empty-hero-dock-height

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-empty-hero-dock-height', 'status': 'fail', 'oracle_ref': 'InputBar.module.css:13-33; InputBar.tsx:598-603', 'rust_ref': 'input_bar.rs:976-1015', 
- Impact: Empty hero composers retain an extra 22px+ strip below the card and vertical centering shifts.

### composer-icons-geometry — defect-placeholder-clamp-and-color

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-placeholder-clamp-and-color', 'status': 'fail', 'oracle_ref': 'InputBar.module.css:231-244,255-269', 'rust_ref': 'rust/crates/ui-prelude/src/comp
- Impact: Long placeholders can grow/wrap the input surface and use the wrong muted color rather than staying within oracle geometry.

### composer-icons-geometry — defect-claim-hint-placement

- Severity/status: fail
- Surface: 
- Defect: {'id': 'defect-claim-hint-placement', 'status': 'fail', 'oracle_ref': 'InputBar.tsx:409-426; InputBar.module.css:210-220', 'rust_ref': 'input_bar.rs:801-805', '
- Impact: Command ghost hints align as a separate block/line rather than inline after the command token, changing draft height and caret alignment.

### composer-submit-draft — composer-submit-draft-D1

- Severity/status: high
- Surface: 
- Defect: In-flight composer draft remains editable instead of immutable/read-only

### composer-submit-draft — composer-submit-draft-D2

- Severity/status: high
- Surface: 
- Defect: Accepted submission fails to clear the committed draft after any in-flight drift

### double-escape-cancel — D1

- Severity/status: blocking
- Surface: 
- Defect: GPUI has no production double-Escape cancellation path

### double-escape-cancel — D2

- Severity/status: major
- Surface: 
- Defect: Stop-sequence interval is not deployment-configurable in GPUI and the dead adapter loses binding-generation identity

### double-escape-cancel — D3

- Severity/status: major
- Surface: 
- Defect: Cancellation failure is not surfaced in the oracle composer error slot

### file-glob-grep-tools — D1

- Severity/status: critical
- Surface: 
- Defect: JS tool mirror drops presentationMeta/presenters/concurrency, so glob/grep tool/result events cannot carry oracle search metadata

### file-glob-grep-tools — D2

- Severity/status: critical
- Surface: 
- Defect: Legacy-worker tools/post-execute listeners are isolated from the native waterfall, preventing over-cap spill files and recovery locators

### file-glob-grep-tools — D3

- Severity/status: critical
- Surface: 
- Defect: Native Rust tool-fs-search implementation is not registered or invoked; runtime is explicitly legacy-admitted

### file-glob-grep-tools — D4

- Severity/status: major
- Surface: 
- Defect: Rust over-cap glob sampling interleaves round-robin selections instead of keeping the oracle grouped-by-entry page

### file-glob-grep-tools — D5

- Severity/status: critical
- Surface: 
- Defect: Native run_ripgrep has no exec signal, timeout, grace, subprocess capture budget, or packaged-binary resolution; it blocks in Command::output()

### file-glob-grep-tools — D6

- Severity/status: minor
- Surface: 
- Defect: Unicode literal directory prefixes produce different rg argv because Rust char::is_alphanumeric is broader than oracle ASCII \w

### file-glob-grep-tools — D7

- Severity/status: minor
- Surface: 
- Defect: Malformed rg --json scalar records and non-u64 line numbers do not match oracle edge behavior

### file-glob-grep-tools — D8

- Severity/status: critical
- Surface: 
- Defect: GPUI search card lacks oracle summary/copy/collapse/expand/head-tail behavior and uses file count as grep shown count

### file-rwe-tools — D1

- Severity/status: critical
- Surface: 
- Defect: read/write/edit absent from shipped runtime: production backend registers only native bash; legacy oracle mirror is test-only opt-in; native tool-fs crate is not a dependency of any runtime crate
- Evidence: rust/apps/web/src/backend.rs:1443-1452,1625,2090-2093,2152 at b94d86436

### file-rwe-tools — D2

- Severity/status: high
- Surface: 
- Defect: legacy mirror resolves relative file paths against process cwd, not session cwd (self-documented interop gap) — wrong-file mutation hazard
- Evidence: backend.rs:5105-5114, 1771-1776

### file-rwe-tools — D3

- Severity/status: high
- Surface: 
- Defect: persisted read-card lang hints diverge wholesale (python/rust/markdown/bash/ruby/ts/js vs oracle py/rs/md/sh/rb/tsx/jsx; most suffixes missing; dotfiles unhandled)
- Evidence: executor.rs:67-93 vs packages/util/code-language/src/index.ts:30-235

### file-rwe-tools — D4

- Severity/status: high
- Surface: 
- Defect: model-facing envelope <path> uses display spelling instead of canonical target key in read/write/edit — diverges on symlinked ancestors (macOS /tmp)
- Evidence: executor.rs:133-157,188,217 vs read.ts:114,155-160 + fs-local/index.ts:155-157

### file-rwe-tools — D5

- Severity/status: medium
- Surface: 
- Defect: read structured output carries extra truncatedByBytes field violating oracle output schema (additionalProperties:false) and the port's own schema
- Evidence: executor.rs:52-53 vs read.ts:87-107,155-160

### file-rwe-tools — D6

- Severity/status: medium
- Surface: 
- Defect: large-file reads fail FS_TOO_LARGE in mod.rs path (oracle streams any size); executor.rs instead reads whole file unbounded — implementations disagree with oracle in opposite directions
- Evidence: u107a/mod.rs:154, executor.rs:121 vs read.ts:144-148

### file-rwe-tools — D7

- Severity/status: low
- Surface: 
- Defect: two divergent native read implementations; astral-pair truncation produces U+FFFD (window.rs) or whole scalar (text.rs) vs oracle lone surrogate
- Evidence: window.rs:53-63, text.rs:42-76 vs read-render.ts:69-71

### file-rwe-tools — D8

- Severity/status: medium
- Surface: 
- Defect: system-prompt guidance for read/write/edit entirely absent in native tree (three oracle sections)
- Evidence: git grep at central commit; oracle read.ts:69-76, write.ts:63-72, edit.ts:77-84

### hero-session-list-geometry — HSLG-001

- Severity/status: critical
- Surface: 
- Defect: Agent preset seat is outside the horizontal hero workspace row in Rust

### hero-session-list-geometry — HSLG-002

- Severity/status: critical
- Surface: 
- Defect: Session row always renders action buttons, omits timestamp/More context trigger, and duplicates pin glyph on pinned rows

### hero-session-list-geometry — HSLG-003

- Severity/status: major
- Surface: 
- Defect: Rust activity precedence puts completed/failed ahead of running and uses a 10px generic loading icon instead of the 14px StateDot spinner

### hero-session-list-geometry — HSLG-004

- Severity/status: minor
- Surface: 
- Defect: Workspace expand triangle is 16px instead of the oracle artwork default 14px

### hero-session-list-geometry — HSLG-005

- Severity/status: major
- Surface: 
- Defect: Session rows use 8px radius and a 2px focus-ring compensation instead of oracle 12px radius plus 3px transparent paint inset/border geometry

### hero-session-list-geometry — HSLG-006

- Severity/status: minor
- Surface: 
- Defect: First flat-list session row incorrectly gets 2px top margin

### memory-attribution — D1

- Severity/status: high
- Surface: 
- Defect: first-launch legacy-payload materialization peaks ~1.55GB tree RSS (npm 1.24GB) and writes 720MB to DSH_HOME
- Evidence: rss-samples.tsv 04:15:22-04:15:40Z; legacy-payload-evidence.txt

### memory-attribution — D2

- Severity/status: medium
- Surface: 
- Defect: steady-state node legacy worker 154-207MB (peak 490MB) dominates tree memory; worker replaced once during boot
- Evidence: rss-samples.tsv; analysis.json

### memory-attribution — D3

- Severity/status: low
- Surface: 
- Defect: Preview Notice modal shows no visible dismiss control and did not dismiss on Escape (unverified by-design)
- Evidence: screenshot-typing-041618.png; screenshot-after-esc.png

### memory-attribution — D4

- Severity/status: low
- Surface: 
- Defect: no settlement-time retire of transient assistant matches (divergence from oracle assembler.ts:305-345, bounded by MAX_MATCHES_PER_CONTEXT=128)
- Evidence: central-src browser.rs

### memory-base-light — MEM-BASE-1

- Severity/status: P1
- Surface: 
- Defect: Fresh-boot steady-state RSS 336 MiB exceeds the 150 MiB base/light-use product budget by 2.24x
- Evidence: measure-raw.json quiescent samples; steady breakdown shell 87.7 + host 51.2 + node 197.6 MiB

### memory-base-light — MEM-BASE-2

- Severity/status: P1
- Surface: 
- Defect: First-boot dependency installation explodes transient memory to ~952 MiB and writes ~1 GiB node_modules into profile
- Evidence: measure-raw.json startup peak sample at 13892ms: children 'npm install typescript@6.0.3' (155.5 MiB RSS) and 'addon-serialize@0.14.0 sherpa-onnx-node@1.13.8' install (649.6 MiB RSS) inside the app process tree; profile dir measured 1.0 GiB after run

### plugin-activate-matrix — PAM-D1

- Severity/status: high
- Surface: 
- Defect: Production HMR cannot be consumed by the Rust plugin manager, so activation changes are not live-applied

### plugin-activate-matrix — PAM-D2

- Severity/status: high
- Surface: 
- Defect: setPluginEnabled never reports overridden

### plugin-activate-matrix — PAM-D3

- Severity/status: high
- Surface: 
- Defect: Protected management bundles can be disabled through the mutation API

### plugin-activate-matrix — PAM-D4

- Severity/status: high
- Surface: 
- Defect: Enable-time platform/compatibility/bundle-patch validation is missing

### plugin-activate-matrix — PAM-D5

- Severity/status: high
- Surface: 
- Defect: Plugin-contributed settings/configuration visibility is not wired in GPUI

### plugin-activate-matrix — PAM-D6

- Severity/status: medium
- Surface: 
- Defect: Startup-only/no-HMR package-resolution publication is missing

### plugin-install-matrix — PIM-001

- Severity/status: critical
- Surface: discover
- Defect: GPUI has no integrated plugin-market Discover surface
- Impact: Market discovery, market install/update entry points, source editing, market error states, and central-index browsing are absent in GPUI.
- Evidence: ['central-src/rust/apps/dsh-gpui/Cargo.toml:12-44 lists dsh-client-ui-plugin-manager but no dsh-client-ui-plugin-market', 'central-src/rust/apps/dsh-gpui/src/plugin_manager.rs:13-32 imports only plugin-manager crates; mechanical grep found no ui-plugin-market/DiscoverController/pluginMarket reference in rust/apps/dsh-gpui', 'oracle packages/client/ui-plugin-market/src/client/index.ts:35-57 contributes a `discover` tab into `plugins.tab`']

### plugin-install-matrix — PIM-002

- Severity/status: high
- Surface: install events
- Defect: Install log stream is never emitted and install-state events are not oracle-shaped
- Impact: Install progress/log UI cannot represent central-registry attempts, failures, or completion faithfully.
- Evidence: ['central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1040-1043 emits one bare installing event before the registry loop', 'central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1082-1123 runs registry attempts without emitting attempt metadata', 'central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1781-1785 declares PLUGIN_MANAGER_INSTALL_LOG_EVENT, but grep shows the constant has no use other than its declaration', 'oracle packages/boot/pl

### plugin-install-matrix — PIM-003

- Severity/status: high
- Surface: install cancellation
- Defect: Cancellation state machine cannot report too-late and confirms cancellation before settlement/restoration
- Impact: Clients can believe files are restored while mutation is still active, and cancellation correctness in the install matrix fails.
- Evidence: ['central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1047-1050 initializes applying=false', 'grep over the file finds no assignment that ever sets applying=true', 'central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1268-1287 returns Cancelled immediately after setting a flag', 'oracle packages/boot/plugin-manager/src/index.ts:1104-1105 enters and announces applying', 'oracle packages/boot/plugin-manager/src/index.ts:1133-1148 returns too-late during applyi

### plugin-install-matrix — PIM-004

- Severity/status: critical
- Surface: install git/tarball
- Defect: Git/tarball installs select the alphabetically last dependency instead of the dependency that changed
- Impact: Git/tarball installation can enable/report the wrong bundle or fail unrelated rows; matrix git/tarball states fail.
- Evidence: ['central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1127-1152 derives no name for Git/tarball and falls back to dependencies.keys().last()', 'oracle packages/boot/plugin-manager/src/index.ts:1081-1090 diffs before/after dependencies and fails ambiguous-install unless exactly one target changed']

### plugin-install-matrix — PIM-005

- Severity/status: high
- Surface: inspect/error states
- Defect: Registry inspection collapses network/unknown/not-found outcomes and continues indiscriminately
- Impact: Discover/install preflight error states are wrong for central-registry outages, timeouts, malformed output, and mirror sync misses.
- Evidence: ['central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:799-863 silently continues transport errors and eventually returns NotFound for every failure', 'central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:764-769 treats any present `/dsh/bundle` JSON value as a bundle; oracle packages/boot/plugin-manager/src/index.ts:147-155 requires `dsh.bundle` to be a non-null object', 'oracle packages/boot/plugin-manager/src/index.ts:663-674 delegates to askRegistries', 'o

### plugin-install-matrix — PIM-006

- Severity/status: critical
- Surface: remove
- Defect: Removal omits stop-profile and bundle-in-use safety guards and skips the post-remove reload
- Impact: Removal can delete code underneath running plugins and leave lifecycle state inconsistent.
- Evidence: ['central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1300-1360 disables then directly runs pnpm remove; no stop-profile or bundle-in-use branch exists', 'oracle packages/boot/plugin-manager/src/index.ts:1156-1187 refuses stop-profile without HMR when the bundle/rows are running, refuses bundle-in-use, and publishes/reloads after successful removal']

### plugin-install-matrix — PIM-007

- Severity/status: high
- Surface: update version listing
- Defect: listVersions ignores the original install registry, misclassifies registry failures, and can return partial version metadata as success
- Impact: Update discovery can miss central/custom-registry versions or present incomplete/errorful data as authoritative.
- Evidence: ['central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1400-1407 builds the plan only from caller/configured registries; installed_from is never consulted', 'central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1427-1434 silently drops transport errors and labels every nonzero exit NotFound', 'central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1480-1483 breaks out of detail lookups but still returns Listed at 1509-1515', 'oracle packages/bo

### plugin-install-matrix — PIM-008

- Severity/status: critical
- Surface: update check
- Defect: Registry update target is not checked before mutation
- Impact: Invalid central-registry update targets cause unnecessary destructive remove/restore cycles and can compound failure.
- Evidence: ['central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1563-1648 validates only semver shape/order and constructs name@version; no registry existence, bundle declaration, or compatibility check occurs before install/remove', 'oracle packages/boot/plugin-manager/src/index.ts:763-766 calls checkRegistryUpdate before mutation', 'oracle packages/boot/plugin-manager/src/index.ts:853-875 requires the target to exist, declare a bundle, and accept the running DSH version before anythin

### plugin-install-matrix — PIM-009

- Severity/status: critical
- Surface: update recovery/progress
- Defect: Update recovery/progress diverges: no update-state events, no Git unreachable precheck, no enable-failure cleanup, wrong restore registry
- Impact: Update failure recovery can leave the wrong package installed or restore through the wrong registry, and users see no step progress.
- Evidence: ['central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1527-1735 contains no emission of PLUGIN_MANAGER_UPDATE_STATE_EVENT (grep finds only the constant declaration)', 'central-src/rust/crates/boot/plugin-manager/src/units/u094b/manager.rs:1665-1723 removes before install without a Git host reachability precheck, never removes a target that reached enable then failed, and restores with options.registry rather than installed_from', 'oracle packages/boot/plugin-manager/src/index.

### plugin-install-matrix — PIM-010

- Severity/status: high
- Surface: install git/spec-host errors
- Defect: Oracle Git connection/transport preflight is absent from the Rust install path
- Impact: Spec-host error states and self-hosted Git transport behavior do not match the oracle matrix.
- Evidence: ['mechanical grep of u094b/u094c found no checkGithubConnection/check_git/chooseGitTransport/choose_git_transport integration', 'oracle packages/boot/plugin-manager/src/index.ts:1009-1035 performs bounded GitHub connection checks, classifies spec-host failures, and streams the check as install-log', 'oracle packages/boot/plugin-manager/src/index.ts:1036-1046 chooses Git transport before pnpm add']

### plugin-invoke-matrix — D1

- Severity/status: blocker
- Surface: 
- Defect: Slash-command unary endpoints are not served by the Rust desktop host
- Evidence: matrix rows 1-2; excerpts/rust_apps_dsh_src_desktop_remote.rs.650-735.txt and .735-770.txt; mechanical-grep.txt

### plugin-invoke-matrix — D2

- Severity/status: blocker
- Surface: 
- Defect: The ported CommandRuntime is not composed into the product runtime or desktop command plane
- Evidence: mechanical-grep.txt shows no CommandRuntime::new/dsh_interaction_commands composition outside the owning crate; oracle-references.txt lines for ctx.commands service

### plugin-invoke-matrix — D3

- Severity/status: major
- Surface: 
- Defect: JS plugin command registrations are not captured or mirrored
- Evidence: mechanical-grep.txt: no commands.register/JsCommand capture in rust/crates/cordis/src/js_bridge; js_bridge mod excerpts list only tool/prompt/web capture surfaces

### plugin-invoke-matrix — D4

- Severity/status: blocker
- Surface: 
- Defect: Installed/legacy plugin tools cannot reach the production desktop model tool registry
- Evidence: rust/apps/dsh/src/desktop_remote.rs:678 opens BrowserBackend::open; rust/apps/web/src/backend.rs:1452 default legacy_tools=None; runtime_boot excerpt contains no JsToolMirrorService installation; mechanical-grep.txt

### plugin-invoke-matrix — D5

- Severity/status: blocker
- Surface: 
- Defect: The native plugin_manager tool always fails for lack of its authorization adapter
- Evidence: excerpts/rust_crates_boot_plugin-manager_src_units_u094c_tools.rs.377-523.txt lines 445-447; mechanical grep shows PluginManagerAuthorization only in its defining crate

### right-sidebar-panels — RSP-001

- Severity/status: critical
- Surface: right sidebar Browser access / More tools
- Defect: right sidebar Browser access / More tools
- Evidence: excerpts/rust-main-right-guide-and-menu.txt; excerpts/rust-main-keybindings.txt; excerpts/oracle-browser-definition.txt; excerpts/oracle-browser-shortcut.txt; logs/static-checks.log

### right-sidebar-panels — RSP-002

- Severity/status: critical
- Surface: right sidebar Browser page panel/loading and missing content states
- Defect: right sidebar Browser page panel/loading and missing content states
- Evidence: excerpts/rust-browser-frame-no-renderer.txt; excerpts/rust-browser-empty-viewport.txt; excerpts/oracle-browser-body.txt; logs/static-checks.log

### right-sidebar-panels — RSP-003

- Severity/status: major
- Surface: right sidebar terminal missing-terminal state
- Defect: right sidebar terminal missing-terminal state
- Evidence: excerpts/rust-main-terminal-render.txt; excerpts/rust-terminal-standalone-missing-state.txt; excerpts/oracle-terminal-missing-and-fit.txt; logs/static-checks.log

### right-sidebar-panels — RSP-004

- Severity/status: major
- Surface: right sidebar unknown content and empty-pane states
- Defect: right sidebar unknown content and empty-pane states
- Evidence: excerpts/rust-main-sidebar-fallthrough-and-shell-menu.txt; excerpts/oracle-sidebar-unavailable.txt; excerpts/oracle-sidebar-locales.txt

### right-sidebar-start-cards — D1-browser-card-missing

- Severity/status: high
- Surface: 
- Defect: The native Start guide omits the desktop oracle Browser card. Rust renders Workspace files, New terminal, then More tools; oracle desktop composes Workspace files (order 10), New terminal (20), Browser (30), then More tools.
- Evidence: runtime/02-start-guide-right-crop.png shows Workspace files, New terminal, More tools and no Browser card.

### right-sidebar-start-cards — D2-shortcut-chip-hardcoded-web-binding

- Severity/status: medium
- Surface: 
- Defect: Workspace files shortcut chip is hardcoded to web-style Alt+primary+P instead of reading the live shortcut catalog; native desktop oracle default is primary+P (⌘P on macOS), and Rust native ToggleFiles is actually secondary-shift-F.
- Evidence: runtime/02-start-guide-right-crop.png visibly shows ⌥⌘P on Workspace files.

### right-sidebar-start-cards — D3-unsafe-overflow-centering

- Severity/status: medium
- Surface: 
- Defect: Rust uses plain GPUI justify_center for the scrollable guide; oracle uses CSS justify-content: safe center so overflowing content falls back to start alignment and remains reachable.

### right-sidebar-start-cards — D4-existing-files-page-leaves-guide-open

- Severity/status: medium
- Surface: 
- Defect: Workspace files card mishandles the existing-page path: Rust selects an existing Files dock tab and returns before closing the source guide, while the oracle always reveals the page and then closes the guide.

### settings-appearance-effects — D1

- Severity/status: high
- Surface: 
- Defect: transcriptView has no production chat effect

### settings-appearance-effects — D2

- Severity/status: high
- Surface: 
- Defect: collapseTiming has no production chat effect

### settings-appearance-effects — D3

- Severity/status: high
- Surface: 
- Defect: foldedReplies has no production chat effect

### settings-appearance-effects — D4

- Severity/status: high
- Surface: 
- Defect: content font size does not resize primary chat content

### settings-appearance-effects — D5

- Severity/status: high
- Surface: 
- Defect: code font size and family do not affect Markdown code

### settings-appearance-effects — D6

- Severity/status: medium
- Surface: 
- Defect: font-family fallback lists are collapsed to their first family

### settings-appearance-effects — D7

- Severity/status: high
- Surface: 
- Defect: linkOpening has no transcript link-routing effect

### settings-appearance-effects — D8

- Severity/status: medium
- Surface: 
- Defect: non-theme chat settings are not optimistic/immediate at click time

### settings-permission-popovers — SPP-D1

- Severity/status: high
- Surface: 
- Defect: /permission popupSelect decoration is not integrated in the GPUI composer
- Impact: Picking /permission cannot open the oracle preset popover, searchable/current-marked option list, loading/error/retry states, or risk confirmation path.

### settings-permission-popovers — SPP-D2

- Severity/status: high
- Surface: 
- Defect: Permission menus do not dismiss on an outside pointer
- Impact: Menus remain open after clicks elsewhere, unlike every oracle Menu.

### settings-permission-popovers — SPP-D3

- Severity/status: high
- Surface: 
- Defect: Risk confirmation is an anchored inline panel, not the oracle modal
- Impact: The most safety-critical permission interaction has different visual hierarchy, placement, modality, dismissal/focus behavior, and controls. On settings it is also anchored upward even though the menu opens downward.

### settings-permission-popovers — SPP-D4

- Severity/status: medium
- Surface: 
- Defect: Composer permission trigger/menu use a generic shield instead of per-preset permission glyphs
- Impact: Users cannot visually distinguish permission modes in the composer the way the oracle permits; row geometry also differs because the icon column is absent.

### settings-permission-popovers — SPP-D5

- Severity/status: medium
- Surface: 
- Defect: Composer menu content and width do not match the oracle Menu
- Impact: Session menu rows are taller/noisier than oracle rows and the popover width/text truncation differ; long descriptions belong to the oracle slash popupSelect rows, not PermissionSelect Menu rows.

### settings-permission-popovers — SPP-D6

- Severity/status: medium
- Surface: 
- Defect: Narrow-composer compact permission mode is never enabled
- Impact: At narrow widths the label remains and composer crowding/overflow diverges from the oracle responsive behavior.

### settings-permission-popovers — SPP-D7

- Severity/status: medium
- Surface: 
- Defect: Settings default selection is shown optimistically before the revisioned write is accepted
- Impact: During slow or failed writes the Rust settings selector can display a value that was never accepted, while oracle keeps the last committed value plus saving state.

### settings-permission-popovers — SPP-D8

- Severity/status: low
- Surface: 
- Defect: Settings permission errors are appended below the row instead of replacing the row description
- Impact: Error-state vertical rhythm and copy duplication differ: Rust can show normal description plus a separate error, while oracle swaps the description to the error.

### slash-catalog — SLASH-CATALOG-001

- Severity/status: high
- Surface: catalog coverage
- Defect: Client command contributions are absent from the slash catalog
- Impact: /file and /model do not appear in the empty-query Add/Commands catalog and cannot be picked.

### slash-catalog — SLASH-CATALOG-002

- Severity/status: high
- Surface: popupSelect integration
- Defect: popupSelect commands are not integrated into the GPUI composer
- Impact: /model and /permission cannot show the oracle option popover; empty, no-results, load-failure retry, submission error, and confirmation states are absent.

### slash-catalog — SLASH-CATALOG-003

- Severity/status: high
- Surface: descriptor identity/canonical built-ins
- Defect: Command definitionId is dropped, so scoped/renamed first-party commands lose canonical presentation and aliases
- Impact: A scoped or renamed first-party command is mislabeled, misses its icon, and localized typed tokens are not resolved as in the oracle.

### slash-catalog — SLASH-CATALOG-004

- Severity/status: high
- Surface: catalog freshness/failure
- Defect: Command and skill catalogs are fetched once, are never invalidated, and failures become a permanent empty catalog
- Impact: Newly installed/removed commands and skills never appear or disappear, and one transient network failure makes the menu empty for the lifetime of the session.

### slash-catalog — SLASH-CATALOG-005

- Severity/status: medium
- Surface: skill grouping/collision semantics
- Defect: Skills are merged into the command list and cross-source duplicates are dropped instead of forming the independent skill source group
- Impact: The Commands/Skills grouping and title behavior differ, same-name skill rows vanish, and keyboard positions do not match the two-source oracle model.

### slash-catalog — SLASH-CATALOG-006

- Severity/status: high
- Surface: typed filtering/ranking
- Defect: Typed-query fuzzy ranking is observably different from the oracle
- Impact: The highlighted first row and every subsequent row can differ for typed queries, so Enter/Tab can select a different command.
- Evidence: textsearch-comparison.json / compare-textsearch.cjs. Concrete reproduction with names [model,big-model,model-list,mxoxdxexl], query `mdl`: oracle order [model,big-model,model-list,mxoxdxexl]; Rust order [model-list,model,big-model,mxoxdxexl].

### slash-catalog — SLASH-CATALOG-007

- Severity/status: medium
- Surface: icons
- Defect: Command icons are incomplete and permission uses the wrong artwork
- Impact: The slash catalog is visually distinguishable from oracle even when the same host commands load; permission communicates the wrong glyph.

### slash-catalog — SLASH-CATALOG-008

- Severity/status: high
- Surface: blocked/frozen states
- Defect: Blocked and frozen composer states do not suppress slash-trigger tracking
- Impact: A menu can remain or reopen during submission/locked composer states that the oracle closes, and owner-blocked composers do not disable the launcher.

### slash-catalog — SLASH-CATALOG-009

- Severity/status: medium
- Surface: programmatic launcher
- Defect: The plus/command-menu launcher mutates the draft instead of opening a synthetic menu over the current selection
- Impact: Clicking the plus button dirties user text, changes caret/revision and future submission behavior, unlike the oracle.

### slash-catalog — SLASH-CATALOG-010

- Severity/status: medium
- Surface: loading/empty group behavior
- Defect: Loading and empty behavior is collapsed into one aggregate state rather than independent source generations
- Impact: When commands are ready but skills are pending (or vice versa), Rust presents the partial roster without the independent pending-group skeleton; users cannot tell that more rows are still loading and the visible group model differs from the oracle.

### slash-catalog — SLASH-CATALOG-011

- Severity/status: medium
- Surface: popup filtering residual
- Defect: The unused Rust popupSelect filtering core does not implement the oracle text-search contract
- Impact: Even after popup integration, popup option filtering will rank/fold differently (for example full-width text and fuzzy ordering), affecting model/permission option selection.

### slash-enter-execution — D1

- Severity/status: unclassified
- Surface: 
- Defect: typed slash fallback does not strong-wait command catalog and can leak literal text as a prompt

### slash-enter-execution — D2

- Severity/status: unclassified
- Surface: 
- Defect: claimed command mode does not suppress slash trigger detection in arguments

### slash-enter-execution — D3

- Severity/status: unclassified
- Surface: 
- Defect: menu-open Enter is swallowed when there is no highlighted/ready row

### slash-enter-execution — D4

- Severity/status: unclassified
- Surface: 
- Defect: typed command dispatch clears draft before settlement and ignores admission misses

### stats-pills-elapsed — defect.fallback-decode-missing-start

- Severity/status: fail
- Surface: elapsed accounting fallback
- Defect: elapsed accounting fallback

### stats-pills-elapsed — defect.fallback-recursive-tool-time

- Severity/status: fail
- Surface: elapsed accounting fallback
- Defect: elapsed accounting fallback

### stats-pills-elapsed — defect.popover-trigger-toggle

- Severity/status: fail
- Surface: StatsPills/ContextMeter popover dismiss
- Defect: StatsPills/ContextMeter popover dismiss

### stats-pills-elapsed — defect.popover-escape-scope

- Severity/status: fail
- Surface: StatsPills/ContextMeter popover dismiss
- Defect: StatsPills/ContextMeter popover dismiss

### stop-click-cancel — SCC-1

- Severity/status: major
- Surface: 
- Defect: promptError surface completely unwired in GPUI composer; stop/send failures misrouted to transcript error rows
- Evidence: ['12-first-instance-auth-failure.png and 24-second-instance-post-submit.png: red transcript error rows render for control-plane failures', "mock-server.log: empty (no model route available fleet-wide; streaming itself blocked by other lanes' defects)"]

### stop-render-oracle — stop-svg-not-exact

- Severity/status: unclassified
- Surface: 
- Defect: shared cubic stop-fill path replaces oracle inline rect and raster output is not pixel-exact
- Evidence: ['svg-comparison.json', 'stop-svg-side-by-side.png', 'stop-svg-pixel-diff.json']

### stop-render-oracle — stop-tooltip-missing

- Severity/status: unclassified
- Surface: 
- Defect: no tooltip or Esc Esc shortcut presentation on either stop control
- Evidence: ['source-excerpts.txt', 'static-reference-counts.txt']

### stop-render-oracle — stop-accessibility-missing

- Severity/status: unclassified
- Surface: 
- Defect: clickable div plus hidden text does not provide oracle button aria-label/keyboard semantics
- Evidence: ['source-excerpts.txt', 'static-reference-counts.txt']

### stop-render-oracle — double-escape-unwired

- Severity/status: unclassified
- Surface: 
- Defect: fixed stop registration and EscapeShortcut have zero production references; plain Escape closes drawers
- Evidence: ['static-reference-counts.txt', 'source-excerpts.txt']

### stop-render-oracle — escape-helper-reset-generation-mismatch

- Severity/status: unclassified
- Surface: 
- Defect: dead helper fails to reset on invalid input and hardcodes generation zero
- Evidence: ['rust-shortcut-b94d864.rs', 'oracle-stop-shortcut.client.spec.ts']

### stop-render-oracle — runtime-primary-projection-incomplete

- Severity/status: unclassified
- Surface: 
- Defect: GPUI owner hardcodes blocked/access/attachment/upload inputs and approximates input phase
- Evidence: ['source-excerpts.txt']

### streaming-autoscroll — streaming-autoscroll-1

- Severity/status: unclassified
- Surface: 
- Defect: SA-1

### streaming-autoscroll — streaming-autoscroll-2

- Severity/status: unclassified
- Surface: 
- Defect: SA-2

### streaming-autoscroll — streaming-autoscroll-3

- Severity/status: unclassified
- Surface: 
- Defect: SA-3

### streaming-autoscroll — streaming-autoscroll-4

- Severity/status: unclassified
- Surface: 
- Defect: SA-4

### sync-session-multiclient — SMC-001

- Severity/status: critical
- Surface: events / exactly-once live follow
- Defect: Rust Host session/follow can duplicate committed events and cannot detect sequence gaps
- Impact: Desktop and web clients can render duplicate rows or apply duplicate projection/event side effects; missed events are silent, so clients diverge.
- Evidence: runtime-result.json checks.rename_follow_events: after one session/rename of session A at seq 0, both independent session/follow clients received exactly two identical session/title frames with seqs [0,0]; exactly_once_each=false. control_baselines and follow_snapshots were otherwise true.

### sync-session-multiclient — SMC-002

- Severity/status: critical
- Surface: events / control projection ownership
- Defect: Projection cell tokens are allocated independently by live attachments and Backend facades, causing cross-session aliasing and wrong/missing control frames
- Impact: session/control baselines and deltas are not trustworthy with multiple sessions/clients; one client can receive another session's projection state or no update at all.
- Evidence: runtime-result.json checks.control_projection_after_prompt: session A was prompted, but both independent session/control clients reported projection frames labeled sessionId smc-b-1795925019 (session B) for seqs 2,4,5,6,7,9; correct_session_frames_client1=0 and wrong_session_frames_client1>0. The test intentionally allocated the backend projection facade token for B before A after runtime attachment order A then B.

### sync-session-multiclient — SMC-003

- Severity/status: critical
- Surface: desktop client event synchronization
- Defect: Native GPUI session/follow has no carrier reconnect supervision, and restart permanently poisons the replacement generation
- Impact: The desktop client stops receiving durable prompt and assistant events while other clients continue, producing persistent multi-client divergence.

### sync-session-multiclient — SMC-004

- Severity/status: critical
- Surface: desktop client control reconnect
- Defect: Native GPUI control reconnect can deadlock while clearing projection stores
- Impact: Session list/running/ownership projection state freezes in desktop after reconnect while web clients continue to update.

### sync-session-multiclient — SMC-005

- Severity/status: major
- Surface: desktop client Host-event synchronization
- Defect: Native shell fragments one logical Host connection into independent per-stream websockets and does not repair Session state when the $events carrier is replaced
- Impact: Desktop session roster and running/ownership state can remain stale indefinitely even though unrelated streams still work.

### sync-session-multiclient — SMC-006

- Severity/status: major
- Surface: desktop client durable-event paging / rebaseline
- Defect: Desktop Host does not expose unary session/events, so native history paging and rebaseline reads fail with HTTP 404
- Impact: Native desktop cannot read bounded durable event pages outside the opening follow snapshot; older-history paging and recovery after invalidation/rebaseline are broken even before the restart defect.
- Evidence: runtime-result.json checks.duplicate_prompt_durable: POST /api/session/events on the freshly launched desktop Host returned HTTP 404 not found.

### sync-terminal-settings — STS-001

- Severity/status: critical
- Surface: session event synchronization / stale client
- Defect: NativeSessionEventStream opens exactly one session/follow websocket generation. When the carrier disconnects or the Host ends the stream, follow() returns an error but the object never reconnects, never invokes the stored StreamFailureListener, and never marks a retryable carrier loss. dispose() also aborts without awaiting quiescence. A client therefore silently stops receiving session events and remains stale.
- Evidence: remote.rs:846 creates gateway/internal session/follow carrier disconnected; the error only leaves follow(). The failure listener field is never used in remote.rs. No loop surrounds open/follow. Oracle restart/dispose contract at journal-stream.ts:223-241 keeps one logical stream across replacement generations and awaits stream disposal plus the consumer.

### sync-terminal-settings — STS-002

- Severity/status: critical
- Surface: session event stream restart
- Defect: restart() is functionally dead after first use/dispose. It sends true on the permanent self.stop watch channel, creates a fresh local stop channel and immediately discards it, then passes self.stop.subscribe() to the replacement task. Since self.stop remains true, the replacement follow loop exits at its first stop check. Errors from startup are explicitly discarded.

### sync-terminal-settings — STS-003

- Severity/status: critical
- Surface: session journal ordering, repair, assistant stream
- Defect: The native adapter appends SessionFollowFrame::Event directly and forwards AssistantStream directly. It does not validate assistant-stream revision contiguity, detect duplicate/overlapping durable events, detect sequence gaps, repair through a bounded Host page, reject a resumed snapshot behind the last applied cursor, or buffer older entries. bufferOlder is an explicit no-op.

### sync-terminal-settings — STS-004

- Severity/status: critical
- Surface: forwarded remote events / multi-client waterfall behavior
- Defect: One GPUI process opens at least three independent owner $events streams (general shell, permission/settings listener, and Models invalidation listener). All three filter for emit frames and provide no waterfall dispatch, cancellation handling, or $events/result call. The Host deliberately delivers each scoped waterfall to every owner event client; these duplicate native deliveries remain unanswered, so scoped remote events can hang until disconnect, and first-result/delegation semantics are not 

### sync-terminal-settings — STS-005

- Severity/status: high
- Surface: terminal close/create race
- Defect: TerminalView::close in Rust detaches and immediately calls remote.close. Unlike the oracle it does not wait for an in-flight creation attempt. If close is pressed while create is still unresolved, close can reach the Host before allocation commits and report missing terminal; creation can then complete afterward, leaving a live orphaned terminal that this client removed from inventory.

### sync-terminal-settings — STS-006

- Severity/status: high
- Surface: terminal stale-client cleanup
- Defect: Rust dispose() only aborts tokens/tasks and returns; it does not await detached stream iterator/input-task quiescence. detach() aborts the connector JoinHandle and attachment token without tracking or joining the asynchronous cleanup. Consumers can therefore observe late frames or input completion after plugin unload, contrary to the oracle guarantee that dispose returns after active and previously detached stream iterators have closed.

### sync-terminal-settings — STS-007

- Severity/status: medium
- Surface: terminal input-control broadcast on drop
- Defect: TerminalAttachment::detach broadcasts state when the controlling attachment detaches, but Drop removes the follower/controller without that broadcast. The Rust public contract says dropping the attachment detaches it; other clients can therefore retain a stale writable/controller state if the owning integration drops rather than explicitly awaits detach.

### terminal-basic — D1

- Severity/status: user-visible
- Surface: 
- Defect: discover_shells returns alphabetical order instead of default-first preference order
- Evidence: terminal/shells returned [{bash,/opt/homebrew/bin/bash},{zsh,/bin/zsh}] while terminal/create resolved the default shell to /bin/zsh; oracle would return zsh first

### terminal-basic — D2

- Severity/status: lifecycle-correctness
- Surface: 
- Defect: close() does not await or own in-flight creation; terminal can survive a successful close

### terminal-basic — D3

- Severity/status: process-leak
- Surface: 
- Defect: post-spawn cancellation path drops the spawned process without termination; failed-allocation tracking missing entirely

### terminal-basic — D4

- Severity/status: frame-stream-parity
- Surface: 
- Defect: newly attached follower receives an extra state frame the oracle never emits

### terminal-basic — D5

- Severity/status: frame-stream-parity
- Surface: 
- Defect: TerminalAttachment Drop clears input controller without broadcasting the release

### terminal-basic — D6

- Severity/status: ordering-parity
- Surface: 
- Defect: terminal roster/list ordering is nondeterministic HashMap iteration instead of insertion order

### terminal-lifecycle — TL-D1

- Severity/status: critical
- Surface: 
- Defect: Closing during creation can orphan a committed terminal
- Impact: A shell the user closed remains running, appears in the host roster/quota, and is reclaimed only by unattended cleanup if at all.
- Evidence: 16 overlapping create/close probes produced 7 surviving running terminals. In race-0/1/4/5 terminal/create itself returned terminal/unavailable "Terminal was closed in this Session" yet terminal/list contained the running terminal, proving close did not join allocation cleanup.

### terminal-lifecycle — TL-D2

- Severity/status: critical
- Surface: 
- Defect: Pending/failed allocation lifecycle and quota accounting are missing
- Impact: Terminal limit/list semantics diverge and failed startup resources can escape ownership.
- Evidence: not runtime-confirmed in this lane; exact static mismatch

### terminal-lifecycle — TL-D3

- Severity/status: critical
- Surface: 
- Defect: Session-owner disposal drops terminals before cleanup success, making failures unretryable
- Impact: A failed cleanup permanently orphans the process and removes it from list/roster even though it may still run.
- Evidence: not runtime-confirmed in this lane; exact static mismatch

### terminal-lifecycle — TL-D4

- Severity/status: major
- Surface: 
- Defect: Retry after terminal-list failure reuses the cached failure
- Impact: Oracle rediscovers the terminal; Rust repeats the stale failure and the tab cannot recover.
- Evidence: not runtime-confirmed in this lane; exact static mismatch

### terminal-lifecycle — TL-D5

- Severity/status: major
- Surface: 
- Defect: New terminal after exit/closure opens an additional tab instead of replacing the ended tab
- Impact: Oracle replaces the corpse in place and its close path cleans the retained record; Rust accumulates exited tabs/retained terminals, which also count toward the terminal limit.
- Evidence: not runtime-confirmed in this lane; exact static mismatch

### terminal-lifecycle — TL-D6

- Severity/status: major
- Surface: 
- Defect: Missing-terminal empty state and replacement action are absent from the GPUI body
- Impact: Oracle shows the localized unavailability message and a New terminal button; Rust falls through to the normal blank terminal surface with only bottom error text and no in-place recovery action.
- Evidence: not runtime-confirmed in this lane; exact static mismatch

### terminal-lifecycle — TL-D7

- Severity/status: major
- Surface: 
- Defect: Agent-terminal roster removal bypasses close-handler cleanup and leaves client attachments mounted
- Impact: Oracle removes the binding/view and joins cleanup through the close path. Rust drops the presentation without invoking its detach callback, so the controller view can remain mounted with its stream/attachment and binding state leaked.
- Evidence: not runtime-confirmed in this lane; exact static mismatch

### terminal-lifecycle — TL-D8

- Severity/status: minor
- Surface: 
- Defect: Focused terminal renders two overlapping cursor blocks, one with unscaled hard-coded metrics
- Impact: Two translucent blocks overlap/darken and diverge in position or size when terminal font scaling changes, unlike the oracle's single xterm cursor.
- Evidence: not runtime-confirmed in this lane; exact static mismatch

### terminal-lifecycle — TL-D9

- Severity/status: minor
- Surface: 
- Defect: Host terminal list order is nondeterministic
- Impact: Roster ordering and the order in which Agent terminal tabs auto-open can change nondeterministically, unlike the oracle.
- Evidence: Sequential creates order-a/order-b/order-c were listed as order-b/order-c/order-a in the confirming probe run.

### thinking-rows-oracle — D1

- Severity/status: major
- Surface: streaming Think row state propagation
- Defect: Streaming reasoning can never enter running state in the production flat GPUI transcript. It uses settled first-line behavior and never exposes the running visual/state transition.

### thinking-rows-oracle — D2

- Severity/status: major
- Surface: Think row shimmer, icon/state chrome, streaming clipping, font metrics
- Defect: The Think header is visually/statically different in both running and expanded states: no moving shimmer, incorrect running color treatment, no chevron-up/hover disclosure affordance, wrong streaming overflow treatment, and no font-delta sizing.

### thinking-rows-oracle — D3

- Severity/status: major
- Surface: nested Think disclosure reset when a Turn folds
- Defect: A manually expanded Think row stays expanded after its parent process is folded and reopened, violating the oracle reset semantics.

### thinking-rows-oracle — D4

- Severity/status: major
- Surface: stopped/failed Turn process always-open invariant
- Defect: Stopped, interrupted, and failed turns can be folded/collapsed in GPUI even though the oracle forbids folding them and disables the collapse control.

### thinking-rows-oracle — D5

- Severity/status: major
- Surface: running status shimmer, numeric stability, and divider visibility
- Defect: The running-turn row lacks the moving shimmer, may show digit jitter from proportional numerals, and displays the horizontal divider in states where the oracle hides it.

### thinking-rows-oracle — D6

- Severity/status: major
- Surface: running elapsed freeze while disconnected/paused
- Defect: Elapsed time continues advancing during connection loss instead of freezing at the last observable duration.

### thinking-rows-oracle — D7

- Severity/status: major
- Surface: running whale animation
- Defect: The whale is a static first PNG frame rather than the oracle animated tail.

### thinking-rows-oracle — D8

- Severity/status: major
- Surface: Turn collapse presentation policy and generation-aware open state
- Defect: Completed-turn collapse state transitions do not follow user presentation preferences or the oracle generation model; verbose/no-fold and folded-reply choices do not affect the flat transcript.

### thinking-rows-oracle — D9

- Severity/status: minor
- Surface: completed Turn footer micro-transition and primitive shimmer implementation
- Defect: State transitions are abrupt and the shared shimmer primitive itself is not oracle-equivalent even where a future caller uses it.

### tool-rows-oracle — TOOLROWS-001

- Severity/status: critical
- Surface: trajectory/activity ledger integration
- Defect: GPUI executable does not integrate the Trajectory conversation view at all.

### tool-rows-oracle — TOOLROWS-002

- Severity/status: major
- Surface: chat nested tool rows
- Defect: Nested subcalls are flattened and lose the oracle nested bordered container geometry.

### tool-rows-oracle — TOOLROWS-003

- Severity/status: major
- Surface: chat nested tool identity
- Defect: Reconstructed exact tool blocks hard-code parent_call_id to None and sub_calls to empty, corrupting nested-call semantics.

### tool-rows-oracle — TOOLROWS-004

- Severity/status: major
- Surface: generic tool row disclosure affordance
- Defect: Collapsed rows lack the oracle hover/focus down-chevron preview and hover color transition.

### tool-rows-oracle — TOOLROWS-005

- Severity/status: major
- Surface: tool row error/stopped state color
- Defect: Rust applies error/warning color to the whole row icon/title; oracle colors only the summary segment.

### tool-rows-oracle — TOOLROWS-006

- Severity/status: major
- Surface: single-file tool expansion body
- Defect: Rust exposes raw input JSON for single-file rows that the oracle suppresses.

### tool-rows-oracle — TOOLROWS-007

- Severity/status: major
- Surface: terminal-backed tool state
- Defect: Nonzero/failed terminal completion is not promoted to row error state in Rust assembly.

### tool-rows-oracle — TOOLROWS-008

- Severity/status: major
- Surface: tool row expansion persistence
- Defect: Expansion keys include row seq, which changes when a running call receives its result, so manual expansion is lost.

### tool-rows-oracle — TOOLROWS-009

- Severity/status: major
- Surface: whole-turn process disclosure
- Defect: Rust renders process chevrons/interaction for every TurnStatus row without the oracle hasContent/canCollapse gate.

### upload-gates-retry — UPG-1

- Severity/status: critical
- Surface: composer upload intake, staged rail, send gate, retry controls
- Defect: composer upload intake, staged rail, send gate, retry controls
- Evidence: The GPUI composer constructs attachment_count=0, upload_denied=true, file_intake_available=false, uploads_pending=false; its slot renderer has no InputBarSlot::Attachments arm; prompt echo and prompt wire content are always attachments Vec::new()/single text part. Exact-commit grep found no ConversationController, create_drafts, retry_file_upload, or file_uploads use in rust/apps/dsh-gpui/src.

### upload-gates-retry — UPG-2

- Severity/status: major
- Surface: owner/principal permission behavior for prompt/cancel/upload
- Defect: owner/principal permission behavior for prompt/cancel/upload
- Evidence: Oracle reads Session-scope useAccess for session/prompt, session/cancel, and fileUploads/upload. GPUI comments say explicit access maps enable owner/viewer projection, but session_access contains workspace/rename/fork endpoints only; no prompt/cancel/upload entries. Composer facts then hard-code prompt_denied=false,cancel_denied=false,upload_denied=true.

### upload-gates-retry — UPG-3

- Severity/status: major
- Surface: image draft failure state must block submission rather than downgrade inline
- Defect: image draft failure state must block submission rather than downgrade inline
- Evidence: Oracle imageReceipts includes every image draft that has any upload state and calls uploadFor, which throws unless that state is ready. Rust uses ready_receipt and otherwise encodes inline, so uploading/error upload states are indistinguishable from intentionally uploadless subagent-continuation images.

### upload-gates-retry — UPG-4

- Severity/status: major
- Surface: retry/supersession stale progress isolation
- Defect: retry/supersession stale progress isolation
- Evidence: Oracle progress first verifies this.fileUploadOperations.get(id)?.controller === controller. Rust progress closure checks only that the attachment id still has an upload entry; it does not verify that its cancellation token is still the current operation.

### upload-gates-retry — UPG-5

- Severity/status: major
- Surface: successful prompt acceptance and attachment ownership/echo lifecycle
- Defect: successful prompt acceptance and attachment ownership/echo lifecycle
- Evidence: Oracle registers local echo before serialization, carries attachment preview/file refs in beginSubmission, races Host acceptance, treats acceptance as success, seeds durable image cache on observed retirement, and releases/revokes attachments exactly once. Rust service explicitly defers echo placement, has no acceptance race/retirement transaction, and the actual app always registers attachments: Vec::new() with on_retire: None.

### upload-gates-retry — UPG-6

- Severity/status: minor
- Surface: composer disposal quiescence
- Defect: composer disposal quiescence
- Evidence: Oracle disposal aborts controllers, awaits every pending upload operation, clears the queue/attachments/uploads, and revokes previews. Rust synchronously aborts/drains/clears but never awaits the spawned upload tasks.

### usage-panel-dismiss — D1

- Severity/status: major
- Surface: 
- Defect: No outside-pointer dismissal of the turn usage panel

### usage-panel-dismiss — D2

- Severity/status: major
- Surface: 
- Defect: No Escape dismissal of the turn usage panel

### usage-panel-dismiss — D3

- Severity/status: moderate
- Surface: 
- Defect: Multiple usage panels open simultaneously; no sibling exclusion

### usage-panel-dismiss — D4

- Severity/status: moderate
- Surface: 
- Defect: Panel placement lacks viewport clamping, flip fallbacks, and scroll

### workspace-rows-icons — folder-active-color-rule

- Severity/status: fail
- Surface: 
- Defect: {'id': 'folder-active-color-rule', 'status': 'fail', 'oracle': 'Rows.tsx:204 uses containsCurrentDescendant || (group.expanded && group.containsCurrent)', 'rust

### workspace-rows-icons — hover-folder-to-chevron-and-actions-reveal

- Severity/status: fail
- Surface: 
- Defect: {'id': 'hover-folder-to-chevron-and-actions-reveal', 'status': 'fail', 'oracle': 'Rows.module.css:156-162 hover swaps folder for chevron; :266-270 reveals proje

### workspace-rows-icons — expanded-chevron-size-rotation-motion

- Severity/status: fail
- Surface: 
- Defect: {'id': 'expanded-chevron-size-rotation-motion', 'status': 'fail', 'oracle': 'artwork.ts:42 triangle-right-fill default size 14; Rows.tsx:231-233 applies no size

### workspace-rows-icons — tree-indent-and-section-spacing

- Severity/status: fail
- Surface: 
- Defect: {'id': 'tree-indent-and-section-spacing', 'status': 'fail', 'oracle': 'WorkspaceBrowser.tsx:520 puts depth*12px in --dsh-workspace-indent on the whole group sec

### workspace-rows-icons — session-row-base-geometry

- Severity/status: fail
- Surface: 
- Defect: {'id': 'session-row-base-geometry', 'status': 'fail', 'oracle': 'Rows.module.css:1-16 shared radius-md(12px), padding 0 8px, paint-inset border/background-clip;

### workspace-rows-icons — session-resting-trailing-content

- Severity/status: fail
- Surface: 
- Defect: {'id': 'session-resting-trailing-content', 'status': 'fail', 'oracle': 'Rows.tsx:650-662 renders compact pending label or relative time, trailing seats, and one

### workspace-rows-icons — session-hover-action-strip

- Severity/status: fail
- Surface: 
- Defect: {'id': 'session-hover-action-strip', 'status': 'fail', 'oracle': 'Rows.tsx:664-678 renders contextMenu.button first then sidebar.workspaces.session.row.action e

### workspace-rows-icons — search-result-row-geometry

- Severity/status: fail
- Surface: 
- Defect: {'id': 'search-result-row-geometry', 'status': 'fail', 'oracle': 'Rows.module.css:32-48 search rows are column flex, min-height 48, radius-lg(16), padding 4px 9

### workspace-rows-icons — drag-insert-marker-chevron

- Severity/status: fail
- Surface: 
- Defect: {'id': 'drag-insert-marker-chevron', 'status': 'fail', 'oracle': 'Rows.module.css:354-394 and browser-styles.client.spec.ts:100-119 require a 12px strip with tw

