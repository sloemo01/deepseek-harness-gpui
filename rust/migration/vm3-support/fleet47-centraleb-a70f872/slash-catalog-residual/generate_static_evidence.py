#!/usr/bin/env python3
"""Generate exact-commit/oracle line excerpts for fleet47 slash-catalog-residual."""
import subprocess
from pathlib import Path

RUST_REPO = Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE_REPO = Path('/Users/devin/repos/deepseek-harness')
OUT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/slash-catalog-residual')
COMMIT = 'a70f8725f89a66a9ba425bb05e98adaf4003fe28'

def git_show(commit, path):
    return subprocess.check_output(['git','-C',str(RUST_REPO),'show',f'{commit}:{path}'], text=True)

def oracle(path):
    return (ORACLE_REPO / path).read_text()

def numbered(text, start, end):
    lines = text.splitlines()
    return ''.join(f'{i:5d}\t{lines[i-1]}\n' for i in range(start, min(end, len(lines)) + 1))

def write_sections(path, sections):
    with open(path, 'w') as f:
        for title, text, start, end in sections:
            f.write(f'===== {title}:{start}-{end} =====\n')
            f.write(numbered(text, start, end))
            f.write('\n')

main = git_show(COMMIT, 'rust/apps/dsh-gpui/src/main.rs')
u141 = git_show(COMMIT, 'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs')
u141view = git_show(COMMIT, 'rust/crates/client/ui-input-trigger/src/units/u141b/view.rs')
u144mod = git_show(COMMIT, 'rust/crates/client/ui-commands/src/units/u144b/mod.rs')
u144cat = git_show(COMMIT, 'rust/crates/client/ui-commands/src/units/u144b/catalog.rs')
u144dir = git_show(COMMIT, 'rust/crates/client/ui-commands/src/units/u144b/directory.rs')
u144surf = git_show(COMMIT, 'rust/crates/client/ui-commands/src/units/u144b/surface.rs')
u142 = git_show(COMMIT, 'rust/crates/client/ui-model-selection/src/units/u142b/mod.rs')
input_bar = git_show(COMMIT, 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
textsearch = git_show(COMMIT, 'rust/crates/util/text-search/src/units/u078a/mod.rs')

write_sections(OUT/'candidate-main-excerpts.txt', [
    ('rust/apps/dsh-gpui/src/main.rs command identity', main, 1322, 1411),
    ('rust/apps/dsh-gpui/src/main.rs command/skill cache', main, 12402, 12469),
    ('rust/apps/dsh-gpui/src/main.rs menu pick', main, 12787, 12812),
    ('rust/apps/dsh-gpui/src/main.rs slash catalog rows/icons', main, 13314, 13545),
    ('rust/apps/dsh-gpui/src/main.rs plus launcher', main, 13829, 13859),
    ('rust/apps/dsh-gpui/src/main.rs trigger/open/blocked facts', main, 18944, 19214),
    ('rust/apps/dsh-gpui/src/main.rs merge skills/render slots', main, 19231, 19327),
])
write_sections(OUT/'candidate-support-unit-excerpts.txt', [
    ('u141b guard/detect', u141, 44, 60),
    ('u141b detect', u141, 471, 515),
    ('u141b menu reducer independent generations', u141, 517, 650),
    ('u141b view projection', u141view, 1, 20),
    ('u141b view grouping/skeletons', u141view, 154, 200),
    ('u144b catalog built-ins/icons', u144cat, 54, 165),
    ('u144b directory invalidation', u144dir, 61, 110),
    ('u144b surface canonical/contribution/search', u144surf, 64, 78),
    ('u144b surface candidates', u144surf, 136, 195),
    ('u144b surface detailed canonical/icons/contributions', u144surf, 236, 307),
    ('u144b popup filter/controller/retry', u144mod, 234, 365),
    ('u142b model popup constants/behavior', u142, 1635, 1812),
    ('u119c input_bar busy/locked derivation', input_bar, 156, 251),
    ('u119c input_bar overlay gate', input_bar, 894, 899),
    ('u078a fuzzy approximation', textsearch, 141, 230),
])

oracle_sections = [
    ('packages/client/ui-commands/src/client/service.ts invalidation/contributions/filter', oracle('packages/client/ui-commands/src/client/service.ts'), 120, 255),
    ('packages/client/ui-commands/src/client/directory.ts cache retry', oracle('packages/client/ui-commands/src/client/directory.ts'), 55, 150),
    ('packages/client/ui-conversation/src/client/apply.ts file contribution', oracle('packages/client/ui-conversation/src/client/apply.ts'), 295, 315),
    ('packages/client/ui-conversation/src/client/apply.ts plus launcher', oracle('packages/client/ui-conversation/src/client/apply.ts'), 540, 560),
    ('packages/client/ui-model-selection/src/client/index.ts model contribution', oracle('packages/client/ui-model-selection/src/client/index.ts'), 124, 164),
    ('packages/client/ui-permission-presets/src/client/index.ts permission decoration', oracle('packages/client/ui-permission-presets/src/client/index.ts'), 186, 201),
    ('packages/client/ui-commands/src/client/popup.ts filter/state', oracle('packages/client/ui-commands/src/client/popup.ts'), 95, 180),
    ('packages/client/ui-commands/src/client/presentation.ts canonical icons', oracle('packages/client/ui-commands/src/client/presentation.ts'), 35, 65),
    ('packages/interaction/commands/src/types.ts definitionId', oracle('packages/interaction/commands/src/types.ts'), 50, 70),
    ('packages/interaction/commands/src/builtin.ts resolver', oracle('packages/interaction/commands/src/builtin.ts'), 1, 60),
    ('packages/client/ui-skill/src/client/index.ts failure/source/invalidation', oracle('packages/client/ui-skill/src/client/index.ts'), 140, 255),
    ('packages/client/ui-input-trigger/src/core/menu.ts independent generations', oracle('packages/client/ui-input-trigger/src/core/menu.ts'), 85, 135),
    ('packages/client/ui-input-trigger/src/client/MenuView.tsx grouping', oracle('packages/client/ui-input-trigger/src/client/MenuView.tsx'), 130, 160),
    ('packages/client/ui-conversation/src/client/input/facade.ts frozen tracking', oracle('packages/client/ui-conversation/src/client/input/facade.ts'), 90, 105),
    ('packages/client/ui-conversation/src/client/input/facade.ts track/submit frozen', oracle('packages/client/ui-conversation/src/client/input/facade.ts'), 250, 265),
    ('packages/client/ui-conversation/src/client/input/facade.ts submit force frozen', oracle('packages/client/ui-conversation/src/client/input/facade.ts'), 495, 502),
    ('packages/util/text-search/src/index.ts fuzzysort delegation', oracle('packages/util/text-search/src/index.ts'), 180, 232),
]
write_sections(OUT/'oracle-excerpts.txt', oracle_sections)
print('wrote exact source excerpts')
