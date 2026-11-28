#!/usr/bin/env python3
"""Assemble the read-only web UI audit report and machine-readable output."""
import json
from pathlib import Path
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/integrated-head-fe4a6a311b/web-ui-runtime-gaps')
scan=json.load(open(OUT/'integration-scan.json'))

def ev(source,path,lines,fact):
    return {'source':source,'path':path,'lines':lines,'fact':fact}

def defect(id,title,severity,confidence,area,rustPaths,oraclePaths,evidence,userImpact,remediationScope,estimatedLaneSize,dependencies):
    return {
        'id':id,'title':title,'severity':severity,'confidence':confidence,'area':area,
        'rustPaths':rustPaths,'oraclePaths':oraclePaths,'evidence':evidence,
        'userImpact':userImpact,'remediationScope':remediationScope,
        'estimatedLaneSize':estimatedLaneSize,'dependencies':dependencies,
    }

defects=[
defect('WEB-UI-001','No launchable Rust web binary or browser artifact build pipeline exists','critical','high','build/launch',
 ['rust/apps/web/Cargo.toml','rust/apps/web/src/lib.rs','rust/crates/client/web/Cargo.toml','rust/crates/client/web/src/webclient/boot.rs'],
 ['apps/web/package.json','apps/web/index.html','apps/web/src/main.ts'],
 [ev('integration-scan.json','integration-scan.json','rustAppsWebHasMainRs / rustAppsWebHtmlFiles / wasmArtifactBuildScripts','Static scan found no rust/apps/web/src/main.rs, no HTML file under rust/apps/web, and only metadata mentions of dsh_client_web_bg.wasm (not a generator).'),
  ev('rust','rust/crates/client/web/Cargo.toml','7-16','The crate declares cdylib/rlib output and browser artifact metadata for dsh_client_web.js, dsh_client_web_bg.wasm, and dsh_client_web.css, but no checked-in or scripted producer is present.'),
  ev('oracle','apps/web/src/main.ts','1-37','The oracle has a browser entry that imports the web boot kernel and runs AppWebEntry from a real index page.')],
 'There is no reproducible way to produce the browser bundle or start the migrated web product, so end users cannot run it at all.',
 'Create the Rust web artifact/build lane: wasm-bindgen glue generation, stylesheet hashing/copying, index template generation, executable target, and smoke fixture validation.',
 'xlarge',[]),
defect('WEB-UI-002','The web host has no production composition root or real backend wiring','critical','high','host/composition',
 ['rust/apps/web/src/webhost/mod.rs','rust/apps/web/src/webhost/assets.rs','rust/apps/dsh-gpui/src/main.rs','rust/crates/bundle/web-app/src/units/u099c/startup.rs'],
 ['apps/web/package.json','packages/bundle/web-app/src/index.ts'],
 [ev('integration-scan.json','integration-scan.json','productionCallSites','Static scan found zero WebHostState::production(...) call sites in rust/.'),
  ev('rust','rust/apps/web/src/webhost/mod.rs','169-177','production(config, gateway, process_owner, credentials) requires an already-composed TypertGatewayRuntime, ProcessOwner, and CredentialProvider.'),
  ev('rust','rust/apps/web/src/webhost/mod.rs','40-54','WebHostConfig carries only bind/dist_index/security/app metadata; no composition root supplies gateway, credentials, process ownership, assets, or a dist index.'),
  ev('oracle','packages/client/web/src/boot-client.ts','62-84','The oracle web boot composes a manifest-driven client plugin tree before mounting the renderer.')],
 'Even if the library compiles, there is no integrated process that connects the browser host to the real harness gateway and serves real assets.',
 'Implement the web launch composition lane: profile/CLI entry, gateway/bundle composition, credential provider/process owner wiring, static dist discovery, and startup failure reporting.',
 'xlarge',['WEB-UI-001']),
defect('WEB-UI-003','Boot configuration, API base, workspace/session deep links, and asset manifest are dead','high','high','boot/routing',
 ['rust/crates/client/web/src/webclient/boot.rs','rust/crates/client/web/src/webclient/app.rs','rust/apps/web/src/webhost/assets.rs'],
 ['apps/web/index.html','packages/client/web/src/apply-injections.ts','packages/client/web/src/boot.ts'],
 [ev('rust','rust/crates/client/web/src/webclient/boot.rs','37-45','BootConfig declares api_base, asset_manifest, workspace_id, and session_id.'),
  ev('rust','rust/crates/client/web/src/webclient/boot.rs','107-108','mount_boot(_config) explicitly discards the parsed config and mounts BrowserApp without parameters.'),
  ev('rust','rust/crates/client/web/src/webclient/app.rs','61,82','Browser transport hardcodes the current-origin /api/remote.mux and /api/{endpoint} paths.'),
  ev('integration-scan.json','integration-scan.json','bootConfigInjectionSites','No host-side dsh-boot-config or BOOT_CONFIG_ELEMENT_ID injection site exists outside the client parser.')],
 'Hosted/non-root deployments, desktop/browser transport overrides, deep links to a workspace or session, and cache-aware asset selection cannot work.',
 'Implement the boot-routing lane: inject and validate boot config in the host, pass it into BrowserApp, resolve API/WebSocket/asset bases, and consume initial workspace/session routing.',
 'medium',['WEB-UI-001','WEB-UI-002']),
defect('WEB-UI-004','The exact raw-byte file-upload route is absent, so attachments cannot upload','high','high','api/exact-routes',
 ['rust/apps/web/Cargo.toml','rust/apps/web/src/webhost/mod.rs','rust/apps/web/src/webhost/unary_api.rs','rust/crates/client/web/src/webclient/app.rs','rust/crates/client/file-upload/src/units/u167a/http.rs','rust/crates/client/file-upload/src/units/u167a/protocol.rs'],
 ['packages/client/file-upload/src/http-route.ts','packages/client/file-upload/src/protocol.ts'],
 [ev('rust','rust/crates/client/web/src/webclient/app.rs','27,567-590','The browser posts application/octet-stream bytes to /api/session/uploadFileBinary.'),
  ev('rust','rust/apps/web/src/webhost/mod.rs','263-264','The host registers only /api/remote.mux and a catch-all /api/{*endpoint} unary route; no exact-route registry is consulted first.'),
  ev('rust','rust/apps/web/src/webhost/unary_api.rs','105-116','The catch-all route validates JSON unary requests and therefore rejects non-application/json upload bytes.'),
  ev('integration-scan.json','integration-scan.json','fileUploadDependencyInAppWeb','rust/apps/web has no dsh-client-file-upload dependency or wiring.'),
  ev('oracle','packages/client/file-upload/src/http-route.ts','29-68','The oracle exact route accepts POST application/octet-stream, sessionId/name/mediaType query parameters, and returns a JSON result with status 200.')],
 'Every attachment upload reaches the JSON-only catch-all and fails with 415 before reaching the implemented Rust upload service.',
 'Wire the file-upload exact-route lane: add the upload unit to web host composition, register exact routes before unary dispatch, and browser-test file/image upload results.',
 'medium',['WEB-UI-002']),
defect('WEB-UI-005','The browser app bypasses the canonical typed transport, mux, and recovery driver','high','high','transport/recovery',
 ['rust/crates/client/web/src/webclient/app.rs','rust/crates/client/web/src/webclient/transport/fetch.rs','rust/crates/client/web/src/webclient/transport/websocket.rs','rust/crates/client/web/src/webclient/transport/recovery_driver.rs'],
 ['packages/client/connection/src/client/rpc.ts','packages/client/connection/src/recovery-config.ts','packages/api/gateway/src/client/stream-client.ts'],
 [ev('integration-scan.json','integration-scan.json','appUsesCanonicalTransport','No BrowserFetchUnary, BrowserWebSocketMux, BrowserRecoveryDriver, or transport::wire reference occurs in app.rs or boot.rs.'),
  ev('rust','rust/crates/client/web/src/webclient/app.rs','67-101,140-190','BrowserApp hand-rolls fetch JSON unary calls and its own WebSocket open/item/end parsing.'),
  ev('rust','rust/crates/client/web/src/webclient/app.rs','26,969','Reconnection uses a fixed 700 ms timer rather than the shared recovery driver.'),
  ev('oracle','packages/client/connection/src/client/rpc.ts','34-66','The oracle browser transport uses the canonical client-request envelope and handles multipart binary responses.')],
 'The app loses multipart byte support, uplink-stream support, typed carrier-loss classification, cancellation generation semantics, network-aware backoff/jitter, and future protocol fixes made in the canonical transport.',
 'Replace hand-rolled app transport with the canonical browser transport lane: construct BrowserFetchUnary/BrowserWebSocketMux from boot config, expose typed stream handles, and drive reconnects through BrowserRecoveryDriver.',
 'large',['WEB-UI-003']),
defect('WEB-UI-006','Unary byte attachments cannot cross the current host/client JSON path','medium','high','wire/binary',
 ['rust/apps/web/src/webhost/unary_api.rs','rust/crates/client/web/src/webclient/app.rs','rust/crates/client/web/src/webclient/transport/fetch.rs'],
 ['packages/client/connection/src/client/rpc.ts','packages/client/connection/src/client/rpc.ts'],
 [ev('rust','rust/apps/web/src/webhost/unary_api.rs','147-157','The host explicitly drops detached byte values because the serde_json facade cannot carry them and always returns attachments: Vec::new().'),
  ev('rust','rust/crates/client/web/src/webclient/app.rs','96-99','The hand-rolled browser caller always parses the response as JSON.'),
  ev('oracle','packages/client/connection/src/client/rpc.ts','57-66','The oracle dispatches multipart responses through parseBinaryResponse rather than assuming JSON.')],
 'Any byte-returning API such as workspace file bytes cannot produce correct results on the current browser path, blocking file/media features.',
 'Complete canonical multipart/binary unary support in the host and consume it through BrowserFetchUnary; validate one byte-valued endpoint end to end.',
 'medium',['WEB-UI-005']),
defect('WEB-UI-007','Only a small subset of Session/Workspace Remote APIs is wired; paging and control APIs are missing','high','high','api/session-workspace',
 ['rust/crates/client/web/src/webclient/app.rs'],
 ['packages/api/session-controller/src/index.ts','packages/api/workspace-controller/src/index.ts'],
 [ev('integration-scan.json','integration-scan.json','rustClientUnaryEndpoints / rustClientStreamEndpoints','The browser wires 13 unary endpoints and 2 stream endpoints: session list/create/rename/prompt/cancel, workspace create/initializeDefault/rename/pin/archive variants, session/follow, workspace/follow, and commands/execute.'),
  ev('endpoint-coverage.csv','endpoint-coverage.csv','all rows','Oracle core decorators expose session search/create/selectModel/modelCatalog/openWorkspacePath/rename/fork/prompt/attachment/updateQueue/cancel/page/events/state/wait/follow/projections/control and workspace create/delete/reorder/follow operations; most are not wired.'),
  ev('rust','rust/crates/client/web/src/webclient/app.rs','451-457','Session follow requests maxMessages: 50.'),
  ev('rust','rust/crates/client/web/src/webclient/app.rs','no session/page match','There is no session/page call, so history older than the follow snapshot cannot be loaded.'),
  ev('oracle','packages/api/session-controller/src/index.ts','483-604','Oracle methods include updateQueue, cancel, page, events, observeEvent/observeProjections/observeState, wait, follow, projections, and control.')],
 'Users cannot search or fork sessions, choose models, page older history, inspect/control state, edit queued prompts, use workspace-path opening, or perform several workspace operations.',
 'Implement the Session/Workspace API coverage lane in vertical slices: model/catalog operations, search/fork/open path, history paging, queue/control state, then workspace delete/reorder parity.',
 'large',['WEB-UI-005']),
defect('WEB-UI-008','Transcript projection and rendering are lossy compared with the oracle and native shell','high','high','ui/conversation',
 ['rust/crates/client/web/src/webclient/app.rs','rust/crates/client/ui-core/src/conversation/browser.rs','rust/crates/client/ui-core/src/conversation/assembler.rs','rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-chat/src/units/u115a/view.rs'],
 ['packages/client/ui-conversation/src/index.ts','packages/client/ui-chat/src/index.ts','packages/client/ui-action-cards/src/index.ts'],
 [ev('rust','rust/crates/client/ui-core/src/conversation/browser.rs','400-499','TranscriptProjection handles only a small set of user/assistant/tool/turn/command/error events and returns empty rows for unknown events.'),
  ev('rust','rust/crates/client/ui-core/src/conversation/browser.rs','419-442','Tool output is flattened to text and truncated at 400 characters.'),
  ev('rust','rust/crates/client/ui-core/src/conversation/assembler.rs','1-80','A richer ConversationAssembler exists in ui-core but BrowserApp uses the simplified browser projection instead.'),
  ev('rust','rust/apps/dsh-gpui/src/main.rs','23,3956','The native shell uses dsh_client_ui_chat rows and render_row.'),
  ev('oracle','packages/client/ui-chat/src/index.ts','1-40','The oracle Chat package owns rich browser transcript behavior and cards.')],
 'Tool calls/results, reasoning, process details, rich cards, attachments, turn navigation, fork/copy interactions, and long output are missing or flattened, making real sessions hard to inspect.',
 'Implement the browser conversation lane: reuse the assembler, port event-to-node semantics, preserve full tool metadata, and add Leptos renderers for tool/turn/attachment rows before advanced cards.',
 'large',['WEB-UI-007']),
defect('WEB-UI-009','The browser client has no manifest/plugin/slot composition architecture; almost all migrated feature UI is GPUI-only','critical','high','ui/client-architecture',
 ['rust/crates/client/web/src/webclient/app.rs','rust/crates/client/web/src/lib.rs','rust/crates/client/ui-chat/src/units/u115a/view.rs','rust/crates/client/web/src/units/u143c/README.md'],
 ['packages/client/web/src/boot-client.ts','packages/client/web/src/mount.ts','packages/client/modules/src/index.ts'],
 [ev('rust','rust/crates/client/web/src/webclient/app.rs','1153-1194','BrowserApp mounts a fixed main layout with WorkspaceNavigator, ConversationTranscript, and ComposerPanel only.'),
  ev('ui-crate-inventory.csv','ui-crate-inventory.csv','all rows','Most migrated ui-* crates contain zero Leptos components and hundreds/thousands of GPUI references; only ui-leptos contains browser components.'),
  ev('rust','rust/crates/client/ui-chat/src/units/u115a/view.rs','1-30','The migrated Chat view is explicitly native GPUI presentation.'),
  ev('rust','rust/crates/client/web/src/lib.rs','8-12','Generated migration units are compiled only for non-wasm native-boot, not the browser target.'),
  ev('oracle','packages/client/web/src/boot-client.ts','22-32,71-84','The oracle requires module-system, renderer, layout, session, chat, sidebar, and status entries, composes all manifest rows through Loader, and audits activation.')],
 'The browser build cannot grow into the oracle product by activating feature plugins or replacing renderers; porting GPUI units does not produce browser UI, so feature parity is structurally absent rather than merely incomplete.',
 'Implement the browser client composition lane: define a WASM-compatible module/plugin registry and lifecycle, browser renderer/slot contracts, a static manifest, activation diagnostics, and migrate shell features behind slots.',
 'xlarge',['WEB-UI-001','WEB-UI-003']),
defect('WEB-UI-010','Workspace and session navigation are incomplete and can become stale','high','high','ui/navigation',
 ['rust/crates/client/web/src/webclient/app.rs','rust/crates/client/ui-leptos/src/workspace/mod.rs'],
 ['packages/api/session-controller/src/index.ts','packages/api/workspace-controller/src/index.ts','packages/client/ui-sidebar/src/index.ts'],
 [ev('rust','rust/crates/client/web/src/webclient/app.rs','517-527','refresh_sessions is a one-shot session/list request rather than a continuously projected query.'),
  ev('rust','rust/crates/client/web/src/webclient/app.rs','733-779','Archive/pin actions are exposed, but there is no workspace delete/reorder, session search/fork/open-path, or richer navigation control.'),
  ev('oracle','packages/api/workspace-controller/src/index.ts','129-189','Oracle workspace operations include delete, insertBefore, insertSessionBefore, archive/unarchive, pin/unpin.'),
  ev('oracle','packages/api/session-controller/src/index.ts','268,347,422','Oracle session operations include search, openWorkspacePath, and fork.')],
 'Users cannot manage the full workspace hierarchy or find/fork/open sessions; renamed/created/deleted entities can disappear or remain stale until manual refresh/reload.',
 'Implement the navigation-management lane: continuous sidebar projection, session search/fork/open-path actions, workspace delete/reorder, accessible rename dialogs, and invalidation rules.',
 'large',['WEB-UI-007']),
defect('WEB-UI-011','Settings, model selection/catalog, credentials/account, and agent-preset UI are absent','high','high','ui/settings-account',
 ['rust/crates/client/web/src/webclient/app.rs','rust/apps/dsh-gpui/src/main.rs'],
 ['packages/api/settings-controller/src/index.ts','packages/api/session-controller/src/index.ts','packages/client/ui-settings/src/index.ts','packages/client/ui-agent-preset/src/index.ts'],
 [ev('integration-scan.json','integration-scan.json','rustClientUnaryEndpoints','No settings/*, credentials/*, session/selectModel, session/modelCatalog, or agent-preset endpoint is wired in the browser app.'),
  ev('rust','rust/apps/dsh-gpui/src/main.rs','397,4145','The native shell owns settings state and renders a settings modal.'),
  ev('oracle','packages/api/settings-controller/src/index.ts','97-166','Oracle settings Remote methods include describe/update/replace/mutate/openSettingsDocument.'),
  ev('oracle','packages/api/session-controller/src/index.ts','289-317','Oracle session methods include selectModel and modelCatalog.')],
 'Browser users cannot configure providers/settings, choose or inspect models, manage credentials/account state, or select agent presets.',
 'Implement the settings/model lane: settings Remote client, modal/document editor, model catalog/selection controls, credential/account status, and preset picker as separate composable panels.',
 'large',['WEB-UI-007','WEB-UI-009']),
defect('WEB-UI-012','File/document sidebars, terminal surfaces, and open-in-app workflows are absent','high','high','ui/workspace-files-terminal',
 ['rust/crates/client/web/src/webclient/app.rs','rust/apps/dsh-gpui/src/main.rs'],
 ['packages/api/workspace-files/src/index.ts','packages/api/terminal-controller/src/index.ts','packages/client/ui-sidebar-files/src/index.ts','packages/client/ui-sidebar-terminal/src/index.ts'],
 [ev('rust','rust/crates/client/web/src/webclient/app.rs','1153-1194','The browser layout contains only the workspace list, transcript, and composer; no left/right sidebar, file tree, document preview, or terminal container exists.'),
  ev('rust','rust/apps/dsh-gpui/src/main.rs','425,442,3592,4135','The native shell owns terminal manager/shells, files navigator, workspace panel, and related rendering.'),
  ev('oracle','packages/api/workspace-files/src/index.ts','272-425','Oracle workspace file APIs include read/readBytes/stat/list/search/changes.'),
  ev('oracle','packages/api/terminal-controller/src/index.ts','152-353','Oracle terminal APIs include environment/shells/list/create/watch/retain/attach/rename/close.')],
 'Users cannot inspect workspace files/documents, use integrated terminals, or open workspace paths in external applications from the browser client.',
 'Implement the workspace-files/terminal lane in two vertical slices: file tree/search/preview using workspaceFiles, then terminal list/attach/watch using terminal streams.',
 'large',['WEB-UI-005','WEB-UI-006','WEB-UI-009']),
defect('WEB-UI-013','Human-in-the-loop interactions, queue editing/steering, and feedback controls are absent','high','high','ui/interactions',
 ['rust/crates/client/web/src/webclient/app.rs','rust/crates/client/ui-core/src/conversation/browser.rs'],
 ['packages/client/ui-approval/src/index.ts','packages/client/ui-approval/src/index.ts','packages/client/ui-message-feedback/src/index.ts','packages/api/session-controller/src/index.ts'],
 [ev('rust','rust/crates/client/web/src/webclient/app.rs','784-791','Prompt submission hardcodes mode queue and has no steer/edit-queue/control affordance.'),
  ev('rust','rust/crates/client/ui-core/src/conversation/browser.rs','400-499','The projection has no dedicated approval, user-question, plan-review, feedback, or interaction row states.'),
  ev('oracle','packages/api/session-controller/src/index.ts','441-604','The oracle exposes prompt modes, updateQueue, wait, follow, projections, and control surfaces needed by interactive sessions.')],
 'Users cannot approve or reject actions, answer agent questions, review plans, steer running work, edit queued prompts, or submit structured feedback.',
 'Implement the interaction lane: interaction event projections, approval/question/plan cards, prompt steer/queue editing controls, feedback entry points, and cancellation semantics.',
 'large',['WEB-UI-007','WEB-UI-008']),
defect('WEB-UI-014','Secure deployment configuration is incomplete: TLS/public-url startup options do not reach the host','high','high','deployment/security',
 ['rust/apps/web/src/webhost/mod.rs','rust/crates/bundle/web-app/src/units/u099c/startup.rs','rust/apps/web/src/webhost/security.rs'],
 ['packages/bundle/web-app/src/index.ts'],
 [ev('rust','rust/apps/web/src/webhost/mod.rs','40-48','WebHostConfig has bind, secure_cookies, trusted_hosts, cookie lifetime, websocket options, and app metadata but no TLS or public URL fields.'),
  ev('rust','rust/apps/web/src/webhost/mod.rs','83-92','WebserverConfig is constructed with tls: None unconditionally.'),
  ev('rust','rust/crates/bundle/web-app/src/units/u099c/startup.rs','26-46,154-182','The startup unit parses host/port/public-url/trusted-host/TLS-shaped options, but no composition passes them into WebHostConfig because there is no call graph.'),
  ev('rust','rust/apps/web/src/webhost/security.rs','21-40','The host hardens CSP/cookies for plain HTTP but cannot terminate TLS itself.')],
 'Non-loopback or production browser deployment cannot be configured securely through the migrated stack; secure-cookie and public-origin behavior is incomplete.',
 'Implement the deployment lane: validated public URL, TLS termination or explicit proxy contract, trusted-host/connect behavior, secure cookie inference, and startup warnings/errors.',
 'medium',['WEB-UI-002']),
defect('WEB-UI-015','Browser copy, localization, theme tokens, and accessibility behavior are hardcoded or absent','medium','high','ui/localization-design',
 ['rust/crates/client/web/src/webclient/app.rs','rust/crates/client/ui-leptos/src/composer/mod.rs','rust/crates/client/ui-leptos/src/workspace/mod.rs','rust/crates/client/ui-core/src/locale/mod.rs'],
 ['packages/client/locale/src/index.ts','packages/client/ui-theme/src/index.ts','packages/client/ui-chat/src/client/locale.ts'],
 [ev('rust','rust/crates/client/web/src/webclient/app.rs','898-916','shell_styles hardcodes colors, spacing, and layout CSS in Rust source.'),
  ev('rust','rust/crates/client/web/src/webclient/app.rs','1000-1150','User-visible English strings such as status, empty state, rename prompt, and composer copy are hardcoded.'),
  ev('oracle','packages/client/ui-theme/brand-font.css','1-20','The oracle browser entry imports theme/brand assets and uses design-system-owned styling.'),
  ev('oracle','packages/client/locale/src/index.ts','1-80','The oracle owns typed locale infrastructure and dictionaries.')],
 'The browser UI cannot be localized or consistently themed; hardcoded browser prompts and sparse labels also weaken accessibility and copy review.',
 'Implement the localization/theme lane: typed copy dictionaries, locale selection, token-based Leptos theme classes, semantic aria labels, and removal of hardcoded product copy.',
 'medium',['WEB-UI-009','WEB-UI-016']),
defect('WEB-UI-016','Runtime-injected inline CSS and the CSP unsafe-inline exception replace the declared external stylesheet contract','medium','high','ui/styling-security',
 ['rust/crates/client/web/src/webclient/app.rs','rust/apps/web/src/webhost/security.rs','rust/crates/client/web/Cargo.toml','rust/crates/client/web/src/webclient/boot.rs'],
 ['apps/web/index.html','packages/client/web/src/apply-injections.ts','packages/client/web/src/base.css'],
 [ev('rust','rust/crates/client/web/src/webclient/app.rs','919-932','install_styles creates a <style id="dsh-rust-web-styles"> element and injects hardcoded CSS at runtime.'),
  ev('rust','rust/apps/web/src/webhost/security.rs','16-31','The CSP permits style-src unsafe-inline; the comment says this is temporary until generated stylesheet/class policy lands.'),
  ev('rust','rust/crates/client/web/Cargo.toml','7-16','Browser metadata declares dsh_client_web.css, but no generation/copy pipeline exists.'),
  ev('oracle','apps/web/src/main.ts','1-5','The oracle entry imports theme CSS through the build/bundler instead of runtime inline style injection.')],
 'The CSP remains weaker than necessary, styles are not cacheable/hashed artifacts, and visual output cannot be validated or versioned as the declared CSS asset.',
 'Implement the styling artifact lane: compile Leptos/theme CSS to the declared external asset, use class tokens, remove runtime style injection, and tighten style-src once validated.',
 'small',['WEB-UI-001']),
]

scopes=[
 {'id':'RS-ARTIFACT','title':'Browser artifact and executable build pipeline','defects':['WEB-UI-001'],'estimatedLaneSize':'xlarge','boundary':'Own wasm-bindgen/static asset generation, index template, executable target, and artifact smoke validation only.','dependsOn':[]},
 {'id':'RS-LAUNCH','title':'Web host launch composition and secure deployment wiring','defects':['WEB-UI-002','WEB-UI-014'],'estimatedLaneSize':'xlarge','boundary':'Own profile/CLI composition, gateway/credential/process wiring, public URL/TLS/proxy configuration, and startup diagnostics.','dependsOn':['RS-ARTIFACT']},
 {'id':'RS-BOOT','title':'Boot configuration, deep links, and base-path routing','defects':['WEB-UI-003'],'estimatedLaneSize':'medium','boundary':'Own boot JSON injection/parsing, api_base/asset manifest consumption, and initial workspace/session routing.','dependsOn':['RS-ARTIFACT']},
 {'id':'RS-UPLOAD','title':'Exact fetch routes and file/image upload','defects':['WEB-UI-004'],'estimatedLaneSize':'medium','boundary':'Own exact-route precedence, upload service wiring, upload response handling, and browser validation.','dependsOn':['RS-LAUNCH']},
 {'id':'RS-TRANSPORT','title':'Canonical browser transport, streams, recovery, and binary responses','defects':['WEB-UI-005','WEB-UI-006'],'estimatedLaneSize':'large','boundary':'Own replacement of hand-rolled browser transport with canonical unary/mux/recovery and multipart bytes.','dependsOn':['RS-BOOT']},
 {'id':'RS-SESSIONS','title':'Session/Workspace API and navigation coverage','defects':['WEB-UI-007','WEB-UI-010'],'estimatedLaneSize':'large','boundary':'Own session/workspace endpoint coverage, history paging, search/fork/open-path, queue prerequisites, and navigation invalidation.','dependsOn':['RS-TRANSPORT']},
 {'id':'RS-COMPOSITION','title':'WASM-compatible client composition and slot architecture','defects':['WEB-UI-009'],'estimatedLaneSize':'xlarge','boundary':'Own browser plugin/module registry, lifecycle/activation diagnostics, renderer contracts, and slot points only.','dependsOn':['RS-BOOT']},
 {'id':'RS-CONVERSATION','title':'Faithful browser conversation projection and rendering','defects':['WEB-UI-008'],'estimatedLaneSize':'large','boundary':'Own event assembly, transcript rows, tool/turn/attachment renderers, and transcript interactions.','dependsOn':['RS-SESSIONS']},
 {'id':'RS-INTERACTIONS','title':'Human-in-loop interaction surfaces','defects':['WEB-UI-013'],'estimatedLaneSize':'large','boundary':'Own approvals/questions/plan review/steer/queue editing/feedback interaction UI and API calls.','dependsOn':['RS-CONVERSATION']},
 {'id':'RS-SETTINGS','title':'Settings, models, credentials/account, and presets','defects':['WEB-UI-011'],'estimatedLaneSize':'large','boundary':'Own settings document/modal, model catalog/selection, account/credential status, and preset selection.','dependsOn':['RS-SESSIONS','RS-COMPOSITION']},
 {'id':'RS-WORKSPACE-SURFACES','title':'Workspace files/document preview and terminal panels','defects':['WEB-UI-012'],'estimatedLaneSize':'large','boundary':'Own file tree/search/preview and terminal list/attach panels; does not own core conversation or composition.','dependsOn':['RS-TRANSPORT','RS-COMPOSITION']},
 {'id':'RS-LOCALIZATION','title':'Locale-owned copy, accessibility, and browser theme tokens','defects':['WEB-UI-015'],'estimatedLaneSize':'medium','boundary':'Own typed copy dictionaries, aria semantics, locale selection, and theme-token usage.','dependsOn':['RS-COMPOSITION']},
 {'id':'RS-STYLING','title':'External styling artifact and CSP tightening','defects':['WEB-UI-016'],'estimatedLaneSize':'small','boundary':'Own CSS generation/copying, class-token migration, removal of inline style injection, and CSP validation.','dependsOn':['RS-ARTIFACT']},
]

stats={
 'defectCount':len(defects),
 'criticalCount':sum(1 for d in defects if d['severity']=='critical'),
 'highCount':sum(1 for d in defects if d['severity']=='high'),
 'mediumCount':sum(1 for d in defects if d['severity']=='medium'),
 'lowCount':sum(1 for d in defects if d['severity']=='low'),
 'rustBrowserUnaryEndpointsWired':len(scan['rustClientUnaryEndpoints']),
 'rustBrowserStreamEndpointsWired':len(scan['rustClientStreamEndpoints']),
 'oracleAppsWebE2eCount':scan['oracleAppsWebE2eCount'],
 'oracleClientUiPackageCount':scan['oracleClientUiPackageCount'],
 'oracleClientSourceFileCount':scan['oracleClientSourceFileCount'],
 'oracleClientSourceLineCount':scan['oracleClientSourceLineCount'],
 'oracleApiDecoratorEvidenceRows':len(json.load(open(OUT/'oracle-api-decorators.json'))),
}

obj={
 'schema':'dsh.integrated-head.web-ui-runtime-gaps.v1',
 'auditCommit':'fe4a6a311b4462f759e848d44f13435995e67ab2',
 'lane':'web-ui-runtime-gaps',
 'generatedBy':'Devin static integrated-head audit (read-only; cargo-independent)',
 'statistics':stats,
 'defects':defects,
 'remediationScopes':scopes,
 'validationNotes':[
  'No cargo check/build/test or broad compilation was run, per lane constraints. Compilation is therefore unverified; inspected files show no obvious static syntax blocker, but this report does not claim successful compilation.',
  'No production implementation files were modified. Helper scripts and report artifacts were written only in this artifact directory.',
  'Evidence files endpoint-coverage.csv, oracle-api-decorators.json, ui-crate-inventory.csv, and integration-scan.json are generated from static source scans and are intended to be auditable inputs to the defect records.',
  'The browser client does use correct Typert envelope keys, correct workspace/session follow frame shapes, correct commands/execute agentId/line/submittedAttachments keys, and correct upload byte framing intent; those are partial wirings, not defects.',
  'The Rust web client currently wires 13 unary endpoints plus session/follow and workspace/follow streams. This is a first-useful shell surface, not oracle or native-shell parity.',
  'The host unary and mux protocol implementations are substantial, but runtime product readiness is blocked by missing artifact/build/launch composition before UI parity work can be validated in a browser.',
  'Root workspace duplicate member entries were observed as a possible cargo manifest risk, but no cargo command was run; this is not counted as a defect because the behavior is unverified.'
 ]
}
(OUT/'structured-output.json').write_text(json.dumps(obj,indent=2)+'\n')

readme=f'''# Rust web UI integrated-head runtime/product gap audit

Audit commit: `fe4a6a311b4462f759e848d44f13435995e67ab2` (`fe4a6a311b`)  
Lane: `web-ui-runtime-gaps`  
Method: read-only static inspection with ripgrep and Python scanning only. No `cargo check/build/test`, broad compilation, git mutation, or production-file edit was performed.

## Executive summary

The Rust browser implementation is **not yet a runnable product** at the integrated head. The inspected protocol pieces are substantial: the Axum host has canonical unary dispatch, a Remote stream mux, admission/security/static-file modules, and the browser crate has canonical fetch/WebSocket/recovery transport modules. The client also uses correct Typert envelope keys and several correct Session/Workspace wire shapes.

However, static integration evidence shows three blocking layers:

1. **No runnable artifact/product path:** `rust/apps/web` has no `src/main.rs`, no repository-owned HTML entry, no wasm-bindgen asset generation path, and zero `WebHostState::production(...)` call sites.
2. **Runtime composition contracts are disconnected:** boot config is parsed then discarded; exact raw-byte upload routes are absent; canonical browser transport/recovery is implemented but unused; TLS/public-url startup options do not reach the web host.
3. **Product surface is a minimal shell, not parity:** BrowserApp mounts only workspace navigation, a simplified transcript, and a composer. It wires 13 unary endpoints plus 2 streams, while the oracle client has 65 `packages/client/ui-*` packages, 263 web e2e files, and roughly {scan['oracleClientSourceFileCount']} client source files / {scan['oracleClientSourceLineCount']} lines. Most migrated Rust `ui-*` crates are GPUI-oriented rather than browser/Leptos UI.

Result: even if compilation succeeds, the current browser UI cannot be built/launched as a complete web product through repository-owned integration. If manually assembled, it would provide only a narrow first-useful chat shell with major runtime and product gaps.

## Counts

- Defects: **{stats['defectCount']}**
- Critical: **{stats['criticalCount']}**
- High: **{stats['highCount']}**
- Medium: **{stats['mediumCount']}**
- Low: **{stats['lowCount']}**
- Rust browser unary endpoints wired: **{stats['rustBrowserUnaryEndpointsWired']}**
- Rust browser stream endpoints wired: **{stats['rustBrowserStreamEndpointsWired']}**
- Oracle web e2e files: **{stats['oracleAppsWebE2eCount']}**
- Oracle client UI packages: **{stats['oracleClientUiPackageCount']}**

## What is wired

### Host/runtime surfaces

- `rust/apps/web/src/webhost/mod.rs:256-268` conditionally registers `/health`, `/connect`, `/api/remote.mux`, catch-all `/api/{{*endpoint}}`, and static fallback.
- `rust/apps/web/src/webhost/unary_api.rs` validates canonical unary HTTP shape, parses `client-request`, checks rpc ids, invokes `gateway.invoke_carrier`, and serializes canonical `server-response` values.
- `rust/apps/web/src/webhost/remote_mux.rs` hands the admitted WebSocket to `serve_remote_stream_mux_framed` with mux options.
- `rust/crates/client/web/src/webclient/app.rs` emits correct `client-request` envelopes with object-shaped `payload.args` and mux `open` frames with object-shaped `payload.args`.
- Browser wired unary endpoints: `{', '.join(scan['rustClientUnaryEndpoints'])}`.
- Browser wired stream endpoints: `{', '.join(scan['rustClientStreamEndpoints'])}`.
- `session/follow` uses an address/activate/assistantStream/maxMessages shape, and `commands/execute` uses the oracle-confirmed `agentId`, `line`, and `submittedAttachments` keys.
- Upload intent is correct in shape: `POST /api/session/uploadFileBinary` as `application/octet-stream` with query parameters.

### Browser-capable UI crates

- `rust/crates/client/ui-leptos` contains browser components and foundational CSS.
- `rust/crates/client/ui-core` contains a richer conversation assembler and browser projection helpers.
- Most other migrated `ui-*` crates contain zero Leptos components and substantial GPUI references; see `ui-crate-inventory.csv`.

## Exact defect findings

'''
for i,d in enumerate(defects,1):
    readme += f"### {i}. `{d['id']}` — {d['title']} ({d['severity']}, {d['confidence']} confidence)\n\n"
    readme += f"- Area: `{d['area']}`; lane size: `{d['estimatedLaneSize']}`\n"
    readme += f"- User impact: {d['userImpact']}\n"
    readme += f"- Remediation scope: {d['remediationScope']}\n"
    if d['dependencies']:
        readme += f"- Dependencies: `{', '.join(d['dependencies'])}`\n"
    readme += "- Key evidence:\n"
    for e in d['evidence'][:5]:
        readme += f"  - `{e['path']}` {e['lines']}: {e['fact']}\n"
    readme += '\n'

readme += '''## Prioritized remediation lanes

The lane order below reflects unblock order, not implementation difficulty. Each scope is bounded so one agent can implement it without spanning unrelated subsystems.

'''
for s in scopes:
    dep = f" Depends on `{', '.join(s['dependsOn'])}`." if s['dependsOn'] else ''
    readme += f"1. `{s['id']}` — **{s['title']}** ({s['estimatedLaneSize']}): defects `{', '.join(s['defects'])}`. Boundary: {s['boundary']}{dep}\n"

readme += '''
## Supporting evidence files

- `structured-output.json` — machine-readable schema/auditCommit/lane/generatedBy/statistics/defects/remediationScopes/validationNotes output.
- `integration-scan.json` — static integration scan facts and endpoint inventories.
- `endpoint-coverage.csv` — core oracle Session/Workspace Remote decorators compared with endpoints wired in BrowserApp.
- `oracle-api-decorators.json` — extracted oracle API decorator evidence across selected API packages.
- `ui-crate-inventory.csv` — static Rust UI-crate file/line/component/GPUI-reference inventory.
- `generate-evidence.py` and `write-artifacts.py` — artifact-local reproducibility helpers; they scan sources only and do not compile or modify production code.

## Validation notes and limits

- Compilation is **unverified** by design: no cargo command was run. This report does not claim that the workspace typechecks.
- No obvious static syntax blocker was observed in the inspected host/client modules, but broad compilation could still reveal type or target-specific errors.
- No production implementation file was edited.
- The observed possible duplicate workspace member entries are not counted as a defect because Cargo behavior was not verified under the no-build constraint.
- Positive wire-shape findings were checked against oracle source/tests before omitting them as defects. In particular, `_request` on `session/list` and `agentId` on `commands/execute` are intentional oracle-compatible keys.
'''
(OUT/'README.md').write_text(readme)
print(json.dumps({'defects':len(defects),'critical':stats['criticalCount'],'high':stats['highCount'],'readmeBytes':len(readme)},indent=2))
