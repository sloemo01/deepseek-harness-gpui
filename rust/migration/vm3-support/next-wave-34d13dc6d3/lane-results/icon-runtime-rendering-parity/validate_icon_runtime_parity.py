#!/usr/bin/env python3
"""Static oracle/Rust icon-runtime parity evidence for the shared-VM lane."""
import json, pathlib, re, subprocess, time

WT = pathlib.Path('/Users/devin/dsh12-lane-icon-runtime-rendering-parity')
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
OUT = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-34d13dc6d3/lane-results/icon-runtime-rendering-parity')
TSX = ORACLE / 'node_modules/.bin/tsx'
SELECTED = ['send-outline','stop-fill','agent-preset-outline','apps-add-outline','apps-add-compact-outline','settings-outline','panel-left-outline','plus-outline','loading-outline','tree-corner']

def run(cmd, cwd=None):
    return subprocess.check_output(cmd, cwd=cwd, text=True)

def load_oracle():
    expr = "import { ICON_ARTWORK, ICON_SYMBOLS } from '/Users/devin/repos/deepseek-harness/packages/client/ui-primitives/src/icons/artwork.ts'; console.log(JSON.stringify({artwork:Object.fromEntries(Object.entries(ICON_ARTWORK).map(([k,v])=>[k,{size:v.size,aspect:v.aspect??null}])),symbols:ICON_SYMBOLS}))"
    return json.loads(run([str(TSX), '-e', expr]))

def load_rust_entries(text):
    pat = re.compile(r'IconArtwork\s*\{\s*glyph:\s*"([^"]+)",\s*size:\s*(\d+),\s*aspect:\s*(None|Some\(\((\d+),\s*(\d+)\)\)),\s*regular:\s*r##"(.*?)"##,\s*medium:\s*r##"(.*?)"##,?\s*\}', re.S)
    entries = {}
    for m in pat.finditer(text):
        glyph,size,asp,aw,ah,reg,med = m.groups()
        entries[glyph] = {'size': int(size), 'aspect': [int(aw), int(ah)] if aw else None, 'regular': reg, 'medium': med}
    return entries

def attr(fragment, name):
    m = re.search(re.escape(name) + r'="([^"]+)"', fragment)
    return m.group(1) if m else None

def viewbox(svg):
    root = svg[:svg.find('>')]
    parts = [p for p in re.split(r'[ ,]+', attr(root, 'viewBox') or '') if p]
    return tuple(float(p) for p in parts[:4]) if len(parts) >= 4 else None

def compact(v, precision=6):
    s = f'{v:.{precision}f}'.rstrip('0').rstrip('.')
    return '0' if s in ('', '-0') else s

def mirror_adjust(svg, width, height):
    if 'vector-effect="non-scaling-stroke"' not in svg or width <= 0 or height <= 0:
        return svg
    vb = viewbox(svg)
    if not vb:
        return svg
    scale = min(width / vb[2], height / vb[3])
    if abs(scale - 1.0) < 0.000001:
        return svg
    root = svg[:svg.find('>')]
    inherited = float(attr(root, 'stroke-width') or '1')
    def repl(m):
        tag = m.group(0)
        if 'vector-effect="non-scaling-stroke"' not in tag or tag.startswith('</'):
            return tag
        own = attr(tag, 'stroke-width')
        base = float(own) if own else inherited
        adjusted = compact(base / scale)
        if own:
            return re.sub(r'stroke-width="[^"]+"', f'stroke-width="{adjusted}"', tag, count=1)
        if tag.endswith('/>'):
            return tag[:-2] + f' stroke-width="{adjusted}"/>' 
        return tag[:-1] + f' stroke-width="{adjusted}">' 
    return re.sub(r'<[^>]+>', repl, svg)

oracle = load_oracle()
icons_path = WT / 'rust/crates/ui-prelude/src/generated/icons.rs'
runtime_path = WT / 'rust/crates/ui-prelude/src/icons.rs'
assets_path = WT / 'rust/crates/ui-prelude/src/assets.rs'
rust_entries = load_rust_entries(icons_path.read_text())
runtime = runtime_path.read_text()
assets = assets_path.read_text()

comparison = {
    'oracleGlyphCount': len(oracle['artwork']),
    'rustGlyphCount': len(rust_entries),
    'missingInRust': sorted(set(oracle['artwork']) - set(rust_entries)),
    'extraInRust': sorted(set(rust_entries) - set(oracle['artwork'])),
    'metadataMismatches': [],
    'svgMismatches': [],
}
for glyph, meta in oracle['artwork'].items():
    rust = rust_entries.get(glyph)
    if not rust:
        continue
    if rust['size'] != meta['size'] or rust['aspect'] != meta['aspect']:
        comparison['metadataMismatches'].append({'glyph': glyph, 'oracle': meta, 'rust': {'size': rust['size'], 'aspect': rust['aspect']}})
    for weight in ('regular', 'medium'):
        oid = f'dsw-icon-{glyph}-{weight}'
        if oracle['symbols'][oid] != rust[weight]:
            comparison['svgMismatches'].append({'glyph': glyph, 'weight': weight})

selected = {}
for glyph in SELECTED:
    meta = oracle['artwork'].get(glyph)
    rust = rust_entries.get(glyph)
    if not meta or not rust:
        selected[glyph] = {'presentInOracle': bool(meta), 'presentInRust': bool(rust)}
        continue
    vb = viewbox(rust['regular'])
    ow, oh = (meta['aspect'] or [1,1])
    selected[glyph] = {
        'byteExactRegular': oracle['symbols'][f'dsw-icon-{glyph}-regular'] == rust['regular'],
        'byteExactMedium': oracle['symbols'][f'dsw-icon-{glyph}-medium'] == rust['medium'],
        'defaultHeight': meta['size'],
        'aspect': meta['aspect'],
        'oracleDefaultBox': [meta['size'] * ow / oh, meta['size']],
        'rustBoxFormulaSame': rust['aspect'] == meta['aspect'] and rust['size'] == meta['size'],
        'viewBox': vb,
        'regularVectorEffectCount': rust['regular'].count('vector-effect="non-scaling-stroke"'),
        'mediumVectorEffectCount': rust['medium'].count('vector-effect="non-scaling-stroke"'),
        'regularRootStrokeWidth': attr(rust['regular'][:rust['regular'].find('>')], 'stroke-width'),
        'mediumRootStrokeWidth': attr(rust['medium'][:rust['medium'].find('>')], 'stroke-width'),
        'weightsByteIdentical': rust['regular'] == rust['medium'],
    }

probe = {}
for glyph, weight, width, height, expected in [
    ('plus-outline','regular',8,8,'2'),
    ('plus-outline','medium',32,32,'0.65'),
    ('send-outline','regular',14,14,'1.142857'),
    ('settings-outline','medium',32,32,'0.609375'),
    ('panel-left-outline','regular',12,12,'1.333333'),
]:
    source = rust_entries[glyph][weight]
    adjusted = mirror_adjust(source, width, height)
    probe[f'{glyph}-{weight}@{width}x{height}'] = {
        'expectedEffectiveCssPx': 1.0 if weight == 'regular' else 1.3,
        'insertedUserUnitStrokeWidth': expected,
        'mirrorContainsExpectedWidth': f'stroke-width="{expected}"' in adjusted,
        'unchangedAtNative16': mirror_adjust(source, 16, 16) == source if viewbox(source) and viewbox(source)[2] == 16 else None,
        'fillOnlyUnaffectedProbe': mirror_adjust(rust_entries['stop-fill'][weight], width, height) == rust_entries['stop-fill'][weight],
    }

def lines_containing(text, needle):
    return [i + 1 for i, line in enumerate(text.splitlines()) if needle in line]

static_checks = {
    'reactSizingLine': 'packages/client/ui-primitives/src/icons/index.tsx:21 width=(size*width)/height height=size data-icon aria-hidden use',
    'rustBoxSizeLines': lines_containing(runtime, 'pub fn box_size'),
    'sizedAssetPathLines': lines_containing(runtime, 'pub fn sized_icon_asset_path'),
    'adjustFunctionLines': lines_containing(runtime, 'pub(crate) fn adjust_non_scaling_strokes'),
    'paintPhaseCurrentColorLines': lines_containing(runtime, 'window.text_style().color'),
    'assetRewriteLines': lines_containing(assets, 'adjust_non_scaling_strokes(svg, width, height)'),
    'assetSizedParseLines': lines_containing(assets, 'parse_sized_icon_key(rest)'),
    'unitTestMarkersPresent': all(marker in runtime for marker in [
        'aspect_box_matches_react_size_formula',
        'sized_keys_round_trip_and_quantize_dimensions',
        'non_scaling_stroke_rewrite_preserves_css_pixel_width',
        'non_vector_artwork_is_byte_unchanged_by_size_rewrite',
    ]),
    'assetUnitTestMarkerPresent': 'plus-outline-regular@8x8.svg' in assets,
}

result = {
    'lane': 'icon-runtime-rendering-parity',
    'generatedAtUnix': int(time.time()),
    'baseCommit': '34d13dc6d34cbdcc6b9eb6e5599cdebf7cb2e48e',
    'validationBaselineCommit': 'cba52164',
    'oracleCheckout': str(ORACLE),
    'worktree': str(WT),
    'commands': [
        '/Users/devin/repos/deepseek-harness/node_modules/.bin/tsx -e <ICON_ARTWORK/ICON_SYMBOLS extraction>',
        'python3 validate_icon_runtime_parity.py',
        'rustfmt --edition 2024 rust/crates/ui-prelude/src/icons.rs rust/crates/ui-prelude/src/assets.rs',
        'rustfmt --edition 2024 --check rust/crates/ui-prelude/src/icons.rs rust/crates/ui-prelude/src/assets.rs',
        'git diff --check',
    ],
    'byteComparison': comparison,
    'selectedGlyphs': selected,
    'nonScalingStrokeProbes': probe,
    'staticChecks': static_checks,
    'currentColorEvidence': {
        'oracle': 'artwork paints strokes/fills with currentColor; productIcon delegates through <use> at packages/client/ui-primitives/src/icons/index.tsx:21-23 and props.ts:5 says color rides currentColor',
        'gpuiStockFinding': 'gpui 0.2.2 src/elements/svg.rs:110 reads style.text.color only, so ancestor text color is not inherited by stock svg',
        'fix': 'rust/crates/ui-prelude/src/icons.rs ProductIconElement reads paint-phase window.text_style().color at line 366, after GPUI applies ancestor/local text-style refinements',
    },
    'accessibilityEvidence': {
        'oracle': 'all product icons are decorative aria-hidden="true" at packages/client/ui-primitives/src/icons/index.tsx:21',
        'rust': 'GPUI 0.2.2 SVG paint emits a MonochromeSprite scene primitive and no DOM/text node; there is no aria-hidden DOM attribute equivalent in this native target',
        'status': 'native-decorative-nonsemantic; browser attribute not transferable',
    },
    'screenshotEvidence': {
        'status': 'blocked-by-shared-vm-constraint',
        'reason': 'cargo builds/checks and broad workspace compilation were explicitly forbidden; target caches were removed, so no runnable native shell screenshot could be produced in this lane',
    },
    'residualsOutsideLane': [
        'Direct gpui::svg().path(icon_asset_path(...)) consumers outside ui-prelude do not get size-qualified non-scaling-stroke correction; they are active product layout files outside this lane scope.',
        'The three Rust extra artwork entries (compass-outline, sidebar-right-fullscreen, sidebar-right-exit-fullscreen) correspond to oracle inline right-sidebar artwork rather than ICON_ARTWORK product symbols; changing their ownership/call sites would touch active sidebar layout outside this lane.',
        'Theme replacement SVGs remain rasterized by GPUI as monochrome alpha masks; multicolor replacement parity requires a GPUI/color-image rendering seam beyond this focused lane.',
    ],
}
OUT.mkdir(parents=True, exist_ok=True)
(OUT / 'icon-runtime-rendering-parity-evidence.json').write_text(json.dumps(result, indent=2) + '\n')
(OUT / 'oracle-rust-byte-comparison.json').write_text(json.dumps(comparison, indent=2) + '\n')
print(json.dumps({
    'svgMismatches': len(comparison['svgMismatches']),
    'metadataMismatches': len(comparison['metadataMismatches']),
    'extraInRust': comparison['extraInRust'],
    'probeFailures': [k for k,v in probe.items() if not v['mirrorContainsExpectedWidth']],
    'staticUnitMarkers': static_checks['unitTestMarkersPresent'] and static_checks['assetUnitTestMarkerPresent'],
}, indent=2))
