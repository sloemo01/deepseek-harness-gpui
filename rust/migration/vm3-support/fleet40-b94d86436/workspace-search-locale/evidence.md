# Lane `workspace-search-locale` — evidence

- **Central commit under validation:** `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (origin/gpui-rust-rewrite, committed 2026-11-28 19:33:28 -0800)
- **Rust clone:** /Users/devin/repos/deepseek-harness-gpui (analyzed read-only via `git archive` of the exact central commit into /tmp/wsl-lane/src — checkout HEAD is a different commit `57a22bc1...`, so all Rust citations below are from the archived central-commit tree)
- **TypeScript oracle:** /Users/devin/repos/deepseek-harness (`packages/client/ui-sidebar-files`, `packages/client/locale`)
- **Surface:** workspace file search, empty states, raw locale key scan, localized copy
- **No product source was edited; nothing committed/pushed.**

## PASS: localized copy is verbatim-identical to the oracle (all 8 locales × 53 keys)

Mechanical parse-and-diff of the oracle dictionaries
(`packages/client/ui-sidebar-files/src/client/locales.ts`, exports zh/en/ja/es/fr/de/ru/pt)
against the Rust dictionaries
(`rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs`, constants ZH/EN/JA/ES/FR/DE/RU/PT):

- keys missing in Rust: **0**
- extra keys in Rust: **0**
- value mismatches: **0** (byte-for-byte after unescaping, including French double-quoted values, `{count}`/`{message}`/`{path}` placeholders, and the NBSP in fr `error.unavailable`)

Machine-readable diff: `sidebar-files-locale-diff.json` (all-empty diff lists).

## PASS: no raw locale keys reachable in the file-search surface (static)

Every literal key passed to `files_copy(cx, ...)` in
`rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs`
(`search.placeholder` L242, `settings.title` L332, `settings.add` L416, `settings.description` L604,
`settings.invalid.*` via L321-327+L615, `search.results` L667, `loading` L688, `empty`/`search.empty` L697-706,
`search.truncated`/`truncated` L817-819) exists in all 8 dictionaries, so the `copy()` fallback
`translate(locale, key).unwrap_or(key)` (locales.rs L985-987) cannot render a raw key for this surface.

## DEFECTS (oracle parity gaps), with reproduction

### D1 — Workspace file search input cannot accept non-ASCII text (CJK search impossible) — HIGH
`rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs` L224:
`_ if key.len() == 1 && !key.chars().next().is_some_and(|c| c.is_control())` — `key.len()` is the
**byte** length, so every non-ASCII character (Chinese/Japanese 3 bytes, accented Latin 2 bytes) is rejected;
there is no IME composition handling and no `key_char` path at all. The same defect exists in the settings
rule editor at L581. The oracle uses a native `<input>` (FileNavigator.tsx L368) with full IME support.
Reproduction: open the Files panel, toggle search, try to type `空` or `é` to search files with CJK names — nothing is inserted.
Impact: users cannot search for non-ASCII file names in a product whose primary locale is Chinese.

### D2 — `search.emptyHint.*` family (8 keys) never rendered — MEDIUM
Oracle: empty search results show an info button whose tooltip explains which filters (hidden / excluded /
ignored-by-gitignore) may have hidden matches — `FileNavigator.tsx` L85-90 (`emptyHint`), L121-134 (SearchNotes).
Rust: the empty-result branch (view.rs L697-706) renders only bare `search.empty`; the keys
`search.emptyHint.hidden|excluded|both|ignored|hiddenIgnored|excludedIgnored|all|label` exist in the
dictionaries but no code path renders them (grep-verified across ui-sidebar-files and dsh-gpui).
Reproduction: search for a string that only matches hidden or excluded files → oracle shows "No matches" + ⓘ
hint; Rust shows only "No matches" with no explanation.

### D3 — `search.incomplete` never surfaced; folded into `truncated` — MEDIUM
Oracle distinguishes `truncated` (first-N shown) from `incomplete` (file limit exceeded / unreadable dirs)
and renders `search.incomplete` copy (FileNavigator.tsx L139).
Rust: `rust/apps/dsh-gpui/src/workspace_files.rs` L374 `truncated |= result.truncated || result.incomplete`
merges the two; the `search.incomplete` key is never rendered anywhere in the Rust UI.

### D4 — Search failure surface missing: no localized `search.failed`, no `search.retry` — MEDIUM
Oracle: failed search renders `t('search.failed', {message})` plus a retry button (FileNavigator.tsx L145-159);
the failure line itself is localized per error code (`error.notFound` etc.).
Rust: `search.failed`/`search.retry` keys exist in dictionaries but are never rendered (grep-verified).
A failed scan sets `self.workspace_error` (main.rs L8114), rendered as a **raw unlocalized backend error string**
(main.rs L13755-13766 `.child(error)`) with no retry control.

### D5 — Hardcoded unlocalized English copy in the workspace-files surface — HIGH (locale parity)
All in `rust/apps/dsh-gpui/src/main.rs`, none routed through any locale dictionary:
- L8547 `"Enter a file name"` (validation error)
- L16103 `"type name/path"` (operation input placeholder)
- L16173 `"Workspace files"` (panel title fallback — duplicates oracle key `guide.title` copy but hardcoded in English for all locales)
- L16204 `"Listing/search truncated; narrow the query."` (invents copy instead of `search.truncated`/`truncated` keys)
- L16206 `"Drop files here to import them."` (no oracle key; unlocalized)
Reproduction: run the app in zh locale — these strings remain English.

### D6 — Empty states diverge: `emptyHidden` never rendered; no per-directory level notes — MEDIUM
Oracle FileTree.tsx L286-299 renders **per directory level**: `loading`, failure line, `emptyHidden`
("Hidden entries are not shown") when a directory contains only hidden entries, `empty` when truly empty,
and `truncated` per level.
Rust view.rs L684-707 renders a single root-level `loading`/`empty`/`search.empty` only:
- a workspace whose root contains only hidden entries shows "Empty directory" (wrong copy; oracle: `emptyHidden`)
- expanded nested directories that are empty or hidden-only render no note at all
- `emptyHidden` exists in the dictionaries but is never rendered (grep-verified)

### D7 — `noWorkspace` never rendered — LOW/MEDIUM
Oracle FilesBody.tsx L65-70: when the session has no workspace directory the files page shows the localized
`noWorkspace` status line ("This session has no workspace directory.") and nothing else.
Rust: no `noWorkspace` render path exists; the panel still renders with the hardcoded English title
"Workspace files" (main.rs L16173, see D5) and an empty tree.

### D8 — Result-count divergence in `search.results` / `search.truncated` — LOW
Oracle: `count = answer.matches.length` — all host-returned matches (face.ts L535), used for both
`search.results` and `search.truncated` (FileNavigator.tsx L137, L394).
Rust: `search.results` counts only rows of `kind == EntryKind::File` (view.rs L654-657), excluding matched
directories; `search.truncated` passes `row_count` (view.rs L809, L817) which **includes synthesized ancestor
directory rows** created in workspace_files.rs L380-398 — a different, larger number than the oracle's match count.

### D9 — Locale fallback chain and interpolation order diverge — LOW (residual)
- Rust `translate()` (locales.rs L947-958) tries `[locale, En, Zh]` for every locale. Oracle uses each
  language's declared fallback chain, which for en **terminates at en** (`locale/src/client/index.ts` L120:
  `zh: { fallback: 'en' }`; chain absent only for English) — a key missing from en renders the raw key in the
  oracle but Chinese text in Rust. No practical effect today because dictionaries are complete.
- Oracle interpolation is a single regex pass (`{(\w+)}`, index.ts L476-480) so a substituted value can never
  re-trigger substitution; Rust `interpolate` (locales.rs) replaces per-arg sequentially, so a value containing
  a later arg's placeholder would be substituted twice (order-dependent). Edge case only; no current caller
  passes user-controlled text into both slots.

## Notes / non-defects
- Tooltip-only oracle keys (`settings.remove`, `settings.toggle`, `search.clear`, `search.showHidden`,
  `search.settings`, `navigator.*`, `autoRefresh.*`) back aria-labels/tooltips in the web oracle; the GPUI
  surface has no tooltip/aria infrastructure and renders icon-only buttons. Not counted as a defect here
  (platform capability difference), but screen-reader/copy parity is inherently absent.
- `error.notFound`/`error.outsideWorkspace`/`error.notDirectory`/`error.unavailable` are wired in
  `rust/crates/client/ui-sidebar-files/src/units/u162c/workspace_tree.rs` L100-106 (host-error translation) —
  present, though unreachable from the native GPUI panel because D4 renders raw errors instead.

## Runtime validation
`build-manifest.json` polling recorded in `runtime-poll.log`. See `result.json` for final status.

## Oracle references (file:line)
- packages/client/ui-sidebar-files/src/client/locales.ts — zh L22-76, en L82+ (8 dictionaries)
- packages/client/ui-sidebar-files/src/client/FileNavigator.tsx — emptyHint L85-90, SearchNotes L121-140,
  SearchFailed L145-160, search input L351-395, results count L394
- packages/client/ui-sidebar-files/src/client/FileTree.tsx — per-level notes L277-299
- packages/client/ui-sidebar-files/src/client/FilesBody.tsx — noWorkspace L65-70
- packages/client/ui-sidebar-files/src/client/face.ts — count L535
- packages/client/locale/src/client/index.ts — fallback chain L120, translate L471-481

## Rust references (central-commit tree)
- rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs — dictionaries, translate L947, copy L985
- rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs — search input L183-250 (byte-check L224),
  settings input byte-check L581, results count L654-657, empty states L684-707, truncated L806-822
- rust/crates/client/ui-sidebar-files/src/units/u162c/workspace_tree.rs — error translation L100-106
- rust/apps/dsh-gpui/src/workspace_files.rs — scan/search backend L280-420, truncated|incomplete merge L374
- rust/apps/dsh-gpui/src/main.rs — search wiring L7878-7948, spawn_workspace_search L8084-8130,
  raw error render L13755-13766, hardcoded copy L8547/L16103/L16173/L16204/L16206
