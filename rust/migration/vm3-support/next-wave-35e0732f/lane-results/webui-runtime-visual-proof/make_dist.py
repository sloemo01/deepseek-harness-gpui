#!/usr/bin/env python3
"""Test-lane replication of dsh-web-build asset packaging for the fixed worktree."""
import os, shutil, subprocess, sys
from pathlib import Path

root = Path('/Users/devin/dsh9-lane-webui-runtime-visual-proof/rust')
wasm_input = Path('/tmp/dsh9-webui-runtime-visual-proof-target/wasm32-unknown-unknown/debug/dsh_client_web.wasm')
dist = Path('/tmp/dsh9-webui-fixed-dist')
bindgen = Path('/tmp/wasm-bindgen-bin/wasm-bindgen')

def digest(data: bytes) -> str:
    h = 0xcbf29ce484222325
    for b in data:
        h ^= b
        h = (h * 0x100000001b3) & 0xffffffffffffffff
    return f'{h:016x}'

if dist.exists():
    shutil.rmtree(dist)
dist.mkdir(parents=True)
staging = dist / '.wasm-bindgen-lane'
staging.mkdir()
subprocess.run([str(bindgen), '--target', 'web', '--out-dir', str(staging), str(wasm_input)], check=True)
glue_path = staging / 'dsh_client_web.js'
wasm_path = staging / 'dsh_client_web_bg.wasm'
wasm_bytes = wasm_path.read_bytes()
wasm_name = f'dsh_client_web_bg-{digest(wasm_bytes)}.wasm'
glue = glue_path.read_text()
assert 'dsh_client_web_bg.wasm' in glue
glue = glue.replace('dsh_client_web_bg.wasm', wasm_name)
assert '__wbg_init' in glue
glue += '\n__wbg_init();\n'
glue_name = f'dsh_client_web-{digest(glue.encode())}.js'

inputs = [
 'crates/client/ui-core/assets/theme/brand-font.css',
 'crates/client/web/assets/base.css',
 'crates/client/ui-core/assets/theme/base.css',
 'crates/client/ui-core/assets/theme/corner-shape.css',
 'crates/client/ui-core/assets/theme/design-platform.css',
 'crates/client/ui-core/assets/theme/focus.css',
 'crates/client/ui-core/assets/theme/onboarding.css',
 'crates/client/ui-core/assets/theme/scrollbar.css',
 'crates/client/ui-core/assets/theme/gradient-shadow-text.css',
 'crates/client/ui-core/assets/theme/shiki.css',
 'crates/client/ui-leptos/src/primitives/foundation.css',
 'crates/client/ui-leptos/src/shell/shell.css',
 'crates/client/web/src/browser_shell.css',
]
fonts=[]
for source_name in ['montserrat-light.woff2','montserrat-regular.woff2','montserrat-medium.woff2']:
    data=(root/'crates/client/ui-core/assets/theme'/source_name).read_bytes()
    stem=source_name.removesuffix('.woff2')
    fonts.append((source_name, f'{stem}-{digest(data)}.woff2', data))
css=''
for item in inputs:
    css += (root/item).read_text() + '\n'
for source_name, output_name, data in fonts:
    css = css.replace(f'url(./{source_name})', f'url(./{output_name})')
for source_name, output_name, data in fonts:
    assert source_name not in css, source_name
css_bytes=css.encode()
css_name=f'dsh_client_web-{digest(css_bytes)}.css'

(dist/wasm_name).write_bytes(wasm_bytes)
(dist/glue_name).write_text(glue)
(dist/css_name).write_bytes(css_bytes)
for source_name, output_name, data in fonts:
    (dist/output_name).write_bytes(data)
shutil.copyfile(root/'crates/client/ui-core/assets/theme/Montserrat-OFL.txt', dist/'Montserrat-OFL.txt')
for name in ['manifest.webmanifest','apple-touch-icon.png','icon-192.png','icon-512.png','icon-maskable-512.png','favicon.svg','favicon-dark.svg']:
    shutil.copyfile(root/'apps/web/assets'/name, dist/name)
for entry in staging.iterdir():
    if entry.name in {'dsh_client_web.js','dsh_client_web_bg.wasm'} or entry.name.endswith('.d.ts'):
        continue
    if entry.is_file(): shutil.copyfile(entry, dist/entry.name)
    elif entry.is_dir(): shutil.copytree(entry, dist/entry.name)
index=f'''<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <link rel="manifest" href="./manifest.webmanifest" />
    <link rel="apple-touch-icon" href="./apple-touch-icon.png" />
    <meta name="mobile-web-app-capable" content="yes" />
    <meta name="apple-mobile-web-app-title" content="DSH" />
    <link rel="icon" type="image/svg+xml" href="./favicon-dark.svg" media="(prefers-color-scheme: dark)" />
    <link rel="icon" type="image/svg+xml" href="./favicon.svg" media="(prefers-color-scheme: light)" />
    <title>DSH Local Build</title>
    <link rel="stylesheet" href="./{css_name}">
    <script type="module" src="./{glue_name}"></script>
  </head>
  <body>
    <div id="root"></div>
    <noscript>DeepSeek Harness requires WebAssembly.</noscript>
  </body>
</html>
'''
(dist/'index.html').write_text(index)
shutil.rmtree(staging)
print(dist)
print(glue_name)
print(wasm_name)
print(css_name)
