# Cold-start independent re-measurement: `2fb601e4d` deferred activation

Independent verification of the cold-start claims in `2fb601e4d` ("Defer desktop
profile activation until demand"), measured by the proof layer with the same
fixture, harness, and rigor as
[COLD-START-AFTER-AFTER-777763531.md](COLD-START-AFTER-AFTER-777763531.md).
Measured at branch head `90934c8b0` (which contains `2fb601e4d`), binary
`dsh-native` release+agentation built locally at that head.

The commit message claims, in a packaged-count-zero fixture: input.ready
158 ms, content.live 391 ms, shell.live 399 ms, first cordis worker 195 ms
after content.live.

## Verdict

**The claim is confirmed for warm-mode shell/content liveness, and even
exceeded — but it is a warm-start claim, not a cold-start claim.** Measured
independently on the 0-plugin fixture:

- Warm shell.live **261.5 ms median** (vs 442.0 at `777763531`): −41%,
  better than the commit's own claimed 399 ms. Warm content.live 255.5 ms
  (vs 430.5): −41%. Warm input.ready 186.0 ms is unchanged (197.5 before).
- **The improvement is a deferral, not a deletion**: warm content.followed
  (the session's follow snapshot from the activated agent) regressed from
  877.0 ms to **1066.5 ms** (+190 ms). The work still happens; it happens
  later. Perceived startup wins, full-readiness loses.
- **Cold mode did not improve.** Cold medians: input.ready 1207.5 ms (was
  967.5), shell.live 1454.5 ms (was 1350.0), content.live 1467.5 ms (was
  1359.5) — flat-to-slightly-worse within machine noise, with materially
  worse tails (shell.live p90 2857 ms vs 1675 ms; two of ten cold runs
  exceeded 2.8 s, one hit 5.4 s). Cold shell.live is still +897.5 ms over
  the 557 ms target.
- **First-after-update regressed further**: shell.live 1238 ms median over
  the six captured runs (was 935.5). The update-path gap versus the original
  BEFORE baseline is now larger, not smaller.
- **New intermittent total-startup failure mode.** Across bench invocations
  at this head, three separate runs in three different modes (warm run 8 of
  attempt one, cold run 1 of attempt two, first-after-update run 7 of the
  final bench) never produced `shell.live`/`content.live` within the 8 s
  observation window, terminating those benches early. No missing-mark
  launch was observed in any of the ~90 accepted launches of the
  `777763531` measurement. Machine noise cannot be fully excluded (the host
  carries constant iOS-simulator `diagnosticd` load), but the recurrence is
  specific to this head.
- **The warm interaction gate cannot pass at this head**: two consecutive
  warm-gate attempts timed out on run 1 — clicking the fixture session row
  did not produce `content.live` within 35 s, while bench-mode warm launches
  (auto-opened fixture) reach content.live in ~256 ms. Whether this is the
  activation-demand path failing to fire on click or a harness click-miss is
  not fully isolated; either way the gate that passed at `777763531`
  (186 ms median) now fails to complete.

## Numbers

Values are milliseconds, written as `median/p90`; RSS is median MiB at the
8 second observation point. 0-plugin fixture, supervised host, release
binary, 10 runs per mode unless noted.

| mode | input.ready | shell.live | content.live | content.followed |
|---|---|---|---|---|
| cold | 1207.5/1846 | 1454.5/2857 | 1467.5/2851 | 3262.0/5377 |
| warm | 186.0/203 | 261.5/279 | 255.5/273 | 1066.5/1179 |
| first-after-update (n=6, bench aborted at run 7) | 243.5/– | 1238.0/– | 1262.5/– | 1258.5/– |

Comparison with the `777763531` AFTER-AFTER measurement (0-plugin, same
harness):

| mode | mark | 777 median | 2fb median | delta |
|---|---|---|---|---|
| cold | input.ready | 967.5 | 1207.5 | +240.0 worse |
| cold | shell.live | 1350.0 | 1454.5 | +104.5 worse |
| cold | content.live | 1359.5 | 1467.5 | +108.0 worse |
| warm | input.ready | 197.5 | 186.0 | −11.5 |
| warm | shell.live | 442.0 | 261.5 | **−180.5 better** |
| warm | content.live | 430.5 | 255.5 | **−175.0 better** |
| warm | content.followed | 877.0 | 1066.5 | +189.5 worse |
| first-after-update | shell.live | 935.5 | 1238.0 | +302.5 worse |

## Interpretation

`2fb601e4d` moves agent activation off the warm launch path: the shell and
first transcript row appear ~40% sooner warm because activation no longer
gates them. That is a real perceived-startup win and it verifies the lane's
claim directionally (their measured numbers are warm-mode numbers, whether
or not they intended that framing).

But the project's cold-start problem — the named target of the whole wave —
is untouched by it: cold medians are flat, cold tails are worse, and the
first-after-update regression is larger. The total work to reach an
activated session is conserved (content.followed +190 ms warm). And the
deferred path introduces a new failure mode in which the shell never
becomes live at all, at a rate of roughly 3 in ~50 measured launches, plus
a session-open click path that twice failed to reach content.live in 35 s.
A deferral-only optimization that sometimes never fires is a regression
hiding behind a benchmark win unless the demand trigger is proven reliable.

## Memory footprint and plugin-count delta

Corrected steady-state physical footprint (`footprint -j`, whole-tree,
prepared profile, all required launch marks validated at sample time):

| cohort | run footprints MiB | median | 777 median |
|---|---|---|---|
| 0-plugin | 187.6 / 188.9 / 186.8 | 187.6 | 185.4 |
| 50-plugin | 187.5 / 187.8 / 189.0 | 187.8 | 183.6 |

Footprint is flat versus `777763531` within noise; the 50-plugin delta
remains negligible in this harness. The 50-plugin launch bench itself
**aborted on cold run 2 with missing content.live/content.followed** — the
fourth missing-mark abort at this head — so no 50-plugin timing medians
exist; the abort is additional evidence for the intermittent startup
failure mode rather than a plugin-count-specific defect.

## Evidence files

Under `docs/architecture/cold-start-after-2fb601e4d/` (raw jsonl/log copies):

| file | contents |
|---|---|
| `count0-final.log` / `count0-final.jsonl` | 0-plugin bench: cold+warm complete, first-after-update partial (aborted run 7) |
| `count0-attempt1.log` | first attempt: cold complete, aborted warm run 8 |
| `count0-retry.log` | retry: aborted cold run 1 |
| `warm-gate.log` / `warm-gate2.log` | both warm-gate attempts, run-1 timeouts |
| `footprint-prepared.jsonl` | corrected steady-state physical footprint rows |
| `count50.jsonl` / `count50.log` | 50-plugin cohort bench |

Methodology caveats identical to the AFTER-AFTER doc apply: cold mode is
dominated by `sudo purge` plus machine noise; the missing-mark aborts mean
first-after-update n=6 rather than 10; the iOS-simulator `diagnosticd` load
was present in all measurements at both heads, so cross-head comparisons
share the noise floor.
