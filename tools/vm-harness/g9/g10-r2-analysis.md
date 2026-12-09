# Goal-10 baseline recheck analysis

- Baseline ledger: `ledger.jsonl`
- Recheck ledger: `recheck-g10-r2.jsonl`
- Matching: exact `(repo, dir)` keys only. Duplicate keys use the last JSONL row and are counted below.
- Compatibility transition cohort: rows valid in both ledgers. Validity changes are reported separately.
- Intervals: exact Clopper-Pearson 95% intervals.

## Coverage

- Baseline rows: 134 raw, 134 unique keys.
- Recheck rows: 115 raw, 115 unique keys.
- Exact-key matches: 115; missing in recheck: 19; extra in recheck: 0.

| Coverage cohort | Covered | Denominator | Coverage |
| --- | ---: | ---: | ---: |
| All baseline keys | 115 | 134 | 85.8% |
| Valid baseline keys | 115 | 115 | 100.0% |
| Invalid baseline keys | 0 | 19 | 0.0% |
| Recheck keys matching baseline | 115 | 115 | 100.0% |

Duplicate keys: baseline 0, recheck 0.

### Baseline keys missing in recheck

| Row | Stratum | Valid | Compatible / reason |
| --- | --- | --- | --- |
| abidhmuhsin/dsh-visualizer (`vendor/harness-client-runtime`) | client_only | False | no dsh.bundle |
| alan79529/dsh-pkb (`plugins/dsh-pkb-client`) | eager | False | no dsh.bundle |
| drindr/dsh-rerun (`.`) | eager | False | no dsh.bundle |
| dusklitsakura/dsh-vigil (`fixtures/audit/config-tamper`) | eager | False | no dsh.bundle |
| fwerkor/local-shell-mcp (`vscode-extension`) | eager | False | no dsh.bundle |
| jaydataengineer/melite (`packages/models/flux-klein`) | eager | False | pnpm exit 1 |
| lcalc-lcalc/dsh-persona (`vendor/cosmokit`) | eager | False | no dsh.bundle |
| lfrs-cyberpunk/dsh-whale-bridge (`plugin`) | lazy_candidate | False | no dsh.bundle |
| longsir0419/dsh-toolkit (`lib/branch`) | client_only | False | pnpm exit 1 |
| longsir0419/dsh-toolkit (`lib/skill`) | client_only | False | pnpm exit 1 |
| morning-start/dsh-code-toolkit (`evals/cases/06-scrub-secrets/before`) | client_only | False | no dsh.bundle |
| morriaty-the-murderer/dsh-plugin-abtest (`fixtures/plugins/control-v1`) | host_inert | False | no dsh.bundle |
| naliehu/outbreak-report-writing (`.`) | lazy_candidate | False | observer output missing (oracle) |
| qigelunbiya/dsh-ssh-files-sidebar (`.`) | eager | False | pnpm exit 1 |
| seekerwxy/dsh-session-tabs (`.`) | client_only | False | no dsh.bundle |
| summersec/sumsec-skills (`semantic-linter`) | eager | False | no dsh.bundle |
| swell05/dsh-whale-tank (`templates/skeleton/overlays/mcp-client`) | eager | False | no dsh.bundle |
| windfromkadath/dsh-plugin-workspace-archive (`.verify/rm`) | eager | False | no dsh.bundle |
| xushuojie/dsh-usage-stats (`.`) | host_inert | False | no dsh.bundle |

### Extra recheck keys

None.

## Validity

| Ledger | Valid | Invalid | Valid share | Exact CI |
| --- | ---: | ---: | ---: | --- |
| Baseline | 115 | 19 | 85.8% | [78.7%, 91.2%] |
| Recheck | 115 | 0 | 100.0% | [96.8%, 100.0%] |

Validity transition matrix over 115 exact-key matches:

| Baseline / Recheck | Valid | Invalid | Row total |
| --- | ---: | ---: | ---: |
| Valid | 115 | 0 | 115 |
| Invalid | 0 | 0 | 0 |

Baseline invalid reasons: no dsh.bundle (14), observer output missing (oracle) (1), pnpm exit 1 (4).

### Rows that became invalid in recheck

None.

### Rows that became valid in recheck

None.

## Compatibility

Rates use valid-row denominators. The paired rows are the exact-key rows valid in both ledgers.

Headline paired comparison: recheck **111/115 (96.5%)** versus baseline **109/115 (94.8%)**, delta **+1.7 pp**.

| Cohort | Rows | Compatible | Rate | Exact CI |
| --- | ---: | ---: | ---: | --- |
| Baseline valid, all | 115 | 109 | 94.8% | [89.0%, 98.1%] |
| Recheck valid, all | 115 | 111 | 96.5% | [91.3%, 99.0%] |
| Paired baseline outcome | 115 | 109 | 94.8% | [89.0%, 98.1%] |
| Paired recheck outcome | 115 | 111 | 96.5% | [91.3%, 99.0%] |

Paired compatibility delta (recheck minus baseline): **+1.7 pp**.

### Compatibility by stratum

Paired rows are assigned by baseline stratum. Cells show compatible/valid, rate, and exact interval.

| Stratum | Baseline valid | Recheck valid | Paired baseline | Paired recheck | Delta |
| --- | --- | --- | --- | --- | ---: |
| eager | 53/55 (96.4%) [87.5%, 99.6%] | 54/55 (98.2%) [90.3%, 100.0%] | 53/55 (96.4%) [87.5%, 99.6%] | 54/55 (98.2%) [90.3%, 100.0%] | +1.8 pp |
| lazy_candidate | 22/25 (88.0%) [68.8%, 97.5%] | 22/25 (88.0%) [68.8%, 97.5%] | 22/25 (88.0%) [68.8%, 97.5%] | 22/25 (88.0%) [68.8%, 97.5%] | +0.0 pp |
| host_inert | 15/15 (100.0%) [78.2%, 100.0%] | 15/15 (100.0%) [78.2%, 100.0%] | 15/15 (100.0%) [78.2%, 100.0%] | 15/15 (100.0%) [78.2%, 100.0%] | +0.0 pp |
| deferred_candidate | 14/15 (93.3%) [68.1%, 99.8%] | 15/15 (100.0%) [78.2%, 100.0%] | 14/15 (93.3%) [68.1%, 99.8%] | 15/15 (100.0%) [78.2%, 100.0%] | +6.7 pp |
| client_only | 5/5 (100.0%) [47.8%, 100.0%] | 5/5 (100.0%) [47.8%, 100.0%] | 5/5 (100.0%) [47.8%, 100.0%] | 5/5 (100.0%) [47.8%, 100.0%] | +0.0 pp |

## Compatibility transition matrix

Cohort: 115 rows valid in both ledgers.

| Baseline / Recheck | Compatible | Incompatible | Row total |
| --- | ---: | ---: | ---: |
| Compatible | 109 stable | 0 regressed | 109 |
| Incompatible | 2 fixed | 4 stable | 6 |

Fixed among baseline-incompatible rows: 2/6 (33.3%) [4.3%, 77.7%]. Regressed among baseline-compatible rows: 0/109 (0.0%) [0.0%, 3.3%].

### Fixed rows

| Row | Stratum | Baseline mismatch | Recheck mismatch | SHA |
| --- | --- | --- | --- | --- |
| little-thing/claude-code-mode (`reference/dsh-session-fork-tree`) | eager | `fork-tree` | none | `92c86ea67c00` → `92c86ea67c00` |
| potterhe/dsh-helloworld (`.`) | deferred_candidate | none | none | `94eddfa125f7` → `94eddfa125f7` |

### Regressed rows

None.

## Oracle-active subset

Oracle-active means oracle_all_active is true; paired cohorts also require valid in both ledgers.

- Baseline valid oracle-active: 75/78 (96.2%) [89.2%, 99.2%].
- Recheck valid oracle-active: 77/78 (98.7%) [93.1%, 100.0%].
- Paired valid-in-both rows: 115; oracle-active in baseline 78, recheck 78, both 78, either 78.

| Paired oracle-active cohort | Baseline outcome | Recheck outcome | Delta |
| --- | --- | --- | ---: |
| Baseline oracle-active | 75/78 (96.2%) [89.2%, 99.2%] | 77/78 (98.7%) [93.1%, 100.0%] | +2.6 pp |
| Recheck oracle-active | 75/78 (96.2%) [89.2%, 99.2%] | 77/78 (98.7%) [93.1%, 100.0%] | +2.6 pp |
| Oracle-active in both | 75/78 (96.2%) [89.2%, 99.2%] | 77/78 (98.7%) [93.1%, 100.0%] | +2.6 pp |
| Oracle-active in either | 75/78 (96.2%) [89.2%, 99.2%] | 77/78 (98.7%) [93.1%, 100.0%] | +2.6 pp |

## Diagnostics

| Count | Baseline | Recheck |
| --- | ---: | ---: |
| Rows with lazy-off diagnostic | 7 | 4 |
| Lazy-off diagnostic compatible | 0 | 0 |
| Lazy-off diagnostic incompatible | 7 | 4 |
| Mismatch attributed to lazy loader | 0 | 0 |
| Rows with mismatched entries | 5 | 4 |
| Mismatched entry total | 5 | 4 |
| Rows with native failure lines | 22 | 21 |
| Rows with oracle failure lines | 31 | 31 |
| Rows with native-only failure lines | 3 | 2 |
| Neither-loaded rows | 24 | 24 |
| No-plugin-entry rows | 24 | 24 |
| Mounted-inert rows | 15 | 0 |

Lazy-off diagnostic presence across exact-key matches: both 4, baseline only 3, recheck only 0, neither 108.

### Oracle entry states

| Ledger | State counts |
| --- | --- |
| Baseline | {"absent": 11, "active": 88, "failed": 1, "pending:slots": 1} |
| Recheck | {"absent": 11, "active": 88, "failed": 1, "pending:slots": 1} |

### Native entry states

| Ledger | State counts |
| --- | --- |
| Baseline | {"absent": 12, "active": 87, "failed": 2} |
| Recheck | {"absent": 11, "active": 88, "failed": 2} |

## Upstream SHA drift

Comparison of install.sha captured by each ledger; no network or upstream repository is queried.

| SHA category | All matched rows | Valid in both |
| --- | ---: | ---: |
| same | 114 | 114 |
| changed | 1 | 1 |
| baseline missing | 0 | 0 |
| recheck missing | 0 | 0 |
| both missing | 0 | 0 |

### Rows with changed upstream SHA

| Row | Stratum | Baseline SHA | Recheck SHA | Compatibility |
| --- | --- | --- | --- | --- |
| perrylink/dsh-emergency-plan (`.`) | eager | `82a2abf4ad78` | `07e89f86c2d7` | True → True |
