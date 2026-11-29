# slash-catalog validation evidence
- Lane: `slash-catalog`
- Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`
- Result: **fail** (11 defects)
- Evidence mode: static/oracle-mechanical only; no runtime binary evidence.
- Oracle repo HEAD observed: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; oracle files used below are the exact copies embedded at central commit `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` and extracted under `exact-commit/`. A sha256 spot/full comparison of the 19 extracted `packages/` oracle files against `/Users/devin/repos/deepseek-harness` found all 19 byte-identical.
- Parent Rust checkout HEAD was stale (`57a22bc1c9747bb065bf72aa8a7435697f503641`, behind 1943), so all Rust evidence uses `git show`/`git grep` at `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`, not the working tree.
- Runtime freshness: `/Users/devin/dsh-fleet40-runtime/build-manifest.json` absent at `2026-11-29T03:42:11Z` and `2026-11-29T03:47:39Z`; no launch, no screenshot, `binary_built_at` empty. Polling was stopped early because static comparison already proves user-visible failure.
## Pass/fail matrix

| Surface | Status | Evidence |
|---|---|---|
| trigger token detection (slash boundary, URLs, whitespace) | pass | Rust ui-input-trigger mod.rs:445-517 mirrors oracle core/detect.ts:13-76 in static control flow. |
| inline position hides input/claim commands | pass | Rust main.rs:10777-10780; oracle service.ts:250. |
| empty-query usage ordering for present host rows | partial | Rust main.rs:10822-10838 implements file/goal/plan/feedback then compact/permission/model/export ranks, but file/model cannot be produced and skill grouping differs. |
| typed query searches name/label and excludes description | partial | keys match at Rust main.rs:10815-10818 vs oracle service.ts:251, but ranking fails SLASH-CATALOG-006. |
| empty/no-match menu closure | pass-with-residual | Rust main.rs:16518-16521 returns no overlay when combined rows are empty; oracle auto-closes all-empty groups. Residual: independent generation semantics fail SLASH-CATALOG-010. |
| loading skeleton presence | partial | Two skeleton bars exist in both, Rust main.rs:10855-10866 vs oracle MenuView.tsx:147-152; group independence fails. |
| catalog contents: host + skill + client contributions | fail | SLASH-CATALOG-001,005. |
| canonical built-in recognition | fail | SLASH-CATALOG-003. |
| icons | fail | SLASH-CATALOG-007. |
| blocked/frozen state handling | fail | SLASH-CATALOG-008. |
| popupSelect empty/error/retry/confirmation states | fail | SLASH-CATALOG-002,011. |
| runtime visual comparison | not-run | No fresh build manifest/binary existed; no screenshot used as evidence. |

## Defects and reproduction steps

### SLASH-CATALOG-001 — Client command contributions are absent from the slash catalog

- Severity/status: high / confirmed-static
- Oracle: `packages/client/ui-commands/src/client/service.ts:226-251 merges host rows with registered contributions; packages/client/ui-conversation/src/client/apply.ts:302-310 registers /file; packages/client/ui-model-selection/src/client/index.ts:129-164 registers /model.`
- Rust: `rust/apps/dsh-gpui/src/main.rs:16491-16521 builds rows only from commands/list plus skills/list; no contribution registry or decoration path is consulted.`
- Impact: /file and /model do not appear in the empty-query Add/Commands catalog and cannot be picked.
- Reproduction: Open a session, type `/` with an empty query. Oracle contains Add rows file/goal/plan/feedback and Commands rows compact/permission/model/export. Rust has no mechanism to add file or model rows.

### SLASH-CATALOG-002 — popupSelect commands are not integrated into the GPUI composer

- Severity/status: high / confirmed-static
- Oracle: `packages/client/ui-model-selection/src/client/index.ts:135-164 and packages/client/ui-permission-presets/src/client/index.ts:186-200 register popupSelect behavior; packages/client/ui-commands/src/client/PopupSelectView.tsx:43-214 renders loading, empty/no-results, error/retry, applying, grouped options, and risk confirmation.`
- Rust: `rust/apps/dsh-gpui/src/main.rs:10243-10263 treats every input-bearing row as a textual claim. The only Rust PopupSelectController occurrences are inside rust/crates/client/ui-commands tests/implementation, with no production use (static-integration-grep.txt). No GPUI PopupSelectView exists.`
- Impact: /model and /permission cannot show the oracle option popover; empty, no-results, load-failure retry, submission error, and confirmation states are absent.
- Reproduction: Pick `/model` or `/permission` from the slash menu. Oracle opens a searchable popup. Rust inserts `/model ` or `/permission ` as a claim.

### SLASH-CATALOG-003 — Command definitionId is dropped, so scoped/renamed first-party commands lose canonical presentation and aliases

- Severity/status: high / confirmed-static
- Oracle: `packages/interaction/commands/src/types.ts:57-65 carries optional definitionId; packages/interaction/commands/src/builtin.ts:27-48 resolves built-ins and localized aliases through definitionId.`
- Rust: `rust/apps/dsh-gpui/src/main.rs:765-770 deserializes only name/description/input; hard-coded exact-name checks appear at 10250-10258, 10782-10797, and 16404-16412.`
- Impact: A scoped or renamed first-party command is mislabeled, misses its icon, and localized typed tokens are not resolved as in the oracle.
- Reproduction: Serve a goal command with definitionId @deepseek-ai/dsh-command-goal but a non-goal registered name. Oracle still recognizes the capability; Rust cannot because the field never reaches the client.

### SLASH-CATALOG-004 — Command and skill catalogs are fetched once, are never invalidated, and failures become a permanent empty catalog

- Severity/status: high / confirmed-static
- Oracle: `packages/client/ui-commands/src/client/service.ts:127-132 invalidates on commands/change, preset selection, and connection reset; directory.ts:61-88 and 95-145 repull/retry. packages/client/ui-skill/src/client/index.ts:143-146 deletes failed fetches and 250-255 invalidates on preset/plugin/connection changes.`
- Rust: `rust/apps/dsh-gpui/src/main.rs:10063-10065 returns whenever an entry exists; 10081-10084 inserts an empty command catalog on error; 10113-10117 stores an empty skill catalog on error. No commands/change, preset, plugin-manager, or connection-reset invalidation exists.`
- Impact: Newly installed/removed commands and skills never appear or disappear, and one transient network failure makes the menu empty for the lifetime of the session.
- Reproduction: Open `/` once, then install a command/skill or switch preset and reopen `/`; Rust keeps the first cached roster. Repeat after forcing the first RPC to fail: the menu remains empty even after the backend recovers.

### SLASH-CATALOG-005 — Skills are merged into the command list and cross-source duplicates are dropped instead of forming the independent skill source group

- Severity/status: medium / confirmed-static
- Oracle: `packages/client/ui-skill/src/client/index.ts:167-183 registers a separate `/` source named skill (order 2), filters names only, and packages/client/ui-input-trigger/src/client/MenuView.tsx:137-152 renders independent source groups.`
- Rust: `rust/apps/dsh-gpui/src/main.rs:16493-16517 appends deduplicated skills into the command vector; 16496-16498 drops a same-name skill before display.`
- Impact: The Commands/Skills grouping and title behavior differ, same-name skill rows vanish, and keyboard positions do not match the two-source oracle model.
- Reproduction: Define a user-invocable skill whose name equals a host command and type `/`. Oracle can render both source rows; Rust keeps only the command.

### SLASH-CATALOG-006 — Typed-query fuzzy ranking is observably different from the oracle

- Severity/status: high / confirmed-mechanical
- Oracle: `packages/client/ui-commands/src/client/service.ts:250-251 uses TextSearchIndex over fuzzy [name,label]; packages/util/text-search/src/index.ts uses fuzzysort scores.`
- Rust: `rust/apps/dsh-gpui/src/main.rs:10812-10821 uses rust/crates/util/text-search, whose implementation is an admitted approximation of fuzzysort.`
- Mechanical evidence: textsearch-comparison.json / compare-textsearch.cjs. Concrete reproduction with names [model,big-model,model-list,mxoxdxexl], query `mdl`: oracle order [model,big-model,model-list,mxoxdxexl]; Rust order [model-list,model,big-model,mxoxdxexl].
- Impact: The highlighted first row and every subsequent row can differ for typed queries, so Enter/Tab can select a different command.
- Reproduction: Type `/mdl` in a catalog containing the shipped/custom rows above; compare the first row with oracle fuzzysort ranking.

### SLASH-CATALOG-007 — Command icons are incomplete and permission uses the wrong artwork

- Severity/status: medium / confirmed-static
- Oracle: `packages/client/ui-commands/src/client/presentation.ts:41-48 maps goal/plan/feedback/compact/permission/export; permission is PermissionIconFullAccessRegular. /file uses IconPaperclipOutlineRegular (apply.ts:305-308) and /model uses IconDataOutlineRegular (ui-model-selection/index.ts:130-133).`
- Rust: `rust/apps/dsh-gpui/src/main.rs:10893-10900 hard-codes permission to generic `shield-outline`; file/model rows are absent, and non-exactly-named built-ins receive no icon.`
- Impact: The slash catalog is visually distinguishable from oracle even when the same host commands load; permission communicates the wrong glyph.
- Reproduction: Open `/` and inspect the permission row; compare shield-only Rust glyph with oracle full-access shield+exclamation artwork. file/model icons are absent with their rows.

### SLASH-CATALOG-008 — Blocked and frozen composer states do not suppress slash-trigger tracking

- Severity/status: high / confirmed-static
- Oracle: `packages/client/ui-conversation/src/client/input/facade.ts:96-102 maps adjudicating/submitting/sending to frozen; 258-260 tracks with that tier; 498-500 force-tracks frozen on submit.`
- Rust: `rust/apps/dsh-gpui/src/main.rs:16234-16239 always passes GuardTier::Plain; 16441-16442 hard-codes blocked:false despite the native InputBar model supporting blocked.`
- Impact: A menu can remain or reopen during submission/locked composer states that the oracle closes, and owner-blocked composers do not disable the launcher.
- Reproduction: Type `/` so the menu is open, submit the draft, or put the session in a composer-blocked state. Oracle freezes/closes trigger tracking; Rust continues to evaluate the slash hit.

### SLASH-CATALOG-009 — The plus/command-menu launcher mutates the draft instead of opening a synthetic menu over the current selection

- Severity/status: medium / confirmed-static
- Oracle: `packages/client/ui-conversation/src/client/apply.ts:546-558 calls inputTriggers.toggleSource with a synthetic hit and the existing selection span.`
- Rust: `rust/apps/dsh-gpui/src/main.rs:11188-11212 appends whitespace plus `/` into the draft when no trigger is active.`
- Impact: Clicking the plus button dirties user text, changes caret/revision and future submission behavior, unlike the oracle.
- Reproduction: With a nonempty draft not ending in whitespace, click the composer plus button. Oracle opens the command menu without editing; Rust inserts ` /`.

### SLASH-CATALOG-010 — Loading and empty behavior is collapsed into one aggregate state rather than independent source generations

- Severity/status: medium / confirmed-static
- Oracle: `packages/client/ui-input-trigger/src/core/menu.ts:81-129 settles/fails groups independently; MenuView.tsx:137-152 hides empty ready groups and shows skeletons only for pending groups without retained rows.`
- Rust: `rust/apps/dsh-gpui/src/main.rs:16491-16492 ORs command and skill loading; 10855-10866 shows skeletons only when the combined row vector is empty.`
- Impact: When commands are ready but skills are pending (or vice versa), Rust presents the partial roster without the independent pending-group skeleton, so users cannot tell that more rows are still loading.
- Reproduction: Delay only the skills/list RPC, type `/`, and observe rows while commands/list has already returned. Oracle keeps a distinct pending Skills group skeleton beside ready command rows; Rust renders only command rows with no pending affordance.

### SLASH-CATALOG-011 — The unused Rust popupSelect filtering core does not implement the oracle text-search contract

- Severity/status: medium / confirmed-static
- Oracle: `packages/client/ui-commands/src/client/popup.ts:99-102 uses TextSearchIndex with fuzzy label and substring detail; packages/util/text-search width/diacritic/case folding is NFKC-based.`
- Rust: `rust/crates/client/ui-commands/src/units/u144b/mod.rs:218-355 hand-rolls search_fold/fuzzy_score and states that full NFKC is supplied elsewhere, but this path does not use that facade.`
- Impact: Even after popup integration, popup option filtering will rank/fold differently (for example full-width text and fuzzy ordering), affecting model/permission option selection.
- Reproduction: Unit-level: compare filter_options for full-width Latin input or fuzzy queries against oracle filterOptions.

## Mechanical filtering check

`compare-textsearch.cjs` implements the oracle fuzzysort path with the oracle repository's installed `fuzzysort` dependency and a direct ASCII port of the Rust DP approximation. Output is `textsearch-comparison.json`. The first catalog-relevant mismatch is query `mdl`:

- oracle: `model`, `big-model`, `model-list`, `mxoxdxexl`
- Rust: `model-list`, `model`, `big-model`, `mxoxdxexl`

This is a user-visible ordering/highlight mismatch, not a visual judgment.

## Visual evidence note

No Rust or side-by-side screenshot was captured because there was no fresh binary/manifest for the exact central commit. No visual similarity is claimed. Icon and layout findings above are source-exact mismatches.
