import re, json, pathlib, hashlib
art=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/workspace-rows-icons-visual')
oracle=(art/'oracle/packages/client/ui-primitives/src/icons/artwork.ts').read_text()
manifest=json.loads((art/'rust-icon-manifest.json').read_text())
entries={(e['glyph'],e['weight']):e for e in manifest['entries']}
glyphs=['folder-close','folder-open','triangle-right-fill','ellipsis-outline','new-chat-outline','pin-fill','pin-outline','archive-outline','unarchive-outline']
out={}
def subst(tmpl,sw):
    return tmpl.replace('${strokeWidth}', str(sw).rstrip('0').rstrip('.') if sw!=1 else '1')
for glyph in glyphs:
    m=re.search(r"^  '%s': \{ size: ([0-9.]+), svg: (?:strokeWidth => `([^`]+)`|\(\) => '([^']+)') \},"%re.escape(glyph), oracle, re.M)
    if not m:
        out[glyph]={'status':'oracle-parse-miss'}; continue
    size=float(m.group(1)); tmpl=m.group(2) or m.group(3)
    expected={'regular':subst(tmpl,1),'medium':subst(tmpl,1.3)}
    detail={'oracle_size':size}
    ok=True
    for weight,want in expected.items():
        path=art/f'rust-{glyph}-{weight}.svg'
        got=path.read_text() if path.exists() else None
        ent=entries.get((glyph,weight))
        same=(got==want or (got is not None and got.rstrip('\n')==want and got[len(got.rstrip('\n')):] in ('\n','\r\n')))
        ok = ok and same and ent is not None and float(ent.get('size',-1))==size and hashlib.sha256((want+'\n').encode()).hexdigest()==ent.get('sha256')
        detail[weight]={
            'byte_identical':got==want,'byte_identical_ignoring_single_file_trailing_newline':same,
            'sha256':hashlib.sha256((got or '').encode()).hexdigest() if got is not None else None,
            'manifest_size':ent.get('size') if ent else None,
            'manifest_sha256':ent.get('sha256') if ent else None,
        }
    detail['rust_size']=detail['regular']['manifest_size']
    detail['status']='pass' if ok else 'fail'
    out[glyph]=detail
print(json.dumps(out,indent=2))
(art/'icon-artwork-comparison.json').write_text(json.dumps(out,indent=2)+'\n')
(art/'icon-artwork-comparison.txt').write_text('\n'.join(f"{g}: {d['status']} size={d.get('oracle_size')} regular={d.get('regular',{}).get('byte_identical_ignoring_single_file_trailing_newline')} medium={d.get('medium',{}).get('byte_identical_ignoring_single_file_trailing_newline')}" for g,d in out.items())+'\n')
