import re,json,sys
# Compare TS exported locale dictionaries (quoted or bare keys) with generated Rust pub const LANG tables.
def extract_block(src,name):
 m=re.search(r'export const %s\b'%name,src)
 if not m:return None
 i=src.index('{',m.end()); depth=0; j=i; instr=None; esc=False
 while j<len(src):
  c=src[j]
  if instr:
   if esc: esc=False
   elif c=='\\': esc=True
   elif c==instr: instr=None
  else:
   if c in "'\"`": instr=c
   elif c=='{': depth+=1
   elif c=='}':
    depth-=1
    if depth==0:return src[i+1:j]
  j+=1
 return None
def entries(body):
 d={}
 pat=re.compile(r"(?:'((?:[^'\\]|\\.)*)'|([A-Za-z_][A-Za-z0-9_]*))\s*:\s*('(?:[^'\\]|\\.)*'|\"(?:[^\"\\]|\\.)*\")\s*,?")
 for mm in pat.finditer(body):
  k=mm.group(1) if mm.group(1) is not None else mm.group(2); raw=mm.group(3); inner=raw[1:-1]
  d[k]=inner.replace('\\n','\n').replace("\\'","'").replace('\\"','"').replace('\\\\','\\')
 return d
def parse_ts(path):
 src=open(path,encoding='utf8').read();out={}
 for loc in ['zh','en','ja','es','fr','de','ru','pt']:
  b=extract_block(src,loc);out[loc]=entries(b) if b is not None else {}
 return out
def ru_unesc(s):
 s=re.sub(r'\\u\{([0-9a-fA-F]+)\}',lambda m:chr(int(m.group(1),16)),s)
 return s.replace('\\n','\n').replace('\\"','"').replace('\\\\','\\')
def parse_rs(path):
 src=open(path,encoding='utf8').read();out={}
 for mm in re.finditer(r'pub const (\w+): &\[\(&str, &str\)\] = &\[(.*?)\n\];',src,re.S):
  name=mm.group(1).lower();d={}
  for row in re.finditer(r'\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,?\s*\)',mm.group(2),re.S):d[row.group(1)]=ru_unesc(row.group(2))
  out[name]=d
 return out
ts=parse_ts(sys.argv[1]);rs=parse_rs(sys.argv[2]);prefix=sys.argv[3] if len(sys.argv)>3 else ''
report={};tot=0
for loc in ['zh','en','ja','es','fr','de','ru','pt']:
 t={k:v for k,v in ts.get(loc,{}).items() if k.startswith(prefix)};r={k:v for k,v in rs.get(loc,{}).items() if k.startswith(prefix)}
 diffs=[]
 for k in sorted(set(t)|set(r)):
  tv,rv=t.get(k),r.get(k)
  if tv is None:diffs.append({'key':k,'kind':'rust-only','rust':rv})
  elif rv is None:diffs.append({'key':k,'kind':'missing-in-rust','oracle':tv})
  elif tv!=rv:diffs.append({'key':k,'kind':'mismatch','oracle':tv,'rust':rv})
 report[loc]={'oracle_count':len(t),'rust_count':len(r),'diffs':diffs};tot+=len(diffs)
report['_total']=tot
print(json.dumps(report,ensure_ascii=False,indent=1))
