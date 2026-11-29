# fleet53 validation evidence — right-sidebar-panels-residual

Lane: `right-sidebar-panels-residual`  
Candidate under test: `6839679c8d6163bd9a392e397c242a1b385b661f`  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust candidate checkout used only through exact-commit `git show`: `/Users/devin/repos/deepseek-harness-gpui`  
Verdict: **FAIL — 10 defects (9 residual/stale-overlap classifications and 1 new audit-granularity defect); 6 supporting checks pass.**

Machine-readable outputs:

- `result.json` — final defect list, classifications, reproduction steps, timestamps.
- `pass-fail-matrix.json` — final pass/fail matrix.
- `static-analysis.json` — mechanical oracle/candidate references.
- `logs/runtime-actions.jsonl` — exact GUI actions, click coordinates, key codes, timestamps, screenshot hashes.
- `logs/binary-verification.json` — exact binary/hash verification.
- `logs/commands.log` — commands and extraction method.
- `runtime-summary.json` — launch/lock/cleanup summary.

## 1. Runtime provenance and hygiene

`/Users/devin/dsh-fleet53-runtime/build-manifest.json` was present and fresh. Its `candidate_commit` was exactly `6839679c8d6163bd9a392e397c242a1b385b661f`, built at `2026-11-29T10:56:56.692688+00:00`.

Verified binaries before launch (`logs/binary-verification.json`):

| binary | sha256 | size | manifest match |
|---|---:|---:|---|
| `/Users/devin/dsh-fleet53-runtime/dsh` | `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0` | 59119360 | yes |
| `/Users/devin/dsh-fleet53-runtime/dsh-gpui` | `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed` | 59335328 | yes |

Timeline:

- verification: `2026-11-29T11:05:19Z`
- lock wait began: `2026-11-29T11:05:19Z`
- lock acquired: `2026-11-29T11:09:29Z` after 249.79 seconds of serialized waiting
- launch: `2026-11-29T11:09:29Z`
- backend ready: `2026-11-29T11:09:43Z`
- first guide screenshot: `2026-11-29T11:10:01Z`
- shell echo screenshot: `2026-11-29T11:10:17Z`
- Cmd-T effect screenshot: `2026-11-29T11:10:19Z`
- process finished/lock released/runtime state removed: `2026-11-29T11:10:23Z`

The driver honored `/tmp/dsh53-runtime-lock`; it never stole another lane's lock. The isolated runtime root was `/tmp/dsh53-right-sidebar-panels-runtime`; the shared legacy-plugin payload cache was symlinked rather than copied. Runtime state was removed and the process exit was 0. No product source was modified.

## 2. Runtime visual facts

### 2.1 Start guide and exact width

`screenshots/01a-start-guide-right576.png` is a crop of x=864..1440, y=190..1010 from the 1600x1200 screen capture. The application window was x=160, y=190, width=1280, height=820, so that crop is exactly the expected `max(300, round(1280 * 0.45)) = 576px` right-sidebar track.

Visible runtime facts:

- exactly three guide cards: **Workspace files**, **New terminal**, **More tools**;
- no Browser card;
- Workspace files chip is `⌥ ⌘ P` visually;
- New terminal exposes the shell chevron and a control/backtick chip;
- the cards are oracle-like 380px-wide, 56px-high rounded capsules with icons, titles, descriptions, chips, a compass watermark, and a lifted centered column.

This supports a pass for core card/default geometry, while proving Browser absence and the files shortcut mismatch.

### 2.2 More tools menu

`screenshots/02-more-tools-menu.png` and crop `screenshots/02a-more-menu-right576.png` were captured at `2026-11-29T11:10:02Z` after clicking the More tools card at `(1290,698.4)`.

The menu contains only:

- Browse other plugins
- Create your plugin

It contains no terminal/browser/custom tool rows and no pin/unpin customization rows.

Exact static cause: `rust/apps/dsh-gpui/src/main.rs:16696` hard-codes:

```rust
let menu_entries: [SidebarMenuEntry<'_>; 0] = [];
```

The menu has later branches for terminal/browser actions, but no entry can generate those branches because the array length is zero.

Oracle reference: `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:161-170` passes every non-files entry to `GuideMoreMenu` with pinned state; `guide-pins.ts:6` fixes only the files card outside customization.

### 2.3 Shell chooser

`screenshots/03-shell-menu.png` and crop `screenshots/03a-shell-menu-right576.png` were captured at `2026-11-29T11:10:04Z` after clicking the terminal-card chevron.

The menu shows `bash` selected with a check and `zsh` beneath it. This is a pass for shell discovery/menu success state. The exact candidate statically implements loading, empty, error/retry, 34px rows, selected check, cancellation on outside mouse down, generation/cancellation, and reset of `terminal_shells_requested` at:

- `rust/apps/dsh-gpui/src/main.rs:16382-16489`
- `rust/apps/dsh-gpui/src/main.rs:13809-13859`

### 2.4 Terminal execution and ownership symptoms

Runtime actions:

1. First shell row clicked at `2026-11-29T11:10:04Z`.
2. Ctrl-backquote sent at `2026-11-29T11:10:07Z`, creating a second bash tab.
3. After five seconds, `screenshots/06a-terminal-blank-right576.png` at `2026-11-29T11:10:14Z` still shows an empty terminal surface: no prompt, output, loading state, or recovery state.
4. `echo RSP53_SHELL_OK` was typed at `2026-11-29T11:10:15Z`; Enter at `11:10:16Z`.
5. `screenshots/07a-shell-echo-right576.png` at `11:10:17Z` shows `RSP53_SHELL_OK` and a `bash-5.3$` prompt. This proves shell execution can work after interaction.
6. However screenshot 07 does not show the initial prompt plus typed command line expected in a normal terminal transcript; it starts with command output. Together with the five-second blank screen this is an attachment/rendering startup symptom.
7. Cmd-T was sent at `11:10:17Z` (macOS key code 17 with command down).
8. `screenshots/08a-cmd-t-readonly-right576.png` at `11:10:19Z` shows a **third bash tab**, not Browser. It also shows `This view is read-only.` with a **Take control** button while the prompt is visible.

Therefore:

- shell execution itself: pass with caveat;
- fresh terminal control/attachment: **fail**, direct residual recurrence of the fleet45 ownership symptom;
- Cmd-T Browser behavior: **fail**, it opens terminal.

The relevant oracle lifecycle contract shares startup through `refresh()` and avoids duplicate creation (`packages/api/terminal-controller/src/client/model.ts:124-152`). The candidate Rust lifecycle pieces are in `rust/crates/api/terminal-controller/src/units/u004c/client.rs:126-161` and `model.rs:164-190,303-335`. Important correction to prior assumptions: `operation_lock` already existed at fleet45, so it is not remediation evidence; the runtime symptom is decisive.

## 3. Exact static comparison findings

### 3.1 Browser access — residual

Oracle:

- `packages/client/ui-sidebar-browser/src/client/definition.tsx:19` — `multiple: true`
- `definition.tsx:23-24` — Browser guide entry uses command `browser.new`
- `packages/client/ui-sidebar-browser/src/client/index.ts:47-63` — desktop `primary+KeyT` opens sidebar kind `browser`

Candidate:

- integrated guide construction at `rust/apps/dsh-gpui/src/main.rs:16551-16642` constructs only Workspace files and New terminal cards before More tools;
- `main.rs:21224` binds `secondary-t` to `NewTerminal`;
- `main.rs:21281` binds ctrl-backquote to `NewTerminal`;
- mechanical exact-candidate grep found no integrated `browser.new` or `NewBrowser` keybinding.

Runtime confirms this: only three cards, and Cmd-T opens a third bash tab.

### 3.2 Browser carrier/content — residual

Oracle Browser is a real carrier-backed web surface:

- `packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129` — live viewport plus restore/loading states;
- `browser/IframeImpl.ts:84-89` — each navigation request is shown through a presentation carrier;
- `electron/ElectronWebViewImpl.ts:52-86` — desktop webview attach/load path.

Candidate:

- `rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:64-69` says `MemoryBrowserFrame` “deliberately does not render web content” and expects native integrations to consume pending requests;
- `frame.rs:121-123,214-222` stores pending render requests;
- no production consumer of those requests was found in exact-candidate static grep;
- `controller.rs:43-47` concretely owns `MemoryBrowserFrame`;
- `view.rs:280-303` `browser-native-viewport` renders only `loading` or an empty string.

This is not merely an access-gap defect; the Browser panel is not a functional web renderer.

### 3.3 Missing terminal recovery — residual

Oracle: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45` renders a centered missing-terminal state with 36px artwork, alert copy, and a New terminal action.

Candidate has the component but does not integrate it:

- `rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-327` implements `TerminalBodyView`, including missing-terminal recovery;
- mechanical exact-candidate grep found no reference to `TerminalBodyView` in integrated `main.rs`;
- `rust/apps/dsh-gpui/src/main.rs:16159-16173` appends generic bottom error text for failed state.

### 3.4 Unknown kind fallback — residual/narrowed

`rust/apps/dsh-gpui/src/main.rs:16320-16332` handles `active_tab_kind == "browser"` narrowly. The final `else` beginning at `main.rs:16332` renders the Start guide for all other non-files/non-terminal/non-browser kinds. Thus an unknown registered kind is misidentified as the Start guide rather than rendered as `tab.unavailable`. The browser branch's own fallback is only for failed browser-view construction and does not solve the generic unknown-kind case.

### 3.5 Shortcut mismatch/conflict — residual

Oracle:

- files desktop shortcut is primary+KeyP (`packages/client/ui-sidebar-files/src/client/index.ts:130-139`);
- Browser desktop shortcut is primary+KeyT (`ui-sidebar-browser/src/client/index.ts:47-63`).

Candidate:

- visible guide chip hard-coded at `main.rs:16542-16545` is `⌥ ⌘ P` on macOS;
- actual integrated files binding at `main.rs:21225` and `21282` is `secondary-shift-f` (Cmd-Shift-F);
- `main.rs:21224` binds `secondary-t` to `NewTerminal`, so Cmd-T conflicts with oracle Browser creation.

Runtime confirms both visible evidence (`⌥ ⌘ P` chip) and Cmd-T opening a bash tab.

### 3.6 Guide overflow — residual

Oracle `GuideBody.module.css:4-19` uses `justify-content: safe center` specifically so an overflowing guide starts at the top and remains reachable. Candidate `main.rs:16335-16340` uses plain `.justify_center()` in a scrolling guide. The candidate does implement the oracle's trailing 10% collapsible spacer (`main.rs:16764-16766`), but not safe overflow alignment.

### 3.7 Existing-page reveal and guide closing — residual/widened

Oracle `GuideBody.tsx:138-142` says a new page replaces the guide; an existing page in its pane is revealed, and the guide then closes itself.

Candidate `main.rs:14057-14088` (`open_dock_page`) first searches primary, secondary, and floating panes for any tab whose `tab.id == kind`. If found, it selects that tab, expands/unhides the sidebar, and returns immediately. The guide-close block occurs later at `main.rs:14082-14084`, so it is skipped on this existing-page path. The same logic also imposes cross-pane same-kind uniqueness, which is not the oracle's occurrence/pane identity semantics.

### 3.8 Browser multiplicity — new audit-granularity defect

Oracle Browser declares `multiple: true` (`definition.tsx:19`). Candidate `open_browser_page` (`main.rs:14096-14098`) delegates to `open_dock_page`, whose early same-kind search (`main.rs:14057-14088`) returns an existing Browser tab instead of creating another controller/page. This was latent at runtime because Browser is inaccessible, but it is a direct contract mismatch.

### 3.9 Layout constants/algorithm — pass

Candidate `rust/crates/client/ui-core/src/layout/mod.rs:12-21` matches oracle constants in `packages/client/ui-layout/src/client/columns.ts:11-31`: center minimum 400; sidebar min/max/default/collapsed 264/420/280/56; right min/default/max ratio 300/.45/.70. Candidate `compute_columns` at `layout/mod.rs:37-66` matches oracle `computeColumns` at `columns.ts:55-63`; oracle first-open preference is `stores.ts:134`, and `main.rs:20620` computes the terminal right default as `RIGHTBAR_MIN.max(viewport * RIGHTBAR_DEFAULT_RATIO)`.

Runtime geometry agreed: the 1280px window's right-sidebar track is the expected 576px.

## 4. Defect classifications and reproduction summary

| ID | classification | severity | summary |
|---|---|---|---|
| RSP53-001 | residual | critical | Browser inaccessible from guide/shortcuts; Cmd-T opens terminal |
| RSP53-002 | residual | critical | Browser has no real web-content carrier/load completion |
| RSP53-003 | residual | major | More tools menu has zero tool/customization entries |
| RSP53-004 | residual | major | missingTerminal recovery state implemented but not integrated |
| RSP53-005 | residual | major | unknown kinds render Start guide instead of unavailable state |
| RSP53-006 | residual | major | files/browser shortcut semantics mismatch oracle and visible chip |
| RSP53-007 | residual | medium | guide overflow uses unsafe plain centering |
| RSP53-008 | residual | medium | existing Files reveal returns before guide close and dedupes across panes |
| RSP53-009 | residual | major | fresh terminal blank/read-only control symptoms recur |
| RSP53-010 | new | medium | Browser multiple=true impossible due same-kind dedupe |

Full reproduction steps and references are in `result.json`.

## 5. Pass/fail matrix summary

16 checks total: **6 pass, 10 fail**. See `pass-fail-matrix.json` for the authoritative machine-readable matrix.

Passes:

1. exact binary freshness;
2. runtime serialization/cleanup;
3. exact default right-sidebar geometry;
4. core guide-card geometry;
5. shell chooser success state;
6. shell command execution after terminal interaction.

Failures are the ten defects above.

## 6. Artifact discipline and limitations

No product source was edited; no commit/push/PR was created; no cargo build, broad test suite, dependency install, or extra worktree was used. Full screenshots are large PNGs but are direct evidence; small focused crops are included for readability. No binary, node_modules tree, target directory, payload cache, `.tmp` extraction tree, or runtime HOME/profile/workspace state was copied into artifacts.

The desktop had macOS notification bubbles in the upper-right during runtime captures. They do not overlap the guide/menu/terminal content used for findings. The right-sidebar evidence is unobscured in the focused 576px crops.
