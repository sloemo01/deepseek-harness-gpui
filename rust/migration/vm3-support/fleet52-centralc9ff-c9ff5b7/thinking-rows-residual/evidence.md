# fleet52 thinking-rows-residual validation evidence

Lane: `thinking-rows-residual`  
Candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (direct central `gpui-rust-rewrite` snapshot)  
Oracle: TypeScript/React at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Result: **FAIL — 8 residual defect surfaces; fleet45 D4 terminal always-open invariant is fixed; 6 supporting passes**  
Generated: 2026-11-29T10:21:44.895833Z

## Verdict

Exact-commit static evidence is decisive: production GPUI thinking rows still cannot enter the oracle running state, running/Think shimmer is absent or non-oracle, elapsed cannot pause, the whale APNG is statically decoded to one frame, nested disclosure reset and presentation policy are absent, and footer micro-transitions remain missing. The candidate did fix the user-visible terminal stopped/failed always-open invariant from fleet45 D4. Pure paragraph/signature and duration helpers continue to pass mechanical oracle comparison.

This lane did not copy fleet45/fleet51 conclusions blindly. It reread exact source with `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>`, reran the mechanical corpus, compared oracle files mechanically, inspected fleet45-to-candidate changes, and recorded that all lane-relevant files are byte-identical between fleet51 candidate `43a8b500` and this candidate (`fleet51-source-identity.json`), which explains convergence with fleet51 while confirming the evidence at the exact requested commit.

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

- Candidate authority: `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout was not used as authority.
- Oracle authority: clean `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Exact excerpts with line numbers: `candidate-source-excerpts.txt`, `oracle-source-excerpts.txt`.
- Structural booleans: `static-structural-checks.json` (25/25 expected shapes present).
- Mechanical corpus: `mechanical_compare.py`, `mechanical_compare.log`, `mechanical-pure-helper-results.json` — 5,911 paragraph cases plus signature cases, zero mismatches.
- APNG evidence: `apng-asset-comparison.json` (asset bytes identical, acTL 60 frames) and `gpui-img-frames-excerpt.txt` (GPUI 0.2.2 PNG path falls through to one `Frame::new(data)`; only GIF/WebP decode frame sequences).
- Change classification: `relevant-source-hash-comparison.json`, `default-open-change-excerpt.txt`, `fleet51-source-identity.json`.
- Commands: `commands.txt`.

## Binary freshness

`binary-verification.json` records `/Users/devin/dsh-fleet52-runtime/build-manifest.json` candidate `c9ff5b7565c004d124b2c523119c712b01256938`, built at `2026-11-29T09:59:45.796335+00:00`:

- `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40` — verified `True`
- `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746` — verified `True`

## Runtime evidence

Runtime status: **completed-probe** — executed but reasoning/visual evidence inconclusive.

- lock acquired: `True`
- launched: `True`
- launched_at: `2026-11-29T10:20:52.287266Z`
- screenshot count: `11`
- session event count: `1`
- prompt reached session: `False`
- raw session contains reasoning: `False`

Screenshots:
- `00-backend-ready.png`
- `01-composer-ready.png`
- `02-prompt-pasted.png`
- `10-reasoning-early.png`
- `11-reasoning-mid.png`
- `12-reasoning-late-or-transition.png`
- `20-running-rapid-a.png`
- `21-running-rapid-b.png`
- `22-running-rapid-c.png`
- `23-content-streaming.png`
- `30-settled-or-late.png`

Lock-owner observations while serialized:
- `lane=workspace-relaunch-autoselect-rpc
pid=80397
acquired=2026-11-29T10:20:26.866616Z
`

The runtime probe was prepared to use a lane-local deterministic OpenAI-compatible reasoning stream (`mock-openai-server.py`, port 49552) and an isolated profile under `/tmp/dsh52-thinking-rows-residual`. The fresh GUI launched and backend became ready, but the runtime evidence is interaction-limited: the composer still showed `Select model`, text entry did not produce a user message, all eleven final-probe screenshots after submission are byte-identical (`e1ffa771...` SHA-256), the mock received zero completion requests, and the copied session contains only the initial `session` event. This is a lane-local setup/driver limitation, not product evidence exonerating the candidate. It does not weaken the exact static proof: D1 makes running Think state unreachable in production, and the running status/whale implementations are directly visible in exact source.

## Constraints observed

No product source was edited; no commits, pushes, PRs, or branch switches; no cargo builds, broad tests, dependency installs, or extra worktrees. The runtime lock was never stolen. Artifacts contain only screenshots/logs/JSON/small excerpts/scripts; no binaries, node_modules, payload caches, target dirs, or runtime extraction trees were copied. The runtime script removes `/tmp/dsh52-thinking-rows-residual` whenever it reaches its cleanup path.
