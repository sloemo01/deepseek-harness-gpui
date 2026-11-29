#!/usr/bin/env python3
"""Machine pixel observations for fleet60 right-sidebar screenshots."""
import json,pathlib,subprocess,time,collections,hashlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/right-sidebar-panels-residual')
SHOTS=ART/'screenshots'
def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
def raw_png(p):
 out=subprocess.check_output(['sips','-g','pixelWidth','-g','pixelHeight',str(p)],text=True)
 w=int(out.split('pixelWidth:')[1].split()[0]); h=int(out.split('pixelHeight:')[1].split()[0])
 raw=subprocess.check_output(['ffmpeg','-loglevel','error','-i',str(p),'-f','rawvideo','-pix_fmt','rgba','-'])
 return w,h,raw
def metrics(name,region):
 p=SHOTS/name
 if not p.exists():return None
 w,h,raw=raw_png(p); x0,y0,x1,y1=region; total=(x1-x0)*(y1-y0); nonwhite=dark=colored=0
 for y in range(y0,y1):
  base=y*w*4
  for x in range(x0,x1):
   i=base+x*4; r,g,b=raw[i],raw[i+1],raw[i+2]
   if min(r,g,b)<250: nonwhite+=1
   if max(r,g,b)<170: dark+=1
   if max(r,g,b)-min(r,g,b)>35 and max(r,g,b)>120: colored+=1
 return {'file':'screenshots/'+name,'region':region,'total_px':total,'nonwhite_px':nonwhite,'nonwhite_ratio':round(nonwhite/total,8),'dark_px':dark,'dark_ratio':round(dark/total,8),'colored_px':colored}
# Window/panel geometry: primary and quick both x=160,y=190,w=1280,h=820; right crop is [864,190,1440,1010].
window={'x':160,'y':190,'width':1280,'height':820}
expected=round(1280*.45)
observed=1440-864
region=[870,250,1438,1000]
files=['04-browser-open-initial.png','04b-browser-example-after-5s.png','05-terminal-shortcut.png','06-terminal-after-owner-wait.png','07-shell-prompt-echo.png','08-cmd-t-effect.png','12-quick-first-terminal.png','13-quick-cmd-t-after-5s.png']
rows=[m for f in files if (m:=metrics(f,region))]
obs={
 'generated_at':utc(),
 'geometry_pixel_analysis':{
  'window':window,
  'expected_width_css_px':expected,
  'observed_width_css_px':observed,
  'right_panel_left_border_blue_x':[863,864],
  'right_panel_right_window_x':1440,
  'right_crop':'screenshots/01a-start-guide-right576.png and other *-right576.png crops are exactly [864,190,1440,1010]',
  'static_formula':'main.rs:20869-20874 uses max(RIGHTBAR_MIN, round(viewport * RIGHTBAR_DEFAULT_RATIO)); ui-core layout constants match oracle 300/0.7/0.45 and compute_columns clamp/solver'
 },
 'observations':{
  'start_guide':'01-start-guide.png and independent quick 10-quick-start-guide.png show four vertically adjacent cards: Workspace files, New terminal, Browser, More tools. Browser is directly visible. The New-terminal card also exposes a shell chevron.',
  'browser_initial':'04-browser-open-initial.png shows a Browser tab, browser toolbar, HTTP(S) placeholder, and start copy; workspace-scoped native construction did not prevent first use in this seeded workspace.',
  'browser_loaded':'04b-browser-example-after-5s.png shows tab/address example.com / https://example.com/ and real Example Domain web content inside the native right sidebar. This revalidates the real WKWebView carrier at d6e23593.',
  'more_menu':'02-more-tools-menu.png and independent unobstructed 11-quick-more-tools-menu.png show only Browse other plugins and Create your plugin. There are no Browser/terminal/custom tool entries and no pin rows.',
  'shell_menu':'03-shell-menu.png shows zsh checked first and bash second. That matches the oracle/default-shell-first contract on this macOS host whose login shell is zsh, and is a fleet58 ordering change fixed at this candidate.',
  'terminal_primary_blank':'05-terminal-shortcut.png at 1.5 seconds and 06-terminal-after-owner-wait.png five seconds later are blank below the zsh tab: no loading/creating/connecting status and no prompt. Pixel metrics record zero dark pixels in the measured viewport for both.',
  'shell_echo':'07-shell-prompt-echo.png shows output RSP58_SHELL_OK and a zsh prompt after typing, but not the typed echo RSP58_SHELL_OK command line or the pre-existing initial prompt history. The inherited probe label says RSP58 even though this is the fleet60 candidate run.',
  'cmd_t':'08-cmd-t-effect.png shows Browser plus two zsh tabs after Cmd-T; the new active zsh view is blank. Quick 13-quick-cmd-t-after-5s.png also shows two zsh tabs and a blank active viewport five seconds after Cmd-T. Cmd-T therefore still does not open Browser.',
  'terminal_quick_blank':'12-quick-first-terminal.png correctly shows a transient Connecting... status and cursor 1.5 seconds after Ctrl-backquote. However 13-quick-cmd-t-after-5s.png remains completely blank five seconds after Cmd-T created a second zsh tab. Thus the oracle startup status path partially appears, but the shortcut-created terminal blank/baseline defect remains residual.'
 },
 'viewport_pixel_analysis':rows,
 'visual_inspection_note':'Visual observations were made directly from the listed PNGs; pixel counts are machine-generated over region [870,250,1438,1000].'
}
(ART/'runtime-observations.json').write_text(json.dumps(obs,indent=2,sort_keys=True))
print(json.dumps({'rows':len(rows),'dark':{r['file']:r['dark_px'] for r in rows}},sort_keys=True))
