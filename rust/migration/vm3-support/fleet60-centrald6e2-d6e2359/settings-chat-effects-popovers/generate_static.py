#!/usr/bin/env python3
"""Exact-candidate static validation evidence for fleet60 settings/chat/effects/popovers.
Reads Rust only through `git show <exact-commit>:path`; never mutates either checkout."""
import json, subprocess, pathlib, time, re, os, shutil, hashlib

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/settings-chat-effects-popovers')
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
CAND='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
PREV='725e33f29b3c3e336fa9aade145c7de68d95701b'
F58=PREV
TMP=pathlib.Path('/tmp/dsh60-settings-chat-effects-static')
LOCALES=['en','zh','ja','es','fr','de','ru','pt']

def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def run(cmd,cwd=None):
    r=subprocess.run(cmd,cwd=cwd,text=True,capture_output=True)
    return {'cmd':' '.join(map(str,cmd)),'returncode':r.returncode,'stdout':r.stdout,'stderr':r.stderr}
def gitshow(repo,path,commit):
    r=subprocess.run(['git','-C',str(repo),'show',f'{commit}:{path}'],text=True,capture_output=True)
    if r.returncode: raise RuntimeError(f'{commit}:{path}: {r.stderr}')
    return r.stdout
def rustshow(path,commit=CAND): return gitshow(RUST,path,commit)
def oracleshow(path): return gitshow(ORACLE,path,'4b399c39a6d1479cd84ca591b4d7c88e24d38a96')
def blob(repo,path,commit):
    r=subprocess.run(['git','-C',str(repo),'rev-parse',f'{commit}:{path}'],text=True,capture_output=True)
    return r.stdout.strip() if r.returncode==0 else None

def sha(s): return hashlib.sha256(s.encode()).hexdigest()

def extract_braced(src, start):
    i=src.index('{',start); depth=0; quote=None; esc=False
    for j in range(i,len(src)):
        c=src[j]
        if quote:
            if esc: esc=False
            elif c=='\\': esc=True
            elif c==quote: quote=None
        else:
            if c in "'\"`": quote=c
            elif c=='{': depth+=1
            elif c=='}':
                depth-=1
                if depth==0: return src[i+1:j]
    raise ValueError('unclosed brace')

def ts_unescape(s):
    return s.replace('\\n','\n').replace("\\'",'\'').replace('\\"','"').replace('\\\\','\\')
def rust_unescape(s):
    s=re.sub(r'\\u\{([0-9a-fA-F]+)\}',lambda m: chr(int(m.group(1),16)),s)
    return s.replace('\\n','\n').replace('\\"','"').replace('\\\\','\\')

def parse_ts_objects(src, names=LOCALES):
    out={}
    entry=re.compile(r"(?:'((?:[^'\\]|\\.)*)'|\"((?:[^\"\\]|\\.)*)\"|([A-Za-z_][A-Za-z0-9_]*))\s*:\s*('(?:[^'\\]|\\.)*'|\"(?:[^\"\\]|\\.)*\")\s*,?",re.S)
    for name in names:
        m=re.search(r'export const '+re.escape(name)+r'\b',src)
        if not m: continue
        body=extract_braced(src,m.end())
        d={}
        for mm in entry.finditer(body):
            key=next(g for g in mm.groups()[:3] if g is not None)
            raw=mm.group(4)
            d[key]=ts_unescape(raw[1:-1])
        out[name]=d
    return out

def parse_rust_tables(src):
    out={}
    tuple_pat=re.compile(r'\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,?\s*\)',re.S)
    for m in re.finditer(r'pub const (\w+): &\[\(&str, &str\)\] = &\[(.*?)\n\];',src,re.S):
        name=m.group(1).lower(); out[name]={}
        for mm in tuple_pat.finditer(m.group(2)):
            out[name][mm.group(1)]=rust_unescape(mm.group(2))
    return out

def parse_rust_locale_match(src):
    out={}
    pat=re.compile(r'"((?:[^"\\]|\\.)*)"\s*=>\s*(?:\{\s*"((?:[^"\\]|\\.)*)"\s*\}|"((?:[^"\\]|\\.)*)")\s*,?',re.S)
    parts=re.split(r'Locale::(\w+) => match key \{',src)
    for i in range(1,len(parts),2):
        name=parts[i].lower(); body=parts[i+1]
        end=body.find('\n        }')
        if end!=-1: body=body[:end]
        d={}
        for mm in pat.finditer(body):
            v=mm.group(2) if mm.group(2) is not None else mm.group(3)
            if v is not None: d[mm.group(1)]=rust_unescape(v)
        out[name]=d
    return out

def function_body(src, fname):
    m=re.search(r'pub fn '+re.escape(fname)+r'\b',src)
    if not m: raise ValueError('missing function '+fname)
    return extract_braced(src,m.end())

def parse_rust_array_rows(src, fname=None):
    if fname: src=function_body(src,fname)
    rows={}
    pos=0
    while True:
        m=re.search(r'"((?:[^"\\]|\\.)*)"\s*=>\s*\[',src[pos:])
        if not m: break
        key=m.group(1); arr_start=pos+m.end()-1
        # array elements are simple string literals in these generated/static copy tables
        depth=0; quote=None; esc=False; end=None
        for j in range(arr_start,len(src)):
            c=src[j]
            if quote:
                if esc: esc=False
                elif c=='\\': esc=True
                elif c==quote: quote=None
            else:
                if c=='"': quote=c
                elif c=='[': depth+=1
                elif c==']':
                    depth-=1
                    if depth==0:
                        end=j; break
        if end is None: raise ValueError('unclosed array')
        vals=[rust_unescape(x) for x in re.findall(r'"((?:[^"\\]|\\.)*)"',src[arr_start:end],re.S)]
        if len(vals)==8: rows[key]=dict(zip(LOCALES,vals))
        pos=end+1
    # transpose to locale maps
    out={l:{} for l in LOCALES}
    for k,vals in rows.items():
        for l,v in vals.items(): out[l][k]=v
    return out

def parse_rust_triples(src):
    out={l:{} for l in LOCALES}
    pat=re.compile(r'\(\s*"(zh|en|ja|es|fr|de|ru|pt)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,?\s*\)',re.S)
    for mm in pat.finditer(src): out[mm.group(1)][mm.group(2)]=rust_unescape(mm.group(3))
    return out

def compare_maps(oracle,rust,prefix=''):
    report={}; total=0
    for loc in LOCALES:
        t={k:v for k,v in oracle.get(loc,{}).items() if k.startswith(prefix)}
        r={k:v for k,v in rust.get(loc,{}).items() if k.startswith(prefix)}
        diffs=[]
        for k in sorted(set(t)|set(r)):
            tv,rv=t.get(k),r.get(k)
            if tv is None: diffs.append({'key':k,'kind':'rust-only','rust':rv})
            elif rv is None: diffs.append({'key':k,'kind':'missing-in-rust','oracle':tv})
            elif tv!=rv: diffs.append({'key':k,'kind':'mismatch','oracle':tv,'rust':rv})
        report[loc]={'oracle_count':len(t),'rust_count':len(r),'diff_count':len(diffs),'diffs':diffs}
        total+=len(diffs)
    return {'total_diffs':total,'locales':report}

def excerpt_rust(out,path,ranges):
    lines=rustshow(path).splitlines(); chunks=[]
    for a,b in ranges:
        chunks.append(f'-- {path}:{a}-{b} at {CAND}\n'+'\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(a,min(b,len(lines))+1)))
    (ART/'excerpts'/out).write_text('\n\n'.join(chunks)+'\n')
def excerpt_oracle(out,path,ranges):
    lines=oracleshow(path).splitlines(); chunks=[]
    for a,b in ranges:
        chunks.append(f'-- {path}:{a}-{b} at oracle HEAD\n'+'\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(a,min(b,len(lines))+1)))
    (ART/'excerpts'/out).write_text('\n\n'.join(chunks)+'\n')

for d in ['excerpts','static','logs','runtime']:
    (ART/d).mkdir(parents=True,exist_ok=True)
if TMP.exists(): shutil.rmtree(TMP)
TMP.mkdir(parents=True)
commands=[]
def record(r): commands.append(r); return r

# Copy comparisons from exact immutable blobs.
comparisons={}
def compare_case(name,oracle_path,rust_path,rust_parser,prefix='',oracle_names=LOCALES,rust_func=None):
    osrc=oracleshow(oracle_path); rsrc=rustshow(rust_path)
    oracle=parse_ts_objects(osrc,oracle_names)
    rust=parse_rust_array_rows(rsrc,rust_func) if rust_parser=='array' else parse_rust_tables(rsrc) if rust_parser=='tables' else parse_rust_locale_match(rsrc) if rust_parser=='locale-match' else parse_rust_triples(rsrc)
    res=compare_maps(oracle,rust,prefix)
    res.update({'oracle_path':oracle_path,'rust_path':rust_path,'prefix':prefix,'oracle_sha256':sha(osrc),'rust_sha256':sha(rsrc),'oracle_blob':blob(ORACLE,oracle_path,'4b399c39a6d1479cd84ca591b4d7c88e24d38a96'),'rust_blob':blob(RUST,rust_path,CAND)})
    comparisons[name]=res
    (ART/f'{name}-diff.json').write_text(json.dumps(res,ensure_ascii=False,indent=1))

compare_case('locale','packages/client/ui-settings-general/src/client/locales.ts','rust/crates/client/ui-settings-general/src/units/u158a/locales.rs','locale-match')
compare_case('chat-settings','packages/client/ui-chat/src/client/locale.ts','rust/crates/client/ui-core/src/chat/locale_data.rs','tables','settings.')
compare_case('theme','packages/client/ui-theme/src/client/locales.ts','rust/crates/client/ui-theme/src/units/u138a/locales.rs','tables')
compare_case('shortcuts','packages/client/ui-shortcuts/src/client/locales.ts','rust/crates/client/ui-shortcuts/src/units/u142c/copy.rs','array')
compare_case('actioncards','packages/client/ui-action-cards/src/client/locales.ts','rust/crates/client/ui-action-cards/src/units/u142a/copy.rs','array','settings.')
compare_case('sessionlog','packages/client/ui-settings-session-log/src/client/locales.ts','rust/crates/client/ui-settings-session-log/src/units/u152c/locales.rs','tables')
compare_case('permission','packages/client/ui-permission-presets/src/client/locales.ts','rust/crates/client/ui-permission-presets/src/units/u147b/copy.rs','array','',LOCALES,'settings')
access_names=['accessEn','accessZh','accessJa','accessEs','accessFr','accessDe','accessRu','accessPt']
osrc=oracleshow('packages/client/ui-permission-presets/src/client/locales.ts'); rsrc=rustshow('rust/crates/client/ui-permission-presets/src/units/u147b/copy.rs')
access_oracle_raw=parse_ts_objects(osrc,access_names)
access_oracle={loc:access_oracle_raw.get('access'+loc.capitalize(),{}) for loc in LOCALES}
access_rust=parse_rust_array_rows(rsrc,'access')
access_res=compare_maps(access_oracle,access_rust)
access_res.update({'oracle_path':'packages/client/ui-permission-presets/src/client/locales.ts','rust_path':'rust/crates/client/ui-permission-presets/src/units/u147b/copy.rs','scope':'current-session permission access popup copy','oracle_sha256':sha(osrc),'rust_sha256':sha(rsrc)})
comparisons['permission-access']=access_res
(ART/'permission-access-diff.json').write_text(json.dumps(access_res,ensure_ascii=False,indent=1))
compare_case('enterbehavior','packages/client/ui-conversation/src/client/locales.ts','rust/crates/client/ui-conversation/src/units/u117a/locales.rs','triples','settings.enter.')
summary={k:{'total_diffs':v['total_diffs'],'locales':{l:{'oracle_count':x['oracle_count'],'rust_count':x['rust_count'],'diff_count':x['diff_count']} for l,x in v['locales'].items()}} for k,v in comparisons.items()}
(ART/'copy-diff-summary.json').write_text(json.dumps(summary,ensure_ascii=False,indent=1))

# Exact relevant-file blob continuity since fleet58, for change triage (not used as a substitute for the direct comparisons above).
paths=['rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/Cargo.toml','rust/crates/client/ui-chat/src/units/u115a/transcript.rs','rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs','rust/crates/client/ui-chat/src/units/u116a/presentation_policy.rs','rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs','rust/crates/client/ui-primitives/src/units/u130c/markdown.rs','rust/crates/client/ui-permission-presets/src/units/u147b/view.rs','rust/crates/client/ui-permission-presets/src/units/u147b/vector.rs','rust/crates/client/ui-permission-presets/src/units/u147b/copy.rs','rust/crates/client/ui-core/src/chat/locale_data.rs','rust/crates/client/ui-settings-general/src/units/u158a/locales.rs','rust/crates/client/ui-theme/src/units/u138a/locales.rs','rust/crates/client/ui-shortcuts/src/units/u142c/copy.rs','rust/crates/client/ui-action-cards/src/units/u142a/copy.rs','rust/crates/client/ui-settings-session-log/src/units/u152c/locales.rs','rust/crates/client/ui-conversation/src/units/u117a/locales.rs','rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs']
rows=[]
for p in paths:
    old=blob(RUST,p,F58); new=blob(RUST,p,CAND)
    rows.append({'path':p,'fleet58_blob':old,'candidate_blob':new,'unchanged_since_fleet58':old==new and old is not None})
(ART/'static/relevant-file-blob-equality.json').write_text(json.dumps({'generated_at':utc(),'fleet58':F58,'candidate':CAND,'rows':rows},indent=1))

# Exact line-bearing excerpts: dynamic anchors, because line numbers shifted after fleet58.
def lines_of(path, oracle=False):
    return (oracleshow(path) if oracle else rustshow(path)).splitlines()
def write_dynamic_excerpt(out, path, needles, oracle=False, before=6, after=10):
    lines=lines_of(path,oracle); chunks=[]; used=[]
    for needle in needles:
        hits=[i+1 for i,l in enumerate(lines) if needle in l]
        if not hits:
            chunks.append(f"-- {path}: NO MATCH for {needle!r} at {'oracle' if oracle else CAND}\n")
            continue
        line=hits[0]; a=max(1,line-before); b=min(len(lines),line+after); used.append({'needle':needle,'line':line,'start':a,'end':b})
        chunks.append(f"-- {path}:{a}-{b} at {'oracle' if oracle else CAND}; anchor {needle!r} line {line}\n"+'\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(a,b+1)))
    (ART/'excerpts'/out).write_text('\n\n'.join(chunks)+'\n')
    return used
excerpt_index={}
excerpt_index['rust-main-settings-chat-effects']=write_dynamic_excerpt('rust-main-settings-chat-effects.txt','rust/apps/dsh-gpui/src/main.rs',['transcript_bridge.spawn_rpc','enter_bridge.spawn_rpc','fn persist_settings_ops','fn configured_family','self.permission_picker.clone()','settings-language-selector','self.transcript_settings.clone()','settings-link-opening','settings-performance-usage','busy_enter: busy_enter_preference','let detailed_usage ='],before=8,after=14)
excerpt_index['rust-transcript-production']=write_dynamic_excerpt('rust-transcript-production.txt','rust/crates/client/ui-chat/src/units/u115a/transcript.rs',['.text_size(px(14.0))','markdown_document(text, None, cx)','Row::Reasoning'],before=6,after=12)
excerpt_index['rust-markdown-adapter']=write_dynamic_excerpt('rust-markdown-adapter.txt','rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs',['MarkdownKind::InlineCode(code) => {','MarkdownKind::CodeBlock { info, text } => {','MarkdownKind::InlineCode(code) => div()'],before=4,after=14)
excerpt_index['rust-primitive-markdown']=write_dynamic_excerpt('rust-primitive-markdown.txt','rust/crates/client/ui-primitives/src/units/u130c/markdown.rs',['font_family("monospace"','text_size(px(12.0))'],before=5,after=10)
excerpt_index['rust-transcript-preference-row']=write_dynamic_excerpt('rust-transcript-preference-row.txt','rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs',['.track_focus(','.on_mouse_down_out(','.on_click('],before=5,after=10)
excerpt_index['rust-enter-behavior-row']=write_dynamic_excerpt('rust-enter-behavior-row.txt','rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs',['.track_focus(','.on_click('],before=5,after=12)
excerpt_index['rust-permission-view']=write_dynamic_excerpt('rust-permission-view.txt','rust/crates/client/ui-permission-presets/src/units/u147b/view.rs',['focus_handle','PermissionSurface::Session','compact','.on_mouse_down_out(','fn render('],before=5,after=14)
excerpt_index['rust-font-rows']=write_dynamic_excerpt('rust-font-rows.txt','rust/crates/client/ui-theme/src/units/u138a/rows.rs',['fn family_row','family_row('],before=5,after=18)
excerpt_oracle('oracle-presentation-policy.txt','packages/client/ui-chat/src/client/presentation-policy.ts',[(1,110)])
excerpt_oracle('oracle-transcript-view.txt','packages/client/ui-chat/src/client/transcript-view.ts',[(1,90)])
excerpt_oracle('oracle-chat-apply.txt','packages/client/ui-chat/src/client/apply.ts',[(155,225),(292,310)])
excerpt_oracle('oracle-theme-presenter.txt','packages/client/ui-layout/src/client/theme-presenter.ts',[(75,100)])
excerpt_oracle('oracle-gradient-markdown.txt','packages/client/ui-theme/src/styles/gradient-shadow-text.css',[(57,64),(90,104),(174,182)])
excerpt_oracle('oracle-permission-index.txt','packages/client/ui-permission-presets/src/client/index.ts',[(160,205)])
excerpt_oracle('oracle-modal-layer.txt','packages/client/ui-primitives/src/useModalLayer.ts',[(49,115)])
excerpt_oracle('oracle-permission-row.txt','packages/client/ui-permission-presets/src/client/PermissionRow.tsx',[(55,75)])
excerpt_oracle('oracle-permission-css.txt','packages/client/ui-permission-presets/src/client/PermissionSelect.module.css',[(75,96)])
excerpt_oracle('oracle-submission-policy.txt','packages/client/ui-conversation/src/client/input/submission-policy.ts',[(45,90)])
excerpt_oracle('oracle-config-form.txt','packages/client/ui-settings/src/client/config-form.ts',[(120,140)])
(ART/'static/excerpt-index.json').write_text(json.dumps(excerpt_index,indent=1))

# Grep proofs at exact commit.
greps=[]
for pattern in ['popupSelect','command\\.decorate','markdown_document\\(text, None','compact: false','split\\(\',\'\\)','ChatPresentationPolicy','presentation_policy_for']:
    r=run(['git','grep','-n','-E',pattern,CAND,'--','rust/apps/dsh-gpui','rust/crates/client/ui-permission-presets','rust/crates/client/ui-chat','rust/crates/client/ui-conversation'],cwd=RUST)
    greps.append({'pattern':pattern,'returncode':r['returncode'],'matches':r['stdout'].splitlines()[:160], 'command':r['cmd']})
(ART/'logs/static-grep.json').write_text(json.dumps({'generated_at':utc(),'greps':greps},indent=1))
(ART/'logs/static-grep.txt').write_text('\n'.join('## '+g['pattern']+'\n'+('\n'.join(g['matches']) if g['matches'] else '(no matches)') for g in greps)+'\n')

# Scoped diffstat since fleet58 and exact oracle identity.
diff=run(['git','diff','--stat',F58,CAND,'--','rust/apps/dsh-gpui','rust/crates/client/ui-chat','rust/crates/client/ui-primitives','rust/crates/client/ui-permission-presets','rust/crates/client/ui-conversation'],cwd=RUST)
(ART/'static/fleet58-to-candidate-scope-diff.txt').write_text('$ '+diff['cmd']+'\n'+diff['stdout']+diff['stderr'])
head=run(['git','rev-parse','HEAD'],cwd=ORACLE)['stdout'].strip()
status=run(['git','status','--short','--']+[v['oracle_path'] for v in comparisons.values()],cwd=ORACLE)
(ART/'static/oracle-identity.json').write_text(json.dumps({'generated_at':utc(),'oracle_head':head,'relevant_status':status['stdout'].splitlines(),'candidate':CAND,'candidate_object':run(['git','cat-file','-t',CAND],cwd=RUST)},indent=1))

# Row-order exact static scan by render-line anchors.
main=rustshow('rust/apps/dsh-gpui/src/main.rs').splitlines()
def find_line(needle,start=17600):
    for i in range(start,len(main)):
        if needle in main[i]: return i+1
    return None
anchors={
 'permission':find_line('col = col.child(self.permission_picker.clone())'),
 'language':find_line('settings-language-selector'),
 'appearance':find_line('self.appearance_row.clone()'),
 'font':find_line('self.font_settings_group.clone()'),
 'transcript':find_line('self.transcript_settings.clone()'),
 'developerTools':find_line('settings-developer-tools'),
 'shortcut':find_line('shortcut_ui::settings_row'),
 'linkOpening':find_line('settings-link-opening'),
 'enterBehavior':find_line('col = col.child(self.enter_behavior_row.clone())'),
 'performanceUsage':find_line('settings-performance-usage'),
 'actionCards':find_line('settings-action-cards'),
 'sessionLog':find_line('settings-session-log-upload'),
 'desktopChannel':find_line('render_desktop_channel_row'),
 'currentVersion':find_line('render_current_version_row'),
}
ordered=list(anchors); lines=[anchors[k] or 10**9 for k in ordered]
row={'generated_at':utc(),'method':'exact-candidate static inspection via git show '+CAND+':rust/apps/dsh-gpui/src/main.rs; no checkout mutation','candidate_order':ordered,'line_anchors':anchors,'monotonic_order':all(a<b for a,b in zip(lines,lines[1:])),'oracle_expected':'permission -20, language 0, appearance 10, font-size 11, transcript-view 12, developer-tools 15, shortcuts 16, link-opening 17, composer-enter 20, performance-usage 30, action-cards 40, session-log-deepseek 90, desktop-update-channel 95, current-version 100','status':'pass' if all(a<b for a,b in zip(lines,lines[1:])) else 'fail'}
(ART/'row-order.json').write_text(json.dumps(row,indent=1))

# Machine-readable defect probes. These are source-pattern proofs, with exact line-bearing excerpts above.
probes={
 'presentation_policy_not_referenced_by_shell':'ChatPresentationPolicy' not in '\n'.join(main) and 'presentation_policy' not in '\n'.join(main),
 'transcript_user_fixed_14':'text_size(px(14.0))' in rustshow('rust/crates/client/ui-chat/src/units/u115a/transcript.rs'),
 'primitive_markdown_no_theme_font_sizes':('code_font_size' not in rustshow('rust/crates/client/ui-primitives/src/units/u130c/markdown.rs') and 'content_font_size' not in rustshow('rust/crates/client/ui-primitives/src/units/u130c/markdown.rs')),
 'font_fallback_first_only':'.split(\',\')' in rustshow('rust/apps/dsh-gpui/src/main.rs') and '.next()' in rustshow('rust/apps/dsh-gpui/src/main.rs'),
 'assistant_markdown_handler_none':'markdown_document(text, None, cx)' in rustshow('rust/crates/client/ui-chat/src/units/u115a/transcript.rs'),
 'transcript_direct_rpc_no_revision':'transcript_bridge.spawn_rpc(\n                    "settings/mutate",\n                    vec![\n                        json!("ui-chat"),\n                        json!([{ "op": "set", "path": [key], "value": value }]),\n                    ],' in rustshow('rust/apps/dsh-gpui/src/main.rs'),
 'enter_direct_rpc_no_revision':'enter_bridge.spawn_rpc(\n                        "settings/mutate",\n                        vec![\n                            json!("ui-conversation"),\n                            json!([{ "op": "set", "path": ["busyEnter"], "value": value }]),\n                        ],' in rustshow('rust/apps/dsh-gpui/src/main.rs'),
 'popupselect_absent':not greps[0]['matches'],
 'compact_false_count':sum('compact: false' in x for x in main),
 'permission_error_appended':'col = col.child(\n                    div()\n                        .py(px(6.0))' in rustshow('rust/apps/dsh-gpui/src/main.rs'),
}
(ART/'static/defect-probes.json').write_text(json.dumps({'generated_at':utc(),'candidate':CAND,'probes':probes},indent=1))
shutil.rmtree(TMP)
print(json.dumps({'status':'ok','copy_total_diffs':sum(v['total_diffs'] for v in comparisons.values()),'row_order':row['status'],'probes':probes}))
