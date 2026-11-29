# fleet54 thinking-rows-residual validation evidence

Lane: `thinking-rows-residual`  
Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (direct central `gpui-rust-rewrite` snapshot)  
Oracle: TypeScript/React at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Result: **FAIL — 8 residual defect surfaces; fleet45 D4 terminal always-open invariant remains fixed; 6 supporting passes**  
Generated: 2026-11-29T11:46:39.099755Z

## Verdict

Exact-commit static evidence is decisive: production GPUI thinking rows still cannot enter the oracle running state, running/Think shimmer is absent or non-oracle, elapsed cannot pause while disconnected, the whale APNG is decoded through GPUI's one-frame PNG path, nested disclosure reset is absent from production wiring, production collapse/open behavior does not consume presentation policy, and footer micro-transitions remain missing. The candidate retains the user-visible terminal stopped/failed always-open fix first observed after fleet45. Pure paragraph/signature and duration helpers continue to pass mechanical oracle comparison.

This lane did not copy fleet53 conclusions blindly. It reread exact source with `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>`, reran the 5,911-case mechanical corpus and all 25 structural checks, regenerated oracle/candidate excerpts, verified the new binary hashes in both locations, and compared the 6839679c..4e9cc501 window. Every lane-relevant non-`main.rs` Rust file is byte-identical to fleet53 (`relevant-source-hash-comparison.json`). `main.rs` changed for other fleet54 surfaces, but every lane-relevant window — turn footer construction, `completed_process_rows`, transcript settings sync, running clock, flat transcript pipeline, and process-open key handling — is byte-identical (`main-lane-window-comparison.json`). `fleet53-to-candidate-relevant-diff.txt` records the full lane-file diff and shows that the only keyword-containing hunk is model-catalog plumbing, not this lane.

A precision correction to the fleet53 wording: policy/reset-capable migration-unit code does exist in `u115a/view.rs` and `ui-core`, so the defect is not total absence of such code in the repository. The user-visible defect is that the production GPUI shell does not call it: `git grep` finds no caller of `render_chat(` or `render_chat_node(` outside their definitions, and `main.rs` imports transcript/format/settings pieces rather than that view implementation (`production-wiring-check.json`).

## Defect matrix

| id | fleet45 classification | severity | surface |
|---|---|---:|---|
| D1 | residual | major | streaming Think row state propagation |
| D2 | residual (changed manifestation) | major | Think row shimmer, disclosure chrome, streaming clipping, and body geometry |
| D3 | residual | major | nested Think disclosure reset across parent Turn folds |
| D5 | residual (changed manifestation) | major | running status shimmer, numeric stability, and divider visibility |
| D6 | residual | major | elapsed freeze while disconnected/paused |
| D7 | residual | major | animated running whale |
| D8 | residual (changed/regressed default-open handling) | major | Turn collapse presentation policy and generation-aware open state |
| D9 | residual | minor | completed Turn footer micro-transition and primitive shimmer implementation |

Detailed reproduction steps and exact oracle/Rust references are machine-readable in `pass-fail-matrix.json`.

## Passes and fixed surface

| id | classification | surface |
|---|---|---|
| P1 | still passing | pure reasoning text/summary preparation |
| P2 | still passing | elapsed duration fragments and closed-turn label decision |
| P3 | still passing | running whale source asset bytes |
| P4 | still passing | closed Turn footer numeric fragment shaping |
| P5 | new candidate verified | fresh binary manifest and hashes |
| P6 | fixed | terminal stopped/failed Turn always-open invariant |

P6 is the only fleet45 defect classified **fixed**: exact candidate `main.rs:1287-1292` treats `Error`, `Aborted`, and `Interrupted` as `always_open`, and `main.rs:1320` keeps process rows visible when that invariant applies. This matches the oracle invariant in `turn-process.ts:49-58` and `ChatNodeSeat.tsx:61-66`. It is not counted as a defect. The implementation still uses a localized-label comparison for footer interactivity, but the user-visible always-open invariant itself is present.

## Exact-source provenance

- Candidate authority: `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout was not used as authority.
- Oracle authority: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Exact excerpts with line numbers: `candidate-source-excerpts.txt`, `oracle-source-excerpts.txt`.
- Structural booleans: `static-structural-checks.json` (25/25 expected shapes present).
- Mechanical corpus: `mechanical_compare.py`, `mechanical_compare.log`, `mechanical-pure-helper-results.json` — 5,911 paragraph cases plus signature cases, zero mismatches.
- APNG evidence: `apng-asset-comparison.json` (asset bytes identical, acTL 60 frames) and `gpui-img-frames-excerpt.txt` (GPUI 0.2.2 PNG path falls through to one `Frame::new(data)`; only GIF/WebP decode frame sequences).
- Change classification: `relevant-source-hash-comparison.json`, `main-lane-window-comparison.json`, `fleet53-to-candidate-relevant-diff.txt`, `default-open-change-excerpt.txt`.
- Production wiring precision check: `production-wiring-check.json`.
- Commands: `commands.txt`.

## Binary freshness

`binary-verification-complete.json` records `/Users/devin/dsh-fleet54-runtime/build-manifest.json` candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`, built at `2026-11-29T11:33:17.537254+00:00`:

- `dsh` runtime-copy sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58` — verified `True`
- `dsh-gpui` runtime-copy sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0` — verified `True`

Both the manifest target copy and `/Users/devin/dsh-fleet54-runtime` copy were checked for sha256, size, and mtime; no binary was copied into artifacts. Runtime-copy mtime recorded for `dsh-gpui`: `2026-11-29T11:33:17.409582Z`.

## Runtime evidence

Runtime status: **blocked-lock-busy** — blocked: /tmp/dsh54-runtime-lock remained owned by other lanes for the serialized wait; exact static evidence remains decisive.

- lock acquired: `False`
- launched: `False`
- launched_at: ``
- screenshot count: `0`
- screenshot times: none
- session event count: ``
- prompt reached session: ``
- raw session contains reasoning: ``

Screenshots:
- none (runtime did not reach screenshots)

Lock-owner observations while serialized:
- `lane=stats-pills-elapsed-residual
pid=72296
acquired=2026-11-29T11:36:58.835434Z
`
- `lane=double-escape-cancel-residual
pid=20199
acquired_at=2026-11-29T11:37:29.587598Z
`
- `lane=stop-click-cancel-residual
pid=8681
acquired_at=2026-11-29T11:38:02.008348Z
`
- `lane=prompt-error-cancel-surface
pid=46174
acquired_at=2026-11-29T11:38:37.249174Z
`
- `lane=memory-base-light
pid=15281
acquired=2026-11-29T11:39:09Z
`

The runtime probe was prepared to use a lane-local deterministic OpenAI-compatible reasoning stream (`mock-openai-server.py`, port 55454) and an isolated profile under `/tmp/dsh54-thinking-rows-residual`; no API secret was required or written. The serialized lock never became available during the 180-second probe window, so no GUI process was launched and no screenshots were captured. Even where runtime visual evidence is absent, it does not weaken the exact static proof: D1 makes running Think state unreachable in production, and the running status/whale implementations are directly visible in exact source.

## Constraints observed

No product source was edited; no commits, pushes, PRs, or branch switches; no cargo builds, broad tests, dependency installs, or extra worktrees. The runtime lock was never stolen. Artifacts contain only screenshots/logs/JSON/small excerpts/scripts; no binaries, node_modules, payload caches, target dirs, or runtime extraction trees were copied. `/tmp/dsh54-thinking-rows-residual` was not created because the probe never passed lock acquisition; no lane temp state remains.
