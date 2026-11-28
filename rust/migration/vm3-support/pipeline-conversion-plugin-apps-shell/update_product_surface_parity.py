#!/usr/bin/env python3
"""Add Nehal-required product-surface parity accounting to existing artifacts."""
import json, os, re
from pathlib import Path

BASE = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-conversion-plugin-apps-shell')
REWRITE = Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
LANE = 'plugin-apps-shell'

def load(name):
    return json.loads((BASE / name).read_text(encoding='utf-8'))

def write(name, value):
    (BASE / name).write_text(json.dumps(value, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')

def lines(path):
    try:
        return (ORACLE / path).read_text(encoding='utf-8').splitlines()
    except OSError:
        return []

lane = next(x for x in json.loads((REWRITE / 'rust/migration/lanes.json').read_text())['lanes'] if x['lane'] == LANE)
packages = {p['source']: p for p in lane['packages']}
placeholder_rx = re.compile(r'Replace this placeholder|todo!|unimplemented!', re.I)
placeholders = []
for package in lane['packages']:
    scope = REWRITE / package['target_scope']
    evidence = []
    production_files = 0
    production_lines = 0
    if scope.is_dir():
        for dirpath, _, filenames in os.walk(scope):
            for filename in filenames:
                if not filename.endswith(('.rs', '.md')):
                    continue
                production_files += 1
                path = Path(dirpath) / filename
                rows = path.read_text(encoding='utf-8').splitlines()
                production_lines += len(rows)
                for number, line in enumerate(rows, 1):
                    if placeholder_rx.search(line):
                        evidence.append({'path': str(path.relative_to(REWRITE)), 'line': number, 'text': line.strip()})
    if evidence:
        placeholders.append({
            'source_package': package['source'], 'crate': package['crate'], 'target_scope': package['target_scope'],
            'production_files': production_files, 'production_lines': production_lines,
            'placeholder_evidence': evidence,
            'oracle_files': package['files'][:8],
            'oracle_line_count': package['loc'],
            'status': 'parity-defect-placeholder-production-scope',
            'optional': False,
        })

surface_parity = {
    'schema': 'dsh-vm3-product-surface-parity-v1',
    'lane': LANE,
    'requirement': 'agent presets, built-in plugins, models/providers, General settings, and Settings/More surfaces are all required parity surfaces; none is optional',
    'placeholder_scope_count': len(placeholders),
    'placeholder_production_scope_parity_defects': placeholders,
    'surface_accounts': [
        {
            'surface': 'agent presets and persona',
            'status': 'parity-defect-partial-production-not-placeholder',
            'owning_crates_units': [
                {'crate': 'dsh-preset-agent-preset', 'target_scope': 'rust/crates/preset/agent-preset/src/units/u102a', 'production_state': 'present, 47 lines'},
                {'crate': 'dsh-preset-agent-preset-registry', 'target_scope': 'rust/crates/preset/agent-preset-registry/src/units/u103b', 'production_state': 'present, 406 lines'},
                {'crate': 'dsh-preset-persona', 'target_scope': 'rust/crates/preset/persona/src/units/u103b', 'production_state': 'present, 101 lines'},
            ],
            'defects': [
                'Oracle remote surface list/read/select is absent as a production Typert remote service: production RegistryPlugin only provides an in-process service.',
                'The Settings-backed selectedDefault flow is not wired in the owning server scope; set_default exists but no production caller or remote select endpoint was found in the lane implementation scan.',
                'Composition inspection/introspection APIs used by preset UI and diagnostics are not represented in the Rust registry surface.',
            ],
            'oracle_evidence': [
                {'path': 'packages/preset/agent-preset-registry/src/index.ts', 'line': 209, 'text': "@Remote('list')"},
                {'path': 'packages/preset/agent-preset-registry/src/index.ts', 'line': 232, 'text': "@Remote('read')"},
                {'path': 'packages/preset/agent-preset-registry/src/index.ts', 'line': 363, 'text': "@Remote('select')"},
                {'path': 'packages/preset/agent-preset-registry/src/preset.ts', 'line': 16, 'text': 'User-selected default; edited through Settings.'},
                {'path': 'packages/preset/agent-preset-registry/tests/registry.spec.ts', 'line': 79, 'text': 'remoteExportList roster oracle'},
                {'path': 'packages/preset/agent-preset-registry/tests/registry.spec.ts', 'line': 110, 'text': 'select minimal oracle'},
                {'path': 'packages/preset/agent-preset-registry/tests/registry.spec.ts', 'line': 136, 'text': 'readDocument oracle'},
                {'path': 'packages/preset/agent-preset-registry/tests/registry.spec.ts', 'line': 226, 'text': 'live selectedDefault update oracle'},
            ],
            'production_evidence': [
                {'path': 'rust/crates/preset/agent-preset-registry/src/units/u103b/mod.rs', 'line': 304, 'text': 'pub fn document — in-process only'},
                {'path': 'rust/crates/preset/agent-preset-registry/src/units/u103b/mod.rs', 'line': 321, 'text': 'pub async fn roster — in-process only'},
                {'path': 'rust/crates/preset/agent-preset-registry/src/units/u103b/mod.rs', 'line': 352, 'text': 'pub async fn bind — no Remote select wrapper'},
                {'path': 'rust/crates/preset/agent-preset-registry/src/units/u103b/mod.rs', 'line': 389, 'text': 'ctx.provide(SERVICE) without Typert remote exposure'},
            ],
            'oracle_fixtures': ['packages/preset/agent-preset-registry/tests/registry.spec.ts', 'packages/preset/agent-preset-registry/tests/composition-inventory.spec.ts', 'packages/client/ui-agent-preset/tests/apply.client.spec.ts'],
        },
        {
            'surface': 'built-in/official plugins and plugin management',
            'status': 'parity-defect-placeholder-and-blocked-partials',
            'owning_crates_units': [
                {'crate': 'dsh-boot-plugin-manager', 'target_scope': 'rust/crates/boot/plugin-manager/src/units/u094a', 'production_state': 'placeholder'},
                {'crate': 'dsh-boot-plugin-market', 'target_scope': 'rust/crates/boot/plugin-market/src/units/u099b', 'production_state': 'placeholder'},
                {'crate': 'dsh-app-plugin-market-generator', 'target_scope': 'rust/apps/plugin-market-generator/src/units/u019b', 'production_state': 'placeholder'},
                {'crate': 'dsh-extensions-plugin-recommendations', 'target_scope': 'rust/crates/extensions/plugin-recommendations/src/units/u102a', 'production_state': 'present but dependent on missing manager/market/runtime parity'},
                {'crate': 'dsh-extensions-creation-recommendations', 'target_scope': 'rust/crates/extensions/creation-recommendations/src/units/u100b', 'production_state': 'present but dependent on missing manager/market/runtime parity'},
            ],
            'defects': [
                'Plugin install/remove/detail/log/run persistence and plugin-manager Remote methods have no production implementation because the owning unit is a three-line placeholder.',
                'Plugin market index configuration, parsing, search, detail, and Settings-driven setIndexes behavior have no production implementation because the owning unit is a three-line placeholder.',
                'The plugin-market generator production unit is a placeholder, so official/built-in plugin index evidence cannot be regenerated parity-for-parity.',
                'Recommendation implementations exist, but end-to-end built-in plugin enable/create flows remain blocked by placeholder manager/market and dynamic-Cordis runtime units.',
            ],
            'oracle_evidence': [
                {'path': 'packages/boot/plugin-manager/src/index.ts', 'line': 325, 'text': 'export class PluginManager extends TypertRemoteService'},
                {'path': 'packages/boot/plugin-manager/src/index.ts', 'line': 417, 'text': '@Remote readBundleDetail'},
                {'path': 'packages/boot/plugin-market/src/index.ts', 'line': 46, 'text': 'Index URLs in display order; Settings and setIndexes write this field'},
                {'path': 'packages/boot/plugin-market/src/index.ts', 'line': 195, 'text': 'Replace the configured index sources through Settings'},
                {'path': 'packages/boot/plugin-market/tests/parse.spec.ts', 'line': 8, 'text': 'parseIndexBody valid body/icon oracle'},
                {'path': 'packages/boot/plugin-manager/tests/versions.spec.ts', 'line': 5, 'text': 'versionFacts compact oracle'},
                {'path': 'snapshots/web/plugin-recommendations/offered.expected.md', 'line': 1, 'text': 'recommended plugin UI oracle'},
            ],
            'production_evidence': [
                {'path': 'rust/crates/boot/plugin-manager/src/units/u094a/mod.rs', 'line': 3, 'text': 'Replace this placeholder'},
                {'path': 'rust/crates/boot/plugin-market/src/units/u099b/mod.rs', 'line': 3, 'text': 'Replace this placeholder'},
                {'path': 'rust/apps/plugin-market-generator/src/units/u019b/mod.rs', 'line': 3, 'text': 'Replace this placeholder'},
            ],
            'oracle_fixtures': ['packages/boot/plugin-manager/tests/versions.spec.ts', 'packages/boot/plugin-market/tests/parse.spec.ts', 'packages/boot/plugin-manager/tests/operations-process.spec.ts', 'snapshots/web/plugin-recommendations'],
        },
        {
            'surface': 'model/provider settings',
            'status': 'parity-defect-cross-lane-surface-blocked-by-lane-owned-shell-and-slot-runtime',
            'owning_crates_units': [
                {'crate': 'dsh-app-web', 'target_scope': 'rust/apps/web/src/units/u017b', 'production_state': 'placeholder; blocks browser Settings surface composition'},
                {'crate': 'dsh-extensions-cordis-client-runner', 'target_scope': 'rust/crates/extensions/cordis-client-runner/src/units/u092', 'production_state': 'placeholder; owns lane-side dynamic slot contract/runtime evidence'},
            ],
            'ownership_boundary': 'The direct TypeScript implementation is packages/client/ui-settings-models and is outside this lane; the lane nevertheless owns the web shell and dynamic slot/runtime catalog required for that surface to exist in the rewritten product.',
            'oracle_evidence': [
                {'path': 'packages/client/ui-settings-models/README.md', 'line': 74, 'text': 'Add model provider / provider editor behavior'},
                {'path': 'packages/extensions/cordis-client-runner/src/client/slot-catalog.ts', 'line': 4307, 'text': "declaredBy settings.section client-ui-settings-models"},
                {'path': 'packages/extensions/cordis-client-runner/src/client/slot-catalog.ts', 'line': 4314, 'text': "key: 'settings.models.provider-card'"},
                {'path': 'packages/extensions/cordis-client-runner/src/client/slot-catalog.ts', 'line': 4560, 'text': 'settings.section list'},
            ],
            'production_evidence': [
                {'path': 'rust/apps/web/src/units/u017b/mod.rs', 'line': 3, 'text': 'Replace this placeholder'},
                {'path': 'rust/crates/extensions/cordis-client-runner/src/units/u092/mod.rs', 'line': 3, 'text': 'Replace this placeholder'},
            ],
            'oracle_fixtures': ['packages/client/ui-settings-models/tests', 'snapshots/sdk/desktop-context'],
            'optional': False,
        },
        {
            'surface': 'General settings and Settings/More shell surfaces',
            'status': 'parity-defect-lane-owned-infrastructure-missing',
            'owning_crates_units': [
                {'crate': 'dsh-extensions-cordis-client-runner', 'target_scope': 'rust/crates/extensions/cordis-client-runner/src/units/u092', 'production_state': 'placeholder'},
                {'crate': 'dsh-app-web', 'target_scope': 'rust/apps/web/src/units/u017b', 'production_state': 'placeholder'},
                {'crate': 'dsh-app-desktop', 'target_scope': 'rust/apps/desktop/src/units/u012a', 'production_state': 'present but no settings persistence symbols found in scoped production scan'},
            ],
            'ownership_boundary': 'The direct General/More React owners are packages/client/ui-settings-general, ui-theme, locale, and related client packages outside this lane. This lane owns the web shell, dynamic slot catalog/runtime, desktop shell settings persistence, plugin-manager backend, and recommendation surfaces those rows depend on.',
            'defects': [
                'The lane-owned slot catalog/runtime unit is a placeholder while the oracle catalog defines settings.general.item, settings.section, settings.section.view, settings trigger/nav/notice seats, and occupants including general, models, agent-presets, and plugin-manager.',
                'The lane-owned Web app unit is a placeholder, so no Settings/More surface can be served through the rewritten browser shell.',
                'Desktop shell settings persistence assigned in this lane has no counterpart in the scoped Rust desktop unit: a scoped grep found no settings symbols, while the oracle defines DesktopSettingsFile and update channel persistence.',
            ],
            'oracle_evidence': [
                {'path': 'packages/extensions/cordis-client-runner/src/client/slot-catalog.ts', 'line': 4095, 'text': 'settings.general.item'},
                {'path': 'packages/extensions/cordis-client-runner/src/client/slot-catalog.ts', 'line': 4560, 'text': 'settings.section'},
                {'path': 'packages/extensions/cordis-client-runner/src/client/slot-catalog.ts', 'line': 4604, 'text': 'settings.section.view'},
                {'path': 'packages/extensions/cordis-client-runner/src/client/slot-catalog.ts', 'line': 6164, 'text': 'client-ui-settings-general SettingsRoot occupant'},
                {'path': 'apps/desktop/src/settings-file.ts', 'line': 1, 'text': 'Shared shell settings storage; reads have no side effects and fields fail independently'},
                {'path': 'apps/desktop/src/settings.ts', 'line': 14, 'text': 'readDesktopSettings startup policy'},
                {'path': 'apps/desktop/tests/settings-file.spec.ts', 'line': 189, 'text': 'DesktopUpdateSettings save/load oracle'},
                {'path': 'packages/extensions/plugin-recommendations/README.md', 'line': 28, 'text': 'Settings → General → Personalized recommendations'},
            ],
            'production_evidence': [
                {'path': 'rust/crates/extensions/cordis-client-runner/src/units/u092/mod.rs', 'line': 3, 'text': 'Replace this placeholder'},
                {'path': 'rust/apps/web/src/units/u017b/mod.rs', 'line': 3, 'text': 'Replace this placeholder'},
                {'path': 'rust/apps/desktop/src/units/u012a', 'line': 0, 'text': 'scoped validation grep found no settings/Settings symbols'},
            ],
            'oracle_fixtures': ['apps/desktop/tests/settings-file.spec.ts', 'apps/desktop/tests/settings.spec.ts', 'apps/desktop/tests/locale-cache.spec.ts', 'packages/client/ui-theme/tests/apply.client.spec.ts', 'packages/client/ui-settings-session-log/tests/apply.client.spec.ts'],
            'optional': False,
        },
        {
            'surface': 'dynamic Cordis built-in plugin surface',
            'status': 'parity-defect-placeholder-production-scopes',
            'owning_crates_units': [
                {'crate': 'dsh-extensions-tool-cordis', 'target_scope': 'rust/crates/extensions/tool-cordis/src/units/u091', 'production_state': 'placeholder'},
                {'crate': 'dsh-extensions-cordis-host-runner', 'target_scope': 'rust/crates/extensions/cordis-host-runner/src/units/u095a', 'production_state': 'placeholder'},
                {'crate': 'dsh-extensions-cordis-client-runner', 'target_scope': 'rust/crates/extensions/cordis-client-runner/src/units/u092', 'production_state': 'placeholder'},
                {'crate': 'dsh-extensions-ui-cordis', 'target_scope': 'rust/crates/extensions/ui-cordis/src/units/u098a', 'production_state': 'placeholder'},
            ],
            'oracle_evidence': [
                {'path': 'packages/extensions/cordis-host-runner/src/index.ts', 'line': 145, 'text': 'DynamicCordisRunnerService'},
                {'path': 'packages/extensions/ui-cordis/src/client/CordisPanel.tsx', 'line': 118, 'text': 'export function CordisPanel'},
                {'path': 'packages/extensions/tool-cordis/tests/cordis-lifecycle.spec.ts', 'line': 1, 'text': 'dynamic lifecycle oracle'},
                {'path': 'snapshots/web/cordis-tool-round/session.v3.jsonl', 'line': 5, 'text': 'cordis_define/cordis run recorded oracle'},
            ],
            'production_evidence': [
                {'path': 'rust/crates/extensions/tool-cordis/src/units/u091/mod.rs', 'line': 3, 'text': 'Replace this placeholder'},
                {'path': 'rust/crates/extensions/cordis-host-runner/src/units/u095a/mod.rs', 'line': 3, 'text': 'Replace this placeholder'},
                {'path': 'rust/crates/extensions/cordis-client-runner/src/units/u092/mod.rs', 'line': 3, 'text': 'Replace this placeholder'},
                {'path': 'rust/crates/extensions/ui-cordis/src/units/u098a/mod.rs', 'line': 3, 'text': 'Replace this placeholder'},
            ],
            'oracle_fixtures': ['packages/extensions/tool-cordis/tests/cordis-lifecycle.spec.ts', 'packages/extensions/ui-cordis/tests/status-icons.client.spec.tsx', 'snapshots/web/cordis-tool-round'],
            'optional': False,
        },
    ],
    'validation_commands': [
        "python3 scan of every lane target_scope for 'Replace this placeholder|todo!|unimplemented!'",
        "grep -RIn -E 'settings|Settings|model|provider|agentPreset|pluginManager|pluginMarket' rust/apps/desktop/src/units/u012a rust/apps/web/src/units/u017b rust/apps/cli/src/units/u019a",
        "grep -RIn 'set_default|SELECTED_EVENT|apply_selection|agentPresets' rust",
    ],
}
write('product-surface-parity.json', surface_parity)

# Extend conversion-quality.
quality = load('conversion-quality.json')
quality['product_surface_parity'] = surface_parity
quality['status'] = 'complete-with-gaps'
write('conversion-quality.json', quality)

# Extend unhandled constructs with product parity defects.
unhandled = load('unhandled-constructs.json')
existing = {x['id'] for x in unhandled['items']}
new_items = [
    {
        'severity': 'critical', 'category': 'production parity', 'id': 'product-placeholder-production-scopes',
        'finding': f"{len(placeholders)} lane production target scopes are explicit placeholders; under Nehal's product rule these are parity defects, not optional unfinished scope.",
        'evidence': {'placeholder_scope_count': len(placeholders), 'scopes': [{k: x[k] for k in ('source_package','crate','target_scope','placeholder_evidence')} for x in placeholders]},
        'impact': 'Placeholder scopes include the Web shell, plugin manager, plugin market, dynamic Cordis runtime/UI, desktop publisher, plugin-market generator, and vendored runtime foundations; no product surface depending on them can reach parity.',
        'strengthening': 'Track every placeholder as a blocking parity defect with its owning crate/unit and oracle fixture before accepting any conversion completion claim.',
    },
    {
        'severity': 'critical', 'category': 'production parity', 'id': 'agent-preset-settings-remote-surface-incomplete',
        'finding': 'Agent preset production code exists but does not expose the oracle list/read/select remote surface or wire the Settings-backed selectedDefault flow; composition inspection is also absent.',
        'evidence': surface_parity['surface_accounts'][0],
        'impact': 'Agent preset selection/editing UI cannot parity-connect to the rewritten Host even though client-side lane-crossing UI expects agentPresets.list/read/select.',
        'strengthening': 'Implement the remote service contract and Settings write path, then replay registry.spec.ts and ui-agent-preset client contract fixtures.',
    },
    {
        'severity': 'critical', 'category': 'production parity', 'id': 'settings-models-general-shell-incomplete',
        'finding': 'Model/provider, General, and Settings/More surfaces are blocked by lane-owned placeholders in the Web shell and dynamic settings slot runtime; desktop shell settings persistence is also absent from the scoped Rust desktop implementation.',
        'evidence': {'model_provider': surface_parity['surface_accounts'][2], 'general_settings_more': surface_parity['surface_accounts'][3]},
        'impact': 'The rewritten product cannot expose required Settings navigation or rows for models/providers, agent presets, plugins, appearance/language, personalized recommendations, or desktop update channel parity.',
        'strengthening': 'Treat cross-lane direct UI ownership explicitly, but require this lane to deliver shell/slot/runtime/backend dependencies and end-to-end Settings navigation oracle evidence.',
    },
]
for item in reversed(new_items):
    if item['id'] not in existing:
        unhandled['items'].insert(0, item)
write('unhandled-constructs.json', unhandled)

# Extend fixture plan.
plan = load('oracle-fixture-plan.json')
ids = {x['id'] for x in plan['compact_fixture_sets']}
add = [
    {
        'id': 'agent-preset-settings-remote-contract', 'priority': 'P0', 'oracle_type': 'server remote + settings write contract',
        'source': [
            {'path': 'packages/preset/agent-preset-registry/tests/registry.spec.ts', 'lines': 414, 'exists': True},
            {'path': 'packages/client/ui-agent-preset/tests/apply.client.spec.ts', 'lines': 1636, 'exists': True},
        ],
        'target_crate': 'dsh-preset-agent-preset-registry', 'target_scope': 'rust/crates/preset/agent-preset-registry/src/units/u103b',
        'covers': ['agentPresets list/read/select remote contract', 'Settings selectedDefault write', 'composition inventory and broken preset reporting'],
        'reuse_plan': 'Extract compact remote request/response rows for list/read/select and the selectedDefault update cases at registry.spec.ts:226-243; do not duplicate the large client spec wholesale.',
    },
    {
        'id': 'desktop-settings-file-contract', 'priority': 'P0', 'oracle_type': 'filesystem settings persistence fixture',
        'source': [
            {'path': 'apps/desktop/tests/settings-file.spec.ts', 'lines': 222, 'exists': True},
            {'path': 'apps/desktop/tests/settings.spec.ts', 'lines': 84, 'exists': True},
        ],
        'target_crate': 'dsh-app-desktop', 'target_scope': 'rust/apps/desktop/src/units/u012a',
        'covers': ['settings.json schema preservation', 'independent invalid fields', 'atomic save semantics', 'desktop update channel persistence'],
        'reuse_plan': 'Extract compact valid/invalid JSON documents and save/load expected states, including unknown-field preservation and write-failure outcomes.',
    },
    {
        'id': 'settings-navigation-slot-contract', 'priority': 'P0', 'oracle_type': 'slot catalog/settings navigation contract',
        'source': [{'path': 'packages/extensions/cordis-client-runner/src/client/slot-catalog.ts', 'lines': 6689, 'exists': True}],
        'target_crate': 'dsh-extensions-cordis-client-runner', 'target_scope': 'rust/crates/extensions/cordis-client-runner/src/units/u092',
        'covers': ['settings.general.item', 'settings.section', 'settings.section.view', 'settings trigger/nav/notice seats', 'models/provider-card extension slots'],
        'reuse_plan': 'Extract a compact slot-key/occupant table for general, models, agent-presets, and plugin-manager entries rather than copying the generated catalog file.',
    },
]
for item in add:
    if item['id'] not in ids:
        plan['compact_fixture_sets'].append(item)
plan['product_surface_requirement'] = 'No agent preset, built-in plugin, model/provider, General, or Settings/More parity surface is optional.'
write('oracle-fixture-plan.json', plan)

# Append concise README section before artifact guide.
readme = (BASE / 'README.md').read_text(encoding='utf-8')
section = f"""
## Product-surface parity update — presets, plugins, models, General, Settings/More

Nehal's updated requirement is explicit: **agent presets, built-in plugins, model/provider settings, General settings, and Settings/More surfaces are all required; none is optional**. `product-surface-parity.json` is now the machine-readable register.

- **{len(placeholders)} lane production target scopes are explicit placeholders** (`Replace this placeholder` or equivalent). These are now classified as blocking parity defects with owning crate/unit and oracle evidence. They include `dsh-app-web` (`rust/apps/web/src/units/u017b/mod.rs:3`), `dsh-boot-plugin-manager` (`rust/crates/boot/plugin-manager/src/units/u094a/mod.rs:3`), `dsh-boot-plugin-market` (`rust/crates/boot/plugin-market/src/units/u099b/mod.rs:3`), the four dynamic-Cordis crates, and the vendored runtime foundations.
- **Agent presets are a parity defect even where Rust code exists.** The oracle exposes `@Remote` `list`/`read`/`select` at `packages/preset/agent-preset-registry/src/index.ts:209`, `:232`, `:363`, and `selectedDefault` is Settings-edited at `src/preset.ts:16`. Production `rust/crates/preset/agent-preset-registry/src/units/u103b/mod.rs:389` only provides an in-process service; no equivalent remote/select/Settings wiring or composition-inspection surface was found.
- **Built-in plugin management is absent.** `PluginManager` (`packages/boot/plugin-manager/src/index.ts:325`) and Plugin Market Settings-driven index behavior (`packages/boot/plugin-market/src/index.ts:46`, `:195`) both map to three-line placeholder scopes.
- **Model/provider and General/Settings/More UI ownership is cross-lane, but this lane owns mandatory infrastructure.** The oracle slot catalog in `packages/extensions/cordis-client-runner/src/client/slot-catalog.ts:4095` (`settings.general.item`), `:4560` (`settings.section`), `:4307`/`:4315` (model settings slots), and `:6164` (SettingsRoot) maps to placeholder `rust/crates/extensions/cordis-client-runner/src/units/u092/mod.rs:3`; `rust/apps/web/src/units/u017b/mod.rs:3` is also a placeholder.
- **Desktop shell settings persistence is missing.** Oracle `apps/desktop/src/settings-file.ts:1` and `apps/desktop/src/settings.ts:14` define validated settings/channel persistence with oracles in `apps/desktop/tests/settings-file.spec.ts:189`; a scoped production scan found no settings symbols in `rust/apps/desktop/src/units/u012a`.

"""
if '## Product-surface parity update' not in readme:
    readme = readme.replace('## Artifact guide\n', section + '## Artifact guide\n')
else:
    readme = readme.split('## Product-surface parity update')[0] + section + '## Artifact guide\n' + readme.split('## Artifact guide\n',1)[1]
(BASE / 'README.md').write_text(readme, encoding='utf-8')

# Append compact risk section.
risk = (BASE / 'semantic-conversion-risks.md').read_text(encoding='utf-8')
addendum = """
## Product-surface parity addendum

Required product surfaces are tracked in `product-surface-parity.json`. In particular, agent preset Settings selection, built-in/official plugin management, model/provider settings, General settings, Settings/More navigation, and dynamic Cordis plugin UI are not optional migration scope. Placeholder production units are blocking parity defects with owning crate/unit evidence; cross-lane direct UI ownership does not excuse missing lane-owned shell, slot-runtime, or backend dependencies.
"""
if '## Product-surface parity addendum' not in risk:
    risk += addendum
(BASE / 'semantic-conversion-risks.md').write_text(risk, encoding='utf-8')

# Update structured output.
structured = load('structured-output.json')
structured['summary'] = (
    'Objective validation completed at rewrite baseline 4e26708c6bbcd74823115e1e50aa333a6556a00e. '
    'The deterministic bundle is useful as an inventory/IR oracle, but conversion and product parity are incomplete: supported file extraction is complete while major executable/type/UI/Python/CSS semantics are missing, and required agent-preset, built-in-plugin, model/provider, General, and Settings/More surfaces have blocking placeholder or incomplete production scopes.'
)
structured['critical_findings'] = (
    f"Pipeline extracted 441/441 supported files, but conversion quality and product parity are incomplete: 22 assigned CSS/Python files are outside extraction; 113 classes/720 callable members, 698 variables, top-level effects, decorators, module augmentation, and export graphs are not rendered; recursive validation finds 4,876 implementation-bearing function-like constructs versus only 1,276 implementation-bearing rendered top-level signatures; flat generated Rust has 25 duplicate type-item extras and 109 duplicate function extras; 144/204 type aliases are complex. Product parity update: {len(placeholders)} lane production scopes are placeholders and therefore blocking defects; agent preset remote/Settings behavior is incomplete; plugin manager/market, dynamic Cordis, Web shell, model/provider, General, Settings/More infrastructure, and desktop settings persistence lack required parity evidence. Oracle tests exist but are uneven, with no nearby tests for vendored foundation packages."
)
if str(BASE / 'product-surface-parity.json') not in structured['artifacts']:
    structured['artifacts'].insert(6, str(BASE / 'product-surface-parity.json'))
for script in ['update_product_surface_parity.py']:
    path = str(BASE / script)
    if path not in structured['artifacts']:
        structured['artifacts'].append(path)
write('structured-output.json', structured)
print(json.dumps({'status':'ok','placeholder_count':len(placeholders),'surface_count':len(surface_parity['surface_accounts'])}, indent=2))
