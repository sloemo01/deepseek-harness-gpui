# fleet53 thinking-rows-residual validation evidence

Lane: `thinking-rows-residual`  
Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f` (direct central `gpui-rust-rewrite` snapshot)  
Oracle: TypeScript/React at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Result: **FAIL — 8 residual defect surfaces; fleet45 D4 terminal always-open invariant is fixed; 6 supporting passes**  
Generated: 2026-11-29T11:08:22.623097Z

## Verdict

Exact-commit static evidence is decisive: production GPUI thinking rows still cannot enter the oracle running state, running/Think shimmer is absent or non-oracle, elapsed cannot pause, the whale APNG is statically decoded to one frame, nested disclosure reset and presentation policy are absent, and footer micro-transitions remain missing. The candidate retains the user-visible terminal stopped/failed always-open fix first observed after fleet45. Pure paragraph/signature and duration helpers continue to pass mechanical oracle comparison.

This lane did not copy older conclusions blindly. It reread exact source with `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>`, reran the mechanical corpus and 25 structural checks, compared the oracle files mechanically, verified the new binary hashes, and inspected the c9ff5b75..6839679c window. Every lane-relevant Rust file is byte-identical to fleet52 candidate c9ff5b75 (`relevant-source-hash-comparison.json`); `fleet52-to-candidate-relevant-diff.txt` records no lane-relevant diff. The newer commits are backend/profile/preset plumbing, so the fleet52 visual-parity state is exactly the state revalidated here.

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

P6 is the only fleet45 defect classified **fixed**: exact candidate `main.rs:1375-1380` treats `Error`, `Aborted`, and `Interrupted` as `always_open`, and `main.rs:1408-1410` keeps process rows visible. This matches the oracle invariant in `turn-process.ts:49-58` and `ChatNodeSeat.tsx:61-66`. It is not counted as a defect. The implementation still uses a localized-label comparison for footer interactivity, but the user-visible always-open invariant itself is present.

## Exact-source provenance

- Candidate authority: `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout was not used as authority.
- Oracle authority: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Exact excerpts with line numbers: `candidate-source-excerpts.txt`, `oracle-source-excerpts.txt`.
- Structural booleans: `static-structural-checks.json` (25/25 expected shapes present).
- Mechanical corpus: `mechanical_compare.py`, `mechanical_compare.log`, `mechanical-pure-helper-results.json` — 5,911 paragraph cases plus signature cases, zero mismatches.
- APNG evidence: `apng-asset-comparison.json` (asset bytes identical, acTL 60 frames) and `gpui-img-frames-excerpt.txt` (GPUI 0.2.2 PNG path falls through to one `Frame::new(data)`; only GIF/WebP decode frame sequences).
- Change classification: `relevant-source-hash-comparison.json`, `fleet52-to-candidate-relevant-diff.txt`, `default-open-change-excerpt.txt`.
- Commands: `commands.txt`.

## Binary freshness

`binary-verification-complete.json` records `/Users/devin/dsh-fleet53-runtime/build-manifest.json` candidate `6839679c8d6163bd9a392e397c242a1b385b661f`, built at `2026-11-29T10:56:56.692688+00:00`:

- `dsh` sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0` — verified `True`
- `dsh-gpui` sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed` — verified `True`

Both the manifest target copy and `/Users/devin/dsh-fleet53-runtime` copy were checked for sha256 and size; no binary was copied into artifacts.

## Runtime evidence

Runtime status: **blocked-lock-busy** — blocked: /tmp/dsh53-runtime-lock remained owned by other lanes for the serialized wait; exact static evidence remains decisive.

- lock acquired: `False`
- launched: `False`
- launched_at: ``
- screenshot count: `0`
- session event count: `0`
- prompt reached session: `False`
- raw session contains reasoning: `False`

Screenshots:
- none (runtime did not reach screenshots)

Lock-owner observations while serialized:
- `lane=stop-click-cancel-residual
pid=18931
acquired_at=2026-11-29T11:05:39.700881Z
`
- `lane=hero-session-list-visual pid=56643 token=1795950360186927000
acquired=2026-11-29T11:06:12.618653Z
`
- `lane=workspace-ownership-race
pid=91372
acquired=2026-11-29T11:06:36Z
`
- `lane=runtime-smoke-version-preview
pid=58125
acquired=2026-11-29T11:06:40.115249Z
`
- `lane=double-escape-cancel-residual
pid=47293
acquired_at=2026-11-29T11:06:55.041037Z
`
- `lane=composer-icons-geometry-residual
pid=49926
acquired=2026-11-29T11:07:26.656161Z
`
- `lane=commands-compact-export-feedback-residual
pid=50330
acquired_at=2026-11-29T11:07:41Z
`
- `lane=workspace-relaunch-autoselect-rpc
pid=64437
acquired=2026-11-29T11:07:58.308084Z
`

The runtime probe was prepared to use a lane-local deterministic OpenAI-compatible reasoning stream (`mock-openai-server.py`, port 49653) and an isolated profile under `/tmp/dsh53-thinking-rows-residual`; `NVIDIA_NIM_API_KEY` was bound only in the probe process environment as a fallback and never written. Even where runtime visual evidence is absent or inconclusive, it does not weaken the exact static proof: D1 makes running Think state unreachable in production, and the running status/whale implementations are directly visible in exact source.

## Constraints observed

No product source was edited; no commits, pushes, PRs, or branch switches; no cargo builds, broad tests, dependency installs, or extra worktrees. The runtime lock was never stolen. Artifacts contain only screenshots/logs/JSON/small excerpts/scripts; no binaries, node_modules, payload caches, target dirs, or runtime extraction trees were copied. The runtime script removes `/tmp/dsh53-thinking-rows-residual` whenever it reaches its cleanup path.
