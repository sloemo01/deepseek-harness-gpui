# upload-gates-retry-residual — exact candidate revalidation

Lane: `upload-gates-retry-residual`  
Candidate: `c9ff5b7565c004d124b2c523119c712b01256938`  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Static source rule: all Rust references below were read with `git -C /Users/devin/repos/deepseek-harness-gpui show c9ff5b7565c004d124b2c523119c712b01256938:<path>`, never the mutable parent checkout.

## Mechanical freshness result

`static-mechanical-checks.json` is the primary machine-readable evidence. The exact candidate's upload/composer-relevant files are byte-identical to fleet51 candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`:

- `rust/apps/dsh-gpui/src/main.rs`: sha256 `4b545e739bc3cf24a5788c5235c5997c3e61c9a3ad9ed107358d6da71fb35b31`, 23122 lines.
- `rust/crates/client/ui-conversation/src/units/u119a/service.rs`: sha256 `b972f68bdd2677849c5cae9c56fe8e83e5e78826b8c3d2032f7474d634303d6b`.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`: sha256 `2ce0802eca02510f8f71609274d54cfd542adc75b0ef41c02c9435e675aa3dbf`.
- `u121a/apply.rs`, `u167a/host.rs`, and `u167a/http.rs` are also byte-identical to fleet51; the latter three are byte-identical to fleet45 too.

This is not a hand-waved copy of fleet45/fleet51 conclusions: exact file bytes and exact needles were compared at the candidate. Where the active native shell replaced the reusable controller after fleet45, the reusable-library pass is not treated as a product-path pass.

## Defect summary

See `defects.json` for reproduction steps and full evidence. Ten defects remain or regressed at exact candidate c9ff5b7:

1. `UPG52-01` outer drop intake ignores locked and machine-busy state: outer drop handlers `main.rs:19757-19761` and `20292-20296` call intake unconditionally; intake `13213-13338` checks only session/backend/non-continuable-subagent and image batch limits. Oracle gates at `InputBar.tsx:248-249,277`.
2. `UPG52-02` `/file` picker is missing: exact candidate has no `prompt_for_paths` or `bindFilePicker`; commands are only `commands/list` plus `session.command` (`main.rs:12216,12308`). Oracle uses `inputHub.pickFiles` (`apply.ts:309`, `facade.ts:738-760`).
3. `UPG52-03` native shell bypasses FIFO/`maxConcurrentFileUploads`: every non-inline path starts an immediate task (`main.rs:13324-13333`); no concurrency marker exists. Oracle/reusable service queue at `service.ts:448-460` and `service.rs:771-798`.
4. `UPG52-04` retry/stale progress supersession is unsafe: native progress/settled events match only attachment id (`main.rs:7327-7369`), retry restarts the same id with no cancellation or generation (`13388-13423`), and upload calls pass cancellation `None` (`1547,1558`). Oracle checks controller identity (`service.ts:395` etc.).
5. `UPG52-05` upload removal/session-switch/disposal is not quiescent: removal and session switch merely drop rows (`main.rs:13141-13144`, `13381-13386`); network work continues uncancelably. Reusable `dispose` (`service.rs:687-701`) aborts but never awaits tasks, unlike oracle `service.ts:194-205`.
6. `UPG52-06` echo-retirement ownership is absent: `on_retire: None` (`main.rs:1762`) and immediate `clear_ready_composer_attachments` after admission (`13677`) versus oracle `onRetire` transaction (`service.ts:297-318`).
7. `UPG52-07` inline-image serialization failure can orphan the local echo: candidate registers the echo before reading inline image bytes and has no `submission.abandon()` path (`main.rs:1757-1763`, `1814-1816`); oracle catches serialization failure and abandons (`service.ts:303-310`).
8. `UPG52-08` acceptance clears ready attachments never captured in the prompt: `clear_ready_composer_attachments` removes every ready row (`main.rs:13428-13435`) after admission (`13677`), rather than only submitted ids as oracle ownership does.
9. `UPG52-09` cross-session draft attachments are cleared, not moved/rebound: `main.rs:13141-13144` versus oracle `apply.ts:367-389` and `service rebindDraftFiles`.
10. `UPG52-10` reusable `ConversationController.send_session` still inlines non-ready image uploads: `service.rs:483-494` falls through to `encode_image` when an existing upload row is not ready; oracle throws (`service.ts:252-264`). The native GPUI shell mitigates its own click path by filtering ready attachments, but the public/reusable controller remains consumed through `u121b/hub.rs:517-520`.

## Owner/permission reclassification

Fleet45-through-fleet51 treated hardcoded `prompt_denied:false`, `cancel_denied:false`, and the absence of a live `fileUploads/upload` read as defects by direct comparison with browser oracle `InputBar.tsx:63-65`. Exact candidate revalidation shows that comparison was too broad for the GPUI product path:

- `rust/apps/dsh-gpui/src/launch.rs:159-207` launches a sibling local `dsh desktop-host` process.
- `rust/apps/dsh/src/desktop_remote.rs:106-114` constructs every gateway invocation peer as `PrincipalKind::Owner`.
- `rust/crates/api/remote-access/src/units/u009a/mod.rs:269,309` bypasses remote-access policy for owner principals; the TypeScript oracle agrees at `packages/api/remote-access/src/index.ts:202` (`excerpts/oracle-remote-access-owner-allow-195-205.ts`).

Because this GPUI shell is the owner principal of its local desktop Host, constant allowed prompt/cancel/upload composer facts are semantically correct for its current product path. Browser `useAccess` remains required for potentially non-owner browser peers. Therefore fleet45 D1 is classified **stale/invalid for owner-local GPUI**, not residual. This does not excuse the independent locked/machineBusy drop-gate defect `UPG52-01`.

## Fixed or still-passing surfaces

- Non-continuable-subagent drop refusal is fixed in the native drop path (`main.rs:13235-13249`).
- Continuable-subagent image inline semantics are fixed in the native drop path (`main.rs:13292-13310`).
- Upload-held send gating remains present (`main.rs:13563-13570`, `13437-13444`).
- Prompt acceptance racing remains present (`main.rs:13602-13646` plus generation guard `13665-13670`).
- Low-level file-upload host exact-Session/rollback/subagent/byte-limit gates remain unchanged/pass (`host.rs` byte-identical; excerpts in `excerpts/rust-upload-host-*`).
- Raw upload HTTP method/content-type/sessionId/no-store gates remain unchanged/pass (`http.rs` byte-identical; excerpts in `excerpts/rust-upload-http-*`).
- Reusable `u121a/apply.rs` cross-session move/rebind implementation remains correct, but it is not the active native GPUI shell behavior; hence `UPG52-09` still fails for the product path.

## Runtime evidence

Binary freshness before launch is recorded in `binary-verification.json`. Both `/Users/devin/dsh-fleet52-runtime/dsh` and `/Users/devin/dsh-fleet52-runtime/dsh-gpui` matched `/Users/devin/dsh-fleet52-runtime/build-manifest.json` exactly for commit `c9ff5b7565c004d124b2c523119c712b01256938`; manifest `built_at` is `2026-11-29T09:59:45.796335+00:00`.

The lane acquired `/tmp/dsh52-runtime-lock` through `mkdir` before launch and released it only after process-tree kill and temp cleanup. Exact verified `/Users/devin/dsh-fleet52-runtime/dsh-gpui` (sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`) launched at `2026-11-29T10:15:47.170556Z` as pid 72207. Backend reached Ready at `2026-11-29T10:15:47.526460Z`; stderr contains only `backend Starting` and `backend Ready`, no panic. Window screenshots were captured at `10:15:48`, `10:15:51`, and `10:15:52`; `/file` visibly reached the hero composer in `screenshots/02-slash-file-composer.png`. The process remained alive through interactions and was then killed; `/tmp/dsh52-upload-gates-runtime` was removed.

Runtime coverage is a limited smoke only. It did not create a credentialed live Session, controlled denied-principal/share state, subagent continuation state, failed upload, or retry race. Those defect determinations above come from exact candidate static control flow mechanically compared with the oracle. The runtime screenshot is corroborating composer evidence, not independent proof of the picker defect.

## Key artifact index

- `defects.json` — ten exact defects with reproduction steps, references, overlap classification.
- `pass-fail-matrix.json` — surface-by-surface pass/fail/fixed/residual matrix.
- `static-mechanical-checks.json` — exact commit hashes, needles, byte comparisons, owner-principal evidence.
- `oracle-mechanical-checks.json` — oracle head, file hashes, exact needle lines.
- `binary-verification.json` and `runtime-summary.json` — binary freshness, launch/screenshot times, lock/process facts.
- `logs/runtime-actions.jsonl`, `logs/dsh-gpui.stderr.log`, `logs/dsh-gpui.stdout.log` — runtime chronology.
- `excerpts/` — small exact Rust candidate and TypeScript oracle source excerpts.
- `commands.log` — command chronology.
