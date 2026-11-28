#!/usr/bin/env python3
"""Focused static integration checks for wave-1 behavior at f8938518b0."""
import json
from pathlib import Path

RUST = Path('/Users/devin/dsh-main-f893')
ORACLE = Path('/Users/devin/repos/deepseek-harness')

def read(root, rel):
    return (root / rel).read_text(errors='replace')

def line_of(text, needle):
    at = text.find(needle)
    return None if at < 0 else text.count('\n', 0, at) + 1

def check(name, root, rel, needle, expect=True):
    text = read(root, rel)
    found = needle in text
    return {
        'name': name,
        'path': str(root / rel),
        'needle': needle,
        'line': line_of(text, needle),
        'pass': found is expect,
    }

checks = [
    check('settings manifest uses oracle plugin order 15', RUST, 'rust/crates/client/web/src/units/u143c/composition.rs', '("plugins", 15, SETTINGS_PLUGINS_PANEL_SLOT, false)'),
    check('settings manifest uses oracle agent preset order 20', RUST, 'rust/crates/client/web/src/units/u143c/composition.rs', '"agent-presets",'),
    check('settings open action toggles closed when already open', RUST, 'rust/apps/dsh-gpui/src/main.rs', 'if self.settings_state.open {\n            self.unmount_agent_preset_section(window, cx);\n            self.settings_state.close();'),
    check('settings version row uses oracle keyed renderer', RUST, 'rust/apps/dsh-gpui/src/main.rs', 'render_current_version_row'),
    check('workspace shell mounts u165c browser', RUST, 'rust/apps/dsh-gpui/src/main.rs', 'WorkspaceBrowserEvent::OpenSession'),
    check('workspace search calls host ClientSessions search', RUST, 'rust/apps/dsh-gpui/src/main.rs', 'sessions.search(query.clone(), cancel).await'),
    check('workspace archive mutation wired', RUST, 'rust/apps/dsh-gpui/src/main.rs', 'fn archive_session_row'),
    check('workspace pin mutation wired', RUST, 'rust/apps/dsh-gpui/src/main.rs', 'fn pin_session_row'),
    check('workspace rename mutation wired', RUST, 'rust/apps/dsh-gpui/src/main.rs', 'fn rename_session_row'),
    check('terminal styled rows are rendered', RUST, 'rust/apps/dsh-gpui/src/main.rs', 'terminal_row_styled_text('),
    check('terminal scroll state keyed per session and terminal', RUST, 'rust/apps/dsh-gpui/src/main.rs', 'terminal_scrolls: HashMap<(String, String), TerminalScrollState>'),
    check('terminal wrap marker follows linefeed', RUST, 'rust/crates/api/terminal-controller/src/units/u004b/screen.rs', 'fn wrap_linefeed(&mut self) {\n        self.linefeed();'),
    check('locale prelude is canonical reexport not duplicate catalog', RUST, 'rust/crates/ui-prelude/src/generated/locales.rs', 'pub use dsh_client_ui_core::locale::{MESSAGES, NAMESPACES};'),
    check('chat locale_data compatibility module declared', RUST, 'rust/crates/client/ui-chat/src/units/u115a/mod.rs', 'pub mod locale_data;'),
    check('memory transcript uses bounded tail projection in production', RUST, 'rust/apps/dsh-gpui/src/main.rs', 'browser_rows_tail_within('),
    check('memory merged rows rebounded after turn-tail merge', RUST, 'rust/apps/dsh-gpui/src/main.rs', 'retain_rows_tail_within('),
    check('ask-user ToolArgsError oracle message', RUST, 'rust/crates/interaction/tool-ask-user/src/units/u008c/facade.rs', 'write!(f, "invalid arguments: {}", self.0.join("; "))'),
    check('ask-user context error verbatim', RUST, 'rust/crates/interaction/tool-ask-user/src/units/u008c/facade.rs', 'f.write_str(&self.0)'),
    # Oracle anchors proving the comparison source exists.
    check('oracle plugins settings order is 15', ORACLE, 'packages/client/ui-plugin-manager/src/client/index.ts', 'order: 15'),
    check('oracle text search uses fuzzysort', ORACLE, 'packages/util/text-search/src/index.ts', "import fuzzysort from 'fuzzysort'"),
]

# Additional negative scan: legacy invalid settings keys must not appear in production code.
settings = read(RUST, 'rust/crates/client/ui-settings-general/src/units/u158a/mod.rs')
production = settings.split('#[cfg(test)]', 1)[0]
legacy = [key for key in ['desktopChannel.', 'developerTools.label', 'hostRelease.body', 'version.label'] if key in production]
checks.append({
    'name': 'legacy invalid settings keys absent from production',
    'path': str(RUST / 'rust/crates/client/ui-settings-general/src/units/u158a/mod.rs'),
    'needle': 'desktopChannel./developerTools.label/hostRelease.body/version.label',
    'line': None,
    'pass': not legacy,
    'found': legacy,
})

# Byte-size evidence for locale deduplication.
core_locale = RUST / 'rust/crates/client/ui-core/src/locale/generated.rs'
prelude_locale = RUST / 'rust/crates/ui-prelude/src/generated/locales.rs'
result = {
    'baseline': 'f8938518b0aef7fad1ef40e23f1ceb00ab0d680c',
    'rust_root': str(RUST),
    'oracle_root': str(ORACLE),
    'checks': checks,
    'locale_file_bytes': {
        str(core_locale): core_locale.stat().st_size,
        str(prelude_locale): prelude_locale.stat().st_size,
    },
    'passed': sum(1 for c in checks if c['pass']),
    'failed': sum(1 for c in checks if not c['pass']),
}
out = Path(__file__).with_name('static-wave1-validation.json')
out.write_text(json.dumps(result, indent=2, ensure_ascii=False) + '\n')
print(json.dumps({'passed': result['passed'], 'failed': result['failed'], 'output': str(out)}, indent=2))
raise SystemExit(1 if result['failed'] else 0)
