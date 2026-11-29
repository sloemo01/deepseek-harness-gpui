#!/usr/bin/env python3
"""Assemble fleet54 thinking-rows-residual matrix, evidence.md, and result.json from generated evidence."""
import json, pathlib
from datetime import datetime, timezone
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/thinking-rows-residual')
CAND='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def load(name,default=None):
    try: return json.loads((OUT/name).read_text())
    except Exception: return default
checks=[
 {'id':'P1','status':'pass','fleet45_overlap':'still passing','surface':'pure reasoning text/summary preparation','oracle':'packages/client/ui-chat/src/client/chat/ReasoningRow.tsx:12-33; packages/client/ui-chat/src/client/reasoning-text.ts:8-24','rust':'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:13-93; rust/crates/client/ui-core/src/chat/format.rs:126-153','evidence':'mechanical-pure-helper-results.json: 5,911 generated paragraph cases plus signature corpus, zero mismatches at this validation run'},
 {'id':'P2','status':'pass','fleet45_overlap':'still passing','surface':'elapsed duration fragments and closed-turn label decision','oracle':'packages/client/ui-chat/src/client/chat/message-chrome.ts:54-64; TurnProcessNodeView.tsx:18-30','rust':'rust/crates/client/ui-core/src/chat/format.rs:194-229; rust/apps/dsh-gpui/src/main.rs:1236-1253','evidence':'mechanical-pure-helper-results.json duration/footer checks; exact candidate main.rs:1236-1253 implements stopped/failure replacement and duration suppression'},
 {'id':'P3','status':'pass','fleet45_overlap':'still passing','surface':'running whale source asset bytes','evidence':'apng-asset-comparison.json byte_identical=true, sha256 0fd990d118113d19af7af4480f2b55d610b103451a08be6f7bf5a146823f8bd3, acTL frames=60; integration defect D7 remains'},
 {'id':'P4','status':'pass','fleet45_overlap':'still passing','surface':'closed Turn footer numeric fragment shaping','oracle':'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.module.css:52-55','rust':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs:917-964','evidence':'candidate transcript.rs:917-964 shapes numeric duration fragments with code font and tnum; this closed-footer pass does not cover running elapsed (D5)'},
 {'id':'P5','status':'pass','fleet45_overlap':'new candidate verified','surface':'fresh binary manifest and hashes','evidence':'binary-verification-complete.json: manifest candidate_commit 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057 and sha256/size match for both manifest-target and fleet54-runtime copies of dsh and dsh-gpui'},
 {'id':'P6','status':'pass','fleet45_overlap':'fixed','surface':'terminal stopped/failed Turn always-open invariant','oracle':'packages/client/ui-chat/src/client/contract/turn-process.ts:49-58; packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:61-66; TurnProcessNodeView.tsx:19,45','rust':'rust/apps/dsh-gpui/src/main.rs:1287-1292,1320; rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2063-2065','evidence':'static-structural-checks.json D4_terminal_always_open_present=true. Exact candidate completed_process_rows treats Error/Aborted/Interrupted as always_open before filtering process rows; replacement stopped/failed footer is non-collapsible.'},
 {'id':'D1','status':'fail','severity':'major','fleet45_overlap':'residual','surface':'streaming Think row state propagation','oracle':'packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:106 passes running={streaming && i === last}; ReasoningRow.tsx:49-67,86-102','rust':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs:92-96,555-560,1619-1639,1928-1933; rust/crates/client/ui-chat/src/browser.rs:202-208,289-296','defect':'Streaming reasoning still cannot enter the oracle running state in the production flat GPUI transcript. Row::Reasoning carries no running bit, BrowserAssistantBlock::Reasoning carries only text, push_browser_row drops BrowserAssistantRow.status for reasoning blocks, and the production flat renderer hard-codes reasoning_row_model(text, false, open, true). The running-capable assistant helper still has no GPUI shell caller.','reproduction':'Run a reasoning-capable turn. While assistant status is running and reasoning chunks arrive before prose, inspect the Think row: the production row is always built with running=false, so the oracle streaming summary rule, data-state=running behavior, and active shimmer cannot occur.'},
 {'id':'D2','status':'fail','severity':'major','fleet45_overlap':'residual (changed manifestation)','surface':'Think row shimmer, disclosure chrome, streaming clipping, and body geometry','oracle':'ReasoningRow.tsx:68-102; ReasoningRow.module.css:41-77; DisclosureRow.tsx:74-117; DisclosureRow.module.css:52-115; TextShimmer.tsx:37-55; TextShimmer.module.css:34-77','rust':'rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:151-221','defect':'Think row presentation is still not oracle-equivalent. The candidate contains no text_shimmer call in its reasoning renderer: the title is plain text and the summary only receives a static shimmer color when model.running is true (unreachable through D1). Collapsed rows still use a constant think icon with no oracle hover chevron-down affordance; streaming summaries still use text ellipsis instead of the oracle fade mask plus clip treatment; expanded body geometry remains fixed 13/20 with a 22px indent rather than delta-aware oracle geometry.','reproduction':'Stream reasoning with a long first-line summary and hover the collapsed Think row, then expand it at non-default font delta. Oracle shows active masked sweep, hover chevron affordance, fade/clipped streaming summary, and delta-aware indentation/typography; GPUI shows static/plain text, constant think icon, ellipsis, and fixed geometry.'},
 {'id':'D3','status':'fail','severity':'major','fleet45_overlap':'residual','surface':'nested Think disclosure reset across parent Turn folds','oracle':'packages/client/ui-chat/src/client/chat/ChatNodeSeat.tsx:61-71,98-131','rust':'rust/apps/dsh-gpui/src/main.rs:1320,20043-20086; production-wiring-check.json','defect':'Nested Think disclosure state still survives parent Turn folding in production GPUI. The shell stores only persistent process_open_rows keys such as reasoning:{seq}; there is no oracle disclosureReset generation or equivalent increment when a process member becomes hidden. An oracle-like reset-capable migration unit exists elsewhere, but production-wiring-check.json shows no shell caller.','reproduction':'Expand a Think row inside a completed turn, collapse the parent Turn, then reopen the parent. Oracle resets nested disclosure state when hidden; GPUI retains reasoning:{seq} in process_open_rows and reopens the nested Think row.'},
 {'id':'D5','status':'fail','severity':'major','fleet45_overlap':'residual (changed manifestation)','surface':'running status shimmer, numeric stability, and divider visibility','oracle':'packages/client/ui-chat/src/client/chat/RunningStatus.tsx:25-45; ChatView.module.css:218-279; TextShimmer.module.css:34-77','rust':'rust/crates/client/ui-chat/src/units/u126a/running.rs:41-86; rust/apps/dsh-gpui/src/main.rs:19367-19395,19819-19824','defect':'The running label is plain text: render_running_status contains no text_shimmer call, no tabular-number font feature, and no conditional divider visibility. The divider is painted unconditionally as a static alias-colored line instead of appearing only when the preceding visible row kind requires separation, with the oracle opacity transition.','reproduction':'Start any turn. Compare the Deep diving row: oracle text sweeps with tabular numerals and divider opacity is conditional on the preceding visible row kind; GPUI shows static plain text, default numeric shaping, and always draws the divider.'},
 {'id':'D6','status':'fail','severity':'major','fleet45_overlap':'residual','surface':'elapsed freeze while disconnected/paused','oracle':'packages/client/ui-chat/src/client/chat/ChatFlow.tsx:91-99; RunningStatus.tsx:25-35','rust':'rust/crates/client/ui-chat/src/units/u126a/running.rs:16-24,41-56; rust/apps/dsh-gpui/src/main.rs:19367-19395,19819-19824','defect':'Elapsed time still advances from wall-clock Utc::now with no paused/disconnected freeze equivalent. render_running_status has no paused parameter, and the shell clock predicate only checks session_running.','reproduction':'Start a long-running turn, interrupt or disconnect the session transport while it remains open, and observe elapsed time. Oracle stops advancing while paused; GPUI keeps recomputing now-start from wall-clock time whenever rendered.'},
 {'id':'D7','status':'fail','severity':'major','fleet45_overlap':'residual','surface':'animated running whale','oracle':'packages/client/ui-chat/src/client/chat/RunningWhaleTail.tsx:1-18; ChatView.module.css:281-317','rust':'rust/crates/client/ui-chat/src/units/u126a/running.rs:10-38; apng-asset-comparison.json; gpui-img-frames-excerpt.txt','defect':'The byte-identical 60-frame APNG is still passed directly to GPUI img as a static image. The oracle uses the APNG as an animated alpha mask with a static SVG fallback; the candidate declares RUNNING_WHALE_REST_PATH but never uses it outside the declaration. GPUI 0.2.2 decodes PNG through a one-frame fallback.','reproduction':'Observe the running status for several seconds with motion enabled. Oracle whale tail animates through the APNG frames; GPUI renders one static image frame.'},
 {'id':'D8','status':'fail','severity':'major','fleet45_overlap':'residual (changed/regressed default-open handling)','surface':'Turn collapse presentation policy and generation-aware open state','oracle':'packages/client/ui-chat/src/client/presentation-policy.ts:1-109; stores.ts:28-44; ChatNodeSeat.tsx:61-117','rust':'rust/apps/dsh-gpui/src/main.rs:7600-7621,7712-7736,19776-19805; production-wiring-check.json; static-structural-checks.json D8_*','evidence':'candidate-source-excerpts.txt; default-open-change-excerpt.txt; production-wiring-check.json; static-structural-checks.json D8_*','defect':'Presentation policy is still not consumed by the production flat transcript pipeline. The shell reads transcriptView/collapseTiming/foldedReplies only to synchronize the settings row, then calls completed_process_rows without mode, timing, folded-reply, answer-generation, interleaving, live-detail, step-grouping, or settled-reasoning-preview policy. Although an oracle-like policy-aware u115a/view.rs migration unit exists, production-wiring-check.json shows no GPUI shell caller. Open state remains direct manual keys, not the oracle generation-aware defer-collapse/next-input policy.','reproduction':'Set Work details to Verbose, change folded replies or collapse timing, and reload a multi-step completed turn. Oracle visibility and default-open behavior follow the policy; GPUI applies the same flat completed_process_rows filter regardless of settings. Also compare a just-completed latest turn: oracle default-open/defer-collapse behavior is generation-aware, while candidate requires manual open keys.'},
 {'id':'D9','status':'fail','severity':'minor','fleet45_overlap':'residual','surface':'completed Turn footer micro-transition and primitive shimmer implementation','oracle':'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.module.css:15-18,30-40,57-61; packages/client/ui-primitives/src/TextShimmer.module.css:34-77','rust':'rust/crates/client/ui-chat/src/units/u115a/transcript.rs:2080-2127; rust/crates/client/ui-primitives/src/units/u131b/controls.rs:524-557','defect':'Footer chevron rotation and hover color remain instantaneous with no 100ms transition equivalent. The shared text_shimmer primitive remains an opacity animation over duplicate text rather than opposed translated sweep/highlight masks in 48 steps; moreover reasoning/running production callers do not use it, so active surfaces are static rather than merely non-oracle-animated.','reproduction':'Toggle a completed turn and compare chevron/color motion frame-by-frame; inspect any active shimmer surface. Oracle has 100ms chrome transition and moving masked sweep; GPUI swaps state instantly and active reasoning/running text is static.'},
]
matrix={'candidate_commit':CAND,'oracle_commit':ORACLE,'generated_at':utc(),'lane':'thinking-rows-residual','checks':checks,'defect_count':sum(c['status']=='fail' for c in checks),'pass_count':sum(c['status']=='pass' for c in checks),'fixed_count':1,'residual_count':sum(c['status']=='fail' for c in checks),'stale_count':0,'new_count':0,'exact_candidate_revalidation':'All lane-relevant non-main Rust files are byte-identical to fleet53 6839679c. main.rs changed, but every lane-relevant main.rs window compares byte-identical in main-lane-window-comparison.json; all 25 exact structural checks were rerun against git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057.'}
(OUT/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')
binv=load('binary-verification-complete.json') or load('binary-verification.json',{})
runtime=load('runtime-summary.json',{})
session=load('runtime-session-summary.json',{})
actions=[]
try: actions=[json.loads(line) for line in (OUT/'runtime-actions.jsonl').read_text().splitlines() if line.strip()]
except Exception: pass
shots=sorted(p.name for p in (OUT/'screenshots').glob('*.png')) if (OUT/'screenshots').exists() else []
lock_acquired=any(a.get('action')=='lock_acquired' for a in actions)
launched=any(a.get('action')=='launch' for a in actions)
shot_events=[a for a in actions if a.get('action')=='screenshot']
runtime_status=runtime.get('runtime_result') or ('blocked-lock-busy' if actions and not lock_acquired else 'not-run')
if runtime_status=='completed-probe' and session.get('raw_contains_reasoning'):
    runtime_conclusion='executed; deterministic reasoning session evidence captured'
elif runtime_status=='completed-probe':
    runtime_conclusion='executed but reasoning/visual evidence inconclusive'
elif runtime_status=='blocked-lock-busy':
    runtime_conclusion='blocked: /tmp/dsh54-runtime-lock remained owned by other lanes for the serialized wait; exact static evidence remains decisive'
elif launched:
    runtime_conclusion='launch attempted; see runtime-summary.json'
else:
    runtime_conclusion='not launched; lock serialization prevented measurement'
defects=[c for c in checks if c['status']=='fail']; passes=[c for c in checks if c['status']=='pass']
rows='\n'.join(f"| {c['id']} | {c.get('fleet45_overlap','')} | {c.get('severity','pass')} | {c['surface']} |" for c in defects)
passrows='\n'.join(f"| {c['id']} | {c.get('fleet45_overlap','')} | {c['surface']} |" for c in passes)
owners=[]
for a in actions:
    if a.get('action')=='lock_busy' and a.get('owner') not in owners: owners.append(a.get('owner'))
owner_text='\n'.join(f'- `{o}`' for o in owners[-12:]) or '- none recorded'
shot_text='\n'.join(f'- `{s}`' for s in shots) or '- none (runtime did not reach screenshots)'
def locinfo(name):
    f=(binv.get('files',{}) or {}).get(name,{})
    loc=(f.get('locations',{}) or {}).get('fleet54_runtime_copy') or f
    return loc
dsh=locinfo('dsh'); gpui=locinfo('dsh-gpui')
md=f'''# fleet54 thinking-rows-residual validation evidence

Lane: `thinking-rows-residual`  
Candidate: `{CAND}` (direct central `gpui-rust-rewrite` snapshot)  
Oracle: TypeScript/React at `{ORACLE}`  
Result: **FAIL — {len(defects)} residual defect surfaces; fleet45 D4 terminal always-open invariant remains fixed; {len(passes)} supporting passes**  
Generated: {utc()}

## Verdict

Exact-commit static evidence is decisive: production GPUI thinking rows still cannot enter the oracle running state, running/Think shimmer is absent or non-oracle, elapsed cannot pause while disconnected, the whale APNG is decoded through GPUI's one-frame PNG path, nested disclosure reset is absent from production wiring, production collapse/open behavior does not consume presentation policy, and footer micro-transitions remain missing. The candidate retains the user-visible terminal stopped/failed always-open fix first observed after fleet45. Pure paragraph/signature and duration helpers continue to pass mechanical oracle comparison.

This lane did not copy fleet53 conclusions blindly. It reread exact source with `git show {CAND}:<path>`, reran the 5,911-case mechanical corpus and all 25 structural checks, regenerated oracle/candidate excerpts, verified the new binary hashes in both locations, and compared the 6839679c..4e9cc501 window. Every lane-relevant non-`main.rs` Rust file is byte-identical to fleet53 (`relevant-source-hash-comparison.json`). `main.rs` changed for other fleet54 surfaces, but every lane-relevant window — turn footer construction, `completed_process_rows`, transcript settings sync, running clock, flat transcript pipeline, and process-open key handling — is byte-identical (`main-lane-window-comparison.json`). `fleet53-to-candidate-relevant-diff.txt` records the full lane-file diff and shows that the only keyword-containing hunk is model-catalog plumbing, not this lane.

A precision correction to the fleet53 wording: policy/reset-capable migration-unit code does exist in `u115a/view.rs` and `ui-core`, so the defect is not total absence of such code in the repository. The user-visible defect is that the production GPUI shell does not call it: `git grep` finds no caller of `render_chat(` or `render_chat_node(` outside their definitions, and `main.rs` imports transcript/format/settings pieces rather than that view implementation (`production-wiring-check.json`).

## Defect matrix

| id | fleet45 classification | severity | surface |
|---|---|---:|---|
{rows}

Detailed reproduction steps and exact oracle/Rust references are machine-readable in `pass-fail-matrix.json`.

## Passes and fixed surface

| id | classification | surface |
|---|---|---|
{passrows}

P6 is the only fleet45 defect classified **fixed**: exact candidate `main.rs:1287-1292` treats `Error`, `Aborted`, and `Interrupted` as `always_open`, and `main.rs:1320` keeps process rows visible when that invariant applies. This matches the oracle invariant in `turn-process.ts:49-58` and `ChatNodeSeat.tsx:61-66`. It is not counted as a defect. The implementation still uses a localized-label comparison for footer interactivity, but the user-visible always-open invariant itself is present.

## Exact-source provenance

- Candidate authority: `git show {CAND}:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout was not used as authority.
- Oracle authority: `/Users/devin/repos/deepseek-harness` at `{ORACLE}`.
- Exact excerpts with line numbers: `candidate-source-excerpts.txt`, `oracle-source-excerpts.txt`.
- Structural booleans: `static-structural-checks.json` (25/25 expected shapes present).
- Mechanical corpus: `mechanical_compare.py`, `mechanical_compare.log`, `mechanical-pure-helper-results.json` — 5,911 paragraph cases plus signature cases, zero mismatches.
- APNG evidence: `apng-asset-comparison.json` (asset bytes identical, acTL 60 frames) and `gpui-img-frames-excerpt.txt` (GPUI 0.2.2 PNG path falls through to one `Frame::new(data)`; only GIF/WebP decode frame sequences).
- Change classification: `relevant-source-hash-comparison.json`, `main-lane-window-comparison.json`, `fleet53-to-candidate-relevant-diff.txt`, `default-open-change-excerpt.txt`.
- Production wiring precision check: `production-wiring-check.json`.
- Commands: `commands.txt`.

## Binary freshness

`binary-verification-complete.json` records `/Users/devin/dsh-fleet54-runtime/build-manifest.json` candidate `{CAND}`, built at `{binv.get('manifest_built_at','')}`:

- `dsh` runtime-copy sha256 `{dsh.get('sha256','')}` — verified `{dsh.get('verified')}`
- `dsh-gpui` runtime-copy sha256 `{gpui.get('sha256','')}` — verified `{gpui.get('verified')}`

Both the manifest target copy and `/Users/devin/dsh-fleet54-runtime` copy were checked for sha256, size, and mtime; no binary was copied into artifacts. Runtime-copy mtime recorded for `dsh-gpui`: `{gpui.get('mtime_utc','')}`.

## Runtime evidence

Runtime status: **{runtime_status}** — {runtime_conclusion}.

- lock acquired: `{lock_acquired}`
- launched: `{launched}`
- launched_at: `{runtime.get('launched_at','')}`
- screenshot count: `{len(shot_events)}`
- screenshot times: none
- session event count: `{session.get('event_count','')}`
- prompt reached session: `{session.get('contains_probe_prompt','')}`
- raw session contains reasoning: `{session.get('raw_contains_reasoning','')}`

Screenshots:
{shot_text}

Lock-owner observations while serialized:
{owner_text}

The runtime probe was prepared to use a lane-local deterministic OpenAI-compatible reasoning stream (`mock-openai-server.py`, port 55454) and an isolated profile under `/tmp/dsh54-thinking-rows-residual`; no API secret was required or written. The serialized lock never became available during the 180-second probe window, so no GUI process was launched and no screenshots were captured. Even where runtime visual evidence is absent, it does not weaken the exact static proof: D1 makes running Think state unreachable in production, and the running status/whale implementations are directly visible in exact source.

## Constraints observed

No product source was edited; no commits, pushes, PRs, or branch switches; no cargo builds, broad tests, dependency installs, or extra worktrees. The runtime lock was never stolen. Artifacts contain only screenshots/logs/JSON/small excerpts/scripts; no binaries, node_modules, payload caches, target dirs, or runtime extraction trees were copied. `/tmp/dsh54-thinking-rows-residual` was not created because the probe never passed lock acquisition; no lane temp state remains.
'''
(OUT/'evidence.md').write_text(md)
result={
 'lane':'thinking-rows-residual','status':'fail','central_commit':CAND,'candidate_commit':CAND,'oracle_commit':ORACLE,'generated_at':utc(),
 'summary':f"FAIL: {len(defects)} thinking/running-row defect surfaces remain residual at exact candidate 4e9cc501; fleet45 terminal-turn always-open invariant remains fixed. Runtime: {runtime_status}.",
 'artifact_dir':str(OUT),'defect_count':len(defects),'residual_count':len(defects),'fixed_count':1,'stale_count':0,'new_count':0,'pass_count':len(passes),
 'defects':defects,'passes':passes,
 'binary':{'built_at':binv.get('manifest_built_at',''),'verified':binv.get('verified'),'path':'/Users/devin/dsh-fleet54-runtime/dsh-gpui','sha256':gpui.get('sha256',''),'mtime_utc':gpui.get('mtime_utc',''),'launched_at':runtime.get('launched_at','')},
 'binary_built_at':binv.get('manifest_built_at',''),
 'runtime':{'status':runtime_status,'conclusion':runtime_conclusion,'lock_acquired':lock_acquired,'launched':launched,'launched_at':runtime.get('launched_at',''),'screenshot_count':len(shot_events),'screenshots':shots,'lock_wait_seconds':runtime.get('lock_wait_seconds'),'session_summary':session or {'note':'not run; runtime lock busy'}},
 'evidence_files':sorted(p.name for p in OUT.iterdir() if p.is_file()) + (['screenshots/'] if (OUT/'screenshots').exists() else []),
 'constraints_observed':['no product source edits','no commits/pushes/PRs','no branch switches','no cargo builds or broad test suites','no dependency installs or extra worktrees','runtime lock never stolen','artifact discipline observed']
}
(OUT/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'status':'fail','defect_count':len(defects),'runtime_status':runtime_status,'launched':launched,'shots':len(shot_events)},sort_keys=True))
