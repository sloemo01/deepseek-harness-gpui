import json, pathlib, datetime
art = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/right-sidebar-start-cards')
src = art/'sources'
oracle_guide = (src/'oracle-GuideBody.txt').read_text()
oracle_css = (src/'oracle-GuideBody-css.txt').read_text()
oracle_term = (src/'oracle-TerminalGuide.txt').read_text()
oracle_term_css = (src/'oracle-TerminalGuide-css.txt').read_text()
oracle_browser = (src/'oracle-browser-definition.txt').read_text()
rust = (src/'rust-main-guide.txt').read_text()
rust_open = (src/'rust-main-open-pages.txt').read_text()

def has(text, needle): return needle in text
checks = [
  dict(id='copy.start', surface='Start tab', oracle='ui-sidebar-right/src/client/locales.ts:91', rust='ui-sidebar-right/u161a/locales.rs:91', expected='Start', actual='Start', status='pass', method='exact locale string comparison'),
  dict(id='copy.workspace', surface='Workspace files card', oracle='ui-sidebar-files/src/client/locales.ts:85-86', rust='ui-sidebar-files/u162a/locales.rs:91-95', expected='Workspace files / Browse files in this session\'s workspace', actual='same strings', status='pass', method='exact locale string comparison'),
  dict(id='copy.terminal', surface='New terminal card', oracle='ui-sidebar-terminal/src/client/locales.ts:36-37', rust='ui-sidebar-terminal/u168c/locales.rs:60-62', expected='New terminal / Run commands in the Session workspace', actual='same strings', status='pass', method='exact locale string comparison'),
  dict(id='copy.more', surface='More tools card', oracle='ui-sidebar-right/src/client/locales.ts:92', rust='ui-sidebar-right/u161a/locales.rs:92', expected='More tools', actual='More tools', status='pass', method='exact locale string comparison'),
  dict(id='geometry.card', surface='all three named cards', oracle='GuideBody.module.css:46-62 and TerminalGuide.module.css:1', rust='apps/dsh-gpui/src/main.rs:14013-14027,14071-14087,14101-14123', expected='width 380; max-width 100%; min-height 56; padding 14px 20px; gap 14; radius XL=20; border 0.5 l3; bg layer1; centered 26px icon box', actual='same literals/tokens in Rust', status='pass', method='source literal/token comparison'),
  dict(id='geometry.text', surface='Workspace/New terminal/More text', oracle='GuideBody.module.css:91-115; TerminalGuide.module.css:5-8', rust='apps/dsh-gpui/src/main.rs:13963-13995,14041-14065,14137-14152', expected='title 14px/19.6 primary; description 11px/15.4 tertiary; text gap 3; truncation', actual='same literals/colors/truncation in Rust', status='pass', method='source literal/token comparison'),
  dict(id='geometry.hero', surface='Start hero', oracle='GuideBody.tsx:122-124; GuideBody.module.css:30-39', rust='apps/dsh-gpui/src/main.rs:13801-13812', expected='56px compass, margin-bottom 16, specific-guide-hero ink', actual='same size/margin/palette token', status='pass', method='source literal/SVG comparison'),
  dict(id='geometry.order', surface='default guide cards', oracle='files definition order 10; terminal registration order 20; browser definition order 30; More follows entries', rust='apps/dsh-gpui/src/main.rs:14006-14221', expected='Workspace files, New terminal, Browser, More tools', actual='Workspace files, New terminal, More tools; no Browser card render', status='fail', method='registry order and render-chain comparison'),
  dict(id='defect.browser-card-missing', surface='Start tab default cards', oracle='ui-sidebar-browser/src/client/definition.tsx:22-25 declares order-30 Browser guide card; composed in packages/bundle/web-app/cordis.patch.yml:338-339', rust='apps/dsh-gpui/src/main.rs:14068-14101 jumps directly from terminal card construction to More card construction; only open_browser_page dispatch remains at 14164-14165', expected='visible Browser card with Browser/Browse web pages and browser artwork', actual='no visible Browser card; content is 80px shorter, terminal-to-More spacing collapses by 80px, and centered absolute positions shift by 40px', status='fail', method='mechanical absence scan plus oracle registry comparison'),
  dict(id='geometry.overflow-centering', surface='Start guide scrolling geometry', oracle='GuideBody.module.css:16 uses justify-content: safe center; comment lines 4-8 require top-reachability when taller than pane', rust='apps/dsh-gpui/src/main.rs:13790-13800 uses plain justify_center', expected='safe-center fallback to start when content overflows', actual='unsafe centering; top of an overflowing guide can be clipped/unreachable', status='fail', method='exact CSS behavior vs GPUI justification comparison'),
  dict(id='behavior.dynamic-shortcuts', surface='Workspace files/New terminal shortcut chips', oracle='GuideBody.tsx:133,156 and TerminalGuide.tsx:35,81 read the live shortcut catalog; files defaults differ by desktop vs web at ui-sidebar-files/src/client/index.ts:133-139', rust='apps/dsh-gpui/src/main.rs:13996-14005 hardcodes ctrl/backquote and Alt+primary+P key labels', expected='effective current bindings; desktop workspace default primary+P (⌘P on macOS), web default alt+primary+P', actual='hardcoded labels, including web-style ⌥⌘P in the native desktop shell; rebinding cannot update cards', status='fail', method='oracle dataflow comparison'),
  dict(id='behavior.workspace-open-existing', surface='Workspace files card open behavior', oracle='GuideBody.tsx:138-142: openTab(kind,{replaceTab:true}) then close even when a page is revealed', rust='apps/dsh-gpui/src/main.rs:11532-11545 returns early after selecting an existing dock page before guide-close logic at 11546-11562', expected='select/reveal existing Files page and close the guide', actual='selects existing Files page but leaves the source guide tab open', status='fail', method='oracle/control-flow comparison'),
  dict(id='behavior.terminal-shell-trigger', surface='New terminal card shell chooser', oracle='TerminalGuide.tsx:55-81; TerminalGuide.module.css:9-11', rust='apps/dsh-gpui/src/main.rs:13815-13961', expected='20x20 trigger, 14px chevron, shell menu rows and selection/open behavior', actual='same basic geometry and behavior present', status='pass', method='source literal/behavior comparison'),
  dict(id='behavior.more-card', surface='More tools card/menu', oracle='GuideBody.tsx:100-116,161-173; GuideBody.module.css:126-131', rust='apps/dsh-gpui/src/main.rs:14101-14221', expected='click toggles right-aligned menu; open state hover fill; min anchor width 380/max 480; discovery+creation rows in default composition', actual='same basic card/menu geometry and rows path present', status='pass', method='source literal/behavior comparison'),
]
summary = {
  'generated_at': datetime.datetime.now(datetime.UTC).isoformat(),
  'central_commit': 'b94d86436aaa20a324f00ddacd43788c1bc2ffb0',
  'oracle_commit': '4b399c39a6d1479cd84ca591b4d7c88e24d38a96',
  'checks': checks,
  'pass_count': sum(c['status']=='pass' for c in checks),
  'fail_count': sum(c['status']=='fail' for c in checks),
}
(art/'static-matrix.json').write_text(json.dumps(summary, indent=2)+'\n')
print(json.dumps({'pass':summary['pass_count'],'fail':summary['fail_count'],'fail_ids':[c['id'] for c in checks if c['status']=='fail']}, indent=2))
