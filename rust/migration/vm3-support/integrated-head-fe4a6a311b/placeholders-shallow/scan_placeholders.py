#!/usr/bin/env python3
"""Static placeholder/shallow-implementation inventory for integrated head fe4a6a311b.
Read-only scanner; emits JSON/CSV evidence in this artifact directory.
"""
import os,re,json,csv,hashlib,collections
from pathlib import Path

REWRITE=Path('/Users/devin/dsh-integrated-audit-fe4a6a311b')
RUST=REWRITE/'rust'
ORACLE=Path('/Users/devin/repos/deepseek-harness')
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/integrated-head-fe4a6a311b/placeholders-shallow')

def strip_comments(s):
    # Preserve newlines; blank out line/block comments while keeping strings intact enough for structural scanning.
    out=[]; i=0; n=len(s); state='code'; block_depth=0
    while i<n:
        c=s[i]; nxt=s[i+1] if i+1<n else ''
        if state=='code':
            if c=='/' and nxt=='/':
                state='line'; out.append(' '); out.append(' '); i+=2; continue
            if c=='/' and nxt=='*':
                state='block'; block_depth=1; out.append(' '); out.append(' '); i+=2; continue
            if c=='"':
                state='string'; out.append(c); i+=1; continue
            if c=="'":
                # Rust lifetimes make apostrophes ambiguous; only treat as char literal when likely closed soon.
                if i+2<n and s[i+2]=="'":
                    state='char'; out.append(c); i+=1; continue
                out.append(c); i+=1; continue
            out.append(c); i+=1; continue
        if state=='line':
            if c=='\n': state='code'; out.append('\n')
            else: out.append(' ')
            i+=1; continue
        if state=='block':
            if c=='/' and nxt=='*': block_depth+=1; out.extend('  '); i+=2; continue
            if c=='*' and nxt=='/':
                block_depth-=1; out.extend('  '); i+=2
                if block_depth==0: state='code'
                continue
            out.append('\n' if c=='\n' else ' '); i+=1; continue
        if state=='string':
            out.append(c)
            if c=='\\' and i+1<n: out.append(s[i+1]); i+=2; continue
            if c=='"': state='code'
            i+=1; continue
        if state=='char':
            out.append(c)
            if c=='\\' and i+1<n: out.append(s[i+1]); i+=2; continue
            if c=="'": state='code'
            i+=1; continue
    return ''.join(out)

def remove_cfg_test(code):
    # Good enough for this codebase: inline unit tests are terminal #[cfg(test)] mod tests blocks.
    idx=code.find('#[cfg(test)]')
    return code[:idx] if idx>=0 else code

def line_no(s,pos): return s.count('\n',0,pos)+1

def find_matching(s,start):
    depth=0; i=start; n=len(s); state='code'
    while i<n:
        c=s[i]; nxt=s[i+1] if i+1<n else ''
        if state=='code':
            if c=='/' and nxt=='/': state='line'; i+=2; continue
            if c=='/' and nxt=='*': state='block'; i+=2; continue
            if c=='"': state='string'; i+=1; continue
            if c=='{': depth+=1
            elif c=='}':
                depth-=1
                if depth==0: return i
            i+=1; continue
        if state=='line':
            if c=='\n': state='code'
            i+=1; continue
        if state=='block':
            if c=='*' and nxt=='/': state='code'; i+=2; continue
            i+=1; continue
        if state=='string':
            if c=='\\': i+=2; continue
            if c=='"': state='code'
            i+=1; continue
    return -1

def extract_functions(src):
    # Finds free functions and impl methods syntactically. This is an audit heuristic, not a Rust parser.
    res=[]
    for m in re.finditer(r'(?m)(?:^|\s)(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)\s*(?:<[^>{]*>)?\s*\(([^)]*)\)',src):
        name=m.group(1); params=m.group(2)
        brace=src.find('{',m.end())
        semi=src.find(';',m.end())
        if brace<0 or (semi>=0 and semi<brace):
            res.append({'name':name,'line':line_no(src,m.start()),'kind':'declaration','body':'','params':params})
            continue
        end=find_matching(src,brace)
        if end<0: continue
        body=src[brace+1:end]
        res.append({'name':name,'line':line_no(src,m.start()),'kind':'body','body':body,'params':params})
    return res

def normalize_body(body):
    x=strip_comments(body)
    x=re.sub(r'/\*.*?\*/',' ',x,flags=re.S)
    x=re.sub(r'\s+','',x)
    return x

def body_echo_kind(fn):
    b=normalize_body(fn['body'])
    if not b: return 'empty-body'
    if 'unimplemented!' in b or 'todo!' in b: return 'explicit-unimplemented'
    # Strip common trailing semicolon/return.
    core=b[:-1] if b.endswith(';') else b
    if core.startswith('return') and core.endswith(';'): core=core[6:-1]
    simple={'Default::default()','std::default::Default::default()','None','Vec::new()','vec![]','String::new()','false','true','0','()','Ok(())','Ok(None)','Ok(Default::default())','Ok(Vec::new())','Ok(String::new())','serde_json::Value::Null','Value::Null','json!({})','json!([])'}
    if core in simple: return 'constant-default-return'
    # Direct echo of one parameter or state.clone()
    params=[]
    for part in fn.get('params','').split(','):
        part=part.strip()
        if not part or part=='&self' or part=='self' or part=='&mut self': continue
        mm=re.match(r'(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*:',part)
        if mm: params.append(mm.group(1))
    if core in params or core.endswith('.clone()') and core[:-8] in params: return 'parameter-echo'
    if core in {'state','state.clone()','input','input.clone()','value','value.clone()'}: return 'parameter-echo'
    return None

def code_metrics(src, separate_test_file=False):
    no_comments=strip_comments(src)
    prod=no_comments if separate_test_file else remove_cfg_test(no_comments)
    lines=prod.splitlines()
    nonblank=sum(1 for l in lines if l.strip())
    attrs=sum(1 for l in lines if l.strip().startswith('#'))
    effective=sum(1 for l in lines if l.strip() and not l.strip().startswith('#'))
    item_patterns={
      'fn':r'\bfn\s+[A-Za-z_]','struct':r'\bstruct\s+[A-Za-z_]','enum':r'\benum\s+[A-Za-z_]',
      'trait':r'\btrait\s+[A-Za-z_]','impl':r'\bimpl(?:<[^>]*>)?\s+','const':r'\bconst\s+[A-Za-z_]',
      'static':r'\bstatic\s+[A-Za-z_]','type':r'\btype\s+[A-Za-z_]','mod':r'\bmod\s+[A-Za-z_]',
      'pub_use':r'\bpub\s+use\s+','use':r'\buse\s+'
    }
    counts={k:len(re.findall(p,prod)) for k,p in item_patterns.items()}
    local_defs=sum(counts[k] for k in ['fn','struct','enum','trait','impl','const','static','type'])
    fns=[] if separate_test_file else extract_functions(src)
    echo=[]
    for f in fns:
        if f['kind']=='body':
            ek=body_echo_kind(f)
            if ek:
                ff={k:v for k,v in f.items() if k!='body'}; ff['echoKind']=ek; echo.append(ff)
    if effective==0: cls='truly-empty-comment-only'
    elif local_defs==0 and counts['pub_use']>0: cls='facade-reexport-only'
    elif local_defs==0 and counts['mod']>0: cls='module-wiring-only'
    elif counts['fn']==0 and local_defs>0: cls='type-constant-only'
    else: cls='substantive-or-mixed'
    return {'production_code_lines':effective,'raw_lines':src.count('\n')+1,'item_counts':counts,'local_definition_count':local_defs,'functions':fns,'echo_functions':echo,'classification':cls}

def owner_crate(rel):
    parts=Path(rel).parts
    if parts[0]=='crates': return '/'.join(parts[:3])
    if parts[0]=='apps': return '/'.join(parts[:2])
    return parts[0]

def unit_of(rel):
    m=re.search(r'/units/(u[0-9a-z]+)(?:/|$)',rel)
    return m.group(1) if m else None

def oracle_paths_in(src):
    vals=re.findall(r'(?:`((?:packages|apps|python|vendor|scripts)/[^`\s]+?\.(?:ts|tsx|yml|yaml|json|js|mjs))`)',src)
    # also manifest paths are separately available; dedupe preserving order
    out=[]
    for v in vals:
        if v not in out: out.append(v)
    return out

# Gather production rust files (exclude migration evidence/tools; include crates+apps only)
files=[]
for base in ['crates','apps']:
    for p in sorted((RUST/base).rglob('*.rs')):
        rel=str(p.relative_to(RUST))
        src=p.read_text(errors='replace')
        separate_test=p.name in {'tests.rs','test.rs'} or '/tests/' in rel
        met=code_metrics(src,separate_test)
        clean=strip_comments(src)
        normalized=re.sub(r'\s+','',strip_comments(src))
        files.append({
          'path':rel,'crate':owner_crate(rel),'unit':unit_of(rel),'bytes':len(src),'rawLines':met['raw_lines'],
          'productionCodeLines':met['production_code_lines'],'classification':met['classification'],
          'itemCounts':met['item_counts'],'localDefinitionCount':met['local_definition_count'],
          'functionCount':len([f for f in met['functions'] if f['kind']=='body']),
          'echoFunctions':met['echo_functions'],'oraclePaths':oracle_paths_in(src),
          'placeholderPhrases':bool(re.search(r'generated placeholders|still a placeholder|migration evidence rather than compiling|intentionally remains empty|narrower duplicate',src,re.I)),
          'crossLaneFacade':bool(re.search(r'cross-lane facade|CROSS-LANE FACADE',src)),
          'compatibilityProjection':bool(re.search(r'compatibility projection',src,re.I)),
          'explicitNotImplemented':bool(re.search(r'not implemented|unimplemented!|todo!',src,re.I)),
          'normHash':hashlib.sha256(normalized.encode()).hexdigest(),'normalizedLength':len(normalized),
        })

# Unit aggregate
units={}
for f in files:
    if not f['unit']: continue
    key=(f['crate'],f['unit'])
    u=units.setdefault(key,{'crate':f['crate'],'unit':f['unit'],'files':[],'productionCodeLines':0,'rawLines':0,'functionCount':0,'echoFunctionCount':0,'classifications':collections.Counter(),'placeholderPhraseFiles':[],'crossLaneFacadeFiles':[],'oraclePaths':[]})
    u['files'].append(f['path']);u['productionCodeLines']+=f['productionCodeLines'];u['rawLines']+=f['rawLines'];u['functionCount']+=f['functionCount'];u['echoFunctionCount']+=len(f['echoFunctions']);u['classifications'][f['classification']]+=1
    if f['placeholderPhrases']:u['placeholderPhraseFiles'].append(f['path'])
    if f['crossLaneFacade']:u['crossLaneFacadeFiles'].append(f['path'])
    for op in f['oraclePaths']:
      if op not in u['oraclePaths']:u['oraclePaths'].append(op)

# Manifest mapping and oracle loc
manifest=json.loads((RUST/'migration/manifest.json').read_text())
unit_manifest={}
for u in manifest['units']:
  arr=[]
  for pkg in u['packages']:
    scope=pkg.get('target_scope','')
    m=re.search(r'rust/(.*?)/src/units/(u[0-9a-z]+)$',scope)
    key=(m.group(1),m.group(2)) if m else None
    arr.append({'unitId':u['id'],'key':key,'source':pkg.get('source'),'loc':pkg.get('loc',0),'files':pkg.get('files',[]),'targetScope':scope})
    if key:
      unit_manifest.setdefault(key,{'oracleLoc':0,'oracleFiles':[],'manifestUnit':u['id'],'sources':[]})
      unit_manifest[key]['oracleLoc']+=pkg.get('loc',0)
      unit_manifest[key]['sources'].append(pkg.get('source'))
      for x in pkg.get('files',[]):
        if x['path'] not in [y['path'] for y in unit_manifest[key]['oracleFiles']]: unit_manifest[key]['oracleFiles'].append(x)

unit_rows=[]
for key,u in units.items():
    mm=unit_manifest.get(key,{})
    oracle_loc=mm.get('oracleLoc')
    ratio=(u['productionCodeLines']/oracle_loc) if oracle_loc else None
    row={**{k:v for k,v in u.items() if k!='classifications'},'classifications':dict(u['classifications']),'oracleManifestLoc':oracle_loc,'oracleManifestFiles':[x['path'] for x in mm.get('oracleFiles',[])],'manifestUnit':mm.get('manifestUnit'),'rustPerOracleLocRatio':ratio}
    unit_rows.append(row)
unit_rows.sort(key=lambda r:(999 if r['rustPerOracleLocRatio'] is None else r['rustPerOracleLocRatio'],r['productionCodeLines']))

# Duplicate hashes: exact normalized whole-file copies, only nonzero implementation-ish files
hashgroups=collections.defaultdict(list)
for f in files:
  if f['normalizedLength']>100 and not f['path'].endswith('/tests.rs'):
    hashgroups[f['normHash']].append(f['path'])
dupgroups=[v for v in hashgroups.values() if len(v)>1]

# Function-body duplicate groups for nontrivial normalized bodies (possible repeated echo/default implementations)
fngroups=collections.defaultdict(list)
for f in files:
  p=RUST/f['path']; src=p.read_text(errors='replace')
  for fn in extract_functions(src):
    if fn['kind']!='body': continue
    nb=normalize_body(fn['body'])
    if len(nb)>=40:
      fngroups[hashlib.sha256(nb.encode()).hexdigest()].append({'path':f['path'],'name':fn['name'],'line':fn['line'],'normalizedLength':len(nb)})
fn_dupgroups=[v for v in fngroups.values() if len({x['path'] for x in v})>1]

# Write evidence
(OUT/'file-inventory.json').write_text(json.dumps(files,indent=2))
with (OUT/'file-inventory.csv').open('w',newline='') as fp:
  w=csv.writer(fp);w.writerow(['path','crate','unit','classification','productionCodeLines','rawLines','functionCount','echoFunctionCount','crossLaneFacade','placeholderPhrases','compatibilityProjection','oraclePaths'])
  for f in files:w.writerow([f['path'],f['crate'],f['unit'],f['classification'],f['productionCodeLines'],f['rawLines'],f['functionCount'],len(f['echoFunctions']),f['crossLaneFacade'],f['placeholderPhrases'],f['compatibilityProjection'],';'.join(f['oraclePaths'])])
(OUT/'unit-inventory.json').write_text(json.dumps(unit_rows,indent=2))
with (OUT/'unit-inventory.csv').open('w',newline='') as fp:
  w=csv.writer(fp);w.writerow(['crate','unit','manifestUnit','productionCodeLines','oracleManifestLoc','rustPerOracleLocRatio','fileCount','functionCount','echoFunctionCount','placeholderFiles','crossLaneFacadeFiles','oracleManifestFiles'])
  for u in unit_rows:w.writerow([u['crate'],u['unit'],u.get('manifestUnit'),u['productionCodeLines'],u.get('oracleManifestLoc'),u.get('rustPerOracleLocRatio'),len(u['files']),u['functionCount'],u['echoFunctionCount'],';'.join(u['placeholderPhraseFiles']),';'.join(u['crossLaneFacadeFiles']),';'.join(u.get('oracleManifestFiles',[]))])
(OUT/'duplicate-file-groups.json').write_text(json.dumps(dupgroups,indent=2))
(OUT/'duplicate-function-groups.json').write_text(json.dumps(fn_dupgroups,indent=2))
summary={
 'rustFiles':len(files),'rustUnits':len(unit_rows),
 'classifications':dict(collections.Counter(f['classification'] for f in files)),
 'filesWithEchoFunctions':sum(1 for f in files if f['echoFunctions']),
 'echoFunctionCount':sum(len(f['echoFunctions']) for f in files),
 'crossLaneFacadeFiles':sum(1 for f in files if f['crossLaneFacade']),
 'placeholderPhraseFiles':sum(1 for f in files if f['placeholderPhrases']),
 'compatibilityProjectionFiles':sum(1 for f in files if f['compatibilityProjection']),
 'exactDuplicateFileGroups':len(dupgroups),'exactDuplicateFiles':sum(len(x) for x in dupgroups),
 'duplicateFunctionGroups':len(fn_dupgroups),'duplicateFunctionInstances':sum(len(x) for x in fn_dupgroups),
 'unitsWithManifestLoc':sum(1 for u in unit_rows if u.get('oracleManifestLoc')),
 'unitsRatioUnderPoint2':sum(1 for u in unit_rows if u.get('rustPerOracleLocRatio') is not None and u['rustPerOracleLocRatio']<0.2),
 'unitsRatioUnderPoint35':sum(1 for u in unit_rows if u.get('rustPerOracleLocRatio') is not None and u['rustPerOracleLocRatio']<0.35),
}
(OUT/'scan-summary.json').write_text(json.dumps(summary,indent=2))
print(json.dumps(summary,indent=2))
print('\nLowest ratios:')
for u in unit_rows[:60]:
 print(f"{u['rustPerOracleLocRatio'] if u['rustPerOracleLocRatio'] is not None else -1:.2f} rust={u['productionCodeLines']:4} oracle={u.get('oracleManifestLoc')} {u['crate']} {u['unit']} files={len(u['files'])}")
