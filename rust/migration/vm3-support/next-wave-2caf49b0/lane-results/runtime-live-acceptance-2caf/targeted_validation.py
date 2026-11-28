import sys,time,json,os
sys.path.insert(0,'/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-2caf49b0/lane-results/runtime-live-acceptance-2caf')
import runtime_driver as r
r.spawn('targeted')
os.environ['DSH_TRACE_STOP']='1'
# NOTE spawn env is fixed before launch, so patch driver spawn cannot retroactively set; product diagnostic still inferred from events.
r.memory('targeted-base')
# corrected stats/usage validation
r.click_rel(.845,.968,'stats-pills-corrected')
time.sleep(1.2); r.shot('40-stats-pills-panel.png')
r.key(53); time.sleep(.3)
r.click_rel(.845,.799,'usage-pill-corrected')
time.sleep(1.2); r.shot('41-turn-usage-panel.png')
r.key(53); time.sleep(.3)
# settings corrected
r.click_rel(.16,.961,'sidebar-settings-button-corrected')
time.sleep(1.5); r.shot('42-settings-open.png')
r.shot_rel('zoom-42-settings-permission-catalog.png',.13,.18,.55,.48)
r.click_rel(.581,.465,'settings-theme-dark')
time.sleep(.5); r.shot('43-settings-dark.png')
r.click_rel(.723,.465,'settings-theme-system')
time.sleep(.5); r.shot('44-settings-system.png')
r.key(53); time.sleep(.4); r.shot('45-settings-closed.png')
# cancellation trace/evidence using click coordinates validated already
r.click_rel(.47,.84,'composer-input-targeted')
r.type_text('Count from 1 to 200 with one number per line and no extra commentary.')
r.key(36); time.sleep(2.0)
r.key(53); time.sleep(.2); r.key(53); time.sleep(1.0)
r.shot('46-targeted-double-escape-state.png')
r.key(36)
time.sleep(5)
r.quit_current('targeted')
time.sleep(.7)
print('done')
