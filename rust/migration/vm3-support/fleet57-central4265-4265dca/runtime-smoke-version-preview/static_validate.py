#!/usr/bin/env python3
"""Static exact-candidate/oracle comparison for fleet57 runtime-smoke-version-preview."""
import json, pathlib, subprocess, hashlib
from datetime import datetime, timezone
ART=pathlib.Path(__file__).resolve().parent
RUST_REPO=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
TS=pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
OLD='71192adb8480ad4c6102f808a241edc620829e61'

def git_show(commit,path):
    return subprocess.run(['git','-C',str(RUST_REPO),'show',f'{commit}:{path}'],text=True,capture_output=True,check=True).stdout

def blob(commit,path):
    r=subprocess.run(['git','-C',str(RUST_REPO),'rev-parse',f'{commit}:{path}'],text=True,capture_output=True)
    return r.stdout.strip() if r.returncode==0 else None

def lines(text,start,end):
    ls=text.splitlines()
    return '\n'.join(f'{i}: {ls[i-1]}' for i in range(start,min(end,len(ls))+1))

def write_excerpt(name,content):
    (ART/'excerpts'/name).write_text(content)

def line_no(text,needle):
    for i,l in enumerate(text.splitlines(),1):
        if needle in l: return i
    return None

def contains_all(text, needles): return {n:(n in text) for n in needles}

rust={
 'welcome_view': git_show(COMMIT,'rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs'),
 'copy': git_show(COMMIT,'rust/crates/client/ui-settings-models/src/units/u155c/copy.rs'),
 'main': git_show(COMMIT,'rust/apps/dsh-gpui/src/main.rs'),
 'dsh_config': git_show(COMMIT,'rust/apps/dsh/src/config.rs'),
 'dsh_main': git_show(COMMIT,'rust/apps/dsh/src/main.rs'),
 'dsh_cargo': git_show(COMMIT,'rust/apps/dsh/Cargo.toml'),
 'compat_rs': git_show(COMMIT,'rust/crates/boot/app-boot/src/units/u093a/compatibility.rs'),
}
oracle={
 'welcome_tsx': (TS/'packages/client/ui-settings-models/src/client/WelcomeNotice.tsx').read_text(),
 'welcome_css': (TS/'packages/client/ui-settings-models/src/client/WelcomeNotice.module.css').read_text(),
 'onboarding_tsx': (TS/'packages/client/ui-settings-models/src/client/OnboardingModal.tsx').read_text(),
 'onboarding_css': (TS/'packages/client/ui-settings-models/src/client/OnboardingModal.module.css').read_text(),
 'modal_css': (TS/'packages/client/ui-primitives/src/Modal.module.css').read_text(),
 'modal_layer': (TS/'packages/client/ui-primitives/src/useModalLayer.ts').read_text(),
 'locales': (TS/'packages/client/ui-settings-models/src/client/locales.ts').read_text(),
 'args': (TS/'apps/cli/src/args.ts').read_text(),
 'bin': (TS/'apps/cli/src/bin.ts').read_text(),
 'compat': (TS/'packages/boot/app-boot/src/plugin-compatibility.ts').read_text(),
 'appboot_pkg': json.loads((TS/'packages/boot/app-boot/package.json').read_text()),
}
# Small exact excerpts used by evidence.md.
write_excerpt('rust-welcome-view-110-330.txt',lines(rust['welcome_view'],110,330))
write_excerpt('rust-main-welcome-mount.txt',lines(rust['main'],8638,8665))
write_excerpt('rust-main-onboarding-render.txt',lines(rust['main'],20955,20973))
write_excerpt('rust-main-onboarding-gating.txt',lines(rust['main'],8795,8812))
write_excerpt('rust-main-shortcut-modal.txt',lines(rust['main'],9343,9374))
write_excerpt('rust-main-startup-session-gating.txt',lines(rust['main'],21395,21440))
write_excerpt('rust-copy-welcome.txt',lines(rust['copy'],316,326))
write_excerpt('rust-runtime-version-env.txt',lines(rust['compat_rs'],180,190))
write_excerpt('rust-dsh-config-version.txt',lines(rust['dsh_config'],218,297))
write_excerpt('rust-dsh-main-version.txt',lines(rust['dsh_main'],35,55))
write_excerpt('oracle-WelcomeNotice.tsx.txt',lines(oracle['welcome_tsx'],35,78))
write_excerpt('oracle-OnboardingModal.tsx.txt',lines(oracle['onboarding_tsx'],14,55))
write_excerpt('oracle-useModalLayer.ts.txt',lines(oracle['modal_layer'],45,112))
write_excerpt('oracle-Modal-reduced-motion.css.txt',lines(oracle['modal_css'],45,60))
write_excerpt('oracle-cli-version.txt',lines(oracle['bin'],24,35)+'\n\n'+lines(oracle['args'],139,160))
write_excerpt('oracle-getDshRuntimeVersion.txt',lines(oracle['compat'],38,51))

en_title="DeepSeek Harness 0.2 is still in preview, and many areas need continued improvement and refinement. We welcome feedback and suggestions from all developers and users. The new desktop app now targets a broad range of users, while developer-related advanced features can be enabled in the settings. DeepSeek Harness’s product features and plugin APIs are expected to continue rapid iteration and evolution, and will gradually stabilize over time.\\n\\nWe look forward to exploring the limits of intelligence together with users and developers around the world, building on open-source, reusable, and composable infrastructure. We welcome everyone to bring their ideas to life with DeepSeek Harness and participate in the community to enrich the plugin ecosystem."
copy_literals={
 'welcomeTitle':'Preview Notice',
 'welcomeBody':en_title,
 'welcomeContinue':'Continue',
 'welcomeError':'The acknowledgement could not be saved. Please try again.',
}
copy_compare={k:{'oracle_exact_literal_present':v in oracle['locales'],'rust_exact_literal_present':v in rust['copy'],'exact_literal_match':(v in oracle['locales']) and (v in rust['copy'])} for k,v in copy_literals.items()}
# Mechanical feature presence, with exact source line locations.
rv=rust['welcome_view']; rm=rust['main']; rc=rust['dsh_config']; rmain=rust['dsh_main']
features={
 'copy_compare':copy_compare,
 'layout':{
  'oracle_width_600': 'width: min(600px, 100%)' in oracle['onboarding_css'],
  'oracle_max_height_100': 'max-height: 100%' in oracle['onboarding_css'],
  'oracle_scroll': 'overflow-y: auto' in oracle['onboarding_css'],
  'rust_max_w_600': '.max_w(px(600.))' in rv,
  'rust_max_h_full': '.max_h_full()' in rv,
  'rust_scroll': '.overflow_y_scroll()' in rv,
  'rust_line_max_w': line_no(rv,'.max_w(px(600.))'),
  'rust_line_scroll': line_no(rv,'.overflow_y_scroll()'),
 },
 'modal_behavior':{
  'oracle_root_inert': 'appRoot.inert = true' in oracle['onboarding_tsx'],
  'oracle_tab_owned': "event.key !== 'Tab'" in oracle['modal_layer'],
  'oracle_escape_owned': "event.key === 'Escape'" in oracle['modal_layer'],
  'rust_overlay_occlude': '.occlude()' in rv,
  'rust_keydown_overlay': '.on_key_down(cx.listener(Self::key_down))' in rv,
  'rust_tab_focuses_button': '"tab" =>' in rv and 'self.button.focus(window)' in rv,
  'rust_enter_only_focused_button': '"enter" | "space" if !disabled && self.button.is_focused(window)' in rv,
  'rust_escape_prevented': '"escape" => window.prevent_default()' in rv,
  'rust_stop_propagation': 'cx.stop_propagation()' in rv,
  'rust_shell_is_visible_use_count': rm.count('is_visible()'),
 },
 'reduced_motion':{
  'oracle_media_disables_animation': '@media (prefers-reduced-motion: reduce)' in oracle['modal_css'] and 'animation: none' in oracle['modal_css'],
  'rust_view_has_conditional': 'if self.overlay.reduce_motion' in rv,
  'rust_shell_hardcoded_false': 'reduce_motion: false' in rm,
  'rust_shell_line': line_no(rm,'reduce_motion: false'),
 },
 'version':{
  'oracle_version': oracle['appboot_pkg']['version'],
  'oracle_bin_reads_runtime': 'getDshRuntimeVersion()' in oracle['bin'],
  'oracle_commander_version': ".version(version, '-V, --version'" in oracle['args'],
  'rust_shipped_config_version_arm': '"-V" | "--version" if inline.is_none() => return Ok(Command::Version)' in rc,
  'rust_shipped_main_prints_version': 'println!("{}", dsh_runtime_version())' in rmain,
  'rust_default_version_literal': '0.2.3-alpha.2',
  'rust_reads_dsh_runtime_version_env': 'std::env::var("DSH_RUNTIME_VERSION")' in rust['compat_rs'],
  'oracle_reads_dsh_runtime_version_env': 'DSH_RUNTIME_VERSION' in oracle['compat'],
  'oracle_version_source_package_manifest': "new URL('../package.json', import.meta.url)" in oracle['compat'],
  'rust_config_line': line_no(rc,'"-V" | "--version"'),
  'rust_main_line': line_no(rmain,'println!("{}", dsh_runtime_version())'),
 },
 'blob_continuity':{},
}
for f in ['rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh/src/config.rs','rust/apps/dsh/src/main.rs','rust/crates/client/ui-settings-models/src/units/u155c/copy.rs','rust/crates/boot/app-boot/src/units/u093a/compatibility.rs']:
    features['blob_continuity'][f]={'fleet56_central7119':blob(OLD,f),'central4265':blob(COMMIT,f),'changed_since_fleet56':blob(OLD,f)!=blob(COMMIT,f)}
features['generated_at']=datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
features['candidate_commit']=COMMIT
features['oracle_commit']=subprocess.run(['git','-C',str(TS),'rev-parse','HEAD'],text=True,capture_output=True).stdout.strip()
(ART/'static-analysis.json').write_text(json.dumps(features,indent=2,sort_keys=True))
print(json.dumps(features,indent=2,sort_keys=True))
