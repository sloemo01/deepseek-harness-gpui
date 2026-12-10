# Goal 12 long-session soak measurement

Measured: 2026-12-09 21:54 through 2026-12-10 00:04 PST on the measurement VM (macOS 26.6.2, arm64, Apple M4 Pro, 16 GiB RAM).

## Result

The packaged app completed the 130 minute wall-clock soak without a crash or process restart. The same `dsh-native` client process (pid 14917) and Node worker process (pid 14919) were present throughout; the harness end row had `exited_before_deadline: false`. The final `returncode: -15` was the harness terminating the still-running app at the end of the measurement, not an application exit.

The workload created and used real sessions through the packaged UI replay. It produced 92 session logs, and all 92 contained a completed `turn/end` event. No session error events and no panic-like stderr lines were found.

Memory did grow linearly under this workload. Exact `footprint -f bytes --swapped` samples over the final 47.1 minutes gave:

| process | first | last | delta | linear slope |
|---|---:|---:|---:|---:|
| GPUI client | 118.8 MiB | 135.4 MiB | +16.6 MiB | **+21.1 MiB/hour** |
| Node worker | 213.5 MiB | 216.8 MiB | +3.2 MiB | **+4.0 MiB/hour** |
| total | 332.3 MiB | 352.2 MiB | +19.8 MiB | **+25.1 MiB/hour** |

Swapped bytes decreased over the same window (client 78.5 to 73.5 MiB; worker 142.3 to 134.5 MiB), so the footprint increase is not an artifact of swapped pages newly entering the total.

A category comparison over a 30 minute interval attributes the client increase almost entirely to small malloc allocations:

| process/category | 30 minute delta |
|---|---:|
| client total | +11.3 MiB |
| client `MALLOC_SMALL` | **+11.2 MiB** |
| worker total | +2.7 MiB |
| worker app-specific tag 16 | +1.9 MiB |
| worker `MALLOC_SMALL` | +0.7 MiB |

During the exact-footprint window, 42 additional session files were created. The client footprint increase was therefore about **0.40 MiB per newly created session** under this workload. The worker increase was about 0.08 MiB per newly created session.

## Interpretation

This is real linear retained-memory growth under the requested create/use-session workload, concentrated in the GPUI client's `MALLOC_SMALL` category. It is not yet proof of an unreachable-object leak: the sessions remain present in the application sidebar and may be intentionally reachable. The result should be read as memory scaling with accumulated sessions unless a follow-up measurement removes or closes those sessions and shows whether the memory is reclaimed.

The worker's smaller +4.0 MiB/hour slope is also worth investigating, but the dominant slope is client-side.

## Method

Measured binary:

- packaged app: `/Users/devin/loader-app/DSH.app`
- source commit: `c0418b8d1b5d202af0996d3222665fb9c1842588`
- `dsh-native` SHA-256: `8e21309d83cd2de2a16fd7b88ce4903f8aadeb64269563f4fef7597dfaf4a1b8`
- packaged `dsh` SHA-256: `b9487d8b85b8c4fa2c89664527b0f17b1f75246104be3a6fd189e4c803edeb45`

The harness launched the packaged binary once with an isolated copy of the count-0 fixture. A UI replay created a fresh session approximately once per minute, typed `soak probe N: reply briefly`, submitted it, and waited. The sampler recorded process-tree RSS once per minute. A later exact-memory sampler recorded `footprint -f bytes --swapped` once per minute for the final 47.1 minutes.

Reproduction shape:

```sh
/opt/homebrew/bin/python3.12 /Users/devin/soak-long-session.py \
  --out /Users/devin/soak-results \
  --minutes 130 \
  --cycle-seconds 60
```

This run predates the later credential-wiring instruction and did not explicitly bind `CMD_API_KEY`; nevertheless every measured session completed. Future validation launches should bind the configured provider key according to the current environment instructions.

## Caveats

- The app and worker were stopped with `SIGSTOP` for 29.3 minutes while the loader acceptance matrix ran. The process lifetime was 2.15 hours wall-clock, but active runtime was only **1.66 hours**. The exact-footprint slope window was entirely after those pauses.
- RSS was compression-distorted and is not a valid leak slope here. For example, worker RSS fell from 262.1 MiB early in the run to 56.6 MiB during compression and later rose again even though exact footprint was comparatively stable. The exact-footprint numbers above are the primary memory evidence.
- Exact footprint collection began partway through the soak, so the slope covers 47.1 minutes rather than the full active runtime.
- The UI loop produced 92 completed sessions rather than one completed session in every minute because model response time and interaction time varied.
- The stderr log contained repeated non-fatal warnings: 91 `job/list` warnings and 182 `goal-round-driver` lines, approximately one warning pair per created session. They did not prevent turn completion.

## Evidence

Raw and derived evidence is committed in `goal-12-measurements/long-session-soak/`:

- `soak-long-session.py`: frozen harness
- `soak-samples.jsonl`: minute RSS/process samples and start/end rows
- `footprint-bytes-samples.jsonl`: exact byte footprint and swapped-byte samples
- `footprint-*.txt`: detailed category snapshots
- `soak-app.stderr.log`: application stderr
- `soak-replay.json`: exact UI replay
- `soak-pauses.jsonl`: pause intervals
- `analyze-soak.py`, `soak-analysis.json`, `soak-analysis.txt`: analyzer and output
