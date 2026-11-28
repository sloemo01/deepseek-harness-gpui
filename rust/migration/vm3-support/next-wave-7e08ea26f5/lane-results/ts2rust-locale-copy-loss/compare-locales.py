import json,re,sys
from pathlib import Path

def parse_strings_at(text,i):
    vals=[]
    n=len(text)
    while len(vals)<4:
        while i<n and text[i].isspace(): i+=1
        if i>=n or text[i]!='"': raise ValueError(f'expected string at {i}: {text[i:i+80]!r}')
        start=i; i+=1; esc=False
        while i<n:
            c=text[i]
            if esc: esc=False
            elif c=='\\': esc=True
            elif c=='"': i+=1; break
            i+=1
        vals.append(json.loads(text[start:i]))
        while i<n and text[i].isspace(): i+=1
        if len(vals)<4:
            if text[i]!=',': raise ValueError(f'expected comma at {i}')
            i+=1
    return vals,i

def parse_generated(path):
    text=Path(path).read_text()
    pos=text.index('pub const MESSAGES')
    pos=text.index('= &[',pos)+4
    rows=[];i=pos;n=len(text)
    while i<n:
        while i<n and text[i].isspace():i+=1
        if i>=n or text[i]==']':break
        if text[i]!='(': raise ValueError(f'expected row at {i}: {text[i:i+100]!r}')
        i+=1
        vals,i=parse_strings_at(text,i)
        while i<n and text[i].isspace():i+=1
        if text[i]==',':
            i+=1
            while i<n and text[i].isspace():i+=1
        while i<n and text[i].isspace():i+=1
        if text[i]!=')': raise ValueError(f'expected close at {i}: {text[i:i+100]!r}')
        i+=1
        while i<n and text[i].isspace():i+=1
        if text[i]==',':i+=1
        rows.append(tuple(vals))
    nspos=text.index('pub const NAMESPACES')
    nsend=text.index('];',nspos)
    namespaces=re.findall(r'^\s*"((?:\\.|[^"\\])*)",?\s*$',text[nspos:nsend],re.M)
    return rows,namespaces

oracle=json.load(open('/tmp/oracle-locale-payload.json'))
orows=[tuple(x) for x in oracle['rows']]
for gen in sys.argv[1:]:
    rows,namespaces=parse_generated(gen)
    om={(n,l,k):m for n,l,k,m in orows}; gm={(n,l,k):m for n,l,k,m in rows}
    missing=sorted(set(om)-set(gm)); extra=sorted(set(gm)-set(om))
    changed=sorted(k for k in set(om)&set(gm) if om[k]!=gm[k])
    ons=set(oracle['namespaces']); gns=set(namespaces)
    print(json.dumps({
      'file':gen,'rows':len(rows),'unique_rows':len(gm),'namespaces':len(namespaces),
      'oracle_rows':len(orows),'oracle_namespaces':len(ons),
      'missing_rows':len(missing),'extra_rows':len(extra),'changed_rows':len(changed),
      'missing_namespaces':sorted(ons-gns),'extra_namespaces':sorted(gns-ons),
      'duplicate_rows':len(rows)-len(gm),
      'missing_examples':[list(x) for x in missing[:8]],
      'extra_examples':[list(x) for x in extra[:8]],
      'changed_examples':[{'row':list(k),'oracle':om[k],'generated':gm[k]} for k in changed[:8]],
    },ensure_ascii=False,indent=2))
