import csv, json, os, re
from pathlib import Path

OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/parity-settings-more-integrated-refresh')
OR=Path('/Users/devin/repos/deepseek-harness')
RS=Path('/Users/devin/repos/deepseek-harness-gpui')
HEAD='57a22bc1c9747bb065bf72aa8a7435697f503641'

def lines(root, rel):
    p=root/rel
    try:return p.read_text(encoding='utf8').splitlines()
    except FileNotFoundError:return []

def locate(root, rel, pattern=None):
    ls=lines(root,rel)
    if not ls:return f'{"oracle" if root==OR else "rust"}:{rel}:missing'
    if pattern:
        rx=re.compile(pattern)
        for i,l in enumerate(ls,1):
            if rx.search(l):return f'{"oracle" if root==OR else "rust"}:{rel}:{i}'
    return f'{"oracle" if root==OR else "rust"}:{rel}:1'

def ol(rel,pat=None):return locate(OR,rel,pat)
def rl(rel,pat=None):return locate(RS,rel,pat)

RUNTIME='rust:rust/apps/dsh-gpui/Cargo.toml:12-16; rust:rust/apps/dsh-gpui/src/main.rs:23-33'
RUNTIME_NOTE='Production dsh-gpui depends only on dsh-ui-prelude, gpui, dsh-host and tokio; its action list has no Settings/More action and no feature crate is linked.'

rows=[]
def add(row_id,surface,category,element,expected,ofile,opat,rfile,rpat,pre,status,severity,defects,validation,notes=''):
    rows.append({
        'row_id':row_id,'surface':surface,'category':category,'element':element,
        'oracle_expected_behavior':expected,
        'oracle_evidence':ol(ofile,opat),
        'rust_integrated_head_evidence':rl(rfile,rpat) if rfile else 'none-found',
        'rust_pre_integration_evidence':pre,
        'rust_runtime_wiring_evidence':RUNTIME,
        'status':status,'severity':severity,'defect_ids':defects,
        'validation_oracle':validation,'notes':notes,
    })

SG='packages/client/ui-settings-general/src/client'
RGEN='rust/crates/client/ui-settings-general/src/units/u158a/mod.rs'
RGEN_STORE='rust/crates/client/ui-settings-general/src/units/u158a/stores.rs'
# Settings shell/navigation rows
add('SH-001','settings-shell','navigation','Sidebar settings trigger wide/rail','Gear icon plus localized Settings label in wide sidebar; 36px icon-only rail button; hover and selected state.',f'{SG}/SettingsRoot.tsx',r'aria-haspopup',RGEN,r'render_trigger','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-settings-general/tests/settings-root.client.spec.tsx')
add('SH-002','settings-shell','action','Trigger tooltip, shortcut and aria state','Tooltip uses localized label, optional shortcut keys, aria-label/aria-keyshortcuts/aria-haspopup=dialog/aria-expanded.',f'{SG}/SettingsRoot.tsx',r'aria-keyshortcuts',RGEN,r'interactive_row','none','missing-at-runtime--unit-partial','major','D-001,D-SH-002','packages/client/ui-settings-general/tests/settings-root.client.spec.tsx','GPUI interactive_row has click/Enter/Space but no visible tooltip or aria-keyshortcuts equivalent in evidence.')
add('SH-003','settings-shell','extension-point','settings.launcher replacement','A single launcher contribution can replace the built-in trigger and receives wide/settingsOpen/openSettings/shortcut/openOnboarding.',f'{SG}/SettingsRoot.tsx',r'settings\.launcher',RGEN,r'render_trigger','none','missing-at-runtime--unit-partial','major','D-001,D-SH-003','packages/client/ui-settings-general/tests/shell.client.spec.ts','No dynamic slot registry reaches the production shell.')
add('SH-004','settings-shell','extension-point','settings.notice row','A single notice contribution renders above the trigger only in wide mode and receives openSettings.',f'{SG}/SettingsRoot.tsx',r'settings\.notice',RGEN,r'render_trigger','none','missing-at-runtime--no-unit','major','D-001,D-SH-004','packages/client/ui-settings-general/tests/shell.client.spec.ts')
add('SH-005','settings-shell','modal','Centered modal shell','Body-portaled full-viewport mask plus centered 824px/max-800px dialog, independently scrollable nav and options; small-browser responsive adaptation.',f'{SG}/SettingsRoot.tsx',r'role="dialog"',RGEN,r'render_modal|PANEL_WIDTH','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-settings-general/tests/settings-root-styles.client.spec.ts')
add('SH-006','settings-shell','action','Close paths','Close button with hidden localized label, mask click, document Escape/modal-layer behavior, and settings shortcut close handling.',f'{SG}/SettingsRoot.tsx',r'onClick=\{onClose\}|useModalLayer',RGEN,r'Gesture::Close','none','missing-at-runtime--unit-partial','critical','D-001,D-SH-006','packages/client/ui-settings-general/tests/settings-root.client.spec.tsx','GPUI has mask/click gesture evidence but no document-level modal stack equivalence is visible in the unit.')
add('SH-007','settings-shell','navigation','Navigation row ordering and fallback','Rows are ordered by registration order; active id falls back to first row if the requested id disappeared.',f'{SG}/SettingsRoot.tsx',r'rows\.find',RGEN_STORE,r'resolved_active','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-settings-general/tests/settings-root.client.spec.tsx')
add('SH-008','settings-shell','navigation','Navigation row rendering','Each row is a button with active styling, aria-current, focus scroll-into-view, icon seat/fallback and localized label.',f'{SG}/SettingsRoot.tsx',r'aria-current',RGEN,r'render_nav|aria_current','none','missing-at-runtime--unit-partial','major','D-001,D-SH-008','packages/client/ui-settings-general/tests/settings-root.client.spec.tsx','GPUI code paints rows but no aria-current/focus scroll semantics were found.')
add('SH-009','settings-shell','icon','Navigation glyphs','account=user, models=data, agent-presets=agent preset, plugins=personalization, archived-sessions=archive, remote=remote connection, unknown=settings fallback; size 16.',f'{SG}/SettingsRoot.tsx',r'function navIcon',RGEN,r'nav_icon_glyph','none','missing-at-runtime--unit-implemented','minor','D-001','packages/client/ui-settings-general/tests/section-icon.client.spec.tsx')
add('SH-010','settings-shell','navigation','Built-in section ids and order','account -10, General 0, Models 10, Plugins link 15, Agent presets 20, Remote connection 25; extension sections can join the same ordered list.',f'{SG}/index.ts',r'id: \'general\'|order: 0',RGEN_STORE,r'SettingsSectionRow','none','missing-at-runtime--unit-partial','critical','D-001,D-SH-010','packages/client/ui-settings-general/tests/apply.client.spec.ts','The Rust store is generic, but no integrated-head composition registers the complete ordered production set.')
add('SH-011','settings-shell','extension-point','Section factory and plug-in settings reuse','settings.section.view renders the selected section; Plugins detail pages can embed the same factory for registered settings sections.',f'{SG}/SettingsSectionView.tsx',r'settings\.section',RGEN_STORE,r'SettingsSectionRow','none','missing-at-runtime--no-unit','major','D-001,D-SH-011','packages/client/ui-settings-general/tests/section-view.client.spec.tsx')
add('SH-012','settings-shell','action','Open configuration file action','Header action probes settings document availability, disables while loading/opening, opens the file, surfaces localized failure.',f'{SG}/SettingsDocumentAction.tsx',r'openDocument',RGEN_STORE,r'SettingsDocumentState','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-settings-general/tests/settings-document-store.client.spec.ts')
add('SH-013','settings-shell','status','Connection indicator','Disconnected/connecting/recovered pills and action labels; minimum 800ms connecting visibility and 2s recovery confirmation; reconnect/restart actions.',f'{SG}/SettingsRoot.tsx',r'RECOVERY_CONFIRMATION_MS',RGEN,r'ConnectionIndicatorState','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-settings-general/tests/settings-root.client.spec.tsx')
add('SH-014','settings-shell','status','Desktop update indicator','Update phases available/checking/download percent/verifying/installing/ready/error, version detail, configuration errors, retry/install action, and hidden interactions with connection state.',f'{SG}/DesktopUpdateIndicator.tsx',r'DesktopUpdateIndicator',RGEN_STORE,r'DesktopUpdatePhase','none','missing-at-runtime--unit-partial','major','D-001,D-SH-014','packages/client/ui-settings-general/tests/desktop-update.client.spec.tsx','Rust has state machine but the full phase rendering/error matrix is not evident in one production-wired view.')
add('SH-015','settings-shell','confirmation','Host release reload prompt','Modal explains service/page version change, shows both versions or Unknown, offers Reload and Not now; dismissal does not reload.',f'{SG}/HostReleasePrompt.tsx',r'hostRelease',RGEN,r'render_host_release_prompt','none','defect-in-unit--runtime-missing','major','D-001,D-GEN-005','packages/client/ui-settings-general/tests/apply.client.spec.ts','Rust renderer calls nonexistent hostRelease.body instead of hostRelease.description and omits service/page version rows.')
add('SH-016','settings-shell','onboarding','Ordered settings onboarding coordinator','Exactly one ordered onboarding step mounts while blank-Hero onboarding is active; explicit reopen closes settings; completion order and reset behavior preserved.',f'{SG}/SettingsRoot.tsx',r'onboardingStep',RGEN_STORE,r'active_onboarding','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-settings-models/tests/apply.client.spec.ts')
add('SH-017','settings-shell','keyboard','settings.open shortcut','Comma with primary on desktop, primary+alt on web; works in page/editable/terminal regions, settings modal closes, other modals block.',f'{SG}/index.ts',r'settings\.open',RGEN,r'Gesture::Open','none','missing-at-runtime--no-unit','major','D-001,D-SH-017','apps/web/tests/settings-chrome.e2e.ts')
add('SH-018','settings-shell','accessibility','Dialog accessibility and focus','role=dialog aria-modal aria-labelledby, autofocus active nav or title, inert background, focus containment/restoration, keyboard activation.',f'{SG}/SettingsRoot.tsx',r'aria-modal',RGEN,r'focusable\(\)','none','missing-at-runtime--unit-partial','major','D-001,D-SH-018','packages/client/ui-settings-general/tests/settings-root.client.spec.tsx')
add('SH-019','settings-shell','localization','Settings shell copy','65 keys in zh/en/ja/es/fr/de/ru/pt, including update errors, connection states, host release copy and General rows.',f'{SG}/locales.ts',r'export const zh', 'rust/crates/client/ui-settings-general/src/units/u158a/locales.rs',r'pub const KEYS','none','data-parity--runtime-missing','minor','D-001','packages/client/ui-settings-general/tests/settings-root.client.spec.tsx','Key-set parity is present in data; rendering key misuse is tracked separately.')
add('SH-020','settings-shell','runtime','Production composition','The production GPUI executable must depend on and mount the settings shell, section plugins, host remotes, persistence and slot equivalents.',f'{SG}/index.ts',r'export function apply','rust/apps/dsh-gpui/src/main.rs',r'actions!\(','none','missing-at-runtime--no-unit','blocker','D-001','apps/web/tests/settings-chrome.e2e.ts',RUNTIME_NOTE)

# General section rows
add('GEN-001','settings-general','extension-point','settings.general.item ordered contributions','General is only a column for ordered feature-owned item contributions; no hardcoded feature rows outside the slot contract.',f'{SG}/GeneralSection.tsx',r'settings\.general\.item',RGEN,r'render_general_section','none','defect-in-unit--runtime-missing','critical','D-001,D-GEN-001','packages/client/ui-settings-general/tests/section-view.client.spec.tsx','Rust render_general_section hardcodes developer/channel/version instead of faithfully reproducing the slot ledger behavior, even though it accepts feature_items.')
add('GEN-002','settings-general','selector','Language row','Language settings row order 0; locale catalog display order; selection writes canonical locale preference even when unchanged; unavailable preference survives.', 'packages/client/locale/src/client/index.ts',r"id: 'language'", 'rust/crates/client/locale/src/units/u145a/language_row.rs',r'Language|select','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/locale/tests/settings-store.client.spec.ts')
add('GEN-003','settings-general','selector','Appearance row','Appearance row order 10 with Light/Dark/System choices; writes theme preference and follows OS appearance for System.', 'packages/client/ui-theme/src/client/index.ts',r"id: 'appearance'", 'rust/crates/client/ui-theme/src/units/u138a/rows.rs',r'appearance|Appearance','none','missing-at-runtime--unit-implemented','critical','D-001','apps/web/tests/settings-appearance.e2e.ts')
add('GEN-004','settings-general','form','Font size disclosure and rows','font-size row order 11; text row expands More font settings; text/code/terminal font family and size rows render only inside disclosure except text size.', 'packages/client/ui-theme/src/client/FontSettingsGroup.tsx',r'fontSize\.more|open &&', 'rust/crates/client/ui-theme/src/units/u138a/rows.rs',r'font','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-theme/tests/font-settings-group.client.spec.tsx')
add('GEN-005','settings-general','persistence','Font persistence and normalization','Font families are normalized comma lists; sizes are integer px within role ranges; revision-guarded Host settings writes; desktop shortcuts adjust all three font sizes.', 'packages/client/ui-theme/src/client/index.ts',r'setFontFamily|setFontSize', 'rust/crates/client/ui-theme/src/units/u138a/settings.rs',r'font','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-theme/tests/settings-store.client.spec.ts')
add('GEN-006','settings-general','selector','Transcript view row','Transcript view settings row order 12 with localized choices and persistent ui-chat transcriptView value.', 'packages/client/ui-chat/src/client/apply.ts',r"id: 'transcript-view'", 'rust/crates/client/ui-chat/src/units/u115a/settings.rs',r'transcript|Transcript','rust/crates/client/ui-chat/src/units/u115b/mod.rs:1 placeholder residue','missing-at-runtime--unit-partial','major','D-001','apps/web/tests/deepseek-messages-settings.e2e.ts')
add('GEN-007','settings-general','selector','Link opening row','Link opening row order 17 controls browser/external opening preference and persists through ui-chat settings.', 'packages/client/ui-chat/src/client/apply.ts',r"id: 'link-opening'", 'rust/crates/client/ui-chat/src/units/u115a/settings.rs',r'link|opening','rust/crates/client/ui-chat/src/units/u115b/mod.rs:1 placeholder residue','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-chat/tests/settings.client.spec.ts')
add('GEN-008','settings-general','toggle','Performance usage row','Performance usage row order 30 toggles token/performance display and persists through ui-chat settings.', 'packages/client/ui-chat/src/client/apply.ts',r"id: 'performance-usage'", 'rust/crates/client/ui-chat/src/units/u115a/settings.rs',r'performance','rust/crates/client/ui-chat/src/units/u115b/mod.rs:1 placeholder residue','missing-at-runtime--unit-partial','major','D-001','apps/web/tests/deepseek-messages-settings.e2e.ts')
add('GEN-009','settings-general','selector','Composer Enter behavior row','Composer Enter row order 20 selects send/newline behavior, updates complementary shortcut presentation, and persists the setting.', 'packages/client/ui-conversation/src/client/apply.ts',r"id: 'composer-enter'", 'rust/crates/client/ui-conversation/src/units/u117a/mod.rs',r'enter|Enter','rust/crates/client/ui-conversation/src/units/u117b/mod.rs:1 placeholder residue','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-conversation/tests/settings.client.spec.ts')
add('GEN-010','settings-general','selector','Permission default picker','Permission row order -20 chooses default Read Only/Workspace Write/Full access for new sessions; loading and unavailable states render.', 'packages/client/ui-permission-presets/src/client/index.ts',r"id: 'permission'", 'rust/crates/client/ui-permission-presets/src/units/u147b/view.rs',r'loading|unavailable|preset','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-permission-presets/tests/settings-store.client.spec.ts')
add('GEN-011','settings-general','confirmation','Full access acknowledgement','Full access requires explicit risk acknowledgement checkbox/dialog, Cancel or Enable; re-evaluates choices before submit; client confirmation is not an authorization boundary.', 'packages/client/ui-permission-presets/src/client/PermissionRow.tsx',r'confirm\.acknowledge|confirm\.enable', 'rust/crates/client/ui-permission-presets/src/units/u147b/view.rs',r'confirm','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-permission-presets/tests/settings-store.client.spec.ts')
add('GEN-012','settings-general','toggle','Session-log upload row','Session log upload settings row order 90 appears only while the namespace is served; overlay toast reports upload outcome.', 'packages/client/ui-settings-session-log/src/client/index.ts',r'order: 90', 'rust/crates/client/ui-settings-session-log/src/units/u152c/mod.rs',r'Upload|upload','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-settings-session-log/tests/settings.client.spec.ts')
add('GEN-013','settings-general','action','Shortcut reference row and dialog','Shortcuts settings row order 16 opens searchable shortcut reference; recorder captures physical keys, detects conflicts/reserved keys, resets on focus loss and persists writes.', 'packages/client/ui-shortcuts/src/client/index.ts',r"id: 'shortcuts'", 'rust/crates/client/ui-shortcuts/src/units/u142c/view.rs',r'ReferenceView|settings_row','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-shortcuts/tests/settings.client.spec.ts')
add('GEN-014','settings-general','toggle','Personalized recommendations row','Action-cards row order 40 appears while namespace served; title/description/details disclosure and save error; setting writes persist.', 'packages/client/ui-action-cards/src/client/mount.ts',r"id: 'action-cards'", 'rust/crates/client/ui-action-cards/src/units/u142a/view.rs',r'SettingsRow','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-action-cards/tests/settings-row.client.spec.tsx')
add('GEN-015','settings-general','toggle','Developer tools row','Developer tools row order 15 labeled Show coding view with description; toggles ui-settings.enabled, saves through settings service, localized save failure.', 'packages/client/ui-settings-general/src/client/index.ts',r"id: 'developer-tools'",RGEN,r'developerTools','rust/crates/client/ui-settings-general/src/units/u158b/mod.rs:1 placeholder residue','defect-in-unit--runtime-missing','critical','D-001,D-GEN-002','packages/client/ui-settings-general/tests/apply.client.spec.ts','Rust view invokes nonexistent developerTools.label key and therefore panics before paint if reached.')
add('GEN-016','settings-general','selector','Desktop update channel','Desktop channel row order 95 offers Stable/Development with description, pending selection single-flight, read/unavailable states, and revision-safe save.', 'packages/client/ui-settings-general/src/client/index.ts',r'desktop-update-channel',RGEN,r'DesktopChannel','rust/crates/client/ui-settings-general/src/units/u158b/mod.rs:1 placeholder residue','defect-in-unit--runtime-missing','critical','D-001,D-GEN-003','packages/client/ui-settings-general/tests/desktop-channel.client.spec.ts','Rust uses nonexistent desktopChannel.* keys and does not render the oracle title/description or unavailable/notice matrix.')
add('GEN-017','settings-general','status','Channel result notices','Applied/configuration/save/uncertain/format/permission/apply outcomes produce localized toast/notice with View details and dismissal by sequence.', 'packages/client/ui-settings-general/src/client/DesktopChannelRow.tsx',r'result\.applied|details',RGEN_STORE,r'ChannelNoticeOutcome','rust/crates/client/ui-settings-general/src/units/u158b/mod.rs:1 placeholder residue','missing-at-runtime--unit-partial','major','D-001,D-GEN-004','packages/client/ui-settings-general/tests/desktop-channel.client.spec.ts')
add('GEN-018','settings-general','status','Current version row','Current version row order 100 renders localized “Current version: {version}”.', 'packages/client/ui-settings-general/src/client/index.ts',r'current-version',RGEN,r'version\.label','rust/crates/client/ui-settings-general/src/units/u158b/mod.rs:1 placeholder residue','defect-in-unit--runtime-missing','minor','D-001,D-GEN-006','packages/client/ui-settings-general/tests/components.client.spec.tsx','Rust uses nonexistent version.label instead of formatted general.currentVersion.')
add('GEN-019','settings-general','error','Read-only and write-failure handling','Every General form respects read-only deployment, revision conflicts, save refusal and leaves correctable draft state where oracle requires it.', 'packages/client/ui-primitives/src/settings-form/SettingsForm.tsx',r'readOnly|saveFailed', 'rust/crates/client/ui-settings/src/units/u155a/config_form.rs',r'read_only|save_failed','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-primitives/tests/settings-form.client.spec.tsx')
add('GEN-020','settings-general','localization','General feature-row copy','All language/theme/chat/conversation/permission/session-log/shortcut/action-card row copy is present in eight locales with exact interpolations.', 'packages/client/ui-theme/src/client/locales.ts',r'export const en', 'rust/crates/client/ui-theme/src/units/u138a/locales.rs',r'pub const EN','none','data-parity--runtime-missing','minor','D-001','packages/client/ui-theme/tests/font-settings-group.client.spec.tsx','See copy-summary rows for per-namespace key counts; exact string equality was not independently diffed.')

# Account rows
ACC='packages/client/ui-settings-account/src/client'
RACC='rust/crates/client/ui-settings-account/src/units/u152c'
add('ACCT-001','settings-account','navigation','Account settings section','Account section registers id account/order -10/localized nav only while account/watch access allows and section is visible.',f'{ACC}/index.ts',r"id: 'account'",f'{RACC}/README.md',r'order −10|order -10','rust/crates/client/ui-settings-account/src/units/u152a/mod.rs:1 pre-integration implementation residue','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-settings-account/tests/apply.client.spec.ts')
add('ACCT-002','settings-account','form','Sign-in and authorization flow','Signed-out account card starts Host authorization, optional browser-compatibility blank-tab/copy-link fallback, expiration/session-required dialogs, and error recovery.',f'{ACC}/AccountSection.tsx',r'sign|Sign',f'{RACC}/runtime.rs',r'auth|sign','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-settings-account/tests/access-revocation.client.spec.ts')
add('ACCT-003','settings-account','status','Account identity and avatar','Avatar/decoded image shared across views, account name/contact/build/device facts, signed-in state and image-load failure handling.',f'{ACC}/AccountSection.tsx',r'avatar|image',f'{RACC}/runtime.rs',r'image|avatar','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-settings-account/tests/apply.client.spec.ts')
add('ACCT-004','settings-account','action','Usage, top-up and more account information','More information disclosure, usage view, top-up external/overlay flow, return-from-top-up reread, HTTPS-only contact links.',f'{ACC}/AccountSection.tsx',r'usage|topUp|more',f'{RACC}/links.rs',r'top|usage','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-settings-account/tests/quota-notice-hold.client.spec.tsx')
add('ACCT-005','settings-account','action','Sign out and access revocation','Sign-out/access revocation cancels watch, revokes before later grants, handles terminal stream/carrier failure and updates all account surfaces.',f'{ACC}/index.ts',r'revoke|signOut',f'{RACC}/runtime.rs',r'revoke','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-settings-account/tests/access-revocation.client.spec.ts')
add('ACCT-006','settings-account','status','Quota notices','ACCOUNT_QUOTA projection in shell quota notices, hold behavior, account page claim and no superseded refresh.',f'{ACC}/AccountNotices.tsx',r'quota',f'{RACC}/platform.rs',r'quota','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-settings-account/tests/quota-notice-hold.client.spec.tsx')
add('ACCT-007','settings-account','extension-point','Account launcher/menu and notifications','settings.launcher account menu signed-in/out states, More label, notifications single contribution, sign-in actions for Models.',f'{ACC}/AccountMenu.tsx',r'settings.launcher|more',f'{RACC}/README.md',r'settings\.launcher','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-settings-account/tests/apply.client.spec.ts')
add('ACCT-008','settings-account','onboarding','Desktop onboarding persistence','Desktop onboarding overlay, seven persisted ui-settings-account fields, chat/devtools writes, API-key presence probe, revision-checked mutations and confirmations.',f'{ACC}/onboarding-settings.ts',r'SaveProgress|seven',f'{RACC}/onboarding.rs',r'SaveProgress','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-settings-account/tests/onboarding.client.spec.ts')
add('ACCT-009','settings-account','localization','Account copy and illustration assets','Exact eight-locale account copy plus localized onboarding illustrations and brand fonts; no credentials/Referer on image fetches.',f'{ACC}/locales.ts',r'export const en',f'{RACC}/locales.rs',r'Locale','none','data-parity--runtime-missing','minor','D-001','packages/client/ui-settings-account/tests/apply.client.spec.ts')

# Models rows
MOD='packages/client/ui-settings-models/src/client'
RMOD='rust/crates/client/ui-settings-models/src/units/u155c'
add('MOD-001','settings-models','navigation','Models settings section','Models section id models/order 10/localized nav registers after settings.section declaration; onboarding contributions coordinate with desktop shell suppression.',f'{MOD}/index.ts',r"id: 'models'",f'{RMOD}/binding.rs',r'models|settings','rust/crates/client/ui-settings-models/src/units/u150a/mod.rs:1 pre-integration catalog residue','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-settings-models/tests/apply.client.spec.ts')
add('MOD-002','settings-models','loading','Provider directory join state','Join live routes, configurable directory rows, redacted settings namespaces, credential states and account catalog; loading/error/retry/read-only/conflict states preserve held mirror.',f'{MOD}/ModelsSection.tsx',r'loadFailed|readOnly|conflict',f'{RMOD}/store.rs',r'load|conflict|read_only','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-settings-models/tests/apply.client.spec.ts')
add('MOD-003','settings-models','status','Credential status dots','Each row exposes confirmed configured/missing API-key state through accessible solid dots; signed-in DeepSeek account state is distinct.',f'{MOD}/ModelsSection.tsx',r'credentialConfigured|credentialMissing',f'{RMOD}/editor.rs',r'credential','none','missing-at-runtime--unit-partial','major','D-001','apps/web/tests/models-settings.e2e.ts')
add('MOD-004','settings-models','form','Provider editor card lifecycle','One editor card at a time; card-kind open state independent; close/cancel/apply/applying; revision conflict tells user to reopen.',f'{MOD}/ModelsSection.tsx',r'editor|Apply',f'{RMOD}/editor.rs',r'apply|editor','none','missing-at-runtime--unit-implemented','critical','D-001','apps/web/tests/models-settings.e2e.ts')
add('MOD-005','settings-models','confirmation','Delete provider confirmation','Delete modal names provider, distinguishes credential-retained versus credential-deleting description, confirm/delete/deleting state, then removes configuration.',f'{MOD}/ModelsSection.tsx',r'deleteTitle|deleteDescriptionWithCredential',f'{RMOD}/editor.rs',r'delete|remove','none','missing-at-runtime--unit-partial','critical','D-001,D-MOD-001','apps/web/tests/models-settings.e2e.ts','Deletion operations exist in host traits, but no exact GPUI confirmation copy/flow evidence was found in the integrated unit.')
add('MOD-006','settings-models','form','Add provider segmented card','One Add button/card; segmented catalog/custom modes; both panels mount once and preserve drafts; switching disabled during writes/endpoint interrogation.',f'{MOD}/ModelsSection.tsx',r'addMode|addCatalog|addCustom',f'{RMOD}/editor.rs',r'catalog|custom','none','missing-at-runtime--unit-partial','critical','D-001','apps/web/tests/models-settings.e2e.ts')
add('MOD-007','settings-models','selector','Catalog provider adoption','Catalog select lists dormant directory providers, uses ProviderCardExtras keyed by namespace, handles exhausted catalog and adopts without losing draft.',f'{MOD}/ModelsSection.tsx',r'addCatalogExhausted',f'{RMOD}/editor.rs',r'catalog','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-settings-models/tests/apply.client.spec.ts')
add('MOD-008','settings-models','form','Custom provider declaration','Custom route/display/protocol/base URL/model list validation; lowercase route rules/taken errors; protocol choices OpenAI completions/responses/Anthropic/Gemini.',f'{MOD}/CustomProviderCard.tsx',r'customRoute|customApi',f'{RMOD}/editor.rs',r'custom_route|protocol','none','missing-at-runtime--unit-implemented','critical','D-001','apps/web/tests/models-settings.e2e.ts')
add('MOD-009','settings-models','form','API key editor','API key input reveal/hide, save/replace/clear pending semantics, env fallback ordered hint/detection states, illegal character rejection, no literal persistence/logging.',f'{MOD}/ProviderEditor.tsx',r'keyReveal|keyFallback',f'{RMOD}/editor.rs',r'api_key|IllegalCharacters','none','missing-at-runtime--unit-implemented','critical','D-001','apps/web/tests/models-settings.e2e.ts')
add('MOD-010','settings-models','form','Base URL and endpoint handling','Base URL field shows default/provider-configured/env source; custom endpoint validation accepts only HTTP(S); protocol-specific placeholders.',f'{MOD}/ProviderEditor.tsx',r'baseUrlDefault|baseUrlEnvironment',f'{RMOD}/editor.rs',r'base_url','none','missing-at-runtime--unit-implemented','major','D-001','apps/web/tests/models-settings.e2e.ts')
add('MOD-011','settings-models','form','Retry policy editor','Retry mode default/transient/all, max retries, initial/max delay, jitter/backoff, error-code add/remove/custom validation and immutable schema writes.',f'{MOD}/ProviderEditor.tsx',r'retryPolicy|retryCodes',f'{RMOD}/editor.rs',r'retry','none','missing-at-runtime--unit-implemented','major','D-001','apps/web/tests/models-settings.e2e.ts')
add('MOD-012','settings-models','form','Model list editing','Add/delete model rows, expand row, edit context window/max tokens with K/M validation, duplicate/empty ID errors, drag reorder plus keyboard up/down help.',f'{MOD}/ProviderEditor.tsx',r'reorderModel|modelsEmpty',f'{RMOD}/editor.rs',r'ModelRows|drop_at','none','missing-at-runtime--unit-implemented','critical','D-001','apps/web/tests/models-settings.e2e.ts')
add('MOD-013','settings-models','action','Fetch available models','Fetch endpoint models with in-flight state, baseURL prerequisite, empty result, searchable selection, select/deselect all, keep-one validation and Update list adoption.',f'{MOD}/ProviderEditor.tsx',r'fetchModels|fetchTitle',f'{RMOD}/operations.rs',r'discover_models','none','missing-at-runtime--unit-partial','major','D-001','apps/web/tests/models-settings.e2e.ts')
add('MOD-014','settings-models','selector','Reasoning level and protocol capabilities','Protocol-specific reasoning choices; Gemini fixed minimal/low/medium/high set and key requirement; schema ordering preserved.',f'{MOD}/store.ts',r'reasoningLevelChoices|protocolChoices',f'{RMOD}/editor.rs',r'protocol_reasoning_levels','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-settings-models/tests/store.client.spec.ts')
add('MOD-015','settings-models','extension-point','Provider card/footer slots','settings.models.provider-card keyed extras and ordered footer contributions render in the correct provider/add contexts.',f'{MOD}/slot-contract.ts',r'provider-card|footer',f'{RMOD}/binding.rs',r'ProviderCardExtras|footer','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-settings-models/tests/apply.client.spec.ts')
add('MOD-016','settings-models','onboarding','Welcome notice and DeepSeek onboarding','Preview notice acknowledgement writes only on Continue; first-run DeepSeek onboarding API key, later/save/saving/error states, explicit reopen supported.',f'{MOD}/index.ts',r'welcome|onboarding',f'{RMOD}/welcome.rs',r'Welcome','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-settings-models/tests/apply.client.spec.ts')
add('MOD-017','settings-models','persistence','Revision-fenced writes and credential secrecy','Ordered settings path ops use captured revision; conflicts recover; credential set/unset redacted; discovery key is request-only and never logged/persisted.',f'{MOD}/operations.ts',r'expected_revision|revision',f'{RMOD}/operations.rs',r'expected_revision|discover_models','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-settings-models/tests/operations.client.spec.ts')
add('MOD-018','settings-models','localization','Models copy','173 keys across eight locales covering every editor, validation, confirmation, empty/loading/error and onboarding string.',f'{MOD}/locales.ts',r'export const en',f'{RMOD}/copy.rs',r'const EN','rust/crates/client/ui-settings-models/src/units/u155b/copy_data.rs pre-integration split copy','data-parity--runtime-missing','minor','D-001','apps/web/tests/models-settings.e2e.ts','Automated key-set comparison found 173/173 oracle keys represented in u155c copy.rs.')

# Agent preset rows
AP='packages/client/ui-agent-preset/src/client'
RAPB='rust/crates/client/ui-agent-preset/src/units/u154b'
RAPA='rust/crates/client/ui-agent-preset/src/units/u154a'
add('AP-001','settings-agent-presets','navigation','Agent presets settings section','Agent presets section id agent-presets/order 20/localized nav; visible independent of Developer tools while general row remains hidden.',f'{AP}/index.ts',r"id: 'agent-presets'",f'{RAPB}/plugin.rs',r'agent-presets','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-agent-preset/tests/apply.client.spec.ts')
add('AP-002','settings-agent-presets','form','Built-in preset roster','Built-in group lists Standard/PTC/Minimal/Creator with names, descriptions, default badge and guide action; broken preset badge appears.',f'{AP}/AgentPresetSection.tsx',r'builtInGroup|presetStandardName',f'{RAPA}/views.rs',r'built_in|Standard','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-agent-preset/tests/apply.client.spec.ts')
add('AP-003','settings-agent-presets','form','Custom preset roster','Custom group lists remote roster entries in order, descriptions/no-description fallback, loading/error/empty/broken states and viewer fencing.',f'{AP}/AgentPresetSection.tsx',r'customGroup|noDescription|brokenBadge',f'{RAPB}/section_store.rs',r'roster|broken','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-agent-preset/tests/apply.client.spec.ts')
add('AP-004','settings-agent-presets','action','Set new-task default','Set as new task default performs single-flight revision-safe write; in-use badge; refusal shows reason; Standard unavailable correction writes Coding Tools when required.',f'{AP}/AgentPresetSection.tsx',r'setDefault|standardUnavailable',f'{RAPB}/section_store.rs',r'default|Coding Tools','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-agent-preset/tests/apply.client.spec.ts')
add('AP-005','settings-agent-presets','dialog','Preset guide dialog','View configuration opens guide with mode details/how-to-use sections/example task/copy/copied/footnotes; close and focus behavior.',f'{AP}/PresetGuideDialog.tsx',r'guideCopy|guideFootnotes',f'{RAPA}/views.rs',r'PresetGuideDialog','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-agent-preset/tests/guide.client.spec.ts')
add('AP-006','settings-agent-presets','action','Creator draft/create plugin','Creator mode create-plugin action checks availability, drafts conversational plugin creation, reports checking/unavailable/missing states.',f'{AP}/index.ts',r'createPluginChecking|creatorDraft',f'{RAPB}/plugin.rs',r'Creator|create_plugin','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-agent-preset/tests/apply.client.spec.ts')
add('AP-007','settings-agent-presets','status','Hero chip and session header preset','New-session seat chip stages/applies preset with intro cue; session header read-only label preserves startup preset; blank-session sync newest-load-wins.',f'{AP}/seat-store.ts',r'stage|syncBlankSession',f'{RAPB}/seat_store.rs',r'sync_blank_session','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-agent-preset/tests/apply.client.spec.ts')
add('AP-008','settings-agent-presets','persistence','Preset roster/settings refresh','Roster reads gateway/invocation-unavailable as empty; refresh on settings/document-updated and connection/reset; dispose removes all registrations.',f'{AP}/index.ts',r'settings/document-updated|connection/reset',f'{RAPB}/plugin.rs',r'document-updated|connection/reset','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-agent-preset/tests/apply.client.spec.ts')
add('AP-009','settings-agent-presets','localization','Agent preset copy','47 keys across eight locales including 19 curated guide keys, exact fallback chain and preset interpolation.',f'{AP}/locales.ts',r'export const en',f'{RAPB}/locales_data.rs',r'pub const KEYS','none','data-parity--runtime-missing','minor','D-001','packages/client/ui-agent-preset/tests/apply.client.spec.ts')

# Plugins manager/more rows
PM='packages/client/ui-plugin-manager/src/client'
RPM='rust/crates/client/ui-plugin-manager/src/units'
add('PLG-001','settings-plugins','navigation','Plugins settings entry','Settings nav entry id plugins/order 15 opens global Plugins panel rather than embedding the manager inside Settings.',f'{PM}/index.ts',r"id: PANEL_ID",f'{RPM}/u153a/integration.rs',r'settings|plugins','rust/crates/client/ui-plugin-manager/src/units/u151a/settings_link.rs pre-integration link facade','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-plugin-manager/tests/settings-link.client.spec.tsx')
add('PLG-002','plugins-manager','navigation','Plugins sidebar panel','Sidebar panel id plugins/order 0/label/icon opens main-column panel; fixed panel cannot be unpinned.',f'{PM}/index.ts',r'sidebar\.panellist',f'{RPM}/u153a/view.rs',r'plugins_panel_icon','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-plugin-manager/tests/apply.client.spec.ts')
add('PLG-003','plugins-manager','tabs','Installed/contributed tabs','Installed tab plus contributed plugins.tab ledger; missing selected tab falls back to Installed and remains stable when it returns; tab aria relationships.',f'{PM}/PluginManagerPage.tsx',r'INSTALLED_TAB|tabsId',f'{RPM}/u153c/slots.rs',r'plugins.tab','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-plugin-manager/tests/components.client.spec.tsx')
add('PLG-004','plugins-manager','list','Built-in configuration/basic/extensions/More grouping','Official optional bundles ordered; pinned/enabled/installed/running appear in main list while eligible held-back official bundles appear in More; activation pins movement.',f'{PM}/PluginManagerPage.tsx',r'orderOptionalBundles|MORE_BUNDLES',f'{RPM}/u153b/model.rs',r'more|pinned','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-plugin-manager/tests/components.client.spec.tsx')
add('PLG-005','plugins-manager','card','Package cards','Artwork, localized/resolved title and description, version/beta/problem/not-running/update tags, counts of components/running/off/error and click-to-detail.',f'{PM}/PluginManagerPage.tsx',r'PackageArtwork|versionTag',f'{RPM}/u153a/view.rs',r'Package|artwork','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-plugin-manager/tests/components.client.spec.tsx')
add('PLG-006','plugins-manager','toggle','Bundle enable/disable','Bundle switch disabled/locked with reason; enable activation state; restart/no-HMR/package-moved/host-module/unmanaged/module-comparison notices; overridden notice.',f'{PM}/PluginManagerPage.tsx',r'restartNotice|overriddenNotice',f'{RPM}/u153b/model.rs',r'SetEnabled|restart','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-plugin-manager/tests/manager-store.client.spec.ts')
add('PLG-007','plugins-manager','toggle','Plugin row enable/disable','Rows render in pack order with state dot, icon, name/description, settings page/configure affordance and switch only while pack enabled; locked/busy/dependency states.',f'{PM}/PluginManagerPage.tsx',r'RowsSection|rowBusy',f'{RPM}/u153b/model.rs',r'SetRowEnabled','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-plugin-manager/tests/components.client.spec.tsx')
add('PLG-008','plugins-manager','error','Metadata/runtime/management errors','Metadata error, row runtime diagnostic, Host management reason, unavailable/no-manageable-profile/read failure/retry/refresh error states are visible.',f'{PM}/PluginManagerPage.tsx',r'MetadataError|RuntimeError|managementText',f'{RPM}/u153a/view.rs',r'client_sync|error','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-plugin-manager/tests/components.client.spec.tsx')
add('PLG-009','plugins-manager','empty','Empty/filter states','No installed plugins, filter input, no matching components, loading spinner, error retry and refresh controls render with correct copy.',f'{PM}/PluginManagerPage.tsx',r'filter|empty|refreshError',f'{RPM}/u153a/view.rs',r'spinner|empty','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-plugin-manager/tests/components.client.spec.tsx')
add('PLG-010','plugins-manager','navigation','Package/row detail navigation','Breadcrumb back to list/More/return tab; detail preserves source context; package leaving list drops back; header focus/scroll management.',f'{PM}/PluginManagerPage.tsx',r'backToPackage|detailFromMore',f'{RPM}/u153a/detail.rs',r'Detail|back','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-plugin-manager/tests/navigation-store.client.spec.ts')
add('PLG-011','plugins-manager','confirmation','Uninstall confirmation and progress','Uninstall button/read-only reasons, confirmation modal, busy progress, cancellation/close semantics, removal result and profile persistence.',f'{PM}/PluginManagerPage.tsx',r'uninstallLabel|ConfirmUninstall',f'{RPM}/u153b/install.rs',r'Remove|uninstall','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-plugin-manager/tests/manager-store.client.spec.ts')
add('PLG-012','plugins-manager','form','Add/install dialog','Choose add method, package/Git/local path spec input, examples, security warning, install guidance collapse, registry selection/default/custom URL validation and remember-choice persistence.',f'{PM}/PluginManagerPage.tsx',r'chooseAddMethod|installGuide|registry',f'{RPM}/u153b/install.rs',r'Install|registry','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-plugin-manager/tests/install-dialog.client.spec.tsx')
add('PLG-013','plugins-manager','loading','Inspect/install lifecycle','Inspect validation, already-installed/built-in/not-found/invalid-path/network/registry errors, install progress terminal log, cancel/wait/result and retry.',f'{PM}/PluginManagerPage.tsx',r'installing|installLog|Inspect',f'{RPM}/u153b/effects.rs',r'Inspect|Install|WaitForInstall','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-plugin-manager/tests/manager-store.client.spec.ts')
add('PLG-014','plugins-manager','action','Version check and update','Check versions on package change/mount, cache, recheck, prerelease filter reset, update available tag/button, update confirmation dialog, progress/rollback/restart.',f'{PM}/PluginManagerPage.tsx',r'versionsUpdateLabel|onEnsureVersions',f'{RPM}/u153c/versions.rs',r'version|update','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-plugin-manager/tests/versions.client.spec.tsx')
add('PLG-015','plugins-manager','document','Package detail document','README/detail markdown with copy/code wrap/footnotes, no raw HTML, relative links as text, authenticated relative images, version identity and stable focus/scroll.',f'{PM}/PluginManagerPage.tsx',r'DetailMarkdown|detail',f'{RPM}/u153a/detail.rs',r'DetailMarkdown|markdown','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-plugin-manager/tests/detail.client.spec.tsx')
add('PLG-016','plugins-manager','extension-point','Configuration ledger and slots','plugins.item/bundle.config/row.config/detail.actions/detail.badge/detail.section/bundle.activation and settings forms render in ledger order with revision-aware writes.',f'{PM}/index.ts',r'plugins\.item',f'{RPM}/u153a/config_ledger.rs',r'ConfigLedger','none','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-plugin-manager/tests/config-ledger.client.spec.ts')
add('PLG-017','plugins-manager','status','Client synchronization notice','Client module synchronization progress/failure order and retry action appear independently of bundle reads.',f'{PM}/index.ts',r'clientSync|retryClient',f'{RPM}/u153a/view.rs',r'client_sync','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-plugin-manager/tests/browser-plugin.client.spec.tsx')
add('PLG-018','plugins-manager','persistence','Navigation/manager persistence','Navigation selection resets when global panel deselected; install registry memory preserves null/custom distinction; analytics/consent wiring uses classified events only.',f'{PM}/navigation-store.ts',r'REGISTRY_MEMORY_KEY|kind: \'more\'',f'{RPM}/u153b/model.rs',r'REGISTRY_MEMORY_KEY','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-plugin-manager/tests/navigation-store.client.spec.ts')
add('PLG-019','plugins-manager','localization','Plugin manager copy and artwork','297 keys across eight locales plus official/default artwork data URLs and color-preserving image rendering.',f'{PM}/locales.ts',r'export const zh',f'{RPM}/u159a/README.md',r'297 keys','none','data-parity--runtime-missing','minor','D-001','packages/client/ui-plugin-manager/tests/components.client.spec.tsx')
add('PLG-020','plugins-manager','runtime','Plugins production assembly','PluginsRuntime, PluginManager, Host probe, registry, detail reads, slot adapters and renderer must be mounted as one lifetime-owned integration.',f'{PM}/index.ts',r'PluginManagerPage',f'{RPM}/u153a/README.md',r'Assembly gaps|Integrat','rust/crates/client/ui-plugin-manager/src/units/u151b/mod.rs:1 placeholder residue','missing-at-runtime--unit-partial','blocker','D-001,D-PLG-001','packages/client/ui-plugin-manager/tests/apply.client.spec.ts','u153a/u153b/u153c are substantial but their own READMEs state external assembly/rendering gaps; production app does not link the crate.')

# Built-in plugin cards
add('BIP-001','plugins-built-in','form','Shell executor settings card','Shell card exposes timeout ms and max output bytes with hints, reset/default, read-only/unavailable/save/saving/saveFailed/invalid number states.', 'packages/client/ui-settings-shell/src/client/ShellCard.tsx',r'timeoutMs|maxOutputBytes', 'rust/crates/client/ui-settings-shell/src/units/u159b/mod.rs',r'timeout|max_output','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-settings-shell/tests/settings.client.spec.ts')
add('BIP-002','plugins-built-in','form','Agent loop settings card','Agent loop card exposes parallel tool call bound with hint plus shared settings-form states and validation.', 'packages/client/ui-settings-agent-loop/src/client/AgentLoopCard.tsx',r'maxParallel', 'rust/crates/client/ui-settings-agent-loop/src/units/u153c/mod.rs',r'max_parallel','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-settings-agent-loop/tests/settings.client.spec.ts')
add('BIP-003','plugins-built-in','form','Subagent settings card','Subagent card exposes its complete oracle settings fields and shared form behavior.', 'packages/client/ui-settings-subagent/src/client/SubagentCard.tsx',r'SubagentCard', 'rust/crates/client/ui-settings-subagent/src/units/u159b/mod.rs',r'Subagent|settings','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-settings-subagent/tests/settings.client.spec.ts')
add('BIP-004','plugins-built-in','form','Web search settings card','Web search card exposes provider/search configuration, enablement, validation, loading/read-only/save failure and all provider-specific fields.', 'packages/client/ui-settings-web-search/src/client/WebSearchCard.tsx',r'WebSearchCard', 'rust/crates/client/ui-settings-web-search/src/units/u160c/mod.rs',r'WebSearch|provider','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-settings-web-search/tests/settings.client.spec.ts')
add('BIP-005','plugins-built-in','extension-point','Official plugin settings reuse','Settings sections registered by plugin rows/bundles appear either in Settings or package detail when no closer configuration registration exists, exactly once in each context.',f'{PM}/PluginManagerPage.tsx',r'settings.section.view',f'{RPM}/u153c/slots.rs',r'settings','none','missing-at-runtime--unit-partial','major','D-001','packages/client/ui-plugin-manager/tests/config-ledger.client.spec.ts')

# Remote connection rows
RC='packages/client/remote-connection/src/client'
RRC='rust/crates/client/remote-connection/src/units/u134c/mod.rs'
add('REM-001','settings-remote-connection','navigation','Remote connection section','Remote section id remote-connection/order 25 registers only in browser/remote-capable composition and stays absent in Desktop.',f'{RC}/index.ts',r"remote-connection",RRC,r'Replace this placeholder','rust/crates/client/remote-connection/src/units/u134b/mod.rs:1 placeholder residue','missing-at-runtime--placeholder','critical','D-001,D-REM-001','packages/client/remote-connection/tests/apply.client.spec.ts','Integrated-head u134c is still a three-line placeholder.')
add('REM-002','settings-remote-connection','form','Access address and private link copy','Access address description, copy link action, copied/failure feedback, private-link warning and invalidation-on-restart copy.',f'{RC}/RemoteConnectionSettings.tsx',r'copyLink|linkWarning',RRC,r'Replace this placeholder','none','missing-at-runtime--placeholder','critical','D-001,D-REM-001','packages/client/remote-connection/tests/apply.client.spec.ts')
add('REM-003','settings-remote-connection','form','QR code lifecycle','Create/regenerate/cancel one-time QR, loading/creating/cancelling states, expiry countdown, used/expired/replaced statuses and retry.',f'{RC}/RemoteConnectionSection.tsx',r'generate|expires|replaced',RRC,r'Replace this placeholder','none','missing-at-runtime--placeholder','critical','D-001,D-REM-001','packages/client/remote-connection/tests/pairing.client.spec.ts')
add('REM-004','settings-remote-connection','error','Reachability and trust warnings','Unreachable-host numbered guidance, untrusted-host warning, HTTP credential warning, load/create/cancel/status uncertain failure recovery.',f'{RC}/locales.ts',r'unreachable-host|untrusted-host',RRC,r'Replace this placeholder','none','missing-at-runtime--placeholder','major','D-001,D-REM-001','packages/client/remote-connection/tests/apply.client.spec.ts')
add('REM-005','settings-remote-connection','confirmation','Pairing requests','Pairing request list/approve/deny/expiration and destructive confirmation semantics are mirrored exactly.',f'{RC}/PairingRequests.tsx',r'PairingRequests',RRC,r'Replace this placeholder','none','missing-at-runtime--placeholder','critical','D-001,D-REM-001','packages/client/remote-connection/tests/apply.client.spec.ts')
add('REM-006','settings-remote-connection','localization','Remote connection copy','All panel/pairing keys across eight locales including security warnings and numbered unreachable-host guidance.',f'{RC}/locales.ts',r'export const en',RRC,r'Replace this placeholder','none','missing-at-runtime--placeholder','major','D-001,D-REM-001','packages/client/remote-connection/tests/apply.client.spec.ts')

# Sidebar More rows
SB='packages/client/ui-sidebar/src/client'
EC='packages/client/ui-entry-customization/src/client'
RSB='rust/crates/client/ui-sidebar/src/units/u168a/mod.rs'
REC='rust/crates/client/ui-entry-customization/src/units/u139c/view.rs'
add('MOR-001','sidebar-more','navigation','More launcher','Panel-list More launcher appears only with entry actions, panel-row geometry, apps-add icon, localized label, aria-haspopup/menu/expanded, menu portal/autofocus/dismissal.',f'{SB}/SidebarRoot.tsx',r'PanelMoreMenu',RSB,r'more_open|ToggleMoreMenu','rust/crates/client/ui-sidebar/src/units/u168b/mod.rs:1 placeholder residue','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-sidebar/tests/sidebar.client.spec.tsx')
add('MOR-002','sidebar-more','navigation','Unpinned panel entries','More menu lists unpinned non-fixed panels in panel order with labels/icons/active check and opens selected panel then dismisses menu.',f'{SB}/SidebarRoot.tsx',r'unpinned_panels|entries=\{panels',RSB,r'unpinned_panels','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-sidebar/tests/sidebar.client.spec.tsx')
add('MOR-003','sidebar-more','action','Pin/unpin affordance','Pinned rows expose unpin button; unpinned More rows expose pin action; focus moves to More after unpin; fixed plugins panel remains pinned.',f'{SB}/SidebarRoot.tsx',r'unpinLabel|focusWithoutRing',RSB,r'set_pinned|FIXED_PANEL_ID','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-sidebar/tests/sidebar.client.spec.tsx')
add('MOR-004','sidebar-more','persistence','Panel pin persistence','Panel pin state is durable across sessions in the oracle shell, not merely in-memory, and migrated GPUI state must use the owning settings/service store.',f'{SB}/panel-pins.ts',r'pin|persist',RSB,r'pub struct PanelPins','none','defect-in-unit--runtime-missing','major','D-001,D-MOR-001','packages/client/ui-sidebar/tests/panel-pins.client.spec.ts','Rust PanelPins is explicitly in-memory in unit docs/code; no durable persistence adapter is evident.')
add('MOR-005','sidebar-more','action','Browse plugins row','More menu includes plugin discovery/install row only while Plugins navigation service is reachable, with separator and pinwheel icon.',f'{EC}/EntryMenuContent.tsx',r'Browse|install',REC,r'Row::Browse','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-entry-customization/tests/entry-menu.client.spec.tsx')
add('MOR-006','sidebar-more','action','Create entry row and Creator draft','Create row uses plus icon and region-specific Creator draft prompt/action for sidebar panels, Conversation views and right-sidebar guide.',f'{EC}/EntryMenuContent.tsx',r'Create|creator',REC,r'Row::Create|creator_prompt','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-entry-customization/tests/entry-menu.client.spec.tsx')
add('MOR-007','sidebar-more','analytics','More analytics','Official panel clicks report menu_name more/sidebar_more and only official panel ids; unknown panels are not reported.',f'{SB}/SidebarRoot.tsx',r'trackEntryClick',RSB,r'SidebarAction','none','missing-at-runtime--no-unit','minor','D-001','packages/client/ui-sidebar/tests/sidebar.client.spec.tsx')
add('MOR-008','sidebar-more','navigation','Scheduled tasks panel entry','Scheduled tasks registers a global panel/icon and participates in pin/More behavior with its task manager page.', 'packages/client/ui-schedule/src/client/index.ts',r'sidebar\.panellist|TaskManagerIcon', 'rust/crates/client/ui-schedule/src/units/u148a/mod.rs',r'TaskManager|panel','rust/crates/client/ui-schedule/src/units/u148b/mod.rs:1 placeholder residue','missing-at-runtime--unit-partial','critical','D-001','packages/client/ui-schedule/tests/apply.client.spec.ts')
add('MOR-009','sidebar-more','runtime','More production composition','Production shell must mount panel registry, pin store, entry-customization rows, plugins/tasks panels and menu focus/keyboard semantics.',f'{SB}/index.ts',r'export function apply',RSB,r'render_sidebar','none','missing-at-runtime--unit-partial','blocker','D-001','packages/client/ui-sidebar/tests/sidebar.client.spec.tsx',RUNTIME_NOTE)

# Cross-cutting settings infrastructure rows
add('X-001','settings-infrastructure','persistence','Settings mirror','Shared mirror describes writable/has_document/namespaces/schema/redacted values/secrets/revision; expected refresh refusal retains held view; invalidation listeners ordered.', 'packages/client/ui-settings/src/client/settings-mirror.ts',r'revision|secrets', 'rust/crates/client/ui-settings/src/units/u155a/settings_mirror.rs',r'revision|secrets','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-settings/tests/settings-mirror.client.spec.ts')
add('X-002','settings-infrastructure','form','Shared settings forms','Schema-driven forms validate immutable paths, dirty state, overridden/default reset, read-only/unavailable/save/saving/refusal, ordered path ops and revision fencing.', 'packages/client/ui-settings/src/client/config-form.ts',r'immutable|revision', 'rust/crates/client/ui-settings/src/units/u155a/config_form.rs',r'immutable|revision','none','missing-at-runtime--unit-implemented','critical','D-001','packages/client/ui-settings/tests/config-form.client.spec.ts')
add('X-003','settings-infrastructure','error','Schema and remote refusal typing','Host refusal is distinct from transport failure; validation/parser/config boundary errors are structured and never silently skipped.', 'packages/client/ui-settings/src/client/schema.ts',r'schema', 'rust/crates/client/ui-settings/src/units/u155a/schema.rs',r'schema','none','missing-at-runtime--unit-implemented','major','D-001','packages/client/ui-settings/tests/schema.client.spec.ts')
add('X-004','settings-infrastructure','runtime','Pre-integration residue isolation','Pre-integration u150/u151/u158b/u158c placeholder or facade code must not be treated as production evidence; integrated-head units require explicit composition.', 'rust/migration/manifest.json',r'u158b', 'rust/crates/client/ui-settings-general/src/units/u158b/mod.rs',r'Replace this placeholder','multiple placeholder units listed in ownership-map.json','placeholder-evidence-only','minor','','rust/migration/manifest.json')

# copy analysis helpers
def extract_obj(s, name):
    m=re.search(r'export const '+re.escape(name)+r'\b[^{=]*=\s*\{',s)
    if not m:return None
    start=m.end()-1; depth=0; quote=None; esc=False; lc=False; bc=False
    for i in range(start,len(s)):
        c=s[i]; n=s[i+1] if i+1<len(s) else ''
        if lc:
            if c=='\n':lc=False
            continue
        if bc:
            if c=='*' and n=='/':bc=False
            continue
        if quote:
            if esc:esc=False
            elif c=='\\':esc=True
            elif c==quote:quote=None
            continue
        if c=='/' and n=='/':lc=True;continue
        if c=='/' and n=='*':bc=True;continue
        if c in "'\"`":quote=c;continue
        if c=='{':depth+=1
        elif c=='}':
            depth-=1
            if depth==0:return s[start+1:i]

def topkeys(body):
    if not body:return []
    keys=[]
    # Locale dictionaries in the oracle are flat copy maps. Match keys at the
    # start of a line or after a same-line comma; requiring the closing quote
    # before the colon avoids URLs such as 'https://...' inside values.
    for m in re.finditer(r"(?:^|,)\s*(?:'([^']+)'|\"([^\"]+)\"|([A-Za-z_$][\w$.-]*))\s*:",body,re.M):
        keys.append(next(g for g in m.groups() if g is not None))
    return keys

def ts_keys(rel, preferred='en', extra=None):
    p=OR/rel
    if not p.exists():return []
    s=p.read_text(encoding='utf8')
    keys=topkeys(extract_obj(s,preferred) or extract_obj(s,'en') or extract_obj(s,'zh') or '')
    if extra:
        erel,eprefix=extra
        ep=OR/erel
        if ep.exists():
            es=ep.read_text(encoding='utf8')
            keys=topkeys(extract_obj(es,eprefix) or '')+keys
    out=[]
    for k in keys:
        if k not in out:out.append(k)
    return out

def rust_keys(rels):
    found=set()
    for rel in rels:
        p=RS/rel
        if not p.exists():continue
        s=p.read_text(encoding='utf8')
        found.update(re.findall(r'^\s*"([A-Za-z0-9_.-]+)"\s*=>',s,re.M))
        found.update(re.findall(r'^\s+"([A-Za-z0-9_.-]+)",',s,re.M))
        found.update(re.findall(r'\(\s*"([A-Za-z0-9_.-]+)"\s*,',s))
        found.update(re.findall(r'/// `([A-Za-z0-9_.-]+)`',s))
    return found

copy_specs=[
 ('settings','packages/client/ui-settings-general/src/client/locales.ts','en',['rust/crates/client/ui-settings-general/src/units/u158a/locales.rs'],None),
 ('settings.models','packages/client/ui-settings-models/src/client/locales.ts','en',['rust/crates/client/ui-settings-models/src/units/u155c/copy.rs'],None),
 ('settings.agentPreset','packages/client/ui-agent-preset/src/client/locales.ts','en',['rust/crates/client/ui-agent-preset/src/units/u154b/locales_data.rs'],('packages/client/ui-agent-preset/src/client/guide-locales.ts','guideEn')),
 ('pluginManager','packages/client/ui-plugin-manager/src/client/locales.ts','en',['rust/crates/client/ui-plugin-manager/src/units/u159a/keys.rs'],None),
 ('settings.account','packages/client/ui-settings-account/src/client/locales.ts','en',['rust/crates/client/ui-settings-account/src/units/u152c/locales.rs','rust/crates/client/ui-settings-account/src/units/u152b/copy.rs'],None),
 ('settings.remoteConnection','packages/client/remote-connection/src/client/locales.ts','en',['rust/crates/client/remote-connection/src/units/u134c/mod.rs'],('packages/client/remote-connection/src/client/pairing-locales.ts','en')),
 ('settings.shell','packages/client/ui-settings-shell/src/client/locales.ts','en',['rust/crates/client/ui-settings-shell/src/units/u159b/locales.rs'],None),
 ('settings.subagent','packages/client/ui-settings-subagent/src/client/locales.ts','en',['rust/crates/client/ui-settings-subagent/src/units/u159b/locales.rs'],None),
 ('settings.agentLoop','packages/client/ui-settings-agent-loop/src/client/locales.ts','en',['rust/crates/client/ui-settings-agent-loop/src/units/u153c/locales.rs'],None),
 ('settings.webSearch','packages/client/ui-settings-web-search/src/client/locales.ts','en',['rust/crates/client/ui-settings-web-search/src/units/u160c/locales.rs'],None),
 ('settings.sessionLog','packages/client/ui-settings-session-log/src/client/locales.ts','en',['rust/crates/client/ui-settings-session-log/src/units/u152c/locales.rs'],None),
 ('settings.theme','packages/client/ui-theme/src/client/locales.ts','en',['rust/crates/client/ui-theme/src/units/u138a/locales.rs'],None),
 ('settings.locale','packages/client/locale/src/locales/settings.ts','en',['rust/crates/client/locale/src/units/u145a/dictionaries.rs'],None),
 ('settings.permission','packages/client/ui-permission-presets/src/client/locales.ts','en',['rust/crates/client/ui-permission-presets/src/units/u147b/copy.rs'],None),
 ('shortcuts','packages/client/ui-shortcuts/src/client/locales.ts','en',['rust/crates/client/ui-shortcuts/src/units/u142c/copy.rs'],None),
 ('actionCards','packages/client/ui-action-cards/src/client/locales.ts','en',['rust/crates/client/ui-action-cards/src/units/u142a/copy.rs'],None),
 ('sidebar','packages/client/ui-sidebar/src/client/locales.ts','en',['rust/crates/client/ui-sidebar/src/units/u168a/locales.rs'],None),
 ('entryCustomization','packages/client/ui-entry-customization/src/client/locales.ts','en',['rust/crates/client/ui-entry-customization/src/units/u139c/copy.rs'],None),
]
copy_summary=[]
start_index=len(rows)+1
for idx,(ns,ofile,pref,rfiles,extra) in enumerate(copy_specs,1):
    ok=ts_keys(ofile,pref,extra)
    rk=rust_keys(rfiles)
    missing=[k for k in ok if k not in rk]
    status='data-parity--runtime-missing' if ok and not missing else ('missing-at-runtime--placeholder' if not rk else 'missing-at-runtime--unit-partial')
    sev='minor' if not missing else 'major'
    defect='D-001' if not missing else 'D-001,D-COPY-'+ns.replace('.','-')
    row_id=f'COPY-{idx:03d}'
    rows.append({
      'row_id':row_id,'surface':'localization','category':'localized-copy','element':ns,
      'oracle_expected_behavior':f'{len(ok)} copy keys in namespace {ns}, each localized in zh/en/ja/es/fr/de/ru/pt with oracle interpolation and fallback behavior.',
      'oracle_evidence':ol(ofile,r'export const '+pref),
      'rust_integrated_head_evidence':'; '.join(rl(x) for x in rfiles),
      'rust_pre_integration_evidence':'none',
      'rust_runtime_wiring_evidence':RUNTIME,
      'status':status,'severity':sev,'defect_ids':defect,
      'validation_oracle':'static key-set comparison in generate_inventory.py plus package locale tests',
      'notes':f'oracle_keys={len(ok)}; rust_matched_oracle_keys={len(ok)-len(missing)}; missing_keys={json.dumps(missing,ensure_ascii=False)}; exact translated strings not diffed by this static scan.'
    })
    copy_summary.append({'namespace':ns,'oracle_keys':len(ok),'rust_matched_oracle_keys':len(ok)-len(missing),'missing_keys':missing,'oracle_evidence':ol(ofile),'rust_evidence':[rl(x) for x in rfiles]})

# Ownership map from migration manifest for scoped packages
manifest=json.loads((RS/'rust/migration/manifest.json').read_text())
scope_names=['ui-settings-general','ui-settings','ui-settings-models','ui-agent-preset','ui-plugin-manager','ui-settings-account','remote-connection','ui-settings-shell','ui-settings-subagent','ui-settings-agent-loop','ui-settings-web-search','ui-settings-session-log','ui-theme','locale','ui-chat','ui-conversation','ui-permission-presets','ui-shortcuts','ui-action-cards','ui-sidebar','ui-entry-customization','ui-schedule']
ownership=[]
for u in manifest['units']:
    for pkg in u.get('packages',[]):
        src=pkg.get('source','')
        if any(src.endswith('/'+n) or src=='packages/client/'+n for n in scope_names):
            target=pkg.get('target_scope','')
            mp=RS/target/'mod.rs'
            placeholder=False
            if mp.exists():
                txt=mp.read_text(encoding='utf8')
                placeholder='Replace this placeholder' in txt or len(txt)<800 and 'placeholder' in txt.lower()
            ownership.append({
                'unit':u['id'],'domain':u.get('domains',[]),'oracle_package':src,'crate':pkg.get('crate'),
                'target':pkg.get('target'),'target_scope':target,'part':pkg.get('part'),
                'oracle_loc':pkg.get('loc'),'unit_total_loc':u.get('loc'),
                'oracle_files':[f['path'] if isinstance(f,dict) else f for f in pkg.get('files',[])],
                'integrated_head_path_exists':(RS/target).exists() if target else False,
                'mod_rs_placeholder_at_integrated_head':placeholder,
                'evidence_epoch':'integrated-head '+HEAD,
            })

# defects: concise canonical defect register
defects=[
 {'id':'D-001','severity':'blocker','status':'open','title':'Production dsh-gpui does not compose Settings or More feature crates','evidence':['rust:rust/apps/dsh-gpui/Cargo.toml:12-16','rust:rust/apps/dsh-gpui/src/main.rs:23-33','oracle:packages/client/ui-settings-general/src/client/index.ts:210-283','oracle:packages/client/ui-sidebar/src/client/SidebarRoot.tsx:119-137'],'expected':'The executable exposes the complete settings modal, general rows, sections, plugin manager, sidebar More menu and persistence/services.','actual':'The executable dependency list contains only prelude/gpui/host/tokio and its action list contains no settings/more actions; migration units are libraries not product surfaces.','affected_rows':[r['row_id'] for r in rows if 'D-001' in r['defect_ids']],'validation_oracle':'Run oracle settings-chrome/settings-appearance/models-settings e2e and equivalent assembled GPUI interaction tests.'},
 {'id':'D-GEN-001','severity':'critical','status':'open','title':'General section conversion hardcodes rows instead of preserving the feature-item slot contract','evidence':['oracle:packages/client/ui-settings-general/src/client/GeneralSection.tsx:14-18','rust:rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:431-450'],'expected':'General renders ordered settings.general.item contributions only.','actual':'Rust accepts feature_items but then hardcodes developer tools, desktop channel and version inside the section renderer, diverging from registration ownership/order.','affected_rows':['GEN-001'],'validation_oracle':'packages/client/ui-settings-general/tests/section-view.client.spec.tsx'},
 {'id':'D-GEN-002','severity':'critical','status':'open','title':'Developer tools row invokes nonexistent locale key','evidence':['rust:rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:489','rust:rust/crates/client/ui-settings-general/src/units/u158a/locales.rs:5-70','oracle:packages/client/ui-settings-general/src/client/locales.ts:55-57'],'expected':'Use developerTools.title and localized description/error.','actual':'copy(locale, "developerTools.label") cannot resolve and copy() expect() panics if rendered.','affected_rows':['GEN-015'],'validation_oracle':'packages/client/ui-settings-general/tests/components.client.spec.tsx'},
 {'id':'D-GEN-003','severity':'critical','status':'open','title':'Desktop channel row invokes nonexistent camelCase locale keys and omits oracle copy/states','evidence':['rust:rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:518-566','oracle:packages/client/ui-settings-general/src/client/locales.ts:5-24'],'expected':'desktop.channel.title/description/stable/nightly/unavailable/error/result copy and full state matrix.','actual':'desktopChannel.stable/nightly/label are absent from KEYS, causing panic; title/description/unavailable states are not rendered.','affected_rows':['GEN-016','GEN-017'],'validation_oracle':'packages/client/ui-settings-general/tests/desktop-channel.client.spec.ts'},
 {'id':'D-GEN-005','severity':'major','status':'open','title':'Host release prompt uses wrong body key and omits service/page version details','evidence':['rust:rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:635-672','oracle:packages/client/ui-settings-general/src/client/HostReleasePrompt.tsx','oracle:packages/client/ui-settings-general/src/client/locales.ts:63-69'],'expected':'hostRelease.description plus service/page/unknown version detail rows.','actual':'hostRelease.body is nonexistent and no detail rows are rendered.','affected_rows':['SH-015'],'validation_oracle':'packages/client/ui-settings-general/tests/apply.client.spec.ts'},
 {'id':'D-GEN-006','severity':'minor','status':'open','title':'Current version row uses nonexistent version.label instead of general.currentVersion interpolation','evidence':['rust:rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:587-593','oracle:packages/client/ui-settings-general/src/client/locales.ts:54'],'expected':'Current version: {version}.','actual':'copy() panics on version.label.','affected_rows':['GEN-018'],'validation_oracle':'packages/client/ui-settings-general/tests/components.client.spec.tsx'},
 {'id':'D-REM-001','severity':'critical','status':'open','title':'Remote connection integrated unit remains placeholder','evidence':['rust:rust/crates/client/remote-connection/src/units/u134c/mod.rs:1-3','oracle:packages/client/remote-connection/src/client/RemoteConnectionSection.tsx','oracle:packages/client/remote-connection/src/client/index.ts'],'expected':'Complete remote connection settings, pairing QR/requests, warnings, statuses, errors and localized copy.','actual':'u134c contains only a placeholder comment; u134b is also placeholder.','affected_rows':['REM-001','REM-002','REM-003','REM-004','REM-005','REM-006'],'validation_oracle':'packages/client/remote-connection/tests/apply.client.spec.ts'},
 {'id':'D-PLG-001','severity':'blocker','status':'open','title':'Plugin manager units do not form an assembled production Plugins page','evidence':['rust:rust/crates/client/ui-plugin-manager/src/units/u153b/README.md:131-140','rust:rust/crates/client/ui-plugin-manager/src/units/u153c/README.md:1-8','rust:rust/crates/client/ui-plugin-manager/src/units/u153a/README.md:49-57'],'expected':'Complete assembled Plugins/More routes and renderer, host adapters, forms, artwork, accessibility and pixel/keyboard behavior.','actual':'Migration READMEs identify external assembly, renderer and validation gaps even before the missing production composition.','affected_rows':['PLG-020'],'validation_oracle':'packages/client/ui-plugin-manager/tests/components.client.spec.tsx'},
 {'id':'D-MOR-001','severity':'major','status':'open','title':'Sidebar panel pins are in-memory in the Rust unit','evidence':['rust:rust/crates/client/ui-sidebar/src/units/u168a/mod.rs:54-77','oracle:packages/client/ui-sidebar/src/client/panel-pins.ts'],'expected':'Panel pin state persists according to the oracle owning store.','actual':'Rust PanelPins is a BTreeSet in memory with no persistence adapter evidence.','affected_rows':['MOR-004'],'validation_oracle':'packages/client/ui-sidebar/tests/panel-pins.client.spec.ts'},
 {'id':'D-MOD-001','severity':'critical','status':'open','title':'Provider deletion confirmation flow lacks exact GPUI evidence','evidence':['oracle:packages/client/ui-settings-models/src/client/ModelsSection.tsx','rust:rust/crates/client/ui-settings-models/src/units/u155c/editor.rs'],'expected':'Modal confirmation names provider and uses correct credential-retained/credential-deleting copy and pending state.','actual':'Host delete/write machinery exists, but exact modal confirmation rendering and copy wiring were not found in the integrated unit scan.','affected_rows':['MOD-005'],'validation_oracle':'apps/web/tests/models-settings.e2e.ts'},
]
# Register every non-rollup defect referenced by matrix rows. Detailed canonical
# defects above remain authoritative; these entries make the matrix/defect join total.
referenced={}
for r in rows:
    for did in [x for x in r['defect_ids'].split(',') if x and x != 'D-001']:
        referenced.setdefault(did,[]).append(r)
known={d['id'] for d in defects}
for did in sorted(set(referenced)-known):
    affected=referenced[did]
    sev='critical' if any(r['severity'] in ('blocker','critical') for r in affected) else 'major'
    defects.append({
        'id':did,'severity':sev,'status':'open',
        'title':'Matrix-referenced parity gap: '+affected[0]['element'],
        'evidence':[affected[0]['oracle_evidence'],affected[0]['rust_integrated_head_evidence'],affected[0]['rust_runtime_wiring_evidence']],
        'expected':affected[0]['oracle_expected_behavior'],
        'actual':'Static integrated-head evidence is absent, partial, misleading, or unreachable; see the linked matrix rows for the exact conversion state.',
        'affected_rows':[r['row_id'] for r in affected],
        'validation_oracle':affected[0]['validation_oracle'],
    })

# copy defect summaries
for ci,cs in enumerate(copy_summary,1):
    if cs['missing_keys']:
        defects.append({'id':'D-COPY-'+cs['namespace'].replace('.','-'),'severity':'major','status':'open','title':f"Missing localized key data for {cs['namespace']}",'evidence':cs['rust_evidence']+[cs['oracle_evidence']],'expected':f"{cs['oracle_keys']} keys represented.",'actual':f"{cs['rust_matched_oracle_keys']} represented; missing keys listed.",'missing_keys':cs['missing_keys'],'affected_rows':[f'COPY-{ci:03d}'],'validation_oracle':'static key-set comparison plus package locale tests'})

# write CSV
csv_path=OUT/'parity-matrix.csv'
with csv_path.open('w',newline='',encoding='utf8') as f:
    writer=csv.DictWriter(f,fieldnames=list(rows[0].keys()))
    writer.writeheader();writer.writerows(rows)

# defects json
summary={
 'lane':'parity-settings-more-integrated-refresh','integrated_head':HEAD,
 'oracle_root':str(OR),'rust_root':str(RS),'generated_by':'static source inventory; no compilation or git mutation',
 'counts':{
   'matrix_rows':len(rows),'behavior_rows':len(rows)-len(copy_specs),'copy_namespace_rows':len(copy_specs),
   'defects':len(defects),'blocker_defects':sum(1 for d in defects if d['severity']=='blocker'),
   'critical_defects':sum(1 for d in defects if d['severity']=='critical'),
   'major_defects':sum(1 for d in defects if d['severity']=='major'),
   'minor_defects':sum(1 for d in defects if d['severity']=='minor'),
   'ownership_entries':len(ownership),
   'placeholder_ownership_entries':sum(1 for o in ownership if o['mod_rs_placeholder_at_integrated_head']),
   'oracle_copy_keys_total':sum(c['oracle_keys'] for c in copy_summary),
   'rust_matched_copy_keys_total':sum(c['rust_matched_oracle_keys'] for c in copy_summary),
 },
 'evidence_epoch_policy':'rust_integrated_head evidence is the checkout at 57a22bc1c9; rust_pre_integration_evidence identifies placeholders/legacy facade units and is never treated as implementation proof.',
 'defects':defects,'copy_summary':copy_summary
}
(OUT/'parity-defects.json').write_text(json.dumps(summary,indent=2,ensure_ascii=False),encoding='utf8')

own_doc={'integrated_head':HEAD,'scope':'Settings/More/General and directly contributing feature packages','entries':ownership,'notes':['target_scope is migration ownership, not proof of runtime composition.','mod_rs_placeholder_at_integrated_head marks explicit placeholder bodies or tiny placeholder scaffold at the integrated checkout.','u158a unit ownership is shared with unrelated packages in the packed migration manifest; inspect oracle_files for exact ownership.']}
(OUT/'ownership-map.json').write_text(json.dumps(own_doc,indent=2,ensure_ascii=False),encoding='utf8')

# markdown notes
status_counts={}
for r in rows:status_counts[r['status']]=status_counts.get(r['status'],0)+1
sev_counts={}
for r in rows:sev_counts[r['severity']]=sev_counts.get(r['severity'],0)+1
copy_lines='\n'.join(f"| `{c['namespace']}` | {c['oracle_keys']} | {c['rust_matched_oracle_keys']} | {len(c['missing_keys'])} |" for c in copy_summary)
notes=f"""# Conversion quality notes — Settings/More/General integrated refresh

Baseline: integrated head `{HEAD}`. Oracle: `/Users/devin/repos/deepseek-harness`. This is a static source inventory: no compilation, no test execution and no git mutation.

## Headline conversion assessment

1. **The decisive product gap is composition, not merely translation quality.** `rust/apps/dsh-gpui/Cargo.toml:12-16` links only `dsh-ui-prelude`, `gpui`, `dsh-host` and `tokio`; `rust/apps/dsh-gpui/src/main.rs:23-33` registers only shell/conversation actions. None of the settings, account, models, preset, plugin-manager, remote-connection, sidebar-panel or entry-customization crates is reachable as a production surface.
2. Several migration units are substantial integrated-head evidence (`u155c` Models, `u154a/u154b` Agent presets, `u153a/u153b/u153c/u159a` Plugins, `u152b/u152c` Account, `u168a` Sidebar). They must not be confused with pre-integration facades/placeholders such as `u150a/u151a/u158b/u158c`; however, even substantial units remain library evidence until composed.
3. `u158a` Settings/General conversion contains concrete runtime-copy defects: four nonexistent keys (`developerTools.label`, `desktopChannel.*`, `version.label`, `hostRelease.body`) pass through an `expect("owned settings shell copy")`, so the rows would panic if mounted. It also hardcodes rows the oracle deliberately leaves to `settings.general.item` contributions.
4. Remote connection remains explicitly unimplemented at the integrated head: `u134c/mod.rs` is a three-line placeholder and `u134b` is also placeholder.
5. Plugin-manager conversion is broad but incomplete: its own unit READMEs say Host/transport adaptation, generated registration, assembled page rendering, fuzzy filtering, scroll/highlight, artwork/previews, focus/IME/Escape and pixel/keyboard comparison remain external or absent.

## Counts

- Matrix rows: **{len(rows)}** ({len(rows)-len(copy_specs)} behavior/infrastructure rows + {len(copy_specs)} namespace copy-summary rows)
- Defect register entries: **{len(defects)}** ({summary['counts']['blocker_defects']} blocker, {summary['counts']['critical_defects']} critical, {summary['counts']['major_defects']} major, {summary['counts']['minor_defects']} minor)
- Ownership entries: **{len(ownership)}**; explicit integrated-head placeholder/scaffold entries: **{summary['counts']['placeholder_ownership_entries']}**
- Oracle localized keys in scoped namespaces: **{summary['counts']['oracle_copy_keys_total']}**; represented in scanned Rust data: **{summary['counts']['rust_matched_copy_keys_total']}**
- Matrix status counts: `{json.dumps(status_counts,sort_keys=True)}`
- Matrix severity counts: `{json.dumps(sev_counts,sort_keys=True)}`

## Localized key-set summary

| Namespace | Oracle keys | Rust-matched oracle keys | Missing |
| --- | ---: | ---: | ---: |
{copy_lines}

Exact translated strings were **not** diffed wholesale; the scan compares key coverage and manually cited rendering-key misuse. A follow-up validator should compare all eight dictionaries value-for-value and interpolation placeholders.

## Evidence epoch rules

- `rust_integrated_head_evidence` in the CSV is evidence read from the current integrated checkout `{HEAD}`.
- `rust_pre_integration_evidence` identifies residue, placeholder or facade units. It is diagnostic only and never production proof.
- Oracle evidence is always TypeScript/React production source or oracle tests under `/Users/devin/repos/deepseek-harness`.

## Recommended validation oracle

Use the existing oracle tests as behavior references, then create assembled GPUI equivalents after composition:

- `apps/web/tests/settings-chrome.e2e.ts` and `settings-appearance.e2e.ts`
- `apps/web/tests/models-settings.e2e.ts` and `models-settings-recovery.e2e.ts`
- `packages/client/ui-settings-general/tests/settings-root.client.spec.tsx`, `shell.client.spec.ts`, `desktop-update.client.spec.tsx`, `desktop-channel.client.spec.ts`
- `packages/client/ui-agent-preset/tests/apply.client.spec.ts`
- `packages/client/ui-plugin-manager/tests/components.client.spec.tsx`, `config-ledger.client.spec.ts`, `manager-store.client.spec.ts`, versions/install/detail suites
- `packages/client/remote-connection/tests/apply.client.spec.ts`
- `packages/client/ui-sidebar/tests` and `packages/client/ui-entry-customization/tests`

Minimum acceptance gate: the production `dsh-gpui` binary visibly opens Settings, lists Account/General/Models/Plugins/Agent presets/Remote connection in oracle order, renders every General row, opens Plugins and More, performs one revision-checked write per form family, shows empty/loading/error/confirmation states, and passes value-for-value eight-locale copy comparison.
"""
(OUT/'conversion-quality-notes.md').write_text(notes,encoding='utf8')

readme=f"""# Settings/More + General parity inventory refresh

Artifacts for lane `parity-settings-more-integrated-refresh` against integrated head `{HEAD}`.

- `parity-matrix.csv` — {len(rows)} machine-readable rows with oracle evidence, integrated-head Rust evidence, pre-integration residue separation, runtime wiring evidence, severity and validation oracle.
- `parity-defects.json` — defect register, counts, copy key summaries and evidence-epoch policy.
- `ownership-map.json` — migration unit/package ownership for scoped crates with placeholder markers.
- `conversion-quality-notes.md` — conversion assessment, counts, key coverage and acceptance gate.
- `generate_inventory.py` — reproducible static inventory generator used for these artifacts.

No production `rust/crates`/`src/units`, manifests, workspace files, ownership files, tools, oracle files or git state were modified. No broad compilation was run.
"""
(OUT/'README.md').write_text(readme,encoding='utf8')
print(json.dumps({'rows':len(rows),'defects':len(defects),'ownership':len(ownership),'out':str(OUT)},indent=2))
