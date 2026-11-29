#!/usr/bin/env python3
"""Static exact-candidate/oracle comparison for fleet46 runtime-smoke-version-preview."""
import hashlib, json, pathlib, re, subprocess
from datetime import datetime, timezone
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/runtime-smoke-version-preview')
RS=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
TS=pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT='31fa71b4669701467269b310d760e99e69779a77'
FLEET45='94dca89161d346718661593dcac0d0b06be36273'
RUST_FILES=[
 'rust/apps/dsh/src/config.rs','rust/apps/dsh/src/main.rs','rust/apps/dsh/Cargo.toml',
 'rust/apps/cli/src/units/u019a/args.rs','rust/apps/cli/Cargo.toml',
 'rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs',
 'rust/crates/client/ui-settings-models/src/units/u155c/copy.rs',
 'rust/apps/dsh-gpui/src/main.rs','rust/crates/client/ui-core/src/layout/metrics.rs']
ORACLE_FILES=[
 'apps/cli/src/bin.ts','apps/cli/src/args.ts','packages/boot/app-boot/src/plugin-compatibility.ts','packages/boot/app-boot/package.json',
 'packages/client/ui-settings-models/src/client/WelcomeNotice.tsx','packages/client/ui-settings-models/src/client/locales.ts',
 'packages/client/ui-settings-models/src/client/OnboardingModal.tsx','packages/client/ui-settings-models/src/client/OnboardingModal.module.css',
 'packages/client/ui-settings-models/src/client/WelcomeNotice.module.css','packages/client/ui-primitives/src/useModalLayer.ts',
 'packages/client/ui-primitives/src/Modal.tsx','packages/client/ui-primitives/src/Modal.module.css']

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def gitshow(commit,path):
 return subprocess.run(['git','-C',str(RS),'show',f'{commit}:{path}'],text=True,capture_output=True,check=True).stdout
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines_with(text,needle):
 return [i+1 for i,l in enumerate(text.splitlines()) if needle in l]
def extract_rust_copy(text,key):
 pat=re.compile(r'"'+re.escape(key)+r'"\s*,\s*\n?\s*"((?:\\.|[^"\\])*)"')
 m=pat.search(text)
 return m.group(1).replace('\\n','\n').replace('\\\"','\"').replace("\\'", "'") if m else None
def extract_ts_copy(text,key):
 pat=re.compile(r'\b'+re.escape(key)+r":\s*'((?:\\.|[^'\\])*)'")
 m=pat.search(text)
 if not m: return None
 return m.group(1).replace('\\n','\n').replace('\\\"','\"').replace("\\'", "'")
def write_excerpt(name, content, ranges):
 out=[]
 lines=content.splitlines()
 for a,b in ranges:
  out.append(f'--- lines {a}-{b} ---')
  out += [f'{i+1:6d}\t{lines[i]}' for i in range(a-1,min(b,len(lines)))]
 (ART/'excerpts'/name).write_text('\n'.join(out)+'\n')

def main():
 (ART/'excerpts').mkdir(exist_ok=True)
 meta=subprocess.run(['git','-C',str(RS),'log','-1','--format=%H%n%P%n%ad%n%s','--date=iso-strict',COMMIT],text=True,capture_output=True,check=True).stdout.splitlines()
 oracle_head=subprocess.run(['git','-C',str(TS),'rev-parse','HEAD'],text=True,capture_output=True,check=True).stdout.strip()
 data={'generated_at':utc(),'candidate_commit':COMMIT,'candidate_metadata':{'commit':meta[0],'parents':meta[1].split(),'date':meta[2],'subject':meta[3] if len(meta)>3 else ''},'oracle_head':oracle_head,'rust_files':{},'oracle_files':{},'copy_comparison':{},'checks':{}}
 texts={}
 oldtexts={}
 for f in RUST_FILES:
  text=gitshow(COMMIT,f); old=gitshow(FLEET45,f)
  texts[f]=text; oldtexts[f]=old
  data['rust_files'][f]={'sha256':sha(text),'fleet45_sha256':sha(old),'byte_identical_to_fleet45':text==old,'line_count':len(text.splitlines())}
 for f in ORACLE_FILES:
  p=TS/f; text=p.read_text()
  data['oracle_files'][f]={'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'line_count':len(text.splitlines())}
  if f.endswith('locales.ts'): locales=text
  elif f.endswith('WelcomeNotice.tsx'): welcome_ts=text
  elif f.endswith('args.ts'): args_ts=text
  elif f.endswith('package.json') and 'app-boot' in f: pkg=text
  elif f.endswith('Modal.module.css'): modalcss=text
  elif f.endswith('OnboardingModal.tsx'): onboarding=text
  elif f.endswith('useModalLayer.ts'): layer=text
 copyrust=texts['rust/crates/client/ui-settings-models/src/units/u155c/copy.rs']
 for key in ['welcomeTitle','welcomeBody','welcomeContinue','welcomeError']:
  rv=extract_rust_copy(copyrust,key); tv=extract_ts_copy(locales,key)
  data['copy_comparison'][key]={'rust_exact_unescaped':rv,'oracle_exact_unescaped':tv,'exact_match':rv==tv,'rust_lines':lines_with(copyrust,'"'+key+'"'),'oracle_lines':lines_with(locales,key+':')}
 mainrs=texts['rust/apps/dsh-gpui/src/main.rs']; welcome=texts['rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs']; config=texts['rust/apps/dsh/src/config.rs']; dshmain=texts['rust/apps/dsh/src/main.rs']; argsrs=texts['rust/apps/cli/src/units/u019a/args.rs']
 expected_version=json.loads(pkg)['version']
 data['checks']={
  'expected_cli_version_stdout_exact':expected_version+'\n',
  'oracle_version_refs':{'bin_ts_get_runtime_version_lines':lines_with((TS/'apps/cli/src/bin.ts').read_text(),'getDshRuntimeVersion'),'args_ts_version_registration_lines':lines_with(args_ts,'.version(version'),'package_json_version_line':lines_with(pkg,'"version"')},
  'rust_shipped_binary_package_is_rust_apps_dsh':'name = "dsh"' in texts['rust/apps/dsh/Cargo.toml'] and 'path = "src/main.rs"' in texts['rust/apps/dsh/Cargo.toml'],
  'rust_shipped_config_has_version_arm': any(x in config for x in ['"--version"','"-V"']),
  'rust_shipped_main_has_version_dispatch':'Version' in dshmain,
  'rust_library_args_has_version_support':{'file':'rust/apps/cli/src/units/u019a/args.rs','version_variant_lines':lines_with(argsrs,'Version(String)'),'parse_version_lines':lines_with(argsrs,'"--version"'),'note':'library package dsh-app-cli is not the shipped rust/apps/dsh binary'},
  'welcome_reduce_motion_hardcoded_false_lines':lines_with(mainrs,'reduce_motion: false'),
  'welcome_is_visible_definition_lines':lines_with(welcome,'pub fn is_visible'),
  'main_root_appends_welcome_entity_lines':lines_with(mainrs,'root = root.child(entity.clone())'),
  'main_calls_welcome_is_visible_count':mainrs.count('.is_visible()'),
  'welcome_render_copy_structure':{'split_paragraphs_lines':lines_with(welcome,'body.split("\\n\\n")'),'scroll_container_lines':lines_with(welcome,'overflow_y_scroll()'),'max_width_600_lines':lines_with(welcome,'max_w(px(600.))'),'button_min_width_120_lines':lines_with(welcome,'min_w(px(120.))')},
  'oracle_modal_expectations':{'onboarding_inert_lines':lines_with(onboarding,'appRoot.inert = true'),'modal_layer_tab_lines':lines_with(layer,"event.key !== 'Tab'"),'reduced_motion_media_lines':lines_with(modalcss,'prefers-reduced-motion: reduce'),'welcome_paragraphs_split_lines':lines_with(welcome_ts,"split('\\n\\n')")},
 }
 # exact excerpts for audit
 write_excerpt('rust-welcome-view-key-render.txt',welcome,[(18,40),(95,190),(193,331)])
 write_excerpt('rust-copy-welcome.txt',copyrust,[(316,325)])
 write_excerpt('rust-main-welcome-mount.txt',mainrs,[(8570,8611),(21012,21021)])
 write_excerpt('rust-dsh-config-main.txt',config+'\n=== rust/apps/dsh/src/main.rs ===\n'+dshmain,[(71,103)])
 write_excerpt('rust-cli-args-version.txt',argsrs,[(26,35),(205,219)])
 write_excerpt('oracle-modal-css.txt',modalcss,[(24,57)])
 write_excerpt('oracle-onboarding-modal.txt',onboarding,[(26,50)])
 write_excerpt('oracle-use-modal-layer.txt',layer,[(37,110)])
 write_excerpt('oracle-welcome-notice.txt',welcome_ts,[(50,75)])
 write_excerpt('oracle-cli-version.txt',(TS/'apps/cli/src/bin.ts').read_text()+'\n=== args.ts ===\n'+args_ts+'\n=== package.json ===\n'+pkg,[(1,60)])
 (ART/'static-analysis.json').write_text(json.dumps(data,indent=2,sort_keys=True))
 print(json.dumps({'status':'ok','artifact':str(ART/'static-analysis.json')},sort_keys=True))
if __name__=='__main__': main()
