#!/usr/bin/env python3
"""Validate the extracted font/icon tables in this directory.

This checks internal extraction consistency and reports (without failing) the
read-only GPUI target comparison. It does not compile either repository.
"""
import json
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent


def load(name):
    return json.loads((HERE / name).read_text())


def fail(errors, message):
    errors.append(message)


def main():
    errors = []
    product = load('product-icons.json')
    icons = product['icons']
    if len(icons) != 106:
        fail(errors, f'expected 106 product glyphs, got {len(icons)}')
    if len({x['glyph'] for x in icons}) != len(icons):
        fail(errors, 'duplicate product glyph keys')
    for row in icons:
        for weight, expected in [('regular', '1'), ('medium', '1.3')]:
            data = row['weights'][weight]
            if 'parse_error' in data['svg_analysis']:
                fail(errors, f"{row['glyph']} {weight}: SVG parse error {data['svg_analysis']['parse_error']}")
            root_sw = data['svg_analysis'].get('root_stroke_width')
            if root_sw is not None and root_sw != expected:
                fail(errors, f"{row['glyph']} {weight}: root stroke-width {root_sw} != {expected}")
        if row['aspect_explicit'] and row['aspect_ratio_width_height'] == [1, 1]:
            fail(errors, f"{row['glyph']}: explicit aspect unexpectedly square")

    code = load('code-file-icons.json')
    counts = code['counts']
    if counts['declared_types'] != 48 or counts['artwork_entries'] != 48 or counts['missing_artwork_for_types'] or counts['extra_artwork_keys']:
        fail(errors, f'code-file icon count mismatch: {counts}')

    assets = load('svg-asset-inventory.json')['items']
    bad_assets = [x['path'] for x in assets if x['parse_error']]
    if bad_assets:
        fail(errors, 'SVG asset parse errors: ' + ', '.join(bad_assets))

    fonts = load('font-system.json')
    if len(fonts['brand_font_faces']) != 3:
        fail(errors, 'expected 3 Montserrat faces')
    if [x['weight'] for x in fonts['brand_font_faces']] != [300, 400, 500]:
        fail(errors, 'Montserrat weights are not [300, 400, 500]')
    if len(fonts['typography_tokens']) != 30:
        fail(errors, f"expected 30 typography tokens, got {len(fonts['typography_tokens'])}")
    if len(fonts['katex']['faces']) != 20:
        fail(errors, f"expected 20 KaTeX faces, got {len(fonts['katex']['faces'])}")
    for face in fonts['katex']['faces']:
        if not any(x['format'] == 'woff2' and x['sha256'] for x in face['declared_sources']):
            fail(errors, f"KaTeX face {face['family']} lacks a hashed WOFF2 source")

    comparison = load('gpui-target-comparison.json')['product_icon_comparison']
    print(f"product glyphs: {len(icons)}; target rows: {comparison['target_rows']}; exact mismatches: {comparison['mismatch_count']}")
    print(f"svg assets: {len(assets)}; css font declarations: {len(load('font-usage-css.json')['items'])}")
    if errors:
        for error in errors:
            print('ERROR:', error, file=sys.stderr)
        return 1
    print('table validation passed')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
