# commands-catalog-residual validation evidence

Lane: `commands-catalog-residual`  
Exact candidate validated: `2af33fae601a4cfcadca2582fa313f4737286564`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (clean)  
Rust evidence source: immutable `git show 2af33fae601a4cfcadca2582fa313f4737286564:rust/...` blobs, not mutable parent checkout `57a22bc1c9747bb065bf72aa8a7435697f503641`. Runtime source checkout `/Users/devin/dsh-central-baea` was exactly the candidate and clean.

## Verdict

**FAIL — fresh exact-candidate runtime `commands/list` does not return the six-command oracle catalog.** It does **not** 404: the measured response was HTTP 200 OK with `result.ok=true`. The decoded `result.value` was **`[]`**, not the required rows `compact, export, feedback, goal, permission, plan`.

The runtime result confirms exact-source static analysis: `commands/list` reads a `BrowserBackend`-owned `CommandRuntime` that is constructed empty and has no production registration path, while the production profile's command mirror registers commands into a separate `CommandsFactory`-owned `CommandRuntime`. Even a perfectly activated command plugin population cannot reach the registry read by this endpoint in the current composition.

Defect count: **2** — one high-severity user-facing catalog defect plus one medium-severity regression-coverage defect.

## Freshness, serialization, and exact timings

- Initial manifest absence polls: `/Users/devin/dsh-fleet50-runtime/build-manifest.json` absent at `2026-11-29T08:43:34Z`, `08:48:00Z`, `08:49:20.738844Z`, and `08:52:23Z`. No stale fleet45–fleet49 binary and no undescribed raw target binary was used.
- Manifest first observed at `2026-11-29T08:53:05Z`; it was republished before launch. Final verified manifest `candidate_commit` and `validation_head` are exactly `2af33fae601a4cfcadca2582fa313f4737286564`.
- Final manifest/binary build time: **`2026-11-29T08:54:13.563823+00:00`**.
- `dsh` sha256 `d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370`, size `57361360`, exact manifest match.
- `dsh-gpui` sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f`, size `59251584`, exact manifest match. It was freshness-verified but not launched because this lane exercises the production desktop Host HTTP surface directly.
- Runtime lock `/tmp/dsh50-runtime-lock`: acquired by this lane at `2026-11-29T08:56:38Z`, owner pid `83972`; held for the entire launch/measurement/shutdown; released at `2026-11-29T08:56:40Z`. Never stolen; another lane owns it after release.
- Launch: `2026-11-29T08:56:38.821885Z` — `/Users/devin/dsh-fleet50-runtime/dsh desktop-host /Users/devin/dsh-central-baea /tmp/dsh50-commands-catalog-tqqks503/project` with fd-3 control channel.
- Ready: `2026-11-29T08:56:40.112369Z` at loopback URL.
- `session/create` finished: `2026-11-29T08:56:40.117684Z`, HTTP 200.
- `commands/list` request started: `2026-11-29T08:56:40.117971Z`; response finished: **`2026-11-29T08:56:40.118321Z`**.
- Controlled shutdown return code `0`; temporary `/tmp/dsh50-commands-catalog-tqqks503` removed; no `/tmp/dsh50-commands-catalog-*` remains.
- Screenshot time: not applicable; this is an HTTP/Remote transport lane rather than a GUI pixel lane. The machine-readable unary response is the required evidence.

## Exact runtime result

Response body (`commands-list-response.json`):

```json
{"type":"server-response","rpcId":"commands-catalog-list-1","result":{"ok":true,"value":[]}}
```

Comparison (`commands-list-comparison.json`):

- HTTP status: **200**
- not 404: **true**
- result ok: **true**
- actual names: **[]**
- expected names: `compact, export, feedback, goal, permission, plan`
- exact oracle catalog equality: **false**

## Oracle catalog authority

The TypeScript oracle mechanically yields exactly six rows, name-sorted as `compact, export, feedback, goal, permission, plan` (`oracle-catalog.expected.json`):

1. `compact` — `@deepseek-ai/dsh-command-compact`; “Compact older conversation history”; no `input`
2. `export` — `@deepseek-ai/dsh-session-log-export`; “Download this Session log as a ZIP archive”; no `input`
3. `feedback` — `@deepseek-ai/dsh-command-feedback`; “Record feedback about this session”; hint `<text>`
4. `goal` — `@deepseek-ai/dsh-command-goal`; “Set or view the goal for a long-running task”; hint `[<objective>|clear|edit <objective>|pause|resume]`; attachments true
5. `permission` — `@deepseek-ai/dsh-permission-presets`; “Switch the permission preset (sandbox mode + approval policy)”; hint `<preset>`
6. `plan` — `@deepseek-ai/dsh-plan-mode`; “Enter or leave plan mode”; hint `[off|message]`; attachments true

Oracle file/line references:

- `compact`: `packages/compaction/command-compact/src/index.ts` lines 3, 104-105
- `export`: `packages/session-query/session-log-export/src/index.ts` lines 82-84
- `feedback`: `packages/feedback/command-feedback/src/index.ts` lines 8, 122-124
- `goal`: `packages/goal/command-goal/src/index.ts` lines 3, 195-197
- `permission`: `packages/interaction/permission-presets/src/index.ts` lines 264-267
- `plan`: `packages/plan/plan-mode/src/index.ts` lines 22, 252-254
- projection/list ordering: `packages/interaction/commands/src/index.ts` lines 218, 315, 319

## Exact candidate control flow

### Route/no-404 path — pass statically and at runtime

- `rust/apps/web/src/backend.rs` line 5063 registers unary `commands/list`; line 5070 encodes `backend.command_runtime().list(Some(&scope))`.
- `rust/apps/dsh/src/desktop_remote.rs` lines 779, 815, 820 capture `dispatcher.unary_endpoints()` and register each endpoint on the Host router; lines 810-813 explicitly identify this as the durable missing-route fix.
- `rust/crates/host/src/rpc.rs` lines 251 and 254 look up the endpoint and return 404 only when unregistered.
- `rust/apps/dsh-gpui/src/main.rs` line 12037 calls `"commands/list"`.
- Fresh runtime returned HTTP 200, so the historical 404 is not residual.

### Catalog population — fail statically and at runtime

- `rust/apps/web/src/backend.rs` line 2544 constructs the backend endpoint registry: `command_runtime: Arc::new(CommandRuntime::new())`.
- `rust/crates/interaction/commands/src/units/u007c/runtime.rs` lines 559, 569, 665, 672 show a new registry starts with an empty global map and `list` name-sorts only whatever is in that registry.
- The only occurrences of `command_runtime` in `backend.rs` are the field, constructor, accessor, accessor clone, and endpoint read (`backend-command-runtime-all-occurrences.txt`); there is no registration into this registry.
- `rust/crates/boot/app-boot/src/units/u093a/factories.rs` line 1013 constructs a second production `CommandRuntime` inside `CommandsFactory`; lines 993-998 provide that instance and its JS mirror as the profile `commands` service.
- `rust/crates/interaction/commands/src/units/u007c/js_mirror.rs` lines 159-162 register mirrored command definitions into `self.runtime` — the factory/profile instance, not the backend instance.
- `production-command-runtime-instances.txt` confirms exactly two non-test production construction sites: `backend.rs:2544` and `factories.rs:1013`.

Because Rust privacy and the complete occurrence list leave no path for registrations to enter the backend-owned instance, `commands/list` cannot return the six oracle rows in this composition. The measured empty array is the direct wire symptom.

### Runtime startup caveat

`host.stderr.log` contains warnings that legacy package resolution in the shared default Harness home pointed at another lane's already-deleted temp payload path, so several legacy command package activations also failed in this fleet run. That shared-cache contamination is not counted as a commands-catalog defect here and is not needed for the verdict: the registry split above is an exact-source structural defect that would yield an empty endpoint catalog even if every command package activated perfectly in the profile. It does mean the runtime empty-array evidence should be read together with, not instead of, the static proof.

## Regression coverage defect

`rust/apps/dsh/src/desktop_remote.rs` line 2379 adds `desktop_remote_commands_list_serves_the_session_command_catalog`, but line 2430 only asserts `listed["result"]["value"].is_array()`. The observed empty array satisfies the test. The test does not mention or compare the six oracle names/metadata and therefore does not pin the contracted exact catalog.

## fleet45/fleet46/fleet47/fleet48 overlap classification

- fleet45's lane result was PASS at `94dca89161d346718661593dcac0d0b06be36273`; it found the older missing-route/404 defect fixed and no catalog defect.
- This lane did not copy that conclusion. Exact candidate blobs were re-read mechanically. `rust/apps/web/src/command_handlers.rs`, which carried the fleet45 handwritten exact catalog, **no longer exists** at `2af33fae` (`fleet45-relevant-blob-comparison.json`). The replacement live-registry composition is split as described above.
- Classification of the historical 404 defect: **fixed, not residual** — confirmed at runtime by HTTP 200.
- Classification of the exact-catalog failure: **new/changed at candidate `2af33fae`**, not a fleet45 residual.
- No older runtime evidence was treated as fresh.

## Artifacts

- `result.json` — machine-readable final verdict and references
- `static-analysis.json` — complete mechanical checks, exact line refs, blob hashes, fleet45 comparison summary, runtime confirmation pointer
- `oracle-catalog.expected.json` — canonical six-row expected wire value
- `commands-list-response.json` / `commands-list-comparison.json` — fresh runtime response and exact comparison
- `runtime-evidence.jsonl`, `runtime-summary.json`, `session-create-response.json`, `host.stderr.log`, `host.stdout.log`, `lock.log` — launch/control/HTTP/shutdown evidence
- `binary-verification.json`, `build-manifest-copy.json`, `binary-shasum.txt`, `binary-stat.txt`, `manifest-poll.jsonl` — freshness evidence
- `oracle-source-excerpts.txt` / `candidate-source-excerpts.txt` — numbered exact-source excerpts
- `production-command-runtime-instances.txt` / `backend-command-runtime-all-occurrences.txt` — occurrence-level proof of the registry split
- `pass-fail-matrix.json` — final matrix
- `defects.json` — exact defect records and reproduction steps
- `commands.log` — exact commands and launch shape
- `validate_runtime.py`, `run_when_locked.py`, `static_validate.py` — reproducibility scripts

Generated final report at `2026-11-29T08:59:20Z`.
