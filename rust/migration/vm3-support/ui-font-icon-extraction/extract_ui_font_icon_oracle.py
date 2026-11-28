#!/usr/bin/env python3
"""Extract font and icon parity tables from the TypeScript oracle.

Read-only with respect to both repositories. Outputs machine-readable JSON files
beside this script. The parser intentionally preserves exact SVG/source strings;
classification fields are derived metadata and are marked as such in the JSON.
"""
from __future__ import annotations

import hashlib
import json
import os
import pathlib
import re
import xml.etree.ElementTree as ET
from typing import Any

HERE = pathlib.Path(__file__).resolve().parent
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
TARGET = pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
CLIENT = ORACLE / 'packages' / 'client'


def rel(path: pathlib.Path, root: pathlib.Path = ORACLE) -> str:
    return path.relative_to(root).as_posix()


def sha256(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open('rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            h.update(chunk)
    return h.hexdigest()


def line_of(text: str, offset: int) -> int:
    return text.count('\n', 0, offset) + 1


def write_json(name: str, value: Any) -> None:
    (HERE / name).write_text(json.dumps(value, indent=2, ensure_ascii=False) + '\n')


def xml_attrs(svg: str) -> dict[str, Any]:
    try:
        root = ET.fromstring(svg)
    except ET.ParseError as e:
        return {'parse_error': str(e)}
    attrs = dict(root.attrib)
    tags: dict[str, int] = {}
    current_fill = current_stroke = fixed_colors = vector_effects = masks = gradients = foreign_objects = 0
    fill_values: set[str] = set()
    stroke_values: set[str] = set()
    colors: set[str] = set()
    for el in root.iter():
        tag = el.tag.rsplit('}', 1)[-1]
        tags[tag] = tags.get(tag, 0) + 1
        for k, v in el.attrib.items():
            lk = k.lower()
            if lk == 'fill':
                fill_values.add(v)
                if v == 'currentColor': current_fill += 1
                elif v not in ('none', 'inherit') and not v.startswith('url('): fixed_colors += 1; colors.add(v)
            if lk == 'stroke':
                stroke_values.add(v)
                if v == 'currentColor': current_stroke += 1
                elif v not in ('none', 'inherit') and not v.startswith('url('): fixed_colors += 1; colors.add(v)
            if lk in ('stop-color', 'color') and v != 'currentColor': colors.add(v)
            if lk == 'vector-effect': vector_effects += 1
        if tag == 'mask': masks += 1
        if tag.endswith('Gradient'): gradients += 1
        if tag == 'foreignObject': foreign_objects += 1
    stroked = current_stroke + sum(1 for v in stroke_values if v not in ('none', ''))
    filled = current_fill + sum(1 for v in fill_values if v not in ('none', ''))
    if stroked and filled: behavior = 'mixed-fill-and-stroke'
    elif stroked: behavior = 'stroke-only-or-primarily-stroke'
    elif filled: behavior = 'fill-only-or-primarily-fill'
    else: behavior = 'no-explicit-fill-or-stroke-elements'
    return {
        'root_attributes': attrs,
        'viewBox': attrs.get('viewBox'),
        'root_fill': attrs.get('fill'),
        'root_stroke': attrs.get('stroke'),
        'root_stroke_width': attrs.get('stroke-width'),
        'root_stroke_linecap': attrs.get('stroke-linecap'),
        'root_stroke_linejoin': attrs.get('stroke-linejoin'),
        'tag_counts': tags,
        'derived_paint_behavior': behavior,
        'counts': {
            'fill_currentColor_elements': current_fill,
            'stroke_currentColor_elements': current_stroke,
            'fixed_paint_elements': fixed_colors,
            'vector_effect_elements': vector_effects,
            'mask_elements': masks,
            'gradient_elements': gradients,
            'foreignObject_elements': foreign_objects,
        },
        'fill_values': sorted(fill_values),
        'stroke_values': sorted(stroke_values),
        'fixed_colors_or_paint_servers': sorted(colors),
    }


# ---------------------------------------------------------------- product icons
def parse_product_icons() -> tuple[list[dict[str, Any]], dict[str, Any]]:
    path = CLIENT / 'ui-primitives/src/icons/artwork.ts'
    src = path.read_text()
    body = src[src.index('export const ICON_ARTWORK = {'):]
    entries: dict[str, dict[str, Any]] = {}
    spans: dict[str, tuple[int, int]] = {}

    pat = re.compile(r"^\s*'([\w-]+)':\s*\{\s*size:\s*(\d+),(?:\s*aspect:\s*\[(\d+),\s*(\d+)\],)?\s*svg:\s*(?:strokeWidth|\(\))\s*=>\s*(`[^`]*`|'[^']*')\s*\},?$", re.M)
    for m in pat.finditer(body):
        name, size, aw, ah, svg = m.groups()
        template = svg[1:-1]
        regular = template.replace('${strokeWidth}', '1')
        medium = template.replace('${strokeWidth}', '1.3')
        entries[name] = {
            'glyph': name,
            'default_height_px': int(size),
            'aspect_ratio_width_height': [int(aw), int(ah)] if aw else [1, 1],
            'aspect_explicit': bool(aw),
            'svg_template_source': template,
            'regular_svg_exact': regular,
            'medium_svg_exact': medium,
            'conditional_geometry': False,
        }
        spans[name] = (m.start(), m.end())

    cond = re.compile(r"^\s*'([\w-]+)':\s*\{\s*size:\s*(\d+),\s*svg:\s*strokeWidth\s*=>\s*strokeWidth\s*===\s*ICON_MEDIUM_STROKE\s*\?\s*`([^`]*)`\s*:\s*`([^`]*)`\s*\},?$", re.M)
    for m in cond.finditer(body):
        name, size, med, reg = m.groups()
        entries[name] = {
            'glyph': name,
            'default_height_px': int(size),
            'aspect_ratio_width_height': [1, 1],
            'aspect_explicit': False,
            'svg_template_source': {'regular_template': reg, 'medium_template': med, 'condition': 'strokeWidth === ICON_MEDIUM_STROKE'},
            'regular_svg_exact': reg.replace('${strokeWidth}', '1'),
            'medium_svg_exact': med.replace('${strokeWidth}', '1.3'),
            'conditional_geometry': True,
        }
        spans[name] = (m.start(), m.end())

    declared = len(re.findall(r"^\s*'[\w-]+':\s*\{\s*size:", body, re.M))
    if len(entries) != declared:
        raise RuntimeError(f'parsed {len(entries)} of {declared} product icon entries')

    rows = []
    for name, entry in entries.items():
        start, end = spans[name]
        base_offset = src.index('export const ICON_ARTWORK = {')
        line = line_of(src, base_offset + start)
        regular = entry.pop('regular_svg_exact')
        medium = entry.pop('medium_svg_exact')
        aw, ah = entry['aspect_ratio_width_height']
        row = {
            **entry,
            'source': {'path': rel(path), 'line': line, 'symbol': f"ICON_ARTWORK['{name}']"},
            'weights': {
                'regular': {'stroke_width': 1, 'symbol_id': f'dsw-icon-{name}-regular', 'svg_exact': regular, 'svg_analysis': xml_attrs(regular)},
                'medium': {'stroke_width': 1.3, 'symbol_id': f'dsw-icon-{name}-medium', 'svg_exact': medium, 'svg_analysis': xml_attrs(medium)},
            },
            'rendering_contract': {
                'size_prop_meaning': 'rendered height in CSS px',
                'rendered_width_px_formula': f'size * {aw} / {ah}',
                'rendered_height_px_formula': 'size',
                'color_model': 'SVG uses currentColor where present; React renders through <use> in a document symbol sprite',
                'theme_override_key_format': 'dsw-icon-<glyph>-<regular|medium>',
            },
        }
        rows.append(row)
    rows.sort(key=lambda r: line_of(src, base_offset + spans[r['glyph']][0]))
    meta = {
        'source': {'path': rel(path), 'lines': {'ICON_REGULAR_STROKE': 9, 'ICON_MEDIUM_STROKE': 12, 'ICON_ARTWORK_start': 22, 'ICON_SYMBOLS': 158}},
        'facts': {
            'glyph_count': len(rows),
            'symbol_count': len(rows) * 2,
            'weights': {'regular': 1, 'medium': 1.3},
            'sprite_installation': 'packages/client/ui-theme/src/client/icon-sprite.ts lines 31-57 installs hidden SVG symbols and swaps theme replacements',
            'sprite_symbol_conversion': 'icon-sprite.ts lines 13-21 copies root attributes except width, height, xmlns, class, and aria-hidden, then moves all children into the symbol',
            'theme_replacement_validation': 'ui-theme/src/client/index.ts lines 515-543 requires a well-formed SVG-namespace svg root with viewBox, forbids style/script, and requires every element id to start with the symbol id plus hyphen',
            'use_site_rendering': 'packages/client/ui-primitives/src/icons/index.tsx lines 17-24 renders <svg><use href=#symbol>; width=(size*aspectW/aspectH), height=size',
        },
    }
    return rows, meta


def parse_icon_exports() -> list[dict[str, Any]]:
    path = CLIENT / 'ui-primitives/src/icons/index.tsx'
    src = path.read_text()
    rows = []
    for m in re.finditer(r"export const (Icon\w+) = productIcon\('([\w-]+)', '(regular|medium)'\)", src):
        rows.append({'component': m.group(1), 'glyph': m.group(2), 'weight': m.group(3), 'source': {'path': rel(path), 'line': line_of(src, m.start())}})
    for m in re.finditer(r"export const (IconAppsAddOutline(?:Regular|Medium)) = appsAddIcon\('(regular|medium)'\)", src):
        rows.append({'component': m.group(1), 'glyph': 'apps-add-outline or apps-add-compact-outline depending on compact prop', 'weight': m.group(2), 'source': {'path': rel(path), 'line': line_of(src, m.start())}, 'special_behavior': 'compact=true selects apps-add-compact-outline'})
    return rows


# --------------------------------------------------------------- code file icons
def object_line_entries(path: pathlib.Path, object_name: str) -> dict[str, tuple[str, int]]:
    src = path.read_text()
    start = src.index(f'export const {object_name}')
    out: dict[str, tuple[str, int]] = {}
    for m in re.finditer(r"^\s*'([^']+)':\s*('(?:[^'\\]|\\.)*'),?\s*$", src[start:], re.M):
        key = m.group(1)
        lit = m.group(2)[1:-1]
        out[key] = (lit, line_of(src, start + m.start()))
    return out


def parse_code_file_icons() -> dict[str, Any]:
    art_path = CLIENT / 'ui-primitives/src/code-file-icon-artwork.ts'
    type_path = CLIENT / 'ui-primitives/src/code-file-types.ts'
    entries = object_line_entries(art_path, 'CODE_FILE_ARTWORK')
    tsrc = type_path.read_text()
    types_match = re.search(r'export const CODE_FILE_TYPES = \[(.*?)\] as const', tsrc, re.S)
    types = re.findall(r"'([^']+)'", types_match.group(1)) if types_match else []
    missing = sorted(set(types) - set(entries))
    extra = sorted(set(entries) - set(types))
    rows = []
    for key in types:
        if key not in entries: continue
        artwork, line = entries[key]
        rows.append({
            'type': key,
            'default_height_width_px': 20,
            'viewBox': '0 0 20 20',
            'outer_svg_contract': 'CodeFileIcon creates width=size height=size viewBox 0 0 20 20 aria-hidden and injects inner artwork through dangerouslySetInnerHTML',
            'inner_svg_markup_exact': artwork,
            'instance_id_token': '__DSH_CODE_ICON_INSTANCE__',
            'source': {'path': rel(art_path), 'line': line, 'symbol': f"CODE_FILE_ARTWORK['{key}']"},
            'derived_paint_behavior': xml_attrs('<svg xmlns="http://www.w3.org/2000/svg">' + artwork + '</svg>'),
        })
    def table(name: str) -> dict[str, str]:
        i = tsrc.index(name)
        j = tsrc.index('}))', i)
        seg = tsrc[i:j]
        return dict(re.findall(r"'([^']+)':\s*'([^']+)'", seg))
    def pairs(name: str) -> list[list[str]]:
        i = tsrc.index(name)
        start = tsrc.index('= [', i) + 2
        j = tsrc.index('\n]', start)
        seg = tsrc[start:j]
        return [list(x) for x in re.findall(r"\['([^']+)',\s*'([^']+)'\]", seg)]
    return {
        'source': {'artwork_path': rel(art_path), 'types_path': rel(type_path), 'code_file_icon_component': 'packages/client/ui-primitives/src/CodeFileIcon.tsx lines 12-28'},
        'counts': {'declared_types': len(types), 'artwork_entries': len(entries), 'missing_artwork_for_types': missing, 'extra_artwork_keys': extra},
        'icons': rows,
        'classification': {
            'file_name_types': table('FILE_NAME_TYPES'),
            'file_name_prefix_types': pairs('FILE_NAME_PREFIX_TYPES'),
            'file_name_suffix_types': pairs('FILE_NAME_SUFFIX_TYPES'),
            'extension_types': table('EXTENSION_TYPES'),
            'priority_order_verified': 'exact basename, basename prefix, basename suffix, Flutter pubspec context for .dart, then extension; see classifyCodeFileType lines 322-340',
        },
    }


# -------------------------------------------------------------- inline SVG scan
def extract_svg_block(text: str, start: int) -> tuple[str, int] | None:
    tag_re = re.compile(r'<(/?)([A-Za-z][\w:-]*)(?:\s[^<>]*?)?(/?)>', re.S)
    depth = 0
    for m in tag_re.finditer(text, start):
        closing, tag, selfclose = m.group(1), m.group(2), m.group(3)
        if depth == 0 and (closing or tag != 'svg'):
            continue
        if closing:
            depth -= 1
            if tag == 'svg' and depth <= 0:
                return text[start:m.end()], m.end()
        elif selfclose or m.group(0).rstrip().endswith('/>'):
            if tag == 'svg' and depth == 0:
                return text[start:m.end()], m.end()
        else:
            depth += 1
    return None


def scan_inline_svgs() -> list[dict[str, Any]]:
    rows = []
    excluded = {
        'packages/client/ui-primitives/src/icons/artwork.ts',
        'packages/client/ui-primitives/src/code-file-icon-artwork.ts',
    }
    for dp, dn, fn in os.walk(CLIENT):
        dn[:] = [d for d in dn if d not in ('node_modules', 'lib', 'dist', 'tests')]
        for f in fn:
            if not f.endswith(('.tsx', '.ts')): continue
            path = pathlib.Path(dp) / f
            rp = rel(path)
            if rp in excluded: continue
            text = path.read_text(errors='ignore')
            pos = 0
            while True:
                start = text.find('<svg', pos)
                if start < 0: break
                got = extract_svg_block(text, start)
                if got is None: break
                block, end = got
                pos = end
                before = text[max(0, start - 700):start]
                owners = re.findall(r'export\s+(?:const|function)\s+([A-Za-z0-9_]+)', before)
                owner = owners[-1] if owners else pathlib.Path(rp).stem
                opening = block.split('>', 1)[0] + '>'
                attrs = dict(re.findall(r'([\w:-]+)=("[^"]*"|\'[^\']*\'|\{[^{}]*(?:\{[^{}]*\}[^{}]*)*\})', opening))
                fixed_colors = sorted(set(re.findall(r'#[0-9A-Fa-f]{3,8}\b', block)))
                rows.append({
                    'owner_component_or_scope': owner,
                    'source': {'path': rp, 'line': line_of(text, start)},
                    'opening_tag_exact': opening,
                    'root_attributes_raw': attrs,
                    'raw_svg_jsx_exact': block,
                    'derived': {
                        'uses_currentColor': 'currentColor' in block,
                        'uses_css_var_paint': bool(re.search(r'(?:fill|stroke)="var\(', block)),
                        'fixed_hex_colors': fixed_colors,
                        'uses_foreignObject': '<foreignObject' in block,
                        'uses_gradient': 'Gradient' in block,
                        'uses_mask': '<mask' in block or 'mask=' in block,
                        'vector_effect_non_scaling_stroke_count': block.count('non-scaling-stroke'),
                        'contains_nested_svg': block.count('<svg') > 1,
                    },
                })
    return rows


# -------------------------------------------------------------------- SVG files
def analyze_svg_file(path: pathlib.Path) -> dict[str, Any]:
    data = path.read_bytes()
    text = data.decode('utf-8', errors='replace')
    try:
        root = ET.fromstring(text)
        attrs = dict(root.attrib)
        parse_error = None
    except ET.ParseError as e:
        attrs = {}
        parse_error = str(e)
    colors = sorted(set(re.findall(r'#[0-9A-Fa-f]{3,8}\b', text)))
    return {
        'path': rel(path),
        'sha256': sha256(path),
        'bytes': len(data),
        'root_attributes': attrs,
        'width': attrs.get('width'),
        'height': attrs.get('height'),
        'viewBox': attrs.get('viewBox'),
        'parse_error': parse_error,
        'derived': {
            'uses_currentColor': 'currentColor' in text,
            'fixed_hex_colors': colors,
            'uses_gradient': 'Gradient' in text,
            'uses_mask': '<mask' in text,
            'uses_foreignObject': '<foreignObject' in text,
            'uses_css_variables': bool(re.search(r'var\(--', text)),
        },
    }


def svg_category(rp: str) -> tuple[str, str]:
    if '/tests/fixtures/' in rp: return 'test_fixture', 'not_product_ui'
    if '/docs/' in rp or '/skills/' in rp: return 'documentation_or_template_artwork', 'not_core_runtime_ui'
    if '/src/client/assets/' in rp: return 'client_runtime_asset', 'core_candidate'
    if rp.startswith('apps/web/public/'): return 'web_shell_asset', 'core_candidate'
    if rp.startswith('apps/desktop/resources/'): return 'desktop_shell_asset', 'core_candidate'
    if rp.startswith('apps/desktop/renderer/'): return 'desktop_renderer_asset', 'core_candidate'
    if rp.startswith('website/'): return 'website_asset', 'not_desktop_product_ui'
    if rp.endswith('/icon.svg') or rp.endswith('/fallback-icon.svg'): return 'plugin_or_package_metadata_icon', 'runtime_plugin_metadata_candidate'
    return 'other_repository_svg', 'review_required'


def scan_svg_assets() -> list[dict[str, Any]]:
    roots = [ORACLE / 'packages', ORACLE / 'apps/web/public', ORACLE / 'apps/desktop/resources', ORACLE / 'apps/desktop/renderer', ORACLE / 'website/public']
    rows = []
    seen = set()
    for root in roots:
        if not root.exists(): continue
        for dp, dn, fn in os.walk(root):
            dn[:] = [d for d in dn if d not in ('node_modules', 'lib', 'dist')]
            for f in fn:
                if not f.endswith('.svg'): continue
                p = pathlib.Path(dp) / f
                rp = rel(p)
                if rp in seen: continue
                seen.add(rp)
                row = analyze_svg_file(p)
                cat, relevance = svg_category(rp)
                row['category'] = cat
                row['gpui_relevance_inference'] = relevance
                rows.append(row)
    rows.sort(key=lambda r: r['path'])
    return rows


# ------------------------------------------------------------------------ fonts
def parse_brand_faces() -> list[dict[str, Any]]:
    path = CLIENT / 'ui-theme/src/styles/brand-font.css'
    text = path.read_text()
    rows = []
    for m in re.finditer(r'@font-face\s*\{(.*?)\}', text, re.S):
        body = m.group(1)
        def prop(name: str) -> str | None:
            mm = re.search(name + r'\s*:\s*([^;]+);', body)
            return mm.group(1).strip() if mm else None
        src = prop('src') or ''
        file_match = re.search(r'url\(\./([^\)]+)\)', src)
        fp = path.parent / file_match.group(1) if file_match else None
        rows.append({
            'family': (prop('font-family') or '').strip("'"),
            'style': prop('font-style'),
            'weight': int(prop('font-weight') or 0),
            'font_display': prop('font-display'),
            'format': 'woff2' if "format('woff2')" in src else None,
            'source': {'path': rel(path), 'line': line_of(text, m.start())},
            'file': {'path': rel(fp) if fp else None, 'sha256': sha256(fp) if fp and fp.exists() else None, 'bytes': fp.stat().st_size if fp and fp.exists() else None},
        })
    rows.sort(key=lambda r: r['weight'])
    return rows


def parse_katex_faces() -> dict[str, Any]:
    base = ORACLE / 'node_modules/.pnpm/katex@0.18.7/node_modules/katex/dist'
    css = base / 'katex.min.css'
    rows = []
    if css.exists():
        text = css.read_text()
        for m in re.finditer(r'@font-face\{(.*?)\}', text):
            body = m.group(1)
            def prop(name: str) -> str | None:
                mm = re.search(name + r'\s*:\s*([^;}]+)(?:;|$)', body)
                return mm.group(1).strip() if mm else None
            src = prop('src') or ''
            urls = re.findall(r'url\((?:\.\/)?fonts\/([^\)]+?)\)\s*format\((?:"|\')?(woff2|woff|truetype)(?:"|\')?\)', src)
            files = []
            for fn, fmt in urls:
                fp = base / 'fonts' / fn
                files.append({'file': fn, 'format': fmt, 'sha256': sha256(fp) if fp.exists() else None, 'bytes': fp.stat().st_size if fp.exists() else None})
            rows.append({'family': (prop('font-family') or '').strip('"'), 'style': prop('font-style'), 'weight': prop('font-weight'), 'declared_sources': files, 'woff2_selected_for_product_bundle': True})
    return {
        'dependency_evidence': [
            {'path': 'packages/client/ui-primitives/package.json line 34', 'fact': 'katex ^0.18.7'},
            {'path': 'packages/client/ui-primitives/src/markdown/MarkdownText.tsx line 25', 'fact': "imports katex/dist/katex.min.css"},
            {'path': 'apps/web/katex-fonts.ts lines 11-33', 'fact': 'Vite transform keeps only WOFF2 URL sources and fails the build if a face lacks one'},
        ],
        'installed_distribution_used_for_extraction': str(base),
        'faces': rows,
    }


def eval_px(expr: str | None, content: float = 14, code: float = 11) -> float | None:
    if expr is None: return None
    e = expr.strip()
    delta = content - 14
    secondary = min(content - 1, max(13, content - 2))
    sdelta = secondary - 13
    cdelta = code - 11
    m = re.fullmatch(r'(\d+(?:\.\d+)?)px', e)
    if m: return float(m.group(1))
    if e == 'var(--dsh-content-font-size, 14px)': return content
    if e == 'var(--dsh-content-font-size-secondary, 13px)': return secondary
    if e == 'var(--dsh-code-font-size, 11px)': return code
    m = re.fullmatch(r'calc\((\d+(?:\.\d+)?)px \+ var\(--dsh-content-font-delta\)\)', e)
    if m: return float(m.group(1)) + delta
    m = re.fullmatch(r'calc\((\d+(?:\.\d+)?)px \+ var\(--dsh-content-font-delta-secondary, 0px\)\)', e)
    if m: return float(m.group(1)) + sdelta
    m = re.fullmatch(r'calc\((\d+(?:\.\d+)?)px \+ var\(--dsh-code-font-delta\)\)', e)
    if m: return float(m.group(1)) + cdelta
    return None


def parse_typography_tokens() -> list[dict[str, Any]]:
    path = CLIENT / 'ui-theme/src/styles/gradient-shadow-text.css'
    rows_by_token: dict[str, dict[str, Any]] = {}
    for no, line in enumerate(path.read_text().splitlines(), 1):
        m = re.search(r'--(dsw-font-[\w-]+?)(?:-(font-family|font-weight|line-height|font-size|font-style))?:\s*([^;]+);', line)
        if not m: continue
        token, prop, value = m.groups()
        if token.startswith('dsw-font-family'): continue
        row = rows_by_token.setdefault(token, {'token': token, 'css_variable': '--' + token, 'source': {'path': rel(path), 'lines': []}, 'css_expressions': {}})
        row['source']['lines'].append(no)
        row['css_expressions']['shorthand' if prop is None else prop.replace('-', '_')] = value.strip()
    rows = []
    for row in rows_by_token.values():
        ex = row['css_expressions']
        if 'font_size' in ex or 'line_height' in ex:
            row['default_evaluated_px'] = {
                'content_font_size': 14, 'code_font_size': 11,
                'font_size': eval_px(ex.get('font_size')),
                'line_height': eval_px(ex.get('line_height')),
            }
        row['source']['first_line'] = min(row['source']['lines'])
        row['source']['last_line'] = max(row['source']['lines'])
        rows.append(row)
    rows.sort(key=lambda r: r['source']['first_line'])
    return rows


def css_without_comments_preserve_lines(text: str) -> str:
    def blank(match: re.Match[str]) -> str:
        return re.sub(r"[^\n]", " ", match.group(0))
    return re.sub(r"/\*.*?\*/", blank, text, flags=re.S)


def scan_font_css_usages() -> list[dict[str, Any]]:
    rows = []
    for dp, dn, fn in os.walk(CLIENT):
        dn[:] = [d for d in dn if d not in ('node_modules', 'lib', 'dist', 'tests')]
        for f in fn:
            if not f.endswith('.css'): continue
            p = pathlib.Path(dp) / f
            selector = None
            for no, line in enumerate(css_without_comments_preserve_lines(p.read_text()).splitlines(), 1):
                stripped = line.strip()
                if stripped.endswith('{') and not stripped.startswith('@'):
                    selector = stripped[:-1].strip()
                for mm in re.finditer(r'(?<!-)font(?:-(family|size|weight|style))?\s*:\s*([^;}]+)', line):
                    prop = 'font' if mm.group(1) is None else 'font-' + mm.group(1)
                    rows.append({'source': {'path': rel(p), 'line': no}, 'selector': selector, 'property': prop, 'value_exact': mm.group(2).strip(), 'line_exact': stripped})
    # Desktop renderer CSS is outside packages/client.
    desktop = ORACLE / 'apps/desktop/renderer'
    for p in sorted(desktop.glob('*.css')):
        selector = None
        for no, line in enumerate(css_without_comments_preserve_lines(p.read_text()).splitlines(), 1):
            stripped = line.strip()
            if stripped.endswith('{') and not stripped.startswith('@'):
                selector = stripped[:-1].strip()
            for mm in re.finditer(r'(?<!-)font(?:-(family|size|weight|style))?\s*:\s*([^;}]+)', line):
                prop = 'font' if mm.group(1) is None else 'font-' + mm.group(1)
                rows.append({'source': {'path': rel(p), 'line': no}, 'selector': selector, 'property': prop, 'value_exact': mm.group(2).strip(), 'line_exact': stripped})
    return rows


def build_font_tables() -> tuple[dict[str, Any], list[dict[str, Any]]]:
    brand = parse_brand_faces()
    typography = parse_typography_tokens()
    usages = scan_font_css_usages()
    katex = parse_katex_faces()
    weights = sorted({u['value_exact'] for u in usages if u['property'] == 'font-weight'} | {str(r['weight']) for r in brand})
    fonts = {
        'facts': {
            'text_stack_exact': ['-apple-system', 'BlinkMacSystemFont', 'Segoe UI', 'PingFang SC', 'Hiragino Sans GB', 'Microsoft YaHei', 'Helvetica Neue', 'Helvetica', 'Arial', 'sans-serif'],
            'text_stack_source': 'packages/client/ui-theme/src/styles/base.css lines 6-10',
            'brand_stack_exact': ['Montserrat'] + ['<text stack>'],
            'brand_stack_source': 'packages/client/ui-theme/src/styles/base.css line 10 and brand-font.css lines 2-24',
            'code_stack_exact': ['SF Mono', 'JetBrains Mono', 'Fira Code', 'Consolas', 'Liberation Mono', 'Menlo', 'Courier', 'PingFang SC', 'Microsoft YaHei'],
            'code_stack_source': 'packages/client/ui-theme/src/styles/base.css lines 11-13; comment lines 3-5 says bare monospace is deliberately omitted because Windows CJK falls back to SimSun',
            'terminal_stack_exact': ['ui-monospace', 'SFMono-Regular', 'Menlo', 'Consolas', 'monospace'],
            'terminal_stack_source': 'packages/client/ui-sidebar-terminal/src/client/terminal.tsx lines 184-189',
            'user_font_prepend_contract': 'body variables --dsh-font-family-text/code/terminal hold normalized user lists and are prepended to built-in stacks; empty means built-in only',
            'user_font_prepend_source': 'packages/client/ui-theme/src/styles/base.css lines 26-34; theme-settings.ts lines 71-89 and 149-169; terminal.tsx lines 184-189',
        },
        'font_size_settings': {
            'text': {'field': 'fontSize', 'css_variable': '--dsh-content-font-size', 'min': 10, 'max': 22, 'default': 14, 'integer_px': True},
            'code': {'field': 'codeFontSize', 'css_variable': '--dsh-code-font-size', 'min': 10, 'max': 16, 'default': 11, 'integer_px': True},
            'terminal': {'field': 'terminalFontSize', 'css_variable': '--dsh-terminal-font-size', 'min': 10, 'max': 20, 'default': 13, 'integer_px': True},
            'source': 'packages/client/ui-theme/src/theme-settings.ts lines 52-69',
        },
        'brand_font_faces': brand,
        'katex': katex,
        'typography_tokens': typography,
        'observed_font_weight_values_in_source_css': weights,
        'weight_note': 'design-platform.css lines 1-3 documents Figma weight 510 as normally rendered 500 because non-variable webfonts snap intermediate weights unpredictably; nevertheless exact source occurrences of 510 and 650 are preserved in font-usage-css.json',
        'platform_fallback_interpretation': {
            'browser_verified': 'CSS uses ordered font-family lists; unavailable families fall through to later families/generic keywords. User-supplied normalized lists precede built-ins.',
            'gpui_mapping_inference': 'GPUI needs an explicit first-available/native-family resolution because it does not inherit CSS font fallback semantics automatically. Preserve order and per-script fallback for CJK families.',
        },
    }
    return fonts, usages


# ------------------------------------------------------------- target comparison
def parse_target_icons() -> dict[str, dict[str, Any]]:
    path = TARGET / 'rust/crates/ui-prelude/src/generated/icons.rs'
    if not path.exists(): return {}
    text = path.read_text()
    rows = {}
    for m in re.finditer(r'IconArtwork \{(.*?)\n    \}', text, re.S):
        b = m.group(1)
        gm = re.search(r'glyph: "([^"]+)"', b)
        sm = re.search(r'size: (\d+)', b)
        am = re.search(r'aspect: (None|Some\(\((\d+), (\d+)\)\))', b)
        rm = re.search(r'regular: r##"(.*?)"##', b, re.S)
        mm = re.search(r'medium: r##"(.*?)"##', b, re.S)
        if gm and sm and rm and mm:
            rows[gm.group(1)] = {'size': int(sm.group(1)), 'aspect': am.group(1) if am else None, 'regular': rm.group(1), 'medium': mm.group(1)}
    return rows


def compare_target(product_rows: list[dict[str, Any]]) -> dict[str, Any]:
    target = parse_target_icons()
    mismatches = []
    oracle = {r['glyph']: r for r in product_rows}
    for glyph, row in oracle.items():
        t = target.get(glyph)
        if t is None:
            mismatches.append({'glyph': glyph, 'issue': 'missing_in_target'})
            continue
        expected_aspect = 'None' if not row['aspect_explicit'] else 'Some((%d, %d))' % tuple(row['aspect_ratio_width_height'])
        diffs = []
        if t['size'] != row['default_height_px']: diffs.append('size')
        if t['aspect'] != expected_aspect: diffs.append('aspect')
        if t['regular'] != row['weights']['regular']['svg_exact']: diffs.append('regular_svg')
        if t['medium'] != row['weights']['medium']['svg_exact']: diffs.append('medium_svg')
        if diffs: mismatches.append({'glyph': glyph, 'issue': 'field_mismatch', 'fields': diffs})
    for glyph in sorted(set(target) - set(oracle)):
        mismatches.append({'glyph': glyph, 'issue': 'extra_in_target'})
    font_hash_rows = []
    for weight, fn in [(300, 'montserrat-light.woff2'), (400, 'montserrat-regular.woff2'), (500, 'montserrat-medium.woff2')]:
        op = ORACLE / 'packages/client/ui-theme/src/styles' / fn
        tp = TARGET / 'packages/client/ui-theme/src/styles' / fn
        font_hash_rows.append({'weight': weight, 'oracle_path': rel(op), 'oracle_sha256': sha256(op), 'target_copy_sha256': sha256(tp) if tp.exists() else None, 'same_bytes': tp.exists() and sha256(tp) == sha256(op)})
    return {
        'scope': 'read-only comparison of oracle extraction against the current GPUI checkout; not a build or compile validation',
        'target_paths': ['rust/crates/ui-prelude/src/generated/icons.rs', 'rust/crates/ui-prelude/src/theme.rs', 'rust/crates/ui-prelude/src/assets.rs'],
        'product_icon_comparison': {'oracle_glyphs': len(oracle), 'target_rows': len(target), 'mismatch_count': len(mismatches), 'mismatches': mismatches},
        'brand_font_byte_comparison': font_hash_rows,
        'target_font_facts_readonly': {
            'theme_rs_lines_268_292': 'TEXT_FAMILY_STACK uses .SystemUIFont, Segoe UI, PingFang SC, Hiragino Sans GB, Microsoft YaHei, Helvetica Neue, Helvetica, Arial; CODE_FAMILY_STACK matches oracle order; BRAND_FAMILY is Montserrat',
            'theme_rs_lines_306_323': 'platform defaults currently choose .SystemUIFont/Segoe UI/Helvetica for text and SF Mono/Consolas/Liberation Mono for code',
            'theme_rs_lines_326_343': 'resolve_installed picks the first installed family from stacks; missing Montserrat falls back to selected text family',
            'gap_observed': 'the shown Typography struct has text/brand/code only; terminal family and terminal font size are not represented there, despite terminal.tsx oracle defaults',
        },
    }


def main() -> None:
    product_rows, product_meta = parse_product_icons()
    write_json('product-icons.json', {'metadata': product_meta, 'icons': product_rows})
    write_json('product-icon-component-exports.json', {'exports': parse_icon_exports(), 'note': 'Exact exported React component to glyph/weight mapping from icons/index.tsx'})
    write_json('code-file-icons.json', parse_code_file_icons())
    write_json('inline-svg-inventory.json', {'scope': 'production TypeScript/TSX under packages/client excluding tests and the two generated/catalogued central artwork tables', 'items': scan_inline_svgs()})
    write_json('svg-asset-inventory.json', {'scope': 'SVG files under packages, apps/web/public, apps/desktop resources/renderer, and website/public; node_modules and build output excluded', 'items': scan_svg_assets()})
    fonts, usages = build_font_tables()
    write_json('font-system.json', fonts)
    write_json('font-usage-css.json', {'scope': 'font declarations in production .css files under packages/client plus apps/desktop/renderer/*.css; tests/build output excluded', 'items': usages})
    write_json('gpui-target-comparison.json', compare_target(product_rows))
    print('wrote extraction tables', len(product_rows), 'product glyphs')


if __name__ == '__main__':
    main()
