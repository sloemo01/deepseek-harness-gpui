#!/usr/bin/env python3
import itertools, json

def oracle(v):
    # packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376-383,381,564
    continuable = v['subagent'] and v['continuable']
    primary_stops = v['running'] and not v['subagent'] and not v['sending'] and (v['empty'] or v['blocked'])
    stop_action_undefined = v['cancel_denied']
    primary_disabled = stop_action_undefined if primary_stops else None
    interruptible = v['running'] and (continuable or (v['sending'] and not v['subagent']))
    show_primary = not (v['cancel_denied'] if primary_stops else v['prompt_denied'])
    return dict(primary_stops=primary_stops, primary_disabled=primary_disabled,
                interruptible=interruptible, show_primary=show_primary)

def rust(v):
    # rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175-193,237-241
    primary_stops = v['running'] and not v['subagent'] and not v['sending'] and (v['empty'] or v['blocked'])
    primary_disabled = v['cancel_denied'] if primary_stops else None
    interruptible = v['running'] and (v['continuable'] or (v['sending'] and not v['subagent']))
    show_primary = not (v['cancel_denied'] if primary_stops else v['prompt_denied'])
    return dict(primary_stops=primary_stops, primary_disabled=primary_disabled,
                interruptible=interruptible, show_primary=show_primary)

names=['running','subagent','continuable','sending','empty','blocked','cancel_denied','prompt_denied']
rows=[]; mismatches=[]
for bits in itertools.product([False,True], repeat=len(names)):
    v=dict(zip(names,bits))
    # continuable is only meaningful when a subagent exists in the oracle projection.
    if v['continuable'] and not v['subagent']:
        continue
    o,r=oracle(v),rust(v)
    rows.append({**v,'oracle':o,'rust':r,'match':o==r})
    if o!=r: mismatches.append(rows[-1])
out={'cases':len(rows),'mismatches':mismatches,'mismatch_count':len(mismatches),'rows':rows}
print(json.dumps(out,indent=2))
