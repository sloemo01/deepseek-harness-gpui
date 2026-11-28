# Workspace, terminal, branching, and session-persistence audit

Baseline: `fe4a6a311b4462f759e848d44f13435995e67ab2` (`fe4a6a311b`). Lane: `workspace-terminal-branching`.

## Method

- Read-only static comparison of the integrated Rust rewrite against the TypeScript oracle. No production files were edited; no cargo check/build/test or broad compilation was run.

- Inspected the GPUI product shell, workspace/terminal controller seams, converted client units, JSONL/session persistence code, runtime wiring, and oracle workflows.

- Used the checkout's unmodified `rust/tools/ts2rust-extract.mjs` and `rust/tools/ts2rust-skeleton.mjs`. Generated IR evidence: `ir/workspace-oracle-ir.json` and `ir/session-persistence-oracle-ir.json`; skeleton comparison evidence: `skeletons/workspace` and `skeletons/session-persistence`.

- Supporting evidence: `structured-output.json`, `evidence-index.json`, `defects.csv`, and `integration-scan.json`.

## Counts

- Defects: **12** — critical **4**, high **6**, medium **2**, low **0**.

- Remediation lanes: **10** — 1 small, 2 medium, 4 large, 3 xlarge.

## Findings

### WTB-001 — GPUI transcript has no branch action, so completed turns cannot be forked (critical, high confidence)

- Area/lane size: branching/session branching / large.

- Rust paths: `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`, `rust/apps/dsh-gpui/src/remote.rs`.

- Oracle paths: `packages/client/ui-chat/src/client/apply.ts`, `packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx`.

  - Evidence: rust/apps/dsh-gpui/src/main.rs:23 imports the simplified transcript rows/render_row path; main.rs:3954-3957 renders every chat row through render_row with no branch callback.

  - Evidence: rust/crates/client/ui-chat/src/units/u115a/transcript.rs:19-47 defines only User/Assistant/Reasoning/Process/Notice/Error rows and transcript.rs:145-187 renders no branch control.

  - Evidence: rust/apps/dsh-gpui/src/remote.rs:206-208 exposes session/fork transport, but no GPUI product path calls it.

  - Evidence: packages/client/ui-chat/src/client/apply.ts:321-328 forks at the completed-turn seq and opens the child; TurnTailNodeView.tsx:68-71 invokes forkAt from the branch action.

- User impact: Users cannot branch a conversation at a completed turn, a core session-navigation workflow; fork lineage and title-increment behavior are unreachable in the native shell.

- Remediation: Wire the migrated turn-tail/branch presentation into the GPUI transcript, gate it on session/fork access and completed-turn availability, invoke ClientSessions fork with increaseTitle, and navigate to the child session with success/error feedback.

### WTB-002 — Every session switch installs another uncancellable polling task that can overwrite the active transcript (critical, high confidence)

- Area/lane size: navigation/product workflows / medium.

- Rust paths: `rust/apps/dsh-gpui/src/main.rs`.

- Oracle paths: `packages/client/ui-workspace/src/client/navigation.ts`, `packages/api/session-controller/src/client/sessions/service.ts`.

  - Evidence: rust/apps/dsh-gpui/src/main.rs:236-269 starts a loop that polls binding.event_source forever and writes runtime.replace_entries for that binding.

  - Evidence: The loop has no cancellation token, generation check, or comparison with the currently retained session; it stops only when the whole ChatRuntime entity cannot be updated.

  - Evidence: main.rs:1868-1880 calls install_session_runtime for every workspace selection and main.rs:1775-1780 does so for every new session, so multiple stale pollers coexist after navigation.

  - Evidence: The oracle central navigation replaces the main session reference rather than layering independent forever-pollers (packages/client/ui-workspace/src/client/navigation.ts:320-328 and surrounding session opening logic).

- User impact: After switching sessions, stale sessions can race the selected session and replace the visible transcript with the wrong conversation; repeated navigation also leaks tasks and increases CPU/memory use.

- Remediation: Give each installed session runtime a generation/cancellation owner, cancel the prior poller before installing a replacement, and make publishing conditional on the current SessionReference generation.

### WTB-003 — Workspace management is not integrated: the browser is flat, sessions are created unowned, and Add Workspace is discarded (critical, high confidence)

- Area/lane size: workspace management / xlarge.

- Rust paths: `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/api/workspace-controller/src/units/u005a/types.rs`, `rust/crates/api/workspace-controller/src/units/u005a/model.rs`, `rust/crates/api/workspace-controller/src/units/u005a/service.rs`.

- Oracle paths: `packages/client/ui-workspace/src/client/index.ts`, `packages/client/ui-workspace/src/client/navigation.ts`, `packages/client/ui-workspace/src/client/tree.ts`, `packages/api/workspace-controller/src/client/index.ts`.

  - Evidence: rust/apps/dsh-gpui/src/main.rs:503-506 initializes WorkspaceBrowserSnapshot with group_by Flat; main.rs:1815-1818 fills flat and explicitly clears groups.

  - Evidence: main.rs:530-532 matches ArchivedSessionRequested, AddWorkspace, and ClearSearch with an empty arm.

  - Evidence: main.rs:1767-1772 creates every new session with workspace_id None and cwd from process current_dir, so durable workspace membership is never requested.

  - Evidence: The Rust workspace-controller client model/types exist under rust/crates/api/workspace-controller/src/units/u005a but are not referenced by remote.rs or main.rs.

  - Evidence: The oracle derives real workspace groups from Host Workspace membership (packages/client/ui-workspace/src/client/tree.ts:333-355,439-456) and startSession chooses current/recent workspace identity before opening (navigation.ts:342-363).

- User impact: Users cannot add, group, reorder, or reliably work across multiple workspaces; new conversations lose durable workspace membership and the sidebar cannot reflect the Host workspace model.

- Remediation: Integrate the Rust workspace-controller remote/follow model into the GPUI shell, populate grouped WorkspaceBrowser snapshots, route Add Workspace through directory flow/create, pass workspace_id on session creation, and keep order/membership synchronized.

### WTB-004 — Archive, unarchive, pin, rename, and session row actions are present as converted components but never wired to Host mutations (high, high confidence)

- Area/lane size: workspace management / large.

- Rust paths: `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/client/ui-workspace/src/units/u163c/archive.rs`, `rust/crates/client/ui-workspace/src/units/u163c/pin.rs`, `rust/crates/client/ui-workspace/src/units/u163c/rename.rs`, `rust/crates/api/workspace-controller/src/units/u005a/types.rs`.

- Oracle paths: `packages/client/ui-workspace/src/client/index.ts`, `packages/client/ui-workspace/src/client/session-actions/context-menus.tsx`, `packages/api/workspace-controller/src/client/index.ts`.

  - Evidence: rust/apps/dsh-gpui/src/main.rs:530-532 explicitly does nothing for ArchivedSessionRequested.

  - Evidence: main.rs:1803-1811 builds SessionNode values without archived or pin state; archived is only read as the default false value during search at main.rs:1841-1848.

  - Evidence: u163c archive/pin/rename modules are presentation/action pieces, but the GPUI shell never invokes workspace archive/pin/unarchive/rename Remote operations.

  - Evidence: The oracle registers archive/pin row actions and rename/archive overlays in packages/client/ui-workspace/src/client/index.ts:406-421 and exposes unarchive/create/rename/delete/reorder mutation callbacks around lines 363-375.

- User impact: Users cannot hide inactive work, restore archived conversations, pin important sessions, or rename sessions from the native workspace browser; archived state can also be represented incorrectly.

- Remediation: Wire workspace-controller mutations and baseline pinned/archived sets into the GPUI workspace browser, including row buttons, context menu entries, confirmations, undo/filter toast behavior, and session rename.

### WTB-005 — Workspace session search is a local filter of already loaded rows rather than the Host session search contract (medium, high confidence)

- Area/lane size: navigation/product workflows / medium.

- Rust paths: `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/client/ui-workspace/src/units/u163a/view.rs`.

- Oracle paths: `packages/client/ui-workspace/src/client/index.ts`, `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.tsx`, `packages/client/ui-workspace/src/client/tree.ts`.

  - Evidence: rust/apps/dsh-gpui/src/main.rs:1822-1850 lowercases the query, immediately sets searching false and has_more false, and filters only workspace_snapshot.flat by title/id/cwd.

  - Evidence: No cancellation, loading state, remote result limit, snippet, or Host hasMore is represented.

  - Evidence: packages/client/ui-workspace/src/client/index.ts:181-185 calls sessions.search(query, signal); WorkspaceBrowser.tsx:1189-1222 performs the asynchronous bounded remote search and tree.ts:593-641 merges remote content results with local ordering and hasMore.

- User impact: Search misses matching message content and older/unloaded sessions, reports no truncation hint, and can show stale local results as if they were authoritative.

- Remediation: Bind the workspace browser search input to the Rust session/search Remote operation with cancellation, loading state, result limit, snippet/ordering merge, and hasMore presentation.

### WTB-006 — The file workspace is fixed at process launch/DSH_WORKSPACE and does not follow the selected session workspace (high, high confidence)

- Area/lane size: workspace management / large.

- Rust paths: `rust/apps/dsh-gpui/src/workspace_files.rs`, `rust/apps/dsh-gpui/src/main.rs`.

- Oracle paths: `packages/client/ui-workspace/src/client/navigation.ts`, `packages/client/ui-sidebar-files/src/client/search-workspace.ts`.

  - Evidence: rust/apps/dsh-gpui/src/workspace_files.rs:61-86 constructs WorkspaceBackend once from DSH_WORKSPACE or std::env::current_dir and canonicalizes that fixed root.

  - Evidence: rust/apps/dsh-gpui/src/main.rs:553-556 stores that backend once at shell construction; select_workspace_session at main.rs:1868-1880 changes only the session runtime and never rebinds the file root.

  - Evidence: New sessions likewise use process current_dir at main.rs:1763-1772 rather than a workspace-controller workspace path.

  - Evidence: The oracle navigation selects a durable Workspace and opens sessions within it (packages/client/ui-workspace/src/client/navigation.ts:342-363).

- User impact: After opening a conversation belonging to another workspace, the file tree, preview, file operations, and open-in-app actions still target the launch directory, exposing the wrong project files.

- Remediation: Resolve the active session/workspace cwd through workspace/session state, rebind or key the file backend by workspace identity, invalidate stale scans/previews/operations atomically, and keep manual DSH_WORKSPACE launch behavior as an explicit fallback.

### WTB-007 — Sidebar terminals bypass the Host terminal-controller and are not session-scoped, reconnectable, or agent-aware (high, high confidence)

- Area/lane size: terminal behavior / xlarge.

- Rust paths: `rust/apps/dsh-gpui/src/terminal.rs`, `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/api/terminal-controller/src/units/u004c/model.rs`, `rust/crates/api/terminal-controller/src/units/u004c/remote.rs`.

- Oracle paths: `packages/api/terminal-controller/src/types.ts`, `packages/api/terminal-controller/src/client/model.ts`, `packages/client/ui-sidebar-terminal/src/client/terminal.tsx`.

  - Evidence: rust/apps/dsh-gpui/src/terminal.rs:203-214 spawns a portable_pty directly in the GUI process and hardcodes DSH_SESSION_ID=gpui-local; terminal.rs:614-623 chooses process current_dir/HOME rather than a Session cwd.

  - Evidence: main.rs:663-665 constructs the local TerminalManager directly and main.rs:1916 calls terminal_manager.create; no use is made of the converted rust/crates/api/terminal-controller u004c client model.

  - Evidence: packages/api/terminal-controller/src/types.ts:16-18 scopes WebTerminalId to one Session/Host lifetime, types.ts:31-40 carries Session cwd and limits, and types.ts:64-69 carries origin/control/sandbox state.

  - Evidence: packages/api/terminal-controller/src/client/model.ts:68-102,157-180,181-210 implements retained Host processes, recovery, and reconnecting streams.

- User impact: Terminals disappear with the GUI process, cannot be recovered after disconnect/restart, are associated with the wrong Session/workspace, and cannot represent agent-created/control-handoff/sandboxed terminals.

- Remediation: Replace the app-local portable-pty manager with the converted terminal-controller client model and stream transport; key terminal inventory/tabs by SessionId, preserve process retention/reconnect, surface environment limits, shell preference, control state, sandbox badges, and close semantics.

### WTB-008 — Terminal fit resizes every running terminal to the visible sidebar grid, corrupting background terminal dimensions (high, high confidence)

- Area/lane size: terminal behavior / small.

- Rust paths: `rust/apps/dsh-gpui/src/main.rs`.

- Oracle paths: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx`, `packages/api/terminal-controller/src/client/model.ts`.

  - Evidence: rust/apps/dsh-gpui/src/main.rs:2592-2607 computes one fit grid and loops over all snapshots, resizing every running terminal whenever dimensions differ.

  - Evidence: The oracle measures and resizes only the currently mounted, visible, writable terminal view: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:122-125 and 191-200; its model sends resize for that one attachment at packages/api/terminal-controller/src/client/model.ts:244-252.

- User impact: Background terminals unexpectedly rewrap/full-screen applications redraw at the wrong size, and switching tabs can repeatedly mutate every shell rather than only the visible one.

- Remediation: Move resize ownership into each terminal tab/view attachment and issue fit-driven resize only for the active visible writable terminal, preserving independent per-terminal dimensions.

### WTB-009 — Terminal rendering reduces the emulator to unstyled plain text instead of preserving terminal formatting and true scrollback behavior (medium, high confidence)

- Area/lane size: terminal behavior / large.

- Rust paths: `rust/apps/dsh-gpui/src/terminal.rs`, `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs`, `rust/crates/client/ui-sidebar-terminal/src/units/u168c/theme.rs`.

- Oracle paths: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx`, `packages/client/ui-sidebar-terminal/src/client/terminal-theme.ts`, `packages/api/terminal-controller/src/client/model.ts`.

  - Evidence: rust/apps/dsh-gpui/src/terminal.rs:384 snapshots state.parser.screen().contents() as one String; contents carries no cell attributes/colors.

  - Evidence: main.rs:2743-2761 splits that String into lines and renders plain SharedString rows; no styled spans, inverse/video attributes, palette, or scrollback-position model is used.

  - Evidence: The oracle writes the original snapshot/output byte stream into xterm at packages/client/ui-sidebar-terminal/src/client/terminal.tsx:157-166 and applies terminal palette/cursor behavior through terminal-theme.ts.

  - Evidence: The oracle terminal model acknowledges ordered snapshot/output frames at packages/api/terminal-controller/src/client/model.ts:346-390 rather than replacing the screen with plain text snapshots.

- User impact: Colored output, inverse video, bold/dim styling, full-screen terminal UI cues, and reliable scrollback semantics are lost or misleading in the native terminal.

- Remediation: Extend the GPUI terminal presentation contract to carry styled cells/rows or incrementally consume encoded output, implement palette/theme behavior and scrollback viewport state, and add oracle-derived terminal rendering fixtures.

### WTB-010 — Rust session-persistence backends are not composed into any application runtime or profile (critical, high confidence)

- Area/lane size: session persistence / xlarge.

- Rust paths: `rust/Cargo.toml`, `rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs`, `rust/crates/session/session-persistence-sqlite/src/units/u027c/sqlite.rs`, `rust/apps/dsh-gpui/src/remote.rs`.

- Oracle paths: `packages/bundle/base/cordis.patch.yml`, `packages/bundle/base/package.json`, `packages/bundle/headless/src/index.ts`.

  - Evidence: rust/Cargo.toml includes crates/session/session-persistence-jsonl as a workspace member, but repository-wide static inspection found no production Rust application or bundle crate importing dsh-session-session-persistence-jsonl or constructing JsonlSessionPersistence.

  - Evidence: rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs:1-9 is the substantive oracle port and rust/crates/session/session-persistence-sqlite/src/units/u027c/sqlite.rs implements SQLite storage, yet neither is exposed through a composed Rust Host/profile.

  - Evidence: rust/apps/dsh-gpui/src/remote.rs:206-208 can only forward session/fork to an already-running Remote Host; the GPUI shell does not create or mount a Rust sessionPersistence service.

  - Evidence: The oracle base profile composes @deepseek-ai/dsh-session-persistence-jsonl in packages/bundle/base/cordis.patch.yml:142-143 and package.json:90; packages/bundle/headless/src/index.ts:266-268 fails loudly when sessionPersistence is absent because sessions would not survive the process.

- User impact: A native Rust runtime cannot independently create, reopen, flush, migrate, or fork durable sessions; conversation history and fork prefixes depend on an external/non-Rust Host rather than the rewritten persistence surface.

- Remediation: Create the Rust Host/profile composition seam for session persistence: instantiate the selected JSONL/SQLite backend with durable roots, register the service in runtime context, wire session lifecycle/fork/resume/flush ownership, and add profile-level startup/adoption checks equivalent to the oracle.

### WTB-011 — JSONL historical-generation migration is detected but explicitly refused because the format-catalog hook is not integrated (high, high confidence)

- Area/lane size: session persistence / large.

- Rust paths: `rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs`, `rust/crates/session/session-format-catalog/src/lib.rs`, `rust/crates/session/session-persistence-jsonl/src/units/u020c/migration_verifier.rs`.

- Oracle paths: `packages/session/session-persistence-jsonl/src/index.ts`, `packages/session/session-format-catalog/src/index.ts`.

  - Evidence: rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs:6-9 states that historical logs are detected/classified but refused until a cross-crate assembly hook is integrated.

  - Evidence: u020b/mod.rs require_stored_log returns FormatUnsupported whenever selected.source_version is below the current Session format version instead of preparing a migrated successor.

  - Evidence: The oracle constructs sessionFormatCatalog adapters at packages/session/session-persistence-jsonl/src/index.ts:368-386, prepares historical migrations through catalog facts and worker verification at index.ts:761-827, and publishes the migrated generation before write open at index.ts:829-851.

  - Evidence: The Rust migration-verifier exists under u020c but is not connected to u020b through createSessionFormatCatalogWithChildren/createRestore equivalent behavior.

- User impact: Existing released-format sessions can be listed as migration-required but cannot actually be opened or migrated by the Rust backend, blocking upgrades and fork/resume of older conversations.

- Remediation: Connect the Rust session-format catalog, child/subagent catalog facts, migration preparation, verifier worker, and immutable successor publication to u020b open/read/write paths, preserving fail-closed unsupported cases.

### WTB-012 — A second divergent JSONL persistence implementation remains exported and rewrites complete logs in place (high, high confidence)

- Area/lane size: session persistence / medium.

- Rust paths: `rust/crates/session/session-persistence-jsonl/src/units/u020a/mod.rs`, `rust/crates/session/session-persistence-jsonl/src/units/u020b/mod.rs`, `rust/crates/session/session-persistence-jsonl/src/units/mod.rs`.

- Oracle paths: `packages/session/session-persistence-jsonl/src/index.ts`, `packages/session/session-persistence-jsonl/src/storage.ts`.

  - Evidence: rust/crates/session/session-persistence-jsonl/src/units/mod.rs exports both u020a and u020b, while u020a and u020b each define a public JsonlSessionPersistence type.

  - Evidence: u020a/mod.rs:116-129 implements write_physical with std::fs::write and u020a/mod.rs:319-340 rewrites the complete artifact for every append; u020a/mod.rs:455-458 syncs only the root for service flush.

  - Evidence: The substantive u020b port implements lazy materialization, hard-link publication, append/fsync/rollback, active writer draining, and generation discovery instead.

  - Evidence: The oracle requires atomic temp/link publication and append-only fsync with rollback at packages/session/session-persistence-jsonl/src/index.ts:1380-1431 and 1524-1557.

- User impact: Even though no current caller was found, the exported duplicate creates a high-risk integration trap: choosing the wrong implementation would expose sessions to whole-log rewrite corruption, O(n) appends, and a false flush barrier.

- Remediation: Remove or quarantine u020a as non-production migration residue, make u020b the sole public JsonlSessionPersistence implementation, and add a static guard preventing duplicate production service implementations.

## Prioritized remediation lanes

1. **Branch/fork product workflow** (`RS-BRANCH`, large): Add branch action, fork invocation, child navigation, access gating, and error handling to the GPUI transcript. Defects: WTB-001.

2. **Session runtime navigation ownership** (`RS-NAV-RUNTIME`, medium): Cancel and generation-fence session event pollers across new/open/switch operations. Defects: WTB-002.

3. **Workspace controller integration** (`RS-WORKSPACE-CORE`, xlarge): Connect workspace Remote/follow state, grouped browser state, workspace-scoped session creation, and workspace-keyed file roots. Defects: WTB-003, WTB-006.

4. **Workspace session actions** (`RS-WORKSPACE-ACTIONS`, large): Wire archive/unarchive/pin/rename mutations, confirmations, menus, row state, and notice behavior. Defects: WTB-004.

5. **Workspace search** (`RS-WORKSPACE-SEARCH`, medium): Implement cancellable remote session search with loading, result ordering, limits, snippets, and hasMore. Defects: WTB-005.

6. **Host terminal-controller integration** (`RS-TERMINAL-CONTROLLER`, xlarge): Move terminal creation/attachment/input/close/recovery to the session-scoped Host terminal controller. Defects: WTB-007.

7. **Terminal resize ownership** (`RS-TERMINAL-FIT`, small): Resize only the active visible writable terminal attachment. Defects: WTB-008.

8. **Terminal faithful rendering** (`RS-TERMINAL-RENDER`, large): Render styled terminal cells/output and implement correct scrollback/theme behavior. Defects: WTB-009.

9. **Session persistence service composition** (`RS-PERSISTENCE-COMPOSITION`, xlarge): Instantiate/register selected durable backends in Rust profiles and wire lifecycle/fork/resume/flush ownership. Defects: WTB-010.

10. **JSONL generation and migration** (`RS-JSONL-MIGRATION`, large): Finish historical migration through the format catalog and remove/quarantine the divergent u020a implementation. Defects: WTB-011, WTB-012.

## Validation notes and limits

- Read-only static audit; no production files were edited and no cargo check/build/test was run.

- The integrated checkout and TypeScript oracle were inspected directly. Rust paths are relative to /Users/devin/dsh-integrated-audit-fe4a6a311b; oracle paths are relative to /Users/devin/repos/deepseek-harness.

- Source-conversion comparison used the hardened rust/tools/ts2rust-extract.mjs and rust/tools/ts2rust-skeleton.mjs without modification. Generated oracle IR evidence is in ir/workspace-oracle-ir.json and ir/session-persistence-oracle-ir.json; comparison skeletons are in skeletons/workspace and skeletons/session-persistence.

- No runtime product execution was performed; user-impact statements are static consequences of the cited control flow and contracts.

- The pre-existing fusion protocol-persistence audit was used only as supporting context; every reported defect cites current integrated-head Rust source and oracle source.

- Repository-wide wiring inspection found no production Rust caller of dsh-session-session-persistence-jsonl; persistence findings therefore distinguish the substantive u020b port from the divergent exported u020a residue.
