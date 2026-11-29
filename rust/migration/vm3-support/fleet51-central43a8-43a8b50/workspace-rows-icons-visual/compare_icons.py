import re, json, pathlib
art=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/workspace-rows-icons-visual')
oracle=(art/'oracle/packages/client/ui-primitives/src/icons/artwork.ts').read_text()
rust=(art/'rust-generated-icons.rs').read_text()
glyphs=['folder-close','folder-open','triangle-right-fill','ellipsis-outline','new-chat-outline','pin-fill','pin-outline','archive-outline','unarchive-outline']
out={}
for glyph in glyphs:
    # Oracle entries relevant to this lane are one-line template or string SVG factories.
    m=re.search(r"^  '%s': \{ size: ([0-9.]+), svg: (?:strokeWidth => `([^`]+)`|\(\) => '([^']+)') \},"%re.escape(glyph), oracle, re.M)
    if not m:
        out[glyph]={'status':'oracle-parse-miss'}; continue
    size=float(m.group(1)); tmpl=m.group(2) or m.group(3)
    def subst(sw):
        return tmpl.replace('${strokeWidth}', str(sw).rstrip('0').rstrip('.') if sw!=1 else '1')
    o_regular=subst(1); o_medium=subst(1.3)
    bm=re.search(r'glyph: "%s",\n\s+size: ([0-9.]+),\n\s+aspect: [^,]+,\n\s+regular: r##"(.*?)"##,\n\s+medium: r##"(.*?)"##,'%re.escape(glyph), rust)
    if not bm:
        out[glyph]={'status':'rust-parse-miss'}; continue
    rsize=float(bm.group(1)); rr=bm.group(2); rm=bm.group(3)
    out[glyph]={
      'status':'pass' if (rsize==size and rr==o_regular and rm==o_medium) else 'fail',
      'oracle_size':size,'rust_size':rsize,
      'regular_byte_identical':rr==o_regular,
      'medium_byte_identical':rm==o_medium,
    }
print(json.dumps(out,indent=2))
(art/'icon-artwork-comparison.json').write_text(json.dumps(out,indent=2)+'\n')
