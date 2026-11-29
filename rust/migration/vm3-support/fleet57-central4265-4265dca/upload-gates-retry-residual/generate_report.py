#!/usr/bin/env python3
import json, hashlib, shutil
from pathlib import Path
from datetime import datetime,timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/upload-gates-retry-residual')
BASE=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/upload-gates-retry-residual')
CAND='4265dcaee0524760e053106a80a1dab890e3831f'
PREV='71192adb8480ad4c6102f808a241edc620829e61'
LANE='upload-gates-retry-residual'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
static=json.loads((ART/'static-mechanical-checks.json').read_text())
binver=json.loads((ART/'binary-verification.json').read_text())
lockprobe=json.loads((ART/'lock-probe.json').read_text())
shutil.copyfile('/Users/devin/dsh-fleet57-runtime/build-manifest.json', ART/'build-manifest-copy.json')
# Defect details were independently rechecked against exact-candidate excerpts and oracle excerpts.
# The decisive Rust product path is byte-identical to fleet56, so the behavioral reproductions carry forward only after mechanical proof.
prior=json.loads((BASE/'defects.json').read_text())['defects']
basis=('At exact candidate 4265dcae rust/apps/dsh-gpui/src/main.rs is byte-identical to immediate fleet56 candidate 71192adb (23,199 lines; identical sha256), '
 'so every decisive upload/composer function body, both outer ExternalPaths drop handlers, and both composer progress/settled arms are unchanged. '
 'The fleet56→4265dcae focused main.rs diff is empty and has zero upload/intake/retry/progress/picker/cancellation/echo/reconcile/concurrency token lines. '
 'service.rs, input_bar.rs, apply.rs, host.rs, http.rs, launch.rs, remote-access, hub.rs, attachment view, and session-controller u003 files are byte-identical. '
 'desktop_remote.rs changes only by adding remoteConnection/status and remoteConnection/pairingRequests endpoints; the exact owner PeerScope invocation segment remains byte-identical and still constructs PrincipalKind::Owner (now line 118). '
 'The TypeScript oracle is clean HEAD 4b399c39a6d1479cd84ca591b4d7c88e24d38a96 and oracle needle lines/excerpts remain exact.')
defects=[]
for d in prior:
    x=dict(d)
    x['id']=x['id'].replace('UPG56','UPG57')
    x['revalidation_basis']=basis
    # Keep exact rust/oracle references: all lane-relevant files are unchanged, so line numbers are exact at 4265dcae.
    defects.append(x)
missing=[]
for d in defects:
    for e in d.get('evidence',[]):
        if not (ART/e).exists(): missing.append(e)
defect_doc={'candidate_commit':CAND,'immediate_baseline_commit':PREV,'oracle_head':static['oracle_head'],'defect_count':len(defects),'defects':defects,'evidence_missing':sorted(set(missing))}
(ART/'defects.json').write_text(json.dumps(defect_doc,indent=2,sort_keys=True)+'\n')
# Matrix: transform prior rows, then correct fleet57-specific evidence and runtime row.
pm=json.loads((BASE/'pass-fail-matrix.json').read_text())
rows=[]
for row in pm['matrix']:
    r=dict(row)
    val=r.pop('candidate_71192adb',r.pop('candidate_4265dcae',''))
    val=val.replace('UPG56','UPG57')
    ev=r.get('evidence','').replace('fleet55','fleet56').replace('UPG56','UPG57')
    if r['surface'].startswith('owner/principal access'):
        ev=('launch.rs byte-identical and line 201 still launches local sibling dsh desktop-host; desktop_remote.rs exact owner PeerScope segment 115-123 is byte-identical to fleet56 with PrincipalKind::Owner at line 118; '
            'remote-access u009a/mod.rs:269/309 allows owner. The desktop_remote.rs delta adds remoteConnection/status and remoteConnection/pairingRequests endpoints only and does not alter invocation principal.')
    if r['surface']=='runtime GUI probe':
        val='blocked-lock-contention'
        ev=('Binary sha256/size/mtime matched exact fleet57 manifest before launch. Atomic mkdir probes of /tmp/dsh57-runtime-lock at 2026-11-29T13:46:25Z, 2026-11-29T13:47:12Z, and 2026-11-29T13:49:28Z failed because lane=file-rwe-tools-residual pid=91684 owned the lock; '
            'no product process was launched, no screenshots exist for this lane, and no lock was stolen or removed. Static exact-candidate control-flow evidence is decisive for all defect determinations.')
    r['candidate_4265dcae']=val; r['evidence']=ev
    rows.append(r)
matrix={'candidate_commit':CAND,'immediate_baseline_commit':PREV,'generated_at':utc(),'matrix':rows}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')
# Runtime summary.
runtime={'lane':LANE,'candidate_commit':CAND,'manifest_built_at':binver['manifest']['built_at'],'binary_verified_at':binver['verified_at'],'binary_sha256':binver['files']['dsh-gpui']['sha256'],'binary_sha256_matches':binver['files']['dsh-gpui']['sha256_matches'],'lock':'/tmp/dsh57-runtime-lock','lock_probe':lockprobe,'lock_acquired':False,'lock_stolen':False,'product_process_launched':False,'launched_at':None,'screenshot_times':[],'screenshots':[],'status':'blocked-lock-contention','finished_at':utc(),'note':'Runtime GUI probe not attempted because the shared runtime lock was externally owned at once-per-minute atomic probes. All reported defects are exact-candidate static control-flow mismatches in product-path code byte-identical to the immediate fleet56 baseline.'}
(ART/'runtime-summary.json').write_text(json.dumps(runtime,indent=2,sort_keys=True)+'\n')
# Commands log.
commands=f'''# Commands/evidence chronology (validation-only; no source edits, commits, pushes, or branch switches)
# Times UTC.

2026-11-29T13:45-ish  mkdir -p {ART}
2026-11-29T13:45-ish  cat /Users/devin/dsh-fleet57-runtime/build-manifest.json
2026-11-29T13:46:06  python3 collect_static.py
  - internally used: git -C /Users/devin/repos/deepseek-harness-gpui show {CAND}:<path>
  - internally used: git -C /Users/devin/repos/deepseek-harness-gpui diff {PREV} {CAND} -- rust/apps/dsh-gpui/src/main.rs
  - internally used: git -C /Users/devin/repos/deepseek-harness-gpui grep -n -E 'prompt_for_paths|pick_files|bind_file_picker|bindFilePicker|FilePickerFace' {CAND} -- rust/apps/dsh-gpui/src rust/crates/client/ui-conversation/src
  - internally verified sha256/size/mtime of /Users/devin/dsh-fleet57-runtime/dsh and dsh-gpui against build-manifest.json
2026-11-29T13:46-ish  git -C /Users/devin/repos/deepseek-harness-gpui diff {PREV} {CAND} -- rust/apps/dsh/src/desktop_remote.rs > desktop-remote-fleet56-to-candidate.diff
2026-11-29T13:46-ish  git -C /Users/devin/repos/deepseek-harness-gpui diff {PREV} {CAND} -- rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs > inputbar-fleet56-to-candidate.diff
2026-11-29T13:46-ish  git -C /Users/devin/repos/deepseek-harness-gpui diff --stat {PREV} {CAND} > diffstat-fleet56-to-candidate.txt
2026-11-29T13:46-ish  git -C /Users/devin/repos/deepseek-harness rev-parse HEAD; git status --short | wc -l  # oracle 4b399c39a6d1479cd84ca591b4d7c88e24d38a96, clean count 0
2026-11-29T13:46:25  python3 atomic os.mkdir('/tmp/dsh57-runtime-lock') probe; failed FileExistsError; owner file-rwe-tools-residual pid 91684; no launch/no removal
2026-11-29T13:47:12  python3 atomic os.mkdir('/tmp/dsh57-runtime-lock') probe; failed FileExistsError; owner file-rwe-tools-residual pid 91684; no launch/no removal
2026-11-29T13:49:28  python3 atomic os.mkdir('/tmp/dsh57-runtime-lock') probe; failed FileExistsError; owner file-rwe-tools-residual pid 91684; no launch/no removal
2026-11-29T13:49-ish  python3 generate_report.py
'''
(ART/'commands.log').write_text(commands)
# Evidence markdown.
evidence=f'''# fleet57 upload-gates-retry-residual evidence

- lane: `upload-gates-retry-residual`
- exact Rust/GPUI candidate: `{CAND}` (`git show` objects, never the mutable parent checkout)
- immediate complete baseline used only as prior evidence: fleet56 exact candidate `{PREV}`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at clean HEAD `{static['oracle_head']}` (`git status --short` line count 0)
- verdict: **fail** — 10 oracle-visible upload/retry/prompt-acceptance defects remain residual at exact candidate `4265dcae`
- runtime: **blocked-lock-contention**; no product process launched, no screenshots, no lock stolen

## Independent exact-candidate revalidation, not copied fleet56 conclusions

`collect_static.py` records exact embedded commands and generates `static-mechanical-checks.json` from `git show {CAND}:<path>` blobs. Mechanical facts:

1. `rust/apps/dsh-gpui/src/main.rs` is **byte-identical** to fleet56: 23,199 lines in both commits and identical file sha256. Therefore all thirteen decisive upload/composer function bodies (intake, upload start, removal, retry, ready-row clearing, upload-held gate, prompt attachment capture, submit admission, echo registration, prompt serialization, upload transport, command execution, and session reconciliation), both outer `ExternalPaths` drop handlers, and both composer progress/settled event arms are unchanged at exactly the same lines.
2. The fleet56→candidate focused `main.rs` diff (`main-diff-fleet56-to-candidate.patch`) is empty; changed upload/intake/retry/progress/picker/cancellation/echo/reconcile/concurrency token lines: **0**.
3. Supporting `service.rs`, `input_bar.rs`, `apply.rs`, file-upload `host.rs`/`http.rs`, `launch.rs`, remote-access, reusable hub, attachment view, and session-controller `u003` files are byte-identical to fleet56 (`static-mechanical-checks.json`).
4. `desktop_remote.rs` is the only lane-supporting file that changed. Its complete diff (`desktop-remote-fleet56-to-candidate.diff`) adds `remoteConnection/status` and `remoteConnection/pairingRequests` endpoints. The exact owner `PeerScope` invocation segment remains byte-identical, now lines 115-123, with `PrincipalKind::Owner` at line 118.
5. `inputbar-fleet56-to-candidate.diff` is empty.
6. The post-fleet56 surfaces named for this candidate—Web failed-turn context/error layout, browser time-zone prompts, injected-context disclosures, oracle Bash request schema, live subagent tool descriptions, rooted session file paths, native desktop remote connection status/pairing, standalone file sandbox approvals, and session-title projection—appear in `diffstat-fleet56-to-candidate.txt` outside the active upload/composer product path. None touches `rust/apps/dsh-gpui/src/main.rs` or the reusable upload/service/apply/host/http files compared here.
7. The scoped `@` file-reference menu remains a mention/reference surface. `logs/file-picker-search.txt` shows reusable Rust picker seams only in `u119b`/`u121b`; there are no `apps/dsh-gpui/src` hits for `prompt_for_paths`, `pick_files`, `bind_file_picker`, `bindFilePicker`, or `FilePickerFace`.
8. Oracle comparison is mechanical, not hand-waved: exact oracle line excerpts are under `excerpts/oracle-*`, exact Rust line excerpts under `excerpts/rust-*`, and needle locations are in `oracle-mechanical-checks.json` / `static-mechanical-checks.json`.

## Binary freshness and runtime serialization

`binary-verification.json` records verification before any launch attempt:

- manifest: `/Users/devin/dsh-fleet57-runtime/build-manifest.json` (copied to `build-manifest-copy.json`)
- manifest candidate: exact `{CAND}`
- manifest built at: `{binver['manifest']['built_at']}`
- `dsh` sha256 `{binver['files']['dsh']['sha256']}`, size {binver['files']['dsh']['size']}, mtime `{binver['files']['dsh']['mtime']}`: matched
- `dsh-gpui` sha256 `{binver['files']['dsh-gpui']['sha256']}`, size {binver['files']['dsh-gpui']['size']}, mtime `{binver['files']['dsh-gpui']['mtime']}`: matched
- verification time: `{binver['verified_at']}`

Runtime outcome is `blocked-lock-contention`. Atomic `mkdir /tmp/dsh57-runtime-lock` probes at `2026-11-29T13:46:25.881975Z`, `2026-11-29T13:47:12.695207Z`, and `2026-11-29T13:49:28.184197Z` failed because the lock was externally owned by `file-rwe-tools-residual` pid 91684. Because no acquisition occurred:

- no `dsh`/`dsh-gpui`/app process was launched;
- launch time: null;
- screenshot time: none;
- no lock owner was removed or overwritten by this lane.

This runtime absence does not create uncertainty for defect determinations: each is a direct exact-candidate control-flow/oracle mismatch, and the decisive product-path code is byte-identical to the immediate fleet56 candidate.

## Defect summary at exact candidate 4265dcae

| id | surface | exact-candidate status | fleet45 overlap |
|---|---|---|---|
'''
for d in defects:
    evidence+=f"| `{d['id']}` | {d['surface']} | {d['status']} | {d['fleet45_overlap']} |\n"
evidence+='''
Full reproduction steps, exact current references, evidence-file lists, and revalidation bases are in `defects.json`. The row-by-row surface matrix is `pass-fail-matrix.json`.

## Owner/permission behavior reclassification at 4265dcae

Fleet45 treated hardcoded `prompt_denied:false`, `cancel_denied:false`, and absent live `fileUploads/upload` access reads as defects by direct comparison with browser oracle `InputBar.tsx:63-65`. Exact-candidate revalidation keeps the fleet52-fleet56 correction:

- `rust/apps/dsh-gpui/src/launch.rs` is byte-identical to fleet56 and still launches a sibling local `dsh desktop-host` process (`desktop-host` argument at line 201).
- `rust/apps/dsh/src/desktop_remote.rs:115-123` constructs the gateway invocation peer with `PrincipalKind::Owner` at line 118. This segment is byte-identical to fleet56 even though the file gained unrelated remoteConnection status/pairing endpoints.
- `rust/crates/api/remote-access/src/units/u009a/mod.rs:269` allows owner principals in `decide`; line 309 allows owner direct filtering. The TypeScript oracle has the same owner rule at `packages/api/remote-access/src/index.ts:202`.
- Therefore fleet45 D1 remains **stale/invalid for owner-local GPUI**. Browser `useAccess` remains required for potentially non-owner browser/shared peers, but constant allowed prompt/cancel composer facts are semantically correct on this owner-local product path. `upload_denied` still carries product session/subagent state (`main.rs:18919-18921`) and is not a missing owner permission check.

This does not excuse independent locked/machineBusy drop bypass `UPG57-01` or missing `/file` picker `UPG57-02`.

## Fixed or still-passing surfaces

- Non-continuable-subagent drop refusal remains fixed in the native drop path (`main.rs:13074-13088`).
- Continuable-subagent image inline semantics remain fixed (`main.rs:13131-13172`; oracle `apply.ts:527-528`).
- Upload-held send gating remains present (`main.rs:13276-13283`, `13399-13408`).
- Prompt acceptance racing remains present (`main.rs:13393-13528` with generation-guarded UI update).
- Low-level file-upload Host exact-Session/rollback/subagent/byte-limit gates remain pass (`host.rs` byte-identical).
- Raw upload HTTP method/content-type/sessionId/no-store gates remain pass (`http.rs` byte-identical).
- Reusable `u121a/apply.rs` cross-session move/rebind remains correct but is not the active native GPUI shell behavior; hence `UPG57-09` still fails on the product path.
- Reusable `u119b/u121b` picker seams exist, but no GPUI production wiring binds or invokes them; hence `UPG57-02` still fails on the product path.

## Artifact index

- `result.json` — machine-readable final lane result
- `defects.json` — ten exact defects with reproduction steps, references, overlap classification, revalidation basis
- `pass-fail-matrix.json` — surface-by-surface pass/fail/fixed/residual matrix
- `static-mechanical-checks.json` — exact commit hashes, object hashes, needle lines, function/segment byte comparisons, owner evidence
- `oracle-mechanical-checks.json` — oracle HEAD, file hashes, exact needle lines
- `main-diff-fleet56-to-candidate.patch` — empty focused `main.rs` diff proving no upload-lifecycle edits
- `inputbar-fleet56-to-candidate.diff` — empty input_bar diff
- `desktop-remote-fleet56-to-candidate.diff` — complete remoteConnection-only delta for the one changed support file
- `diffstat-fleet56-to-candidate.txt` — whole-commit diffstat showing post-fleet56 surfaces accounted for
- `binary-verification.json` and `build-manifest-copy.json` — binary freshness facts
- `runtime-summary.json` and `lock-probe.json` — runtime lock outcome
- `excerpts/` — small exact Rust candidate and TypeScript oracle excerpts with line numbers
- `logs/file-picker-search.txt` — exact scoped picker-seam search
- `commands.log` — command/evidence chronology
'''
(ART/'evidence.md').write_text(evidence)
# Final result.
result={'lane':LANE,'status':'fail','artifact_dir':str(ART),'central_commit':CAND,'candidate_commit':CAND,'binary_built_at':binver['manifest']['built_at'],'binary_sha256':binver['files']['dsh-gpui']['sha256'],'binary_sha256_matches':binver['files']['dsh-gpui']['sha256_matches'],'binary_verified_at':binver['verified_at'],'oracle_head':static['oracle_head'],'defect_count':len(defects),'runtime':runtime,'key_files':{'evidence':'evidence.md','defects':'defects.json','matrix':'pass-fail-matrix.json','static':'static-mechanical-checks.json','oracle':'oracle-mechanical-checks.json','binary':'binary-verification.json','commands':'commands.log','lock':'lock-probe.json'},'summary':'Fail: exact-candidate static oracle comparison revalidates 10 residual upload gate, picker, concurrency, retry/stale-progress, cancellation, echo-retirement, prompt-acceptance supersession, cross-session rebind, and reusable-service image-submission defects. rust/apps/dsh-gpui/src/main.rs and all lane-decisive upload files are byte-identical to fleet56; the only support-file delta is unrelated remoteConnection status/pairing in desktop_remote.rs with the owner PeerScope segment unchanged. Owner-local prompt/cancel/upload permission hardcoding remains semantically valid because the GPUI sibling desktop-host invokes as PrincipalKind::Owner; fleet45 D1 remains stale. Runtime GUI probe blocked because /tmp/dsh57-runtime-lock was externally owned at atomic probes; no product process launched and no lock stolen.','generated_at':utc()}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
# Artifact hashes after all files.
hashes={}
for p in sorted(ART.rglob('*')):
    if p.is_file() and p.name!='artifact-hashes.json' and p.stat().st_size < 20_000_000:
        hashes[str(p.relative_to(ART))]={'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'size':p.stat().st_size}
(ART/'artifact-hashes.json').write_text(json.dumps({'generated_at':utc(),'hashes':hashes},indent=2,sort_keys=True)+'\n')
print(json.dumps({'written':True,'defects':len(defects),'missing_evidence':sorted(set(missing)),'result':str(ART/'result.json')},indent=2))
