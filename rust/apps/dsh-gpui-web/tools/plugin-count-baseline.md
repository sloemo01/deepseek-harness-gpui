# Installed-only plugin-count launch baseline (non-canonical)

**Result: inconclusive for plugin-count equivalence; absolute cold targets missed.**
The cold `shell.live` median changed by +118.5 ms in forward order and
−192.5 ms in reverse order, against a 66 ms 0/0 band. For `content.live`
the changes were +121.5 ms and −200 ms against 69 ms. The direction reversal
does not support a reproducible cold regression or improvement. Warm
`shell.live` and `content.live` medians stayed within the 118 ms control
band; first-after-update `focus.ready` medians were lower in both comparisons
(−19.5 and −14 ms against 2.5 ms), which is not an equivalence result.
The observed bands are local controls, not statistical confidence intervals.

The cold p90s exceeded the existing targets in every block: `input.ready`
987–1211 ms (target <557), `shell.live` 3304–3530 ms (target <557),
and `content.live` 3312–3536 ms (target <605). These are failures against
the absolute targets on this machine and fixture, not evidence about the
canonical frozen-store acceptance gate.

## Workload and method

- arm64 macOS VM; release `dsh-native` and sibling `dsh` built starting at
  “Measure native launches by synthetic plugin count,” with agentation
  enabled. The exact source revision is in this note's commit message.
  The JSC commit landed while Cargo was running; neither executable
  used the new crate. Native SHA-256:
  `afa655349ac726406fdee6947a58c85b4e6ff9a033ae8ddf9ed05529a284c04a`.
  Host SHA-256: `1a94a8be7b63567bb59a09136cd0ec4457fb182fb7f93653b9875f4ef22147eb`.
- The frozen store was unavailable. Both cohorts were generated from one
  minimal Desktop store with a single workspace and a synthetic one-turn
  transcript. The counts refer to added installed/selected packages with
  empty patches and no client UI; the base and Web bundles are common to
  both. This was a seeded session launch, not a Home workload.
- Ran `launch-bench.py --release --host supervised --runs 10 --rss
  --observe-seconds 8 --plugin-cohort … --plugin-count … --fixture-session …`
  under `/opt/homebrew/bin/python3.12`, with `DSH_PLUGIN_TREE` unset.
  Blocks ran serially as 0, 0, 50, 50, 0. The harness purged the page cache
  for cold runs and replaced the executable inode for first-after-update.
  Each block has 10 complete launches per mode, 150 launches total.
- Each cell below is median / p90 in ms. The 0/0 band is the maximum of
  the absolute changes from control #1 to #2 and from #2 to #5, separately
  by mode, mark, and statistic. The paired deltas compare adjacent 0/50
  blocks in opposite order; positive means the 50-plugin block was slower.
  Raw files on the measurement VM: `~/dsh-plugin-lane-launch-results/non-canonical-minimal-block-*.jsonl`.

### cold

| Mark | 0 #1 | 0 #2 | 50 #3 | 50 #4 | 0 #5 | 0/0 band | 50 #3 − 0 #2 | 50 #4 − 0 #5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `process.start` | 383.5 / 733 | 273 / 382 | 274.5 / 310 | 279.5 / 294 | 291 / 322 | 110.5 / 351 | 1.5 / -72 | -11.5 / -28 |
| `frame.first.presented` | 1026 / 1255 | 988.5 / 1041 | 1037 / 1069 | 995.5 / 1088 | 1038 / 1067 | 49.5 / 214 | 48.5 / 28 | -42.5 / 21 |
| `input.ready` | 983 / 1211 | 951 / 987 | 994 / 1021 | 949.5 / 1045 | 996.5 / 1024 | 45.5 / 224 | 43 / 34 | -47 / 21 |
| `focus.ready` | 1302.5 / 1537 | 1268 / 1359 | 1328 / 1351 | 1274.5 / 1378 | 1318.5 / 1351 | 50.5 / 178 | 60 / -8 | -44 / 27 |
| `shell.live` | 3281.5 / 3396 | 3215.5 / 3304 | 3334 / 3530 | 3075 / 3381 | 3267.5 / 3491 | 66 / 187 | 118.5 / 226 | -192.5 / -110 |
| `content.live` | 3293 / 3389 | 3224 / 3312 | 3345.5 / 3536 | 3079 / 3394 | 3279 / 3504 | 69 / 192 | 121.5 / 224 | -200 / -110 |

RSS median/p90 (KiB), same block order: client 90016/90304, 90168/90272, 90216/90272, 90144/90256, 90240/90320; Host tree 210304/211152, 210400/210832, 210696/210960, 210576/211392, 210640/210960.

### warm

| Mark | 0 #1 | 0 #2 | 50 #3 | 50 #4 | 0 #5 | 0/0 band | 50 #3 − 0 #2 | 50 #4 − 0 #5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `process.start` | 7 / 8 | 7 / 8 | 7.5 / 9 | 7 / 8 | 7 / 8 | 0 / 0 | 0.5 / 1 | 0 / 0 |
| `frame.first.presented` | 179.5 / 201 | 184 / 196 | 169.5 / 190 | 178 / 195 | 174 / 187 | 10 / 9 | -14.5 / -6 | 4 / 8 |
| `input.ready` | 167 / 189 | 171 / 181 | 156.5 / 177 | 166 / 181 | 163 / 174 | 8 / 8 | -14.5 / -4 | 3 / 7 |
| `focus.ready` | 373 / 395 | 366.5 / 383 | 290 / 360 | 364 / 384 | 358.5 / 377 | 8 / 12 | -76.5 / -23 | 5.5 / 7 |
| `shell.live` | 1803.5 / 1912 | 1776 / 1911 | 1734.5 / 1798 | 1763 / 1813 | 1658 / 1807 | 118 / 104 | -41.5 / -113 | 105 / 6 |
| `content.live` | 1798.5 / 1907 | 1771 / 1905 | 1729.5 / 1801 | 1756.5 / 1809 | 1653 / 1801 | 118 / 104 | -41.5 / -104 | 103.5 / 8 |

RSS median/p90 (KiB), same block order: client 89656/89680, 89672/89984, 89936/90336, 89712/90160, 89632/89936; Host tree 210640/211184, 210800/211184, 210872/211360, 210904/211312, 210464/210992.

### first-after-update

| Mark | 0 #1 | 0 #2 | 50 #3 | 50 #4 | 0 #5 | 0/0 band | 50 #3 − 0 #2 | 50 #4 − 0 #5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `process.start` | 22 / 27 | 23 / 26 | 22 / 23 | 21.5 / 25 | 22 / 26 | 1 / 1 | -1 / -3 | -0.5 / -1 |
| `frame.first.presented` | 257 / 303 | 249 / 279 | 258 / 277 | 242.5 / 252 | 252 / 274 | 8 / 24 | 9 / -2 | -9.5 / -22 |
| `input.ready` | 224 / 261 | 216.5 / 247 | 220 / 240 | 212.5 / 223 | 218.5 / 246 | 7.5 / 14 | 3.5 / -7 | -6 / -23 |
| `focus.ready` | 446.5 / 482 | 444.5 / 470 | 425 / 468 | 428 / 442 | 442 / 493 | 2.5 / 23 | -19.5 / -2 | -14 / -51 |
| `shell.live` | 1825 / 1887 | 1836 / 1969 | 1854 / 1964 | 1796.5 / 1929 | 1817 / 1930 | 19 / 82 | 18 / -5 | -20.5 / -1 |
| `content.live` | 1826.5 / 1894 | 1836.5 / 1976 | 1849.5 / 1959 | 1801.5 / 1945 | 1812 / 1921 | 24.5 / 82 | 13 / -17 | -10.5 / 24 |

RSS median/p90 (KiB), same block order: client 90256/90336, 90064/90192, 90280/90640, 90216/90448, 89976/90032; Host tree 210472/210624, 210624/211248, 210936/211328, 210616/211408, 210344/210544.

Repeat the comparison on the frozen store before making any startup-equivalence
claim. Neither this run nor the tab-only fixture measures 50 Tier-1 startup
contributions.
