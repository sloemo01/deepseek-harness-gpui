import sys,time
sys.path.insert(0,'/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-2caf49b0/lane-results/runtime-live-acceptance-2caf')
import runtime_driver as r
r.spawn('targeted2')
# Open existing session and inspect footer affordances.
r.click_rel(.17,.47,'existing-session-row')
time.sleep(1.5); r.shot('50-existing-session-loaded.png')
r.click_rel(.845,.968,'stats-pills-in-session')
time.sleep(1.0); r.shot('51-stats-pills-panel.png')
r.key(53); time.sleep(.3)
# Settings gear opens menu; choose Settings menu item.
r.click_rel(.16,.961,'settings-gear')
time.sleep(.5)
r.click_rel(.16,.82,'settings-menu-item')
time.sleep(1.4); r.shot('52-settings-open.png')
r.shot_rel('zoom-52-settings-permission-catalog.png',.12,.18,.56,.5)
r.click_rel(.581,.465,'settings-theme-dark')
time.sleep(.4); r.shot('53-settings-dark.png')
r.click_rel(.723,.465,'settings-theme-system')
time.sleep(.4); r.shot('54-settings-system.png')
r.key(53); time.sleep(.3); r.shot('55-settings-closed.png')
r.quit_current('targeted2')
print('done')
