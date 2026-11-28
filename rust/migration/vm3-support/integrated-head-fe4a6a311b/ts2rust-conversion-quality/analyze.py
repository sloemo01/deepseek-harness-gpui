import json, os, re, csv
from pathlib import Path
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/integrated-head-fe4a6a311b/ts2rust-conversion-quality')
RROOT=Path('/Users/devin/dsh-integrated-audit-fe4a6a311b')
idx=json.load(open(ART/'unit-index.json'))

def snake(value):
    s=re.sub(r'([a-z0-9])([A-Z])',r'\1_\2',value)
    s=re.sub(r'[^A-Za-z0-9]+','_',s).strip('_').lower()
    return s or 'value'

def constcase(value):
    return snake(value).upper()

def strip_comments(src):
    # Remove line and block comments well enough for declaration scanning; preserve newlines.
    src=re.sub(r'//[^\n]*','',src)
    src=re.sub(r'/\*.*?\*/','',src,flags=re.S)
    return src

def rust_files(scope):
    p=RROOT/scope
    return sorted(p.glob('*.rs')) if p.exists() else []

def load_rust(scopes):
    out=[]; concat=''
    for scope in scopes:
        for f in rust_files(scope):
            raw=f.read_text()
            code=strip_comments(raw)
            rel=str(f.relative_to(RROOT))
            out.append({'path':rel,'raw':raw,'code':code})
            concat += '\n' + code
    return out,concat

def variants(name,kind):
    vs={name,snake(name)}
    if kind in ('FunctionDeclaration','MethodDeclaration','GetAccessor','SetAccessor','Constructor','VariableDeclaration'):
        vs.add(snake(name))
    if kind in ('ClassDeclaration','InterfaceDeclaration','TypeAliasDeclaration','EnumDeclaration'):
        vs.add(name)
    if name.isupper() or kind=='VariableDeclaration': vs.add(constcase(name))
    return [v for v in vs if v]

def decl_present(name,kind,code):
    # declaration-oriented matching, avoiding documentation-only mentions.
    for v in variants(name,kind):
        vv=re.escape(v)
        pats=[]
        if kind in ('ClassDeclaration','InterfaceDeclaration','TypeAliasDeclaration','EnumDeclaration'):
            pats=[rf'\b(?:pub\s+)?(?:struct|enum|trait|type)\s+{vv}\b']
        elif kind=='VariableDeclaration':
            pats=[rf'\b(?:pub\s+)?(?:const|static)\s+{re.escape(constcase(name))}\b',rf'\b(?:pub\s+)?fn\s+{re.escape(snake(name))}\b']
        else:
            pats=[rf'\b(?:pub\s+)?(?:async\s+)?fn\s+{vv}\b']
        if any(re.search(p,code) for p in pats): return True,v
    # trait/type implementations sometimes use exact type names even if type aliases are imported
    if kind in ('ClassDeclaration','InterfaceDeclaration','TypeAliasDeclaration','EnumDeclaration') and re.search(rf'\b{re.escape(name)}\b',code):
        return True,name
    return False,None

def parse_reexports(decl):
    clause=decl.get('exportClause') or ''
    if not clause.startswith('{'): return []
    body=clause.strip('{}')
    result=[]
    for part in body.split(','):
        part=part.strip()
        if not part: continue
        part=re.sub(r'^type\s+','',part)
        # export { x as y }; local name before as, public after as
        bits=re.split(r'\s+as\s+',part)
        public=bits[-1].strip()
        if public: result.append(public)
    return result

def inventory(ir):
    files=[]; exports={}; decls=[]; jsx=[]
    for f in ir['files']:
        for d in f['declarations']:
            dd=dict(d); dd['file']=f['path']; decls.append(dd)
            if d.get('exported') and d.get('name'):
                exports[d['name']]={'name':d['name'],'kind':d['kind'],'file':f['path'],'reexport':False}
            if d['kind']=='ExportDeclaration':
                for name in parse_reexports(d):
                    exports.setdefault(name,{'name':name,'kind':'ReExport','file':f['path'],'reexport':True})
        for j in f.get('jsxRoots',[]):
            jj=dict(j); jj['file']=f['path']; jsx.append(jj)
        files.append(f['path'])
    funcs=[]
    classes=[]
    types=[]
    for d in decls:
        if d['kind']=='FunctionDeclaration' and d.get('name'):
            funcs.append({'name':d['name'],'kind':'function','file':d['file'],'exported':bool(d.get('exported')),'methods':[]})
        elif d['kind']=='VariableStatement':
            for v in d.get('variables') or []:
                if v.get('callable'):
                    funcs.append({'name':v['name'],'kind':'variable-callable','file':d['file'],'exported':bool(d.get('exported')),'methods':[]})
        elif d['kind']=='ClassDeclaration' and d.get('name'):
            methods=[]
            for m in d.get('members') or []:
                if m.get('kind') in ('MethodDeclaration','GetAccessor','SetAccessor','Constructor') and m.get('name'):
                    methods.append(m['name'])
            classes.append({'name':d['name'],'file':d['file'],'exported':bool(d.get('exported')),'methods':methods,'memberCount':len(d.get('members') or [])})
        elif d['kind'] in ('InterfaceDeclaration','TypeAliasDeclaration','EnumDeclaration') and d.get('name'):
            types.append({'name':d['name'],'kind':d['kind'],'file':d['file'],'exported':bool(d.get('exported'))})
    return {'files':files,'exports':exports,'decls':decls,'functions':funcs,'classes':classes,'types':types,'jsx':jsx}

def jsx_sig(node):
    if not isinstance(node,dict): return ''
    tag=node.get('tag','fragment' if node.get('type')=='fragment' else node.get('type','?'))
    children=''.join(jsx_sig(c) for c in node.get('children') or [])
    return f'<{tag}>{children}</{tag}>'

rows=[]; details={}
for u,x in sorted(idx.items()):
    ir=json.load(open(ART/x['ir']))
    inv=inventory(ir)
    files,code=load_rust(x['rustScopes'])
    missing_exports=[]; present_exports=[]
    for name,e in sorted(inv['exports'].items()):
        kind=e['kind'] if e['kind']!='ReExport' else 'FunctionDeclaration'
        ok,v=decl_present(name,kind,code)
        (present_exports if ok else missing_exports).append({'name':name,'kind':e['kind'],'file':e['file'],'matched':v,'reexport':e['reexport']})
    missing_functions=[]; present_functions=[]
    for f in inv['functions']:
        ok,v=decl_present(f['name'],'FunctionDeclaration',code)
        rec=dict(f); rec['matched']=v
        (present_functions if ok else missing_functions).append(rec)
    class_rows=[]
    for c in inv['classes']:
        ok,v=decl_present(c['name'],'ClassDeclaration',code)
        meth_missing=[]; meth_present=[]
        for m in c['methods']:
            if m=='constructor': continue
            mok,mv=decl_present(m,'MethodDeclaration',code)
            (meth_present if mok else meth_missing).append(m)
        class_rows.append({**c,'present':ok,'matched':v,'missingMethods':meth_missing,'presentMethods':meth_present})
    type_rows=[]
    for t in inv['types']:
        ok,v=decl_present(t['name'],t['kind'],code)
        type_rows.append({**t,'present':ok,'matched':v})
    todos=[]
    for rf in files:
        for n,line in enumerate(rf['raw'].splitlines(),1):
            if re.search(r'\b(todo!|unimplemented!|panic!\s*\(\s*"not implemented)',line):
                todos.append({'path':rf['path'],'line':n,'text':line.strip()})
    value_lines=[]
    for rf in files:
        for n,line in enumerate(rf['raw'].splitlines(),1):
            if 'serde_json::Value' in line or re.search(r'\bValue\b',line) and 'serde_json' in line:
                value_lines.append({'path':rf['path'],'line':n,'text':line.strip()})
    jsx_tags=[]
    for j in inv['jsx']:
        jsx_tags.append({'file':j['file'],'rootTag':j.get('tag') or j.get('type'),'signature':jsx_sig(j)[:300]})
    # rough JSX translation evidence: component/tag names or GPUI render tree constructors in rust
    jsx_missing=[]
    for j in jsx_tags:
        tag=j['rootTag']
        base=tag.split('.')[-1] if tag else tag
        if base and base[0].isupper() and not re.search(rf'\b{re.escape(base)}\b',code):
            jsx_missing.append(j)
    stats={
      'oracleFileCount':len(inv['files']),
      'rustFileCount':len(files),
      'exportCount':len(inv['exports']),
      'coveredExportCount':len(present_exports),
      'missingExportCount':len(missing_exports),
      'functionCount':len(inv['functions']),
      'coveredFunctionCount':len(present_functions),
      'missingFunctionCount':len(missing_functions),
      'classCount':len(inv['classes']),
      'coveredClassCount':sum(1 for c in class_rows if c['present']),
      'typeCount':len(inv['types']),
      'coveredTypeCount':sum(1 for t in type_rows if t['present']),
      'jsxRootCount':len(inv['jsx']),
      'jsxMissingComponentRootCount':len(jsx_missing),
      'todoCount':len(todos),
      'serdeValueLineCount':len(value_lines),
    }
    details[u]={'area':x['area'],'stats':stats,'rustScopes':x['rustScopes'],'oracleFiles':inv['files'],
      'missingExports':missing_exports,'presentExports':present_exports,
      'missingFunctions':missing_functions,'presentFunctions':present_functions,
      'classes':class_rows,'types':type_rows,'jsx':jsx_tags,'jsxMissingComponents':jsx_missing,
      'todos':todos,'serdeValueLines':value_lines[:500]}
    rows.append({'unit':u,'area':x['area'],**stats})
json.dump(details,open(ART/'coverage-details.json','w'),indent=2)
with open(ART/'coverage-summary.csv','w',newline='') as fh:
    w=csv.DictWriter(fh,fieldnames=list(rows[0].keys())); w.writeheader(); w.writerows(rows)
print(json.dumps(rows,indent=2))
