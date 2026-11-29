# fleet58 settings/chat-effects/popovers validation evidence

- Lane: `settings-chat-effects-popovers`
- Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (`gpui-rust-rewrite` exact immutable commit object)
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (clean for relevant files)
- Generated: `2026-11-29T14:37:29Z`
- Method: static exact-candidate inspection only through `git show <commit>:path` / `git grep <commit>` plus mechanical copy parsing. Neither product checkout was mutated.

## Runtime freshness and serialization

| item | value |
|---|---|
| manifest built_at | `2026-11-29T14:26:27.184922+00:00` |
| manifest candidate_commit | `725e33f29b3c3e336fa9aade145c7de68d95701b` |
| dsh sha256 match | `True` |
| dsh-gpui sha256 match | `True` |
| binary verification time | `2026-11-29T14:32:27Z` |
| launch time | `null` — runtime lock never acquired |
| screenshot time | `null` — no process launched |
| final lock probe | `2026-11-29T14:37:02Z`, owner: `lane=double-escape-cancel-residual / pid=68223 / acquired_at=2026-11-29T14:36:50.309977Z / ` |

Runtime GUI interaction is **blocked**, not failed: `/tmp/dsh58-runtime-lock` was occupied by other fleet58 lanes at repeated probes. This lane used mkdir-only acquisition, never stole the lock, launched no `dsh`/`dsh-gpui` process, and left no process tree or runtime temp profile. Static evidence below is exact and independently sufficient for the 19 open defects.

## fleet57 → fleet58 scoped delta

The exact scoped diff (`static/fleet57-to-candidate-scoped.diff`, diffstat in `static/fleet57-to-candidate-scope-diff.txt`) changes incremental/transient transcript folding, native streaming Think/reasoning disclosure shimmer, trajectory synchronization, and Browser/WebKit shell integration. It does **not** wire `ChatPresentationPolicy` into production, change the settings-row composition/order, add `/permission popupSelect`, change link/markdown handlers, make font families editable, or alter the settings-popover keyboard/model semantics. No new scoped static regression was identified in that diff.

## Copy/order/persistence results

- Direct locale copy parity is clean for chat settings, theme, shortcuts, action cards, session log, permission settings, permission access popup, and Enter behavior: all `total_diffs=0` in `copy-diff-summary.json`.
- Settings General remains non-parity: `locale-diff.json` shows five rust-only `general.group.*` keys in each of 8 locales, 40 direct copy diffs total.
- Row order remains non-oracle: candidate visual order is `language, appearance, font, permission, transcript, actionCards, developerTools, performanceUsage, enterBehavior, linkOpening, shortcut, sessionLog, desktopChannel, currentVersion`; oracle slot order is `permission -20, language 0, appearance 10, font-size 11, transcript-view 12, developer-tools 15, shortcuts 16, link-opening 17, composer-enter 20, performance-usage 30, action-cards 40, session-log-deepseek 90, desktop-update-channel 95, current-version 100`.
- Turn/reply copy feedback remains consistent with the oracle per-item guard model: exact candidate `main.rs:20291-20315` (turn copy epoch/reset) and `main.rs:19431-19447` (question reply active-copy guard).
- `persist_settings_ops` is revisioned at exact candidate `main.rs:7732-7744`, but transcript and Enter writers bypass it (`main.rs:5902-5929`), so the related defects remain open.

## Defect matrix

| defect | severity | area | classification | title |
|---|---|---|---|---|
| `F58-SCE-D1` | high | chat-effects | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Transcript view setting still has no production GPUI transcript effect |
| `F58-SCE-D2` | high | chat-effects | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Collapse timing setting still has no production GPUI transcript effect |
| `F58-SCE-D3` | medium | chat-effects | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Folded replies setting still has no production GPUI transcript effect |
| `F58-SCE-D4` | medium | appearance-effects | changed-but-residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Content font size still does not resize primary user bubble rows or assistant outer rows |
| `F58-SCE-D5` | medium | appearance-effects | changed-but-residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Inline Markdown code still ignores Code font size and code font family in normal inline flow |
| `F58-SCE-D6` | low | appearance-effects | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Comma-separated font fallback lists are collapsed to the first family |
| `F58-SCE-D7` | high | chat-effects | changed-but-residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Link opening setting still does not control assistant Markdown links |
| `F58-SCE-D8` | medium | settings-persistence | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Transcript, link-opening, performance, and Enter settings do not publish oracle-optimistic shared values |
| `F58-SCE-D9` | medium | settings-persistence | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Transcript and Enter-behavior mutations omit expectedRevision fencing |
| `F58-SCE-D10` | high | permission-popovers | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Slash /permission popupSelect command surface is absent from the GPUI shell |
| `F58-SCE-D11` | medium | permission-popovers | changed-but-residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Risk confirmation lacks oracle modal autofocus, focus containment, and restoration semantics |
| `F58-SCE-D12` | low | permission-popovers | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Compact narrow-composer permission mode is never enabled |
| `F58-SCE-D13` | low | permission-popovers | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Settings permission errors are appended below the row instead of replacing the row description |
| `F58-SCE-D14` | medium | settings-popovers | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Link-opening and performance rows are cycle-only buttons, not oracle option popovers |
| `F58-SCE-D15` | medium | settings-popovers | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Language, transcript, and Enter popovers lack oracle keyboard/focus semantics |
| `F58-SCE-D16` | low | settings-popovers | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Enter-behavior menu does not dismiss on outside pointer down |
| `F58-SCE-D17` | medium | appearance-popovers | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Font-family settings rows are read-only text, not editable fields |
| `F58-SCE-D18` | medium | settings-copy | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Settings General adds five rust-only group-label keys in every locale |
| `F58-SCE-D19` | high | settings-order | residual at fleet58 725e33f2; fleet45/fleet54/fleet55/fleet56/fleet57 line not fixed | Settings General grouping and row order diverge from the oracle slot order |

Detailed reproduction steps, oracle refs with file/line, exact candidate refs with file/line, and evidence files are in `defects.json`. Machine-readable source anchors/probes are in `static/exact-refs.json` and `static/defect-probes.json`.

## Pass/fail matrix summary

{
  "pass": 13,
  "fail": 19,
  "blocked": 1
}

The full matrix is `pass-fail-matrix.json`. Runtime is the only blocked row; every fail row maps one-to-one to a defect in `defects.json`.

## Artifact guide

- `defects.json`
- `pass-fail-matrix.json`
- `copy-diff-summary.json`
- `locale-diff.json`
- `row-order.json`
- `static/exact-refs.json`
- `static/defect-probes.json`
- `static/relevant-file-blob-equality.json`
- `static/fleet57-to-candidate-scoped.diff`
- `logs/static-grep.txt`
- `logs/main-policy-grep.txt`
- `runtime/binary-verification.json`
- `runtime/lock-acquisition.json`
- `generate_static.py`
- `commands.txt`

No binaries, node_modules, payload caches, target directories, or runtime state were copied into artifacts. `/tmp/dsh58-settings-chat-effects-static` was removed by the generator; `/tmp/dsh58-settings-chat-effects-runtime` was never created.
