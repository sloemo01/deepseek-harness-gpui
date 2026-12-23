# Oracle Modification-Surface Coverage Map

Exhaustive audit of every legitimate plugin modification surface in Oracle (`packages/client`, `apps/web`, `packages/host`) compared against the native GPUI implementation (`rust/apps/dsh-gpui-web`, `rust/crates/client/ui-core`, `apps/web/src/gpui-bridge*.ts`) at branch tip `90934c8b0`. This document makes the "let the plugin modify everything inside the harness" mandate enumerable and serves as the fleet's fix roadmap.

## Executive Summary

| # | Modification Surface Category | Oracle Surface Count / Scope | Native Verdict | Key Missing Gap |
|---|---|---|---|---|
| 1 | Declared UI Slots | **137** real Oracle slots (131 in bridge catalog + 6 uncatalogued) | **PARTIAL** (26/137 = 19.0% hosted) | 111 slots unhosted (brand marks, composer, transcript nodes, tool views, sidebar rows, settings sub-slots, root/sidebar/rightbar) |
| 2 | CSS Token & Theme System | **619** CSS custom properties across 15+ categories + `ctx.theme` API | **PARTIAL** (238/619 = 38.4% color-only) | 0 fonts/radii/shadows/shiki/layout tokens; skips `<link>`/`adoptedStyleSheets`; no `var()` cascade; no scoped rules; strict wallpaper URL filter |
| 3 | Branding Surfaces | `sidebar.brand.mark`, `sidebar.brand.name`, `conversation.hero.brand.mark`, `--dsh-boot-*`, `document.title` | **PARTIAL** (1/5 surfaces) | Only `sidebar.brand.name` hosted; brand marks, hero whale, boot splash, and window title are hardcoded in GPUI |
| 4 | Mascot & Decoration Anchors | `shell.overlay`, `conversation.input.overlay`, `conversation.composer.dock`, `document.body.append`, `UNDERLAY_VIEW` | **PARTIAL** | `shell.overlay` & `conversation.input.overlay` hosted, but no DOM anchor geometry sync for composer/sidebar/chat rects and `in_hole` drops drag capture |
| 5 | Composer Surfaces | 18 composer/input slots + `--dsh-composer-*` + `ComposerBlockRegistry` + `inputTriggers` + `ComposerSubmissionPolicy` | **PARTIAL** (5/18 slots) | `conversation.composer`, `.bar`, `.dock`, `.model*`, `.permission`, `.attachments`, `.placeholder`, `.plan`, send-button skinning all unhosted |
| 6 | Sidebar Row & Chrome Surfaces | 16 sidebar/workspace slots + `--dsh-sidebar-*` + `data-session-panel-row` | **PARTIAL** (3/16 slots) | `sidebar.session.row.leading/trailing/hover`, `sidebar.toggle.badge`, `sidebar.brand.mark`, `sidebar.workspaces*`, `sidebar.settings` all unhosted |
| 7 | Transcript, Bubble, Avatar & Markdown Surfaces | 14 chat/tool slots + `--dsw-specific-bubble*` + `--shiki-token-*` + `--dsl-code-*` + `data-chat-flow*` | **NO** (0/14 slots) | Zero transcript slots hosted (`conversation.chat.node`, `.markdown.fence`, `.turnTail`, `.assistant-actions`, `.user.before`, `.aside`, `tool.call.toolview`); no avatar/bubble/markdown skinning |
| 8 | Settings Injection (Beyond `settings.section`) | 16 settings slots (`settings.section` + 15 sub-slots) | **PARTIAL** (2/16 slots) | Only `settings.section` and `settings.models.footer` hosted; `settings.general.item`, `.header`, `.action`, `.launcher`, `.notice`, `.onboarding`, `.section.icon`, `.trigger` unhosted |
| 9 | Keyboard & Input Interception | `ctx.shortcuts` (`register`, `registerFixed`, `edit`), `inputTriggers`, `keydown` listeners, `contextMenus` | **NO** | Zero bridge from `ctx.shortcuts` or `inputTriggers` to GPUI; `WKWebView` only sees keys when focused |
| 10 | Slotless `webserver/index-inject` & Raw DOM | `webserver/index-inject` HTML/CSS/JS, 621 `data-*` selectors, `document.body` / `#root` mutation, custom HTTP/WS routes | **PARTIAL** | `OVERLAY_VIEW` executes JS/CSS, but hidden Oracle DOM lacks native layout coordinates, `004434454` omits composed first-party leaves, and State-2 clicks do not dispatch |

## Why `claude-style` Fails Completely in Native Today

The `nwflower/dsh-claude-style` skin (789 stars) is a textbook diagnostic because it hits four independent blind spots simultaneously: its asterisk brand mark targets `sidebar.brand.mark` and `conversation.hero.brand.mark` (both unhosted; native hardcodes the whale in `home_whale.rs` and `shell.rs`), its warm accent palette relies on CSS `var()` cascade and non-color typography/radius/composer rules (only 238 color-only root/body tokens are sampled by `plugin_theme.js`, `<link>`/`adoptedStyleSheets` are ignored at `plugin_theme.js:28`, and cascaded derived tokens are never recomputed), its composer companion/mascot targets `conversation.composer` / `conversation.composer.bar` / DOM selectors (all unhosted and unanchored in `OVERLAY_VIEW`), and its shell/sidebar CSS targets `[data-slot=...]` / `body` selectors that have no counterpart in GPUI elements.

---

## Category 1: All Declared Oracle Slots (137 Total)

Oracle's `packages/client/*/src` and `apps/web/src` declare **136** non-test slots; `apps/web/src/gpui-bridge-surfaces.ts` tracks **131** (`25` `MAPPED_SLOTS` + `1` `settings.section` + `105` `UNHOSTED_SLOTS`, including `tool.view.cordis`). **Six real Oracle slots are missing from the bridge catalog entirely:** `conversation.approval.card`, `conversation.chat.user.content`, `conversation.content`, `conversation.user.text`, `settings.section.view`, and `workspace.picker`. Overall slot coverage is **26/137 (19.0%)** hosted, **102** `pending`, **3** `wrapper` (HOC), and **6** uncatalogued.

| Slot Name | Kind | Scope | Owner Package | Declaration | Native Support |
|---|---|---|---|---|---|
| `contextMenu.content` | `keyed` | `root` | `ui-context-menu` | `packages/client/ui-context-menu/src/client/index.ts:43` | **NO (pending)** |
| `contextMenu.icon` | `keyed` | `root` | `ui-context-menu` | `packages/client/ui-context-menu/src/client/index.ts:41` | **NO (pending)** |
| `conversation.approval.card` | `single` | `session` | `ui-approval` | `packages/client/ui-approval/src/client/contract/slots.ts:37` | **NO (uncatalogued)** |
| `conversation.approval.detail` | `single` | `session` | `ui-approval` | `packages/client/ui-approval/src/client/index.ts:95` | **NO (pending)** |
| `conversation.chat.aside` | `single` | `session` | `ui-chat` | `packages/client/ui-chat/src/client/apply.ts:266` | **NO (pending)** |
| `conversation.chat.assistant-actions` | `list` | `session` | `ui-chat` | `packages/client/ui-chat/src/client/contract/slots.ts:512` | **NO (pending)** |
| `conversation.chat.commandview` | `keyed` | `session` | `ui-chat` | `packages/client/ui-chat/src/client/contract/slots.ts:494` | **NO (pending)** |
| `conversation.chat.flow` | `single` | `session` | `ui-chat` | `packages/client/ui-chat/src/client/apply.ts:263` | **NO (pending)** |
| `conversation.chat.markdown.fence` | `hoc` | `session` | `ui-chat` | `packages/client/ui-chat/src/client/apply.ts:265` | **NO (wrapper)** |
| `conversation.chat.message.images` | `single` | `session` | `ui-chat` | `packages/client/ui-chat/src/client/contract/slots.ts:486` | **NO (pending)** |
| `conversation.chat.node` | `keyed` | `session` | `ui-chat` | `packages/client/ui-chat/src/client/apply.ts:246` | **NO (pending)** |
| `conversation.chat.reasoning.body` | `single` | `session` | `ui-chat` | `packages/client/ui-chat/tests/reasoning-render-fixture.tsx:36` | **NO (pending)** |
| `conversation.chat.text-interaction` | `keyed` | `session` | `ui-chat` | `packages/client/ui-chat/src/client/apply.ts:264` | **NO (pending)** |
| `conversation.chat.turnTail` | `list` | `session` | `ui-chat` | `packages/client/ui-chat/src/client/contract/slots.ts:506` | **NO (pending)** |
| `conversation.chat.user.before` | `chain` | `session` | `ui-chat` | `packages/client/ui-chat/src/client/contract/slots.ts:476` | **NO (pending)** |
| `conversation.chat.user.content` | `single` | `session` | `ui-chat` | `packages/client/ui-chat/src/client/contract/slots.ts:415` | **NO (uncatalogued)** |
| `conversation.chat.user.images` | `single` | `session` | `ui-chat` | `packages/client/ui-chat/src/client/apply.ts:198` | **NO (pending)** |
| `conversation.composer` | `chain` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:350` | **NO (pending)** |
| `conversation.composer.bar` | `single` | `root` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:351` | **NO (pending)** |
| `conversation.composer.dock` | `list` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/contract/slots.ts:315` | **NO (pending)** |
| `conversation.content` | `single` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/contract/slots.ts:377` | **NO (uncatalogued)** |
| `conversation.header` | `single` | `root` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:340` | **NO (pending)** |
| `conversation.header.leading` | `single` | `root` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:437` | **NO (pending)** |
| `conversation.hero.agentPreset` | `single` | `root` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:356` | **NO (pending)** |
| `conversation.hero.brand.mark` | `single` | `root` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:354` | **NO (pending)** |
| `conversation.hero.frame` | `hoc` | `root` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:353` | **NO (wrapper)** |
| `conversation.hero.options` | `list` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:357` | **NO (pending)** |
| `conversation.hero.workspace` | `single` | `root` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:355` | **NO (pending)** |
| `conversation.hero.workspace.directoryFlow` | `single` | `root` | `ui-workspace` | `packages/client/ui-workspace/src/client/index.ts:427` | **NO (pending)** |
| `conversation.input.activity` | `single` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/contract/slots.ts:331` | **YES** |
| `conversation.input.attachments` | `single` | `root` | `ui-conversation` | `packages/client/ui-conversation/src/client/contract/slots.ts:351` | **NO (pending)** |
| `conversation.input.dock` | `list` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:352` | **YES** |
| `conversation.input.left` | `list` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/contract/slots.ts:320` | **YES** |
| `conversation.input.model` | `single` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/contract/slots.ts:372` | **NO (pending)** |
| `conversation.input.model.label` | `single` | `session` | `ui-model-selection` | `packages/client/ui-model-selection/src/client/slots.ts:84` | **NO (pending)** |
| `conversation.input.model.options` | `list` | `session` | `ui-model-selection` | `packages/client/ui-model-selection/src/client/slots.ts:54` | **NO (pending)** |
| `conversation.input.model.pane` | `keyed` | `session` | `ui-model-selection` | `packages/client/ui-model-selection/src/client/slots.ts:64` | **NO (pending)** |
| `conversation.input.overlay` | `list` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/contract/slots.ts:310` | **YES** |
| `conversation.input.permission` | `single` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/contract/slots.ts:365` | **NO (pending)** |
| `conversation.input.placeholder` | `chain` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/contract/slots.ts:341` | **NO (pending)** |
| `conversation.input.plan` | `single` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/contract/slots.ts:360` | **NO (pending)** |
| `conversation.input.right` | `list` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/contract/slots.ts:325` | **YES** |
| `conversation.plan-review.actions` | `list` | `session` | `ui-user-questions` | `packages/client/ui-user-questions/src/client/index.ts:390` | **NO (pending)** |
| `conversation.session` | `single` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:349` | **NO (pending)** |
| `conversation.session.header` | `single` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:438` | **NO (pending)** |
| `conversation.session.header.actions` | `list` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:447` | **NO (pending)** |
| `conversation.session.header.corner` | `single` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:449` | **NO (pending)** |
| `conversation.session.header.lineage` | `single` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:446` | **NO (pending)** |
| `conversation.session.header.utilities` | `list` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:448` | **YES** |
| `conversation.session.header.views.actions` | `list` | `root` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:450` | **NO (pending)** |
| `conversation.session.panel.environment.row` | `list` | `session` | `ui-session-panel` | `packages/client/ui-session-panel/src/client/slots.ts:51` | **NO (pending)** |
| `conversation.session.panel.indicator` | `list` | `session` | `ui-session-panel` | `packages/client/ui-session-panel/src/client/slots.ts:44` | **NO (pending)** |
| `conversation.session.panel.section` | `list` | `session` | `ui-session-panel` | `packages/client/ui-session-panel/src/client/slots.ts:24` | **YES** |
| `conversation.session.panel.section.actions` | `keyed` | `session` | `ui-session-panel` | `packages/client/ui-session-panel/src/client/slots.ts:35` | **NO (pending)** |
| `conversation.trajectory.images` | `single` | `session` | `ui-trajectory` | `packages/client/ui-trajectory/src/client/trajectory-contract.ts:103` | **NO (pending)** |
| `conversation.user.text` | `keyed` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/contract/slots.ts:202` | **NO (uncatalogued)** |
| `conversation.user.text.node` | `keyed` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:168` | **NO (pending)** |
| `conversation.view` | `list` | `session` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:399` | **YES** |
| `deliverables.file.actions` | `list` | `session` | `ui-deliverables` | `packages/client/ui-deliverables/src/client/index.ts:70` | **NO (pending)** |
| `deliverables.review.file.actions` | `list` | `session` | `ui-deliverables` | `packages/client/ui-deliverables/src/client/file-actions.ts:21` | **NO (pending)** |
| `forge.change-request.card.actions` | `list` | `session` | `client-ui-forge` | `packages/experimental/client-ui-forge/src/client/mount.ts:464` | **NO (pending)** |
| `forge.changes.file.menu` | `list` | `session` | `client-ui-forge` | `packages/experimental/client-ui-forge/src/client/mount.ts:496` | **NO (pending)** |
| `forge.changes.toolbar` | `list` | `session` | `client-ui-forge` | `packages/experimental/client-ui-forge/src/client/mount.ts:495` | **NO (pending)** |
| `forge.diff.comment.actions` | `list` | `session` | `client-ui-forge` | `packages/experimental/client-ui-forge/src/client/mount.ts:498` | **NO (pending)** |
| `forge.diff.line.annotation` | `keyed` | `session` | `client-ui-forge` | `packages/experimental/client-ui-forge/src/client/mount.ts:497` | **NO (pending)** |
| `forge.review.conversation` | `single` | `session` | `client-ui-forge` | `packages/experimental/client-ui-forge/src/client/slots.ts:80` | **NO (pending)** |
| `main` | `keyed` | `root` | `ui-chat` | `packages/client/ui-chat/tests/chat-apply.client.spec.tsx:83` | **YES** |
| `main.conversation` | `single` | `root` | `ui-conversation` | `packages/client/ui-conversation/src/client/apply.ts:577` | **NO (pending)** |
| `plugins.add.actions` | `list` | `root` | `ui-plugin-manager` | `packages/client/ui-plugin-manager/src/client/slot-contract.ts:135` | **NO (pending)** |
| `plugins.bundle.activation` | `keyed` | `root` | `ui-plugin-manager` | `packages/client/ui-plugin-manager/src/client/slot-contract.ts:143` | **YES** |
| `plugins.bundle.config` | `keyed` | `root` | `ui-plugin-manager` | `packages/client/ui-plugin-manager/src/client/slot-contract.ts:159` | **YES** |
| `plugins.detail.actions` | `list` | `root` | `ui-plugin-manager` | `packages/client/ui-plugin-manager/src/client/slot-contract.ts:173` | **YES** |
| `plugins.detail.badge` | `list` | `root` | `ui-plugin-manager` | `packages/client/ui-plugin-manager/src/client/slot-contract.ts:178` | **YES** |
| `plugins.detail.section` | `list` | `root` | `ui-plugin-manager` | `packages/client/ui-plugin-manager/src/client/slot-contract.ts:185` | **YES** |
| `plugins.item` | `list` | `root` | `ui-plugin-manager` | `packages/client/ui-plugin-manager/src/client/slot-contract.ts:153` | **YES** |
| `plugins.row.config` | `keyed` | `root` | `ui-plugin-manager` | `packages/client/ui-plugin-manager/src/client/slot-contract.ts:167` | **YES** |
| `plugins.tab` | `list` | `root` | `ui-plugin-manager` | `packages/client/ui-plugin-manager/src/client/slot-contract.ts:141` | **NO (pending)** |
| `rightbar` | `single` | `root` | `ui-sidebar-documentpreview` | `packages/client/ui-sidebar-documentpreview/tests/document-seat.client.spec.tsx:55` | **NO (pending)** |
| `rightbar.session` | `single` | `session` | `ui-sidebar-right` | `packages/client/ui-sidebar-right/src/client/index.ts:236` | **NO (pending)** |
| `root` | `single` | `root` | `ui-renderer` | `packages/client/ui-renderer/tests/registry.client.spec.ts:278` | **NO (pending)** |
| `settings.action` | `list` | `root` | `ui-settings` | `packages/client/ui-settings/src/client/contract/slots.ts:60` | **NO (pending)** |
| `settings.close` | `single` | `root` | `ui-settings` | `packages/client/ui-settings/src/client/contract/slots.ts:66` | **NO (pending)** |
| `settings.general.item` | `list` | `root` | `ui-settings` | `packages/client/ui-settings/src/client/contract/slots.ts:115` | **NO (pending)** |
| `settings.header` | `single` | `root` | `ui-settings` | `packages/client/ui-settings/src/client/contract/slots.ts:54` | **NO (pending)** |
| `settings.launcher` | `single` | `root` | `ui-settings` | `packages/client/ui-settings/src/client/contract/slots.ts:32` | **NO (pending)** |
| `settings.launcher.notifications` | `single` | `root` | `ui-settings-account` | `packages/client/ui-settings-account/src/client/account-ui.ts:47` | **NO (pending)** |
| `settings.models.footer` | `list` | `root` | `ui-settings-models` | `packages/client/ui-settings-models/src/client/slot-contract.ts:40` | **YES** |
| `settings.models.provider-card` | `keyed` | `root` | `ui-settings-models` | `packages/client/ui-settings-models/src/client/slot-contract.ts:33` | **NO (pending)** |
| `settings.models.sign-in` | `single` | `root` | `ui-settings-models` | `packages/client/ui-settings-models/src/client/slot-contract.ts:35` | **NO (pending)** |
| `settings.notice` | `single` | `root` | `ui-settings` | `packages/client/ui-settings/src/client/contract/slots.ts:38` | **NO (pending)** |
| `settings.onboarding` | `list` | `root` | `ui-settings` | `packages/client/ui-settings/src/client/contract/slots.ts:100` | **NO (pending)** |
| `settings.remoteConnection.content` | `single` | `root` | `remote-connection` | `packages/client/remote-connection/src/client/slots.ts:16` | **NO (pending)** |
| `settings.remoteConnection.extensions` | `list` | `root` | `remote-connection` | `packages/client/remote-connection/src/client/slots.ts:27` | **NO (pending)** |
| `settings.section` | `list` | `root` | `ui-settings` | `packages/client/ui-settings/src/client/contract/slots.ts:81` | **YES** |
| `settings.section.icon` | `list` | `root` | `ui-settings` | `packages/client/ui-settings/src/client/contract/slots.ts:89` | **NO (pending)** |
| `settings.section.view` | `list` | `root` | `ui-settings` | `packages/client/ui-settings/src/client/contract/slots.ts:23` | **NO (uncatalogued)** |
| `settings.trigger` | `single` | `root` | `ui-settings` | `packages/client/ui-settings/src/client/contract/slots.ts:48` | **NO (pending)** |
| `shell.bottom` | `single` | `root` | `ui-layout` | `packages/client/ui-layout/src/client/index.ts:96` | **YES** |
| `shell.leading` | `single` | `root` | `ui-layout` | `packages/client/ui-layout/src/client/index.ts:121` | **NO (pending)** |
| `shell.overlay` | `list` | `root` | `ui-layout` | `packages/client/ui-layout/src/client/index.ts:107` | **YES** |
| `shell.quota-notice` | `chain` | `root` | `ui-chat` | `packages/client/ui-chat/src/client/apply.ts:344` | **NO (pending)** |
| `sidebar` | `single` | `root` | `ui-layout` | `packages/client/ui-layout/src/client/index.ts:70` | **NO (pending)** |
| `sidebar.brand.mark` | `single` | `root` | `ui-sidebar` | `packages/client/ui-sidebar/src/client/index.ts:101` | **NO (pending)** |
| `sidebar.brand.name` | `single` | `root` | `ui-sidebar` | `packages/client/ui-sidebar/src/client/index.ts:102` | **YES** |
| `sidebar.chat.conversation` | `single` | `session` | `ui-subagent` | `packages/client/ui-subagent/src/client/sidebar-chat/index.tsx:45` | **NO (pending)** |
| `sidebar.footer.action` | `list` | `root` | `ui-sidebar` | `packages/client/ui-sidebar/src/client/index.ts:107` | **YES** |
| `sidebar.panellist` | `list` | `root` | `ui-sidebar` | `packages/client/ui-sidebar/src/client/index.ts:91` | **YES** |
| `sidebar.panellist.actions` | `list` | `root` | `ui-sidebar` | `packages/client/ui-sidebar/src/client/index.ts:104` | **NO (pending)** |
| `sidebar.panellist.trailing` | `list` | `root` | `ui-sidebar` | `packages/client/ui-sidebar/src/client/index.ts:95` | **NO (pending)** |
| `sidebar.right.pane.tab` | `keyed` | `session` | `ui-sidebar-right` | `packages/client/ui-sidebar-right/src/client/index.ts:246` | **YES** |
| `sidebar.right.pane.tab.title` | `keyed` | `session` | `ui-sidebar-right` | `packages/client/ui-sidebar-right/src/client/index.ts:247` | **YES** |
| `sidebar.right.tab.document` | `keyed` | `session` | `ui-sidebar-documentpreview` | `packages/client/ui-sidebar-documentpreview/src/client/index.ts:116` | **NO (pending)** |
| `sidebar.right.tab.document.action` | `keyed` | `session` | `ui-sidebar-documentpreview` | `packages/client/ui-sidebar-documentpreview/src/client/index.ts:119` | **NO (pending)** |
| `sidebar.right.tab.document.actions` | `list` | `session` | `ui-sidebar-documentpreview` | `packages/client/ui-sidebar-documentpreview/src/client/index.ts:117` | **NO (pending)** |
| `sidebar.right.tab.document.office.pdf` | `keyed` | `session` | `ui-sidebar-documentpreview` | `packages/client/ui-sidebar-documentpreview/src/client/office/OfficeBody.tsx:19` | **NO (pending)** |
| `sidebar.right.tab.document.unpreviewable` | `list` | `session` | `ui-sidebar-documentpreview` | `packages/client/ui-sidebar-documentpreview/src/client/index.ts:118` | **NO (pending)** |
| `sidebar.right.tab.files.actions` | `list` | `session` | `ui-sidebar-files` | `packages/client/ui-sidebar-files/src/client/index.ts:46` | **NO (pending)** |
| `sidebar.right.tab.guide` | `chain` | `session` | `ui-sidebar-right` | `packages/client/ui-sidebar-right/src/client/index.ts:299` | **YES** |
| `sidebar.right.tab.guide.actions` | `list` | `root` | `ui-sidebar-right` | `packages/client/ui-sidebar-right/src/client/index.ts:295` | **NO (pending)** |
| `sidebar.right.tab.guide.entry` | `keyed` | `session` | `ui-sidebar-right` | `packages/client/ui-sidebar-right/src/client/index.ts:296` | **NO (pending)** |
| `sidebar.right.tab.menu.item` | `list` | `session` | `ui-sidebar-right` | `packages/client/ui-sidebar-right/src/client/index.ts:161` | **NO (pending)** |
| `sidebar.session.action` | `hoc` | `root` | `ui-sidebar` | `packages/client/ui-sidebar/src/client/index.ts:108` | **NO (wrapper)** |
| `sidebar.session.row.hover` | `list` | `root` | `ui-workspace` | `packages/client/ui-workspace/src/client/index.ts:388` | **NO (pending)** |
| `sidebar.session.row.leading` | `list` | `root` | `ui-workspace` | `packages/client/ui-workspace/src/client/index.ts:386` | **NO (pending)** |
| `sidebar.session.row.trailing` | `list` | `root` | `ui-workspace` | `packages/client/ui-workspace/src/client/index.ts:387` | **NO (pending)** |
| `sidebar.settings` | `single` | `root` | `ui-sidebar` | `packages/client/ui-sidebar/src/client/index.ts:106` | **NO (pending)** |
| `sidebar.toggle.badge` | `single` | `root` | `ui-sidebar` | `packages/client/ui-sidebar/src/client/index.ts:103` | **NO (pending)** |
| `sidebar.workspaces` | `single` | `root` | `ui-sidebar` | `packages/client/ui-sidebar/src/client/index.ts:105` | **NO (pending)** |
| `sidebar.workspaces.directoryFlow` | `single` | `root` | `ui-workspace` | `packages/client/ui-workspace/src/client/index.ts:384` | **NO (pending)** |
| `sidebar.workspaces.session.menu.item` | `list` | `root` | `ui-workspace` | `packages/client/ui-workspace/src/client/index.ts:398` | **NO (pending)** |
| `sidebar.workspaces.session.row.action` | `list` | `root` | `ui-workspace` | `packages/client/ui-workspace/src/client/index.ts:385` | **NO (pending)** |
| `tool.call.images` | `single` | `session` | `ui-tool` | `packages/client/ui-tool/src/client/contract/slots.ts:39` | **NO (pending)** |
| `tool.call.toolview` | `keyed` | `session` | `ui-tool` | `packages/client/ui-tool/src/client/apply.ts:42` | **NO (pending)** |
| `tool.view.cordis` | `?` | `?` | `?` | catalog-only | **NO (pending)** |
| `workspace.picker` | `single` | `root` | `ui-workspace` | `packages/client/ui-workspace/src/client/contract/slots.ts:241` | **NO (uncatalogued)** |
| `workspace.picker.directoryFlow` | `single` | `root` | `ui-workspace` | `packages/client/ui-workspace/src/client/index.ts:438` | **NO (pending)** |
| `workspace.toast` | `keyed` | `root` | `ui-workspace` | `packages/client/ui-workspace/src/client/index.ts:421` | **NO (pending)** |

---

## Category 2: Token & Theme System (`--dsw-*`, `--dsh-*`, `--dsl-*`, `--shiki-*`)

Oracle defines **619** CSS custom properties across `packages/client` and `apps/web/src`, plus the `ctx.theme` service (`packages/client/ui-theme/src/client/index.ts`) supporting selectable themes, per-mode override layers, `body[data-ds-dark-theme]`, and font family/size controls. Native extracts tokens via `rust/apps/dsh-gpui-web/src/platform/plugin_theme.js` into `rust/apps/dsh-gpui-web/src/platform/plugin_theme_native.rs` against the **238** color-only entries in `TOKEN_NAMES` (`rust/crates/client/ui-core/src/theme/tokens.rs:13-279`).

| Token Category | Oracle Count | Examples | Native Support | Exact Evidence & Gap |
|---|---:|---|---|---|
| Alias colors (`--dsw-alias-*`) | 138 | `--dsw-alias-bg-base`, `--dsw-alias-brand-primary`, `--dsw-alias-button-primary-fill` | **PARTIAL** | In `TOKEN_NAMES`, but `plugin_theme.js:28` skips `<link>`/`adoptedStyleSheets`, line 16 skips non-root/body selectors, and `candidates` skips CSS `var()` cascaded tokens |
| Static palette (`--dsw-static-*`) | 82 | `--dsw-static-deepseek-500`, `--dsw-static-blue-500`, `--dsw-static-amber-500` | **PARTIAL** | Extracted if explicitly set on `root`/`body`, but overriding a static color does **not** re-derive alias tokens in GPUI (`Theme::set_token_overrides`) |
| Component-specific colors (`--dsw-specific-*`) | 22 | `--dsw-specific-bubble`, `--dsw-specific-sidebar-fill`, `--dsw-specific-input-major` | **PARTIAL** | Same `<link>`/cascade blind spots as alias colors |
| Typography & font scale (`--dsw-font-*`, `--dsh-font-*`, `--dsh-content-*`) | 187 | `--dsw-font-base-16-font-family`, `--dsh-font-family-text-default`, `--dsh-font-family-code-default` | **NO** | Zero font-family, font-size, line-height, or weight tokens extracted; `plugin_theme.js:57` rejects everything failing `CSS.supports('color', value)` |
| Radii (`--dsw-radius-*`) | 6 | `--dsw-radius-sm`, `--dsw-radius-md`, `--dsw-radius-lg`, `--dsw-radius-panel` | **NO** | Hardcoded in `dsh_ui_prelude::metrics::radius`; never overridden by plugins |
| Shadows & elevation (`--dsw-shadow-*`, `--dsw-elevation-*`) | 9 | `--dsw-shadow-lv1..3`, `--dsw-elevation-panel`, `--dsw-elevation-prominent` | **NO** | Not extracted or wired into GPUI `box_shadow` |
| Syntax & code blocks (`--shiki-token-*`, `--dsl-code-*`, `--json-tree-*`) | 23 | `--shiki-token-keyword`, `--dsl-code-block-background`, `--dsl-code-block-border-radius` | **NO** | Only `--dsw-alias-markdown-code-block` and `--dsw-alias-json-tree-*` exist; Shiki syntax token overrides are completely ignored |
| Composer & chat layout (`--dsh-composer-*`, `--dsh-chat-*`, `--dsh-sidebar-*`) | 21 | `--dsh-composer-card-max-width`, `--dsh-chat-content-width`, `--dsh-sidebar-row-padding` | **NO** (1 partial) | Only `--dsh-composer-text-max-height` is read (`plugin_bridge.rs:23`); all other 20 layout vars ignored |
| Terminal (`--dsl-terminal-*`) | 7 | `--dsl-terminal-font`, `--dsl-terminal-line-height`, `--dsl-terminal-gutter` | **NO** | Native terminal ignores CSS variable overrides |
| Focus, motion, scrollbar, gradients, menus (`--dsw-focus-*`, `--ds-transition-*`, `--dsh-scrollbar-*`, `--dsw-gradient-*`, `--dsw-menu-*`) | 15 | `--dsw-focus-ring-color`, `--dsw-menu-backdrop-filter`, `--dsw-gradient-onboarding-*` | **NO** | Only `--dsw-menu-surface-fill` is in `TOKEN_NAMES`; focus ring, backdrop filter, gradients, and scrollbar styling ignored |
| Boot splash (`--dsh-boot-*`) | 7 | `--dsh-boot-bg`, `--dsh-boot-brand`, `--dsh-boot-arc` | **NO** | Native shell has no HTML boot splash |
| Wallpapers (`background-image` on `html`/`body`) | CSS image/video/canvas | `url(...)`, `data:`, `blob:`, `https:`, `linear-gradient(...)`, `<video>`/`<canvas>` | **PARTIAL** | `plugin_theme.js:62-69` & `plugin_theme_native.rs:54-56` only accept same-origin relative `/path` PNG/JPEG/WebP <= 8 MiB; drops `data:`, `blob:`, gradients, SVG, video, and WebGL |

**Critical fix direction for Category 2:** In `plugin_theme.js`, stop filtering `owner?.tagName !== 'STYLE'` (walk all non-first-party stylesheets including `<link>` and `document.adoptedStyleSheets`), **diff `getComputedStyle(body)` for ALL `TOKEN_NAMES` against the default light/dark baseline** instead of only `candidates` written in a rule block (this automatically captures 100% of CSS `var()` cascade!), and extend the snapshot schema with typography (`fontFamily`, `codeFontFamily`), radii, Shiki colors, focus ring, and `data:`/gradient/underlay wallpaper descriptors.

---

## Category 3: Branding Surfaces (Logo, Product Name, Version, Splash)

| Surface | Oracle Mechanism | Native Support | Evidence & Gap |
|---|---|---|---|
| Sidebar brand mark (logo/asterisk/icon) | `sidebar.brand.mark` (`ui-sidebar/src/client/index.ts:101`) | **NO** | Listed in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:134`); native `shell.rs` draws hardcoded DSH mark |
| Sidebar brand name | `sidebar.brand.name` (`ui-sidebar/src/client/index.ts:102`) | **YES** | Hosted in `shell.rs:386, 416` (`MAPPED_SLOTS`) |
| Home hero brand mark (whale / custom logo) | `conversation.hero.brand.mark` (`ui-conversation`) | **NO** | Listed in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:78`); native hardcodes `HomeWhale` (`app.rs:275`, `home_whale.rs`) |
| Thinking / running whale mascot | `conversation.chat.flow` / CSS / DOM replacement | **NO** | Native hardcodes `WhaleFrames` (`chat.rs:4460`) with zero plugin hook |
| Window title, product version, boot splash | `document.title`, `--dsh-boot-*`, `packages/client/web/src/boot-page.ts` | **NO** | Native window title and about/version strings are not bridged from `OVERLAY_VIEW` |

---

## Category 4: Mascot & Decoration Anchors

| Anchor Pattern | Oracle Mechanism | Native Support | Evidence & Gap |
|---|---|---|---|
| Full-viewport floating overlay (`shell.overlay`) | `shell.overlay` (`ui-layout`), fixed-position DOM above shell (`z-index`) | **PARTIAL** | Hosted (`app.rs:1287-1288`), but `webkit.rs:119` (`in_hole` before `capture_active`) drops drag capture across GPUI occlusion holes |
| Composer-anchored overlay (`conversation.input.overlay`) | `conversation.input.overlay` (`ui-conversation`) | **PARTIAL** | Hosted (`app.rs:1284-1285`), but anchor rect sync to GPUI composer bounds is coarse; plugins positioning via `.dsw-composer` DOM selector fail |
| Composer dock / mascot perch (`conversation.composer.dock`, `conversation.composer.bar`) | `ui-conversation/src/client/contract/slots.ts` | **NO** | Both in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:73-74`) |
| Direct `document.body.append(...)` floating pets (`whale-girl`, `whale-widget`) | Unslotted `position: fixed` element appended to `document.body` | **PARTIAL** | Only visible if inside `OVERLAY_VIEW` and reported in `INPUT_REGIONS`; `038051cc0` / `MARKET-TOP10-MATRIX.md:218` confirms `whale-girl` body-append overlays still fail |
| Behind-shell live underlay (`wallpaper-engine` video/WebGL/canvas) | `z-index: -1` / `body` background layer behind `#root` | **NO** | No `UNDERLAY_VIEW` (`NSView` behind GPUI `CAMetalLayer`) implemented yet; GPUI `backdrop_filter` also cannot sample an external `NSView` |

---

## Category 5: Composer Decorations, Send-Button Re-skins & Input-Row Modifications

| Surface | Oracle Mechanism | Native Support | Evidence & Gap |
|---|---|---|---|
| Input left/right/activity/dock slots | `conversation.input.left`, `.right`, `.activity`, `.dock` | **YES** | Hosted in `composer.rs:2162-2175` and `dock.rs:118-144` |
| Composer text max-height / min-height restyle | `ComposerStyle` (`plugin_bridge.rs:22-68`) | **PARTIAL** | Reads only 3 height metrics; ignores border, radius, shadow, background, padding, and send-button styles |
| Whole composer / bar / dock replacement | `conversation.composer`, `.composer.bar`, `.composer.dock` | **NO** | All 3 in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:72-74`) |
| Model / permission / plan / attachment / placeholder slots | `conversation.input.model*` (4), `.permission`, `.plan`, `.attachments`, `.placeholder` | **NO** | All 8 in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:83-90`) |
| Send button re-skin / custom composer blocks / submission policy | CSS targeting `[data-testid]` / button, `ComposerBlockRegistry`, `ComposerSubmissionPolicy`, `inputTriggers` | **NO** | Native composer (`composer.rs`) draws send button, blocks, and triggers directly in GPUI with no plugin bridge |

---

## Category 6: Sidebar Row Modifications, Badges & Status Dots

| Surface | Oracle Mechanism | Native Support | Evidence & Gap |
|---|---|---|---|
| Panel nav list & footer actions | `sidebar.panellist`, `sidebar.footer.action` | **YES** | Hosted in `shell.rs:852-869` and `pages.rs` |
| Session row leading / trailing / hover badges & status dots | `sidebar.session.row.leading`, `.trailing`, `.hover` | **NO** | All 3 in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:148-150`); prevents plugins adding status dots, badges, or quick actions to session rows |
| Session row action wrapper & workspace row/menu actions | `sidebar.session.action` (HOC), `sidebar.workspaces.session.row.action`, `.menu.item` | **NO** | All 3 in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:147, 155-156`) |
| Sidebar toggle badge, panel list actions/trailing, workspaces, settings trigger | `sidebar.toggle.badge`, `sidebar.panellist.actions`, `.trailing`, `sidebar.workspaces`, `sidebar.settings`, `sidebar` | **NO** | All 6 in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:133, 136-137, 151-153`) |

---

## Category 7: Transcript Area (Message Bubbles, Avatars, Markdown, Tool Views)

| Surface | Oracle Mechanism | Native Support | Evidence & Gap |
|---|---|---|---|
| Custom chat nodes & turn tails (GenUI, interactive cards) | `conversation.chat.node`, `conversation.chat.turnTail`, `conversation.chat.aside` | **NO** | All in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:60, 66, 69`); directly explains GenUI rendering raw JSON (`MARKET-TOP10-MATRIX.md:218`) |
| Markdown fenced code block wrapper (Mermaid, charts, GenUI) | `conversation.chat.markdown.fence` (HOC) | **NO** | `UNHOSTED_SLOTS` (`wrapper`, `gpui-bridge-surfaces.ts:64`) |
| Custom tool call views & command views | `tool.call.toolview`, `tool.call.images`, `conversation.chat.commandview` | **NO** | All in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:62, 157-158`) |
| Assistant actions, user-before, reasoning body, message images, text interaction | `conversation.chat.assistant-actions`, `.user.before`, `.user.content`, `.user.images`, `.message.images`, `.reasoning.body`, `.text-interaction`, `.flow` | **NO** | All 8 unhosted; zero per-message plugin injection in `chat.rs` |
| Bubble re-skinning, avatar replacement, markdown typography/code themes | `--dsw-specific-bubble*`, `--shiki-token-*`, `--dsl-code-*`, `[data-chat-flow-kind]`, `[data-markdown-variant]` | **PARTIAL** | Only `--dsw-specific-bubble` color token is bridged; bubble radius/shadow/padding, avatars, and Shiki/markdown CSS are not bridged |

---

## Category 8: Settings Page Injection (Beyond `settings.section`)

| Surface | Oracle Mechanism | Native Support | Evidence & Gap |
|---|---|---|---|
| Settings sections & models footer | `settings.section`, `settings.models.footer` | **YES** | Hosted in `settings.rs:602, 880, 1550-1564` |
| General settings items (used by `wallpaper-engine`, `liang-skin`, `codex-ui`, `claude-style-reasoning-slider`) | `settings.general.item` | **NO** | In `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:119`) — high-impact market gap |
| Settings section icons, header, actions, notice, onboarding, launcher, trigger, close | `settings.section.icon`, `.header`, `.action`, `.notice`, `.onboarding`, `.launcher`, `.launcher.notifications`, `.trigger`, `.close`, `.section.view` | **NO** | All 10 unhosted (`gpui-bridge-surfaces.ts:117-130` + uncatalogued `settings.section.view`) |
| Models provider card / sign-in & remote connection extensions | `settings.models.provider-card`, `.sign-in`, `settings.remoteConnection.content`, `.extensions` | **NO** | All 4 in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:123-124, 127-128`) |

---

## Category 9: Keyboard, Shortcuts, Context Menus & Input Interception

| Surface | Oracle Mechanism | Native Support | Evidence & Gap |
|---|---|---|---|
| Global/scoped keyboard shortcuts (`ctx.shortcuts.register` / `registerFixed`) | `packages/client/ui-shortcuts/src/client/index.ts:38-66` (18 core call sites + market plugins) | **NO** | Zero bridge from `ctx.shortcuts` to GPUI keymap (`app.rs`); shortcuts registered by plugins in `OVERLAY_VIEW` never fire when GPUI has focus |
| Raw `window`/`document` `keydown` listeners | `addEventListener('keydown', ...)` in plugin scripts | **NO** | GPUI consumes keystrokes natively; `WKWebView` only receives keys when a WebKit element is first responder |
| Composer input triggers (`@`, `/`, custom triggers) | `inputTriggers` service (`packages/client/ui-reference`) | **NO** | Native `trigger.rs` is hardcoded; plugin-registered triggers are never bridged |
| Context menu injection | `contextMenus` service, `contextMenu.content`, `contextMenu.icon` | **NO** | Both slots in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:57-58`) |

---

## Category 10: Slotless `webserver/index-inject`, Raw DOM & State-2 Surfaces

| Surface | Oracle Mechanism | Native Support | Evidence & Gap |
|---|---|---|---|
| `webserver/index-inject` (`head` / `body` HTML, `<style>`, `<link>`, `<script>`) | `packages/host/webserver/src/index.ts:90, 848` | **PARTIAL** | Runs inside `/gpui/plugin-runtime.html` (`OVERLAY_VIEW`), **but** `<link>` stylesheets are ignored by `plugin_theme.js:28`, and injected DOM only appears if unclipped by `INPUT_REGIONS` |
| Stable DOM selectors (`621` `data-*` attrs: `data-slot`, `data-chat-flow-kind`, `data-session-panel-row`, `data-dockkit-pane`, `data-testid`) | CSS rules and `MutationObserver`/`querySelector` scripts targeting Oracle DOM structure | **NO** | Native GPUI elements have no DOM; hidden Oracle DOM in `OVERLAY_VIEW` does not mirror GPUI's real bounding boxes, so selector-driven skins (`claude-style`, `codex-ui`, `liang-skin`) either no-op or blank the right panel (`MARKET-TOP10-MATRIX.md:218`) |
| State-2 destructive region takeover (`main.conversation`, `rightbar`, `sidebar`, `root`) | Full region replacement or CSS restyle in Oracle | **PARTIAL (broken interaction)** | `004434454` strips composed first-party leaves (`New terminal`, `Browser` tiles lost in Better Sidebar), and `90934c8b0` proved State-2 tile clicks are currently non-interactive (visual-only) |
| Custom Host HTTP/WS routes & client services (`ctx.provide(...)`, 71 client services) | `webServer.route(...)`, Cordis service injection | **PARTIAL** | Embedded Host serves static assets (`85b58826e`), but `MARKET-TOP10-MATRIX.md:304` documents 8+ missing Host service projections (`subprocess.resolveExecutable`, `sessions.registerMessageProjection`, `authorization.registerFlow`, `loader.create`, `sessionPersistence.list`) |

---

## Prioritized Fix Roadmap for the Fleet

1. **Wave 1 — Unlock Skins & Brand/Accent Parity (Fixes `claude-style`, `liang-skin`, `codex-ui`):**
   - Fix `plugin_theme.js` + `plugin_theme_native.rs` to walk `<link>`/`adoptedStyleSheets`, diff **all** computed `TOKEN_NAMES` (capturing CSS `var()` cascade), and extract typography (`--dsh-font-family-*`, `--dsw-font-*`), radii (`--dsw-radius-*`), Shiki syntax colors, focus ring, and `data:`/gradient wallpapers.
   - Host `sidebar.brand.mark` and `conversation.hero.brand.mark` in `shell.rs` and `app.rs` (replacing hardcoded DSH whale/logo when a plugin registers them).
2. **Wave 2 — Unlock Interactive State-2 & High-Frequency Missing Slots (Fixes `better-sidebar`, `genui`, `wallpaper-engine`, `whale-girl`):**
   - Fix State-2 click dispatch (`90934c8b0`), restore composed first-party leaves in `gpui-bridge.ts` (`004434454`), and fix `webkit.rs` `in_hole` drag-capture drop (`bb59be654`).
   - Host the top market-used missing slots: `settings.general.item`, `settings.section.icon`, `conversation.chat.node`, `conversation.chat.turnTail`, `conversation.chat.markdown.fence`, `tool.call.toolview`, `conversation.composer.dock`, `sidebar.session.row.leading/trailing/hover`, and `sidebar.toggle.badge`.
   - Sync live GPUI anchor rects (composer, sidebar, rightbar, chat viewport) into `OVERLAY_VIEW` CSS custom properties / anchor elements so composer-anchored mascots and `body`-append overlays land at exact coordinates.
3. **Wave 3 — Complete "Modify Everything" Coverage (Remaining Slots, Keyboard, Underlay, Host Projections):**
   - Add `UNDERLAY_VIEW` (behind GPUI `CAMetalLayer`) for live video/WebGL/canvas wallpapers (`wallpaper-engine`).
   - Bridge `ctx.shortcuts` and `inputTriggers` from `OVERLAY_VIEW` to GPUI's global key dispatcher and `trigger.rs`.
   - Close the remaining 8 Host service-projection gaps (`subprocess.resolveExecutable`, `compaction` engine binding, `sessions.registerMessageProjection`, etc.) and catalog the 6 uncatalogued Oracle slots in `gpui-bridge-surfaces.ts`.

---

## Second-Tier Extension: 15 Unexplored Oracle Surfaces

Exhaustive audit of 15 additional modification territories beyond the initial 10 categories across `packages/client`, `packages/host`, `apps/web/src`, and `apps/desktop/src`. Items that do not exist in Oracle (or are desktop-shell-private and not plugin-reachable) are explicitly marked **Out of scope** so the fleet does not chase non-existent parity targets.

### Summary Matrix (Categories 11–25)

| # | Territory | Exists in Oracle | Plugin-Reachable | Native Verdict | Key Evidence / Scope Note |
|---|---|---|---|---|---|
| 11 | Backend -> UI push channels (RPC/WS/badges/tray/OS notif) | **YES** (RPC/WS/badges); **YES** (tray/OS notif, shell-private) | **YES** (RPC/WS/badges); **NO** (tray/OS notif) | **PARTIAL** | Host HTTP/WS/RPC works (minus 8 Host projections), but badge/toast slots (`sidebar.toggle.badge`, `settings.launcher.notifications`, `shell.quota-notice`, `workspace.toast`) are unhosted; tray (`apps/desktop/src/tray.ts`) and `new Notification()` (`update-attention.ts:43`) are shell-private (out of scope) |
| 12 | Notification / Alert / Modal / Permission system | **YES** | **YES** | **NO** | `workspace.toast`, `settings.notice`, `shell.quota-notice`, `conversation.approval.card`/`.detail` all unhosted; `gpui-bridge.ts:526` hides `[role="dialog"][aria-modal="true"]` with `display: none !important` |
| 13 | Context menus everywhere (sessions, files, links, tabs) | **YES** | **YES** | **NO** | `ctx.contextMenus.register` (`ui-open-in-app/src/client/context-menus.tsx:75-202`) and 5 menu slots (`contextMenu.content`, `.icon`, `sidebar.workspaces.session.menu.item`, `sidebar.right.tab.menu.item`, `forge.changes.file.menu`) have zero GPUI bridge |
| 14 | Tool-result & document renderers (beyond `toolview`) | **YES** | **YES** | **NO** | `ctx.documentPreviews.register` (`ui-sidebar-documentpreview`), `ctx.actionCards`, `ctx.userQuestionPanels`, `ctx.configForms`, `conversation.chat.markdown.fence`, `tool.call.toolview` are all unbridged |
| 15 | Editor, code viewer & diff viewer surfaces | **YES** (preview/diff); **NO** (no core Monaco/CodeMirror) | **YES** | **PARTIAL** | Custom right-sidebar tabs (`sidebar.right.pane.tab`) work, but all 5 `sidebar.right.tab.document*` slots, `documentPreviews`, and all 6 `forge.*` diff/review slots are unhosted |
| 16 | Terminal surface (xterm, theme, prompt injection) | **YES** (xterm/theme); **NO** (no prompt-injection slot) | **PARTIAL** | **NO** | Native `terminal.rs` ignores `--dsl-terminal-*` (7 vars) and does not bridge `ctx.webTerminals`; `004434454` also omitted Better Sidebar's `New terminal` tile |
| 17 | Browser pane surface | **YES** (`ui-sidebar-browser`) | **PARTIAL** (tab open/focus only) | **PARTIAL** | Native `browser.rs` exists, but `ctx.sidebarRight` / `ctx.sidebarRightTabs` calls from `OVERLAY_VIEW` do not control GPUI's native browser tab (no internal browser-chrome slots exist in Oracle) |
| 18 | Drag-drop, clipboard & paste transformations | **YES** (`fileDrag`, composer file intake); **NO** (no global paste interceptor) | **PARTIAL** | **NO** | GPUI owns OS drag-drop and composer paste (`composer.rs`, `composer_files.rs`) with zero bridge to `ctx.fileDrag` |
| 19 | Link / URL handling interception | **PARTIAL** (`ctx.fileActions`, context-menu URL actions; no global protocol hook) | **PARTIAL** | **NO** | Native GPUI opens URLs directly via OS without consulting `ctx.fileActions` or `ctx.contextMenus` |
| 20 | Animation / motion system (`--ds-transition-*`, `@keyframes`) | **YES** | **YES** | **NO** | GPUI uses hardcoded Rust curves (`motion.rs`) and ignores `--ds-transition-*`, `data-chat-motion`, and plugin `@keyframes` |
| 21 | Sound / haptics | **NO** | **NO** | **OUT OF SCOPE** | Zero `AudioContext`, `new Audio`, `playSound`, `haptic`, `vibrate`, or `shell.beep` calls exist in Oracle (`packages/client`, `packages/host`, `apps/desktop/src`); plugins using Web Audio inside `OVERLAY_VIEW` already work natively in `WKWebView` |
| 22 | UI-mutating client services (16 of 84 non-test services) | **YES** | **YES** | **NO** | **0 of 16** UI-mutating client services (`layout`, `sidebarRight`, `sidebarRightTabs`, `uiConversation`, `uiSession`, `uiWorkspace`, `contextMenus`, `shortcuts`, `theme`, `locale`, `documentPreviews`, `actionCards`, `fileDrag`, `inputTriggers`, `pluginNavigation`, `accountUi`) forward mutations from `OVERLAY_VIEW` back to GPUI — **direct root cause of Better Sidebar's dead `Files` tile click (`90934c8b0`)** |
| 23 | Multi-window / popout surfaces | **PARTIAL** (Electron shell-private windows; `window.open` external) | **NO** (no plugin window-spawn API) | **OUT OF SCOPE** | `apps/desktop/src` owns multi-window Electron chrome privately; no plugin popout-window API exists in Oracle |
| 24 | Onboarding / first-run surfaces | **YES** (`settings.onboarding` + `DesktopOnboarding`) | **YES** (`settings.onboarding`) | **NO** | `settings.onboarding` is in `UNHOSTED_SLOTS` (`gpui-bridge-surfaces.ts:126`) |
| 25 | Update / About / Crash surfaces | **PARTIAL** (Electron shell-private; `ErrorBoundary` in `ui-renderer`) | **NO** (app update/about/crash); **YES** (plugin-manager updates) | **OUT OF SCOPE** (app) / **PARTIAL** (plugins) | App auto-updater (`apps/desktop/src/update-coordinator.ts`) and crash reporting (`crash-report.ts`) have no plugin hooks; plugin-manager update UI is hosted for `plugins.item`/`plugins.detail.*` and unhosted for `plugins.tab`/`plugins.add.actions` |

### Category 22 Detail: The 16 UI-Mutating Client Services (Root Cause of Dead State-2 Actions)

Oracle exposes **84** non-test client services across `packages/client/*/src`. Sixty-eight are pure data/RPC/transport/config services (`remote.*`, `sessions`, `sessionQuery`, `credentials`, `config`, etc.) that work inside `OVERLAY_VIEW` whenever the Host serves their RPCs. The remaining **16 services directly mutate Oracle's UI state**, and **none of them currently bridge state changes back to GPUI**:

| Client Service | Oracle Source | UI Mutations Plugins Trigger | Native Bridge Status |
|---|---|---|---|
| `layout` | `packages/client/ui-layout/src/client/index.ts` | Open/close/resize left & right sidebars, switch active main panel, toggle fullscreen/drawer | **NO** — mutates hidden React layout only |
| `sidebarRight` | `packages/client/ui-sidebar-right/src/client/index.ts` | Open/focus/close right-sidebar tabs (`files`, `git`, `terminal`, `browser`, `document`, plugin tabs) | **NO** — clicking Better Sidebar's `Files` tile calls `sidebarRight` in hidden React, never opening GPUI's native Files panel |
| `sidebarRightTabs` | `packages/client/ui-sidebar-right/src/client/index.ts` | Register custom right-sidebar tab definitions (`keepMounted`, icons, labels, shortcuts) | **PARTIAL** — tab list mirrored for `sidebar.right.pane.tab`, but activation/focus not bridged back to GPUI |
| `uiConversation` | `packages/client/ui-conversation/src/client/index.ts` | Scroll transcript, focus composer, insert text/attachments, submit/stop turns, show input notices | **NO** |
| `uiSession` | `packages/client/ui-session/src/client/index.ts` | Switch active session, create/archive/delete session, bind session scope | **NO** |
| `uiWorkspace` | `packages/client/ui-workspace/src/client/index.ts` | Switch workspace, open directory picker, trigger workspace toasts | **NO** |
| `contextMenus` | `packages/client/ui-context-menu/src/client/index.ts` | Register context menu items & show menu toast notifications | **NO** |
| `shortcuts` | `packages/client/ui-shortcuts/src/client/index.ts` | Register/override global & scoped keyboard shortcuts | **NO** |
| `theme` | `packages/client/ui-theme/src/client/index.ts` | Switch light/dark/system, register custom theme presets, change font family/size | **PARTIAL** (passive CSS polling only; imperative `ctx.theme.setTheme()` / font mutations not bridged) |
| `locale` | `packages/client/locale/src/client/index.ts` | Register plugin dictionaries and switch active UI language | **NO** (GPUI locale does not sync with `OVERLAY_VIEW` mutations) |
| `documentPreviews` | `packages/client/ui-sidebar-documentpreview/src/client/document/registry.ts` | Register custom file-extension viewers/editors (e.g. `dsh-marktext`, Office, Audio) | **NO** |
| `actionCards` | `packages/client/ui-action-cards/src/client/index.ts` | Register interactive inline recommendation/action cards | **NO** |
| `fileDrag` | `packages/client/ui-sidebar-files/src/client/index.ts` | Drag files from workspace tree into composer or tabs | **NO** |
| `inputTriggers` | `packages/client/ui-reference/src/client/index.ts` | Register `@`/`/`-style composer autocomplete triggers | **NO** |
| `pluginNavigation` | `packages/client/ui-plugin-manager/src/client/index.ts` | Navigate UI to Plugins list or a specific plugin bundle detail page | **NO** |
| `accountUi` | `packages/client/ui-settings-account/src/client/account-ui.ts` | Open login/onboarding/settings overlays | **NO** |

### Architectural Takeaway for the Fleet

Adding slots alone is **not** enough to make State-2 plugins interactive: bridging the **top 6 imperative UI-mutating client services** (`sidebarRight`, `layout`, `uiSession`, `uiConversation`, `contextMenus`, `documentPreviews`) over `dshBridge` (WebKit -> GPUI commands) is what turns visual-only State-2 surfaces like Better Sidebar's tiles, plugin navigation buttons, and custom file viewers into real working native interactions.
