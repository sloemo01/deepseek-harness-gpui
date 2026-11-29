# fleet60 settings/chat-effects/popovers validation evidence

- Lane: `settings-chat-effects-popovers`
- Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (`gpui-rust-rewrite` exact immutable commit object)
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (unchanged/clean for the relevant oracle files)
- Generated: `2026-11-29T15:45Z`
- Method: exact immutable reads through `git show d6e23593…:path` / `git grep d6e23593…`, mechanical copy parsing against the oracle, exact fleet58→fleet60 blob/diff comparison, and two serialized runtime launches. Neither product checkout was mutated.

## Runtime freshness, serialization, and timestamps

| item | value |
|---|---|
| manifest | `/Users/devin/dsh-fleet60-runtime/build-manifest.json` |
| manifest candidate | `d6e23593aa48c69ef4e823a842eaddb61d2ad200` |
| binary build time | `2026-11-29T15:20:18.665153+00:00` |
| dsh sha256 | `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a` — matches manifest |
| dsh-gpui sha256 | `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892` — matches manifest |
| binary verification time | `2026-11-29T15:29:38.486710Z` (`runtime/binary-verification.json`) |
| run1 lock | waited without stealing; acquired `2026-11-29T15:35:48.672389Z`, released `15:36:12.478953Z` |
| run1 launch/screenshot | launch `15:35:54.756555Z`; screenshots `15:36:06.385885Z` through `15:36:12.103429Z` |
| run2 launch/screenshot | launch `2026-11-29T15:41:14.863285Z`; screenshots `15:41:17Z` through `15:41:31.707922Z` |
| process/temp cleanup | both runs exited 0 after Cmd-Q; `/tmp/dsh60-settings-chat-effects-runtime` removed; lock released by owner script |

Runtime artifacts: `logs/runtime-results-run1.json`, `logs/runtime-actions-run1.jsonl`, `logs/runtime-results-run2.json`, `logs/runtime-actions-run2.jsonl`, and `screenshots/`.

## Direct runtime observations

1. Settings opens with rust-only group captions **Preferences** and **Chat experience**, and visibly orders Language/Appearance/Font before Permission/Work details (`screenshots/11-settings-content-initial.png`). This corroborates D18/D19.
2. In run2 the Language selector opened a menu (`screenshots/12-language-menu-open.png`). A click inside the Settings panel but outside the menu left the menu open (`screenshots/13-language-menu-after-inside-panel-click.png`); it was still open after the Appearance dark-card click (`screenshots/14-after-appearance-dark-click.png`). This is direct runtime confirmation of the non-oracle popover semantics in D15.
3. Because the menu remained open, the later click aimed at the font disclosure landed in the open language menu and selected Deutsch. The final UI is German (`screenshots/15-font-disclosure-open.png`) and the project settings document records `locale.preference="de"`, `revision=1`. The same file records `ui-theme.preference="dark"`, `revision=1` after the Dark card click (`logs/runtime-results-run2.json`). These mutations prove settings persistence works, while the overlay behavior corroborates the popover defect.
4. The expanded font section is visible in `screenshots/15-font-disclosure-open.png` with Textschrifart/Codeschriftart input fields. Static inspection proves these are production `u138b` `FamilyFieldInput` controls; fleet58 D17 was a false positive caused by inspecting unused `u138a` rows.
5. In dark mode the unselected Light/System cards paint bright blue while Dark is selected (`screenshots/14-after-appearance-dark-click.png`). This is visually inconsistent with the oracle transparent/unselected and module-platform/selected card treatment and supplements the exact static D20 layout mismatch.

## Copy/order/persistence results

- Direct locale copy parity is clean for chat settings, theme, shortcuts, action cards, session log, permission settings, permission access popup, and Enter behavior: all `total_diffs=0` in `copy-diff-summary.json`.
- Settings General remains non-parity: `locale-diff.json` shows five rust-only `general.group.*` keys in each of 8 locales, 40 direct copy diffs total.
- Candidate flat order is `language, appearance, font, permission, transcript, developerTools, performanceUsage, actionCards, enterBehavior, linkOpening, shortcut, sessionLog, desktopChannel, currentVersion`; oracle slot order is `permission -20, language 0, appearance 10, font-size 11, transcript-view 12, developer-tools 15, shortcuts 16, link-opening 17, composer-enter 20, performance-usage 30, action-cards 40, session-log-deepseek 90, desktop-update-channel 95, current-version 100` (`row-order.json`).
- `persist_settings_ops` is revisioned at `main.rs:7752-7763`, but transcript and Enter writers bypass it with positional direct RPCs at `main.rs:5922-5929` and `5942-5949`.

## fleet58 → fleet60 delta and fleet45-overlap classification

Exact scoped changes include Browser workspace storage, permission runtime context, model catalog, terminal ownership/settings tests, time-context reminder, Account indicator, workspace review controls, login shell ordering, and the post-fleet58 Appearance card commit `bb963a812`. The transcript/permission/popover/settings-write implementation blobs are otherwise unchanged.

- Fixed/stale: fleet58 D17 is fixed/not reproducible at the correct production seam. Production imports `FontSettingsGroup` from `u138b` at `main.rs:297-301`; `u138b` constructs `FamilyFieldInput` entities, commits normalized values on Enter/Blur, and mounts those inputs when writable (`u138b/rows.rs:200-318,548-589`, `u138b/input.rs`). The read-only `u138a` row cited by fleet58 is not production evidence.
- Residual/changed-but-residual: D1-D16, D18, and D19 remain open at d6e23593; D4/D5/D7/D11 are changed-but-residual, the rest residual.
- New: D20 is a post-fleet58 Appearance-card regression. `bb963a812` replaced the prior flex wrap/basis/`px(32)` implementation with a custom 3-or-1 grid probe and universal `px(12)`, whereas oracle `AppearanceRow.module.css:18-38` uses `flex-wrap: wrap`, `flex: 1 1 180px`, and `padding: 20px 32px`.

## Defect matrix

Open defect count: **19**. Detailed reproduction steps, oracle refs, exact candidate refs, evidence links, and classifications are in `defects.json`.

| defect | severity | area | classification | title |
|---|---|---|---|---|
| `F60-SCE-D1` | high | chat-effects | residual | Transcript view setting still has no production GPUI transcript effect |
| `F60-SCE-D2` | high | chat-effects | residual | Collapse timing setting still has no production GPUI transcript effect |
| `F60-SCE-D3` | medium | chat-effects | residual | Folded replies setting still has no production GPUI transcript effect |
| `F60-SCE-D4` | medium | appearance-effects | changed-but-residual | Content font size still does not resize primary user bubble rows or assistant outer rows |
| `F60-SCE-D5` | medium | appearance-effects | changed-but-residual | Inline Markdown code still ignores Code font size and code font family in normal inline flow |
| `F60-SCE-D6` | low | appearance-effects | residual | Comma-separated font fallback lists are collapsed to the first family |
| `F60-SCE-D7` | high | chat-effects | changed-but-residual | Link opening setting still does not control assistant Markdown links |
| `F60-SCE-D8` | medium | settings-persistence | residual | Transcript, link-opening, performance, and Enter settings do not publish oracle-optimistic shared values |
| `F60-SCE-D9` | medium | settings-persistence | residual | Transcript and Enter-behavior mutations omit expectedRevision fencing |
| `F60-SCE-D10` | high | permission-popovers | residual | Slash /permission popupSelect command surface is absent from the GPUI shell |
| `F60-SCE-D11` | medium | permission-popovers | changed-but-residual | Risk confirmation lacks oracle modal autofocus, focus containment, and restoration semantics |
| `F60-SCE-D12` | low | permission-popovers | residual | Compact narrow-composer permission mode is never enabled |
| `F60-SCE-D13` | low | permission-popovers | residual | Settings permission errors are appended below the row instead of replacing the row description |
| `F60-SCE-D14` | medium | settings-popovers | residual | Link-opening and performance rows are cycle-only buttons, not oracle option popovers |
| `F60-SCE-D15` | medium | settings-popovers | residual | Language, transcript, and Enter popovers lack oracle keyboard/focus semantics |
| `F60-SCE-D16` | low | settings-popovers | residual | Enter-behavior menu does not dismiss on outside pointer down |
| `F60-SCE-D18` | medium | settings-copy | residual | Settings General adds five rust-only group-label keys in every locale |
| `F60-SCE-D19` | high | settings-order | residual | Settings General grouping and row order diverge from the oracle slot order |
| `F60-SCE-D20` | low | appearance-popovers | new post-fleet58 | Responsive Appearance cards no longer use the oracle flex basis/wrapping and wide-card padding |

## Pass/fail matrix summary

`pass-fail-matrix.json` currently counts **14 pass**, **19 fail**, **0 blocked**. Every fail row maps to an open defect. Passes include exact binary freshness, immutable inspection, 8 direct copy families, production editable font-family fields, theme persistence, copy feedback, and runtime GUI smoke.

## Artifact guide

- `defects.json`
- `pass-fail-matrix.json`
- `copy-diff-summary.json`, `locale-diff.json`, `row-order.json`
- `static/supplementary-probes.json`, `static/relevant-file-blob-equality.json`, `static/u138b-fleet58-to-candidate.diff`, `static/fleet58-to-candidate-scope-diff.txt`
- `excerpts/rust-u138b-appearance-font.txt`, `excerpts/oracle-appearance-css.txt`, `excerpts/oracle-font-family-row.txt`, `excerpts/rust-main-settings-chat-effects.txt`
- `logs/static-grep.txt`, `logs/main-policy-grep.txt`
- `runtime/binary-verification.json`
- `logs/runtime-results-run1.json`, `logs/runtime-results-run2.json`
- `screenshots/`

No binaries, node_modules, payload caches, target directories, or runtime state were copied into artifacts. Payload caches were only symlinked inside the temporary runtime profile by the runtime driver, and that entire temporary profile was removed.
