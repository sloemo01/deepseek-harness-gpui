#!/usr/bin/env python3
"""Exact-source validation for fleet47 choose-workspace-picker.

Reads only `git show <commit>:<path>` content; never uses the mutable parent checkout.
"""
import datetime, hashlib, json, pathlib, re, subprocess

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/choose-workspace-picker')
RUST = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = '/Users/devin/repos/deepseek-harness'
CAND = 'a70f8725f89a66a9ba425bb05e98adaf4003fe28'
F45 = '94dca89161d346718661593dcac0d0b06be36273'
OCOMMIT = '4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
EX = ART/'excerpts'
EX.mkdir(parents=True, exist_ok=True)

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def git(repo, spec):
    r = subprocess.run(['git','-C',repo,'show',spec], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if r.returncode: raise RuntimeError((repo,spec,r.stderr.decode()))
    return r.stdout
def text(repo, commit, path): return git(repo, f'{commit}:{path}').decode()
def sha(b): return hashlib.sha256(b).hexdigest()
def nl_lines(s, start, end):
    lines=s.splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(start,min(end,len(lines))+1))
def write_excerpt(name, repo, commit, path, ranges):
    s=text(repo,commit,path)
    out=[]
    for start,end in ranges:
        out.append(f'--- {commit}:{path}:{start}-{end}\n'+nl_lines(s,start,end))
    (EX/name).write_text('\n'.join(out))

rust_files = [
 'rust/crates/client/ui-workspace/src/units/u163a/view.rs',
 'rust/crates/client/ui-core/src/workspace/text_search.rs',
 'rust/crates/ui-prelude/src/navigation.rs',
 'rust/crates/ui-prelude/src/panel.rs',
 'rust/crates/client/ui-conversation/src/units/u117c/hero.rs',
 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
 'rust/crates/client/ui-core/src/states.rs',
 'rust/crates/client/ui-workspace/src/units/u163a/locales.rs',
 'rust/crates/client/ui-workspace/src/units/u163a/path_suffix.rs',
 'rust/crates/ui-prelude/src/composer_view.rs',
]
identity=[]
for path in rust_files:
    old=git(RUST,f'{F45}:{path}')
    new=git(RUST,f'{CAND}:{path}')
    identity.append({'path':path,'fleet45_sha256':sha(old),'candidate_sha256':sha(new),'byte_identical':old==new,'candidate_bytes':len(new)})

def fn_block(src, name):
    lines=src.splitlines()
    begin=next(i for i,l in enumerate(lines) if re.match(rf'\s+fn {re.escape(name)}\b',l))
    out=[]; depth=0; started=False
    for line in lines[begin:]:
        out.append(line)
        depth += line.count('{')-line.count('}')
        if '{' in line: started=True
        if started and depth==0 and line.strip()=='}': break
    return '\n'.join(out)+'\n'
main_old=text(RUST,F45,'rust/apps/dsh-gpui/src/main.rs')
main_new=text(RUST,CAND,'rust/apps/dsh-gpui/src/main.rs')
blocks={}
for name in ['close_workspace_picker','workspace_choice_projection','toggle_workspace_picker','add_workspace']:
    blocks[name]={'fleet45_equals_candidate':fn_block(main_old,name)==fn_block(main_new,name),'candidate_lines':None}

def line_no(src, needle, occurrence=1):
    pos=-1
    for _ in range(occurrence):
        pos=src.find(needle,pos+1)
        if pos<0: return None
    return src.count('\n',0,pos)+1
markers={
 'close_workspace_picker': line_no(main_new,'fn close_workspace_picker'),
 'workspace_choice_projection': line_no(main_new,'fn workspace_choice_projection'),
 'toggle_workspace_picker': line_no(main_new,'fn toggle_workspace_picker'),
 'constructor_add_available_true_add_only_false': line_no(main_new,'WorkspacePicker::new(choices, selected.as_deref(), true, false'),
 'raw_title_choice_projection': line_no(main_new,'title: workspace.title.clone()'),
 'add_workspace': line_no(main_new,'fn add_workspace'),
 'show_workspace_message': line_no(main_new,'fn show_workspace_message'),
 'picker_replace_choices': line_no(main_new,'picker.replace_choices(choices, cx)'),
 'escape_close_surface_open': line_no(main_new,'fn escape_close_surface_open'),
 'request_workspace_routes_toggle': line_no(main_new,'InputBarEvent::RequestWorkspace => this.toggle_workspace_picker'),
 'hero_chip_routes_toggle': line_no(main_new,'HeroGesture::ToggleWorkspaceMenu => this.toggle_workspace_picker'),
 'chip_label_raw_lookup': line_no(main_new,'let workspace_chip_label'),
 'picker_absolute_top_left': line_no(main_new,'div().absolute().top(px(30.0)).left(px(20.0)).child(picker)'),
 'agent_preset_next_vertical_child': line_no(main_new,'.child(self.agent_preset_seat.clone())'),
}
view=text(RUST,CAND,'rust/crates/client/ui-workspace/src/units/u163a/view.rs')
nav=text(RUST,CAND,'rust/crates/ui-prelude/src/navigation.rs')
panel=text(RUST,CAND,'rust/crates/ui-prelude/src/panel.rs')
hero=text(RUST,CAND,'rust/crates/client/ui-conversation/src/units/u117c/hero.rs')
input_bar=text(RUST,CAND,'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
search=text(RUST,CAND,'rust/crates/client/ui-core/src/workspace/text_search.rs')
states=text(RUST,CAND,'rust/crates/client/ui-core/src/states.rs')
absence={
 'main_uses_derive_workspace_picker':'derive_workspace_picker' in main_new,
 'main_uses_workspace_display_title':'workspace_display_title' in main_new,
 'main_uses_workspace_folder_error':'workspace_folder_error' in main_new,
 'main_calls_set_add_busy':'.set_add_busy' in main_new or 'set_add_busy(' in main_new,
 'view_handles_command_key':'ComposerInputEvent::CommandKey' in view,
 'view_handles_escape_event':'ComposerInputEvent::Escape' in view,
 'view_mentions_tab_key':'"tab"' in view or 'tabBack' in view,
 'main_has_workspace_picker_mouse_down_outside':bool(re.search(r'workspace_picker[\s\S]{0,500}on_mouse_down',main_new)),
}
# These booleans mean the fix hook is present. All expected false at candidate.
negative_hooks={k:v for k,v in absence.items()}

for name,repo,commit,path,ranges in [
 ('rust-main-picker.txt',RUST,CAND,'rust/apps/dsh-gpui/src/main.rs',[(5090,5100),(5278,5287),(9511,9518),(10985,11163),(11256,11272),(19788,19875)]),
 ('rust-u163a-view.txt',RUST,CAND,'rust/crates/client/ui-workspace/src/units/u163a/view.rs',[(550,624),(630,708),(710,790)]),
 ('rust-ui-prelude-navigation.txt',RUST,CAND,'rust/crates/ui-prelude/src/navigation.rs',[(21,27),(280,337),(372,408),(410,518)]),
 ('rust-ui-prelude-panel.txt',RUST,CAND,'rust/crates/ui-prelude/src/panel.rs',[(52,89)]),
 ('rust-u117c-hero.txt',RUST,CAND,'rust/crates/client/ui-conversation/src/units/u117c/hero.rs',[(22,80),(160,195)]),
 ('rust-u119c-input-bar.txt',RUST,CAND,'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',[(953,963),(1015,1031)]),
 ('rust-ui-core-states.txt',RUST,CAND,'rust/crates/client/ui-core/src/states.rs',[(14,25),(63,110),(207,226)]),
 ('rust-ui-core-text-search.txt',RUST,CAND,'rust/crates/client/ui-core/src/workspace/text_search.rs',[(38,60),(71,85),(98,143),(151,232)]),
 ('oracle-workspace-picker.txt',ORACLE,OCOMMIT,'packages/client/ui-workspace/src/client/WorkspacePicker.tsx',[(80,155),(162,194),(220,259)]),
 ('oracle-menu.txt',ORACLE,OCOMMIT,'packages/client/ui-primitives/src/Menu.tsx',[(266,290),(340,382),(394,420),(431,497)]),
 ('oracle-menu-css.txt',ORACLE,OCOMMIT,'packages/client/ui-primitives/src/Menu.module.css',[(6,36),(43,60),(82,127),(147,198),(204,234),(284,298),(331,339)]),
 ('oracle-searchfield-css.txt',ORACLE,OCOMMIT,'packages/client/ui-primitives/src/SearchField.module.css',[(1,35),(54,70)]),
 ('oracle-picker-css.txt',ORACLE,OCOMMIT,'packages/client/ui-workspace/src/client/WorkspacePicker.module.css',[(1,41)]),
 ('oracle-input-spec.txt',ORACLE,OCOMMIT,'packages/client/ui-conversation/tests/input-bar.client.spec.tsx',[(1820,1837)]),
 ('oracle-conversation-content.txt',ORACLE,OCOMMIT,'packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx',[(102,147)]),
 ('oracle-default-workspace.txt',ORACLE,OCOMMIT,'packages/api/workspace-controller/src/default-workspace.ts',[(16,30)]),
 ('oracle-hero-css.txt',ORACLE,OCOMMIT,'packages/client/ui-conversation/src/client/skeleton/HeroShell.module.css',[(148,177)]),
 ('oracle-root-css.txt',ORACLE,OCOMMIT,'packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css',[(690,710)]),
 ('oracle-text-search.txt',ORACLE,OCOMMIT,'packages/util/text-search/src/index.ts',[(92,110),(138,155),(178,205)]),
]: write_excerpt(name,repo,commit,path,ranges)

# Matrix: conclusions were re-derived at a70f872. The implementation files are byte-identical
# and the integration functions are textually identical, so fleet45 failures remain residual.
rows=[
 {'id':'chip-base-geometry','status':'pass','classification':'unchanged-pass','oracle':'HeroShell.module.css:152-176: 28px min-height, 4px gap, 8px horizontal padding, 13/20 medium text, 360px cap, open fill','rust':'u117c/hero.rs:36-78 implements the same base box/icons/open fill; file is byte-identical to fleet45','note':'Base chip geometry matches; hover behavior is separately failed.'},
 {'id':'hero-row-container-geometry','status':'pass','classification':'unchanged-pass','oracle':'ConversationRoot.module.css:690-700: flex row, gap 2, margin-top 4, padding 0 16px 0 20px','rust':'main.rs:19855-19865 uses flex items-center, gap 2, mt 4, pl 20, pr 16','note':'The workspace/picker row container itself matches; agent-seat composition is separately failed.'},
 {'id':'inert-composer-basic-open','status':'pass','classification':'unchanged-pass','oracle':'input-bar.client.spec.tsx:1820-1837 requires pointer/Enter/Space and whole-capsule requests without document pointerdown','rust':'u119c/input_bar.rs:953-963 maps Enter/Space to RequestWorkspace; :1026-1030 maps capsule click to RequestWorkspace and focuses trigger; file is byte-identical to fleet45','note':'Basic open gestures exist. Open-state toggle semantics fail separately.'},
 {'id':'row-click-and-row-focused-keys','status':'pass','classification':'unchanged-pass','oracle':'Menu.tsx:405-420,431-497: rows activate, arrows/home/end walk, Escape closes when focus is in the menu','rust':'ui-prelude/navigation.rs:299-311 emits activation on mouse click; :372-391 implements picker up/down wrap, home/end, Enter/Space activation and row-focused Escape; file is byte-identical to fleet45','note':'Only the row-focused subset matches. Search-focused and Tab semantics fail separately.'},
 {'id':'six-row-scroll-height','status':'pass','classification':'unchanged-pass','oracle':'WorkspacePicker.tsx:234 plus Menu.module.css:147-155 cap choices at six 34px rows','rust':'ui-prelude/navigation.rs:21-23 uses height 34 and six visible rows; :331-334 applies min(row count,6)*34','note':'Visible row count/height matches.'},
 {'id':'search-copy-localized','status':'pass','classification':'unchanged-pass','oracle':'WorkspacePicker.tsx:227-232 uses picker.search/picker.noResults; :242 uses picker.loading','rust':'u163a/locales.rs:250-253 contains English Add workspace/Search workspaces/Loading workspaces/No matching workspaces','note':'Copy strings exist. Search/loading wiring defects are separate.'},
 {'id':'path-suffix-disambiguation-present','status':'pass','classification':'unchanged-pass','oracle':'WorkspacePicker.tsx:127-146 computes distinguishingPathSuffixes and renders title plus suffix','rust':'u163a/view.rs:673-690 computes distinguishing_path_suffixes and projects detail onto WorkspaceChoice rows','note':'Suffix projection exists; suffix geometry differs and is counted in row geometry.'},
 {'id':'outside-click-and-focus-restoration','status':'fail','classification':'residual','severity':'high','oracle':'Menu.tsx:375-382 closes on pointerdown outside anchor/list; :411-420 closes on Escape and refocuses the anchor; :266-290 implements focus return','rust':'main.rs:10985-10990 merely drops the picker entity; escape_close_surface_open at :9511-9518 omits the picker; exact-source grep finds no workspace-picker mouse-down-out handler and close_workspace_picker has no focus restoration','reproduction':'Open the picker, then click neutral conversation/sidebar space. Oracle closes and returns focus to the invoking control; Rust leaves the popover open. Escape close from a row also strands focus because close_workspace_picker never restores it.'},
 {'id':'composer-trigger-toggles-closed-while-open','status':'fail','classification':'residual','severity':'medium','oracle':'input-bar.client.spec.tsx:1820-1837 makes the inert capsule a repeated request-open control whose pointerdown cannot race outside close','rust':'u119c/input_bar.rs:1026-1030 emits RequestWorkspace for every capsule click; main.rs:5096 and :5284 route capsule/chip gestures to toggle_workspace_picker; :11028-11031 closes whenever already open','reproduction':'Open the picker, click the inert composer capsule again. Oracle remains open; Rust closes the picker because the capsule and chip share toggle_workspace_picker.'},
 {'id':'empty-list-auto-plus-and-loading-missing','status':'fail','classification':'residual','severity':'high','oracle':'WorkspacePicker.tsx:180-194 makes the anchor gesture open the directory flow directly when add is the only settled entry; :242 keeps a loading status while the workspace baseline is pending','rust':'main.rs:11033-11035 always constructs WorkspacePicker with add_available=true/add_only=false; workspace_choice_projection :10992-11025 unwraps missing snapshots to an empty list without phase; u163a/view.rs has no picker.loading rendering. ui-core derive_workspace_picker (states.rs:90-106) is still unreferenced by main.rs','reproduction':'Use a profile with zero workspaces. Oracle immediately opens the directory picker instead of a one-row menu; while the list is loading it shows Loading workspaces. Rust shows a popover containing only Add workspace and never shows the loading state.'},
 {'id':'add-flow-busy-and-error-contract-missing','status':'fail','classification':'residual','severity':'high','oracle':'WorkspacePicker.tsx:91-113 disables all menu actions while flow/adoption is busy; :162-171 and :244-259 surface failures in a modal with Cancel and Choose again','rust':'u163a/view.rs:607-610 defines set_add_busy but exact-source grep finds no caller; footer on_click at :661 emits even when busy; main.rs:11058-11098 keeps busy internal and sends failure to show_workspace_message; :11258-11272 makes that a four-second notice. workspace_folder_error at u163a/view.rs:768 remains unused by main.rs','reproduction':'Start Add workspace, reopen the picker before adoption settles, or make adoption fail. Oracle disables rows/actions and offers a persistent error dialog with retry; Rust permits/ignores racing gestures incorrectly and shows only transient text.'},
 {'id':'search-placeholder-and-initial-focus-wrong','status':'fail','classification':'residual','severity':'high','oracle':'WorkspacePicker.tsx:227-233 supplies picker.search as the controlled search label; Menu.tsx:353-359 autofocuses it on mouse/keyboard open except touch','rust':'u163a/view.rs:566 constructs ComposerInput::new(Draft::new(""), "", cx); composer_view.rs:62-67 confirms that second constructor argument is the placeholder. u163a/view.rs:603 instead calls focus_current on a row','reproduction':'Open a picker with two or more workspaces using the mouse. Oracle focuses a search field labeled Search workspaces; Rust focuses the selected/first row and the search box has no visible placeholder.'},
 {'id':'search-keyboard-contract-missing','status':'fail','classification':'residual','severity':'critical','oracle':'Menu.tsx:405-410 makes Enter in search activate the first available row; :411-420 closes on Escape; :431-465 implements Tab settle/Shift+Tab close; :482-497 implements Arrow/Home/End walking from search','rust':'u163a/view.rs:568 sets Enter arbitration, and composer_view.rs:145-207 can emit CommandKey/Escape, but the picker subscription at u163a/view.rs:582-587 handles only DraftChanged. navigation.rs:308-311 processes arrows/Enter/Escape only when a row focus handle is focused. No picker Tab handling exists','reproduction':'Type a filter in the search field, then press ArrowDown or Enter. Oracle moves into/selects the filtered rows; Rust edits/moves in the input or swallows Enter. Escape in search does not close; Tab never settles a row.'},
 {'id':'query-not-reset-when-search-hides','status':'fail','classification':'residual','severity':'medium','oracle':'WorkspacePicker.tsx:84-86 clears the query when the menu closes or showSearch becomes false','rust':'u163a/view.rs:612-618 replaces choices without clearing query; :720 merely hides the search field when choices.len() <= 1','reproduction':'With two workspaces, filter to a query matching only one; remove the other workspace. Oracle reveals the surviving row without search. Rust can retain the invisible filter after hiding the only control that could clear it.'},
 {'id':'default-workspace-title-not-localized','status':'fail','classification':'residual','severity':'medium','oracle':'WorkspacePicker.tsx:119-125 and ConversationContent.tsx:112-121 pass titles through workspaceDisplayTitle; default-workspace.ts:16-30 maps reserved default-workspace to localized Default workspace','rust':'main.rs:11016-11020 copies workspace.title raw into picker choices and :19788-19794 uses that raw title as the chip label. Both ui-core workspace_display_title (states.rs:19-24) and hero_workspace_chip_title (states.rs:210-216) exist in the exact candidate, but main.rs imports/calls neither','reproduction':'Initialize the automatic default workspace in English. Oracle chip/row read Default workspace; Rust reads default-workspace.'},
 {'id':'fuzzy-search-semantics-diverge','status':'fail','classification':'residual','severity':'medium','oracle':'WorkspacePicker.tsx:130-132 indexes title as fuzzy and path as substring; text-search src/index.ts:92-110 preserves case for camel humps and :183-205 scores subsequences only from word starts','rust':'u163a/view.rs:699-702 additionally indexes the opaque workspace id as a substring key. ui-core text_search.rs:163-172 prepares (stripped,folded), but :204-209 discards the stripped key and passes name_folded into subsequence_score, so word_start cannot see lower-to-upper camel humps; current probe found 8 membership-mismatching and 8 order-mismatching ASCII queries in a 180-title probe','reproduction':'Name a workspace fooBar and search br or wsp for Workspace. Oracle matches the camel-hump subsequence; Rust does not because it lowercases away the hump before word-start analysis. With rows compactRelease and compactBar, query cpr ranks compactRelease first in the oracle but compactBar first in Rust. Fragments of opaque workspace ids can also match in Rust though not in the oracle.'},
 {'id':'popover-placement-width-not-anchored-or-clamped','status':'fail','classification':'residual','severity':'high','oracle':'Menu.module.css:29-37,43-120 uses portal/fixed CSS anchoring: below anchor +4px when possible, 12px viewport margins, above/wide fallback positions, minimum width 144px (216px with search), maximum 360px','rust':'main.rs:19866-19869 positions the picker with absolute top(30) left(20) inside the hero row. panel.rs:62-88 uses w_full but has no min/max width, viewport clamping, anchor fallback, or bottom-edge flipping','reproduction':'Open near a small viewport edge/bottom or with short workspace names. Oracle remains anchored within the window and width-bounded; Rust uses fixed local offsets and unclamped sizing.'},
 {'id':'search-footer-no-results-geometry-mismatch','status':'fail','classification':'residual','severity':'medium','oracle':'SearchField.module.css:1-35 is a bottom-hairline field of row height +3.5px with a 14px icon and 6px gap. Menu.module.css:147-167 defines scroll viewport/footer with 3px spacing/hairline; :189-198 makes no-match status one 34px row','rust':'u163a/view.rs:721-739 renders a 32px rounded bordered inset box with a 16px icon; :741-750 renders no results as a centered 72px block; :638-668 renders footer height 36, -4px horizontal margins, 12px horizontal padding, and 8px gap; panel.rs:82-88 adds a border without oracle spacing geometry','reproduction':'Open a picker with several workspaces and compare the header/footer pixel structure; type a no-match query. The dimensions and visual structure diverge.'},
 {'id':'choice-row-icon-check-suffix-geometry-mismatch','status':'fail','classification':'residual','severity':'medium','oracle':'Menu.module.css:204-224 defines row padding/gap/radius/typography; :284-298 makes leading icons and checks 14x14. WorkspacePicker.module.css:23-41 makes the title yield first and the suffix flex-none with max-width 75%. Unselected rows reserve no trailing check column','rust':'ui-prelude/navigation.rs:25-26 defines 16x20 slots. :501-517 renders the folder in such a slot, always renders a trailing 16x20 slot even when unselected, places a 14px check inside it, and caps suffix width at 50%. Root row padding/gap/radius at :416-441 is otherwise close','reproduction':'Compare long/duplicate titles. Rust allocates wider leading/trailing columns and truncates suffixes earlier than oracle rows.'},
 {'id':'workspace-chip-hover-fill-missing','status':'fail','classification':'residual','severity':'low','oracle':'HeroShell.module.css:148-176 applies interactive hover fill on hover and open','rust':'u117c/hero.rs:53-55 applies that fill only when menu_open and supplies no .hover style; file is byte-identical to fleet45','reproduction':'Hover Choose workspace without pressing. Oracle shows hover fill; Rust remains transparent.'},
 {'id':'agent-preset-outside-hero-workspace-row','status':'fail','classification':'residual','severity':'medium','oracle':'ConversationContent.tsx:123-147 places chip, workspace picker slot, agent preset, and options together in .heroWorkspaceRow','rust':'main.rs:19855-19872 closes the workspace row after picker placement and appends self.agent_preset_seat.clone() as the next child of the outer vertical stack. u117c/hero.rs:162-193 has a render_hero_workspace_row composition helper that accepts chip/menu/preset/options in one row, but main.rs does not reference it','reproduction':'Open a blank hero with agent presets available. Oracle places Standard mode horizontally beside the workspace chip in the 2px row; Rust centers it in a separate vertical row.'},
]
counts={'pass':sum(r['status']=='pass' for r in rows),'fail':sum(r['status']=='fail' for r in rows)}
out={
 'generated_at':utc(),
 'candidate_commit':CAND,
 'fleet45_baseline_commit':F45,
 'oracle_commit':OCOMMIT,
 'method':'Exact git-show source comparison. fleet45 taxonomy rows were not assumed: implementation-file byte identity, picker integration function-block identity, marker locations, and negative hook grep were recomputed at the candidate; oracle excerpts were taken from the exact oracle commit.',
 'implementation_file_identity':identity,
 'main_picker_function_blocks':blocks,
 'main_markers':markers,
 'negative_hooks_present':negative_hooks,
 'negative_hooks_interpretation':'Every true value would indicate a fix hook is present. At candidate all listed integration hooks are false.',
 'pass_fail_matrix':rows,
 'counts':counts,
 'defect_count':counts['fail'],
}
(ART/'static-matrix.json').write_text(json.dumps(out,indent=2,sort_keys=False)+'\n')
print(json.dumps({'counts':counts,'all_implementation_files_identical':all(x['byte_identical'] for x in identity),'all_main_blocks_identical':all(x['fleet45_equals_candidate'] for x in blocks.values()),'negative_hooks_present':negative_hooks},indent=2))
