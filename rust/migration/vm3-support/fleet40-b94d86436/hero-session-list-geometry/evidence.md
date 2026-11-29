# hero-session-list-geometry validation evidence

- Lane: `hero-session-list-geometry`
- Central commit: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`2026-11-28T19:33:28-08:00`)
- Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`2026-11-22T16:50:28+08:00`)
- Rust source basis: exact `git show b94d...:<path>` extracts under `sources/`; the parent checkout HEAD was stale (`57a22bc1c9747bb065bf72aa8a7435697f503641`) and was not switched or edited.
- Oracle visual reference: `oracle-S-O-01-workspace-row-hover.png`, sha256 `0e08ca6feeda2990586e10bbcbbd698565edd0ca0c3d39512c770b6bb28bb909`.
- Freshness: fleet manifest appeared at `2026-11-29T03:47:59.272607Z`; `binary_built_at=2026-11-29T03:47:29Z`. Independently verified hashes: `dsh` `88e21c83a448a8bb338eefc3829670fc96866879481caa1d96ed1119c78821a0`, `dsh-gpui` `c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a`, exactly matching the manifest.

## Runtime seeding evidence

Before opening the GUI, this lane spawned the exact fresh `dsh` Host through its private fd-3 control protocol in `/tmp/dsh40-hslg-seed` (script: `seed-host.py`; RPC transcript: `logs/seed-rpc.json`). It created:

- workspace `e0568a70-c83a-4103-b8fe-a1f73237996f`, title `workspace-target`;
- nonblank pinned session `session-69c5ca99-1d35-4245-80b4-8fa8bbcbc1f7`, title `Geometry validation row`, with an admitted offline prompt that failed immediately with `AUTH` (therefore exercising nonblank/failed row state without spending model tokens);
- blank session `hslg-blank-session`.

The runtime state is small JSON plus two session logs; no binary, target directory, node_modules tree, or isolated-home payload cache was copied into this artifact.

## Pass/fail matrix

| Surface/check | Result | Evidence |
|---|---:|---|
| Workspace chip icon order and chip metrics: folder open/closed, label, 12px chevron, 28px height, 4px gap, 8px horizontal padding | **static-pass** | Oracle `sources/oracle-EmptyHero.tsx` and `sources/oracle-HeroShell.module.css`; Rust `sources/rust-hero-b94d.rs:24-79` matches the same order/metrics. |
| Hero workspace-row container metrics: row flex, center alignment, 2px gap, 4px top margin, 20/16px horizontal padding | **static-pass** | Oracle `sources/oracle-ConversationRoot.module.css:690-700`; Rust integration `sources/rust-main-b94d.rs:16884-16899`. |
| Agent preset seat participates in the same horizontal hero row beside the workspace chip | **fail** | HSLG-001 |
| Session row resting trailing content (relative time/status label, trailing slot, one pin indicator) | **fail** | HSLG-002 |
| Session row hover/menu actions hidden at rest and shown only in the oracle interaction states, including More/context-menu trigger | **fail** | HSLG-002 |
| Running/unread/waiting status precedence and ongoing spinner geometry | **fail** | HSLG-003 |
| Workspace-row folder-to-triangle hover replacement and exact 14px triangle artwork | **partial/fail** | replacement behavior exists in Rust `sources/rust-u165c-view-b94d.rs:1635-1670`, but HSLG-004 makes the triangle 16px instead of the oracle's 14px. |
| Session row outer geometry: 32px height, radius, transparent-border/padding alignment | **partial/fail** | height matches (`sources/rust-u165c-view-b94d.rs:1097`; oracle `sources/oracle-Rows.module.css:123-126`); HSLG-005. |
| Flat-list vertical spacing | **fail** | HSLG-006 |
| Fluent SVG artwork for ordinary folder/pin/archive glyphs | **static-pass** | Independent fleet comparison recorded in `workspace-rows-icons/icon-artwork-comparison.txt`; the exact generated Rust artwork is mechanically identical for folder-close/open, pin-fill/outline, archive/unarchive, ellipsis, new-chat, and triangle-right-fill. The local defects are use/placement/size/state composition, not corrupted base SVG path data. |

## Defects and reproduction

### HSLG-001 — agent preset seat is outside the hero workspace row (critical geometry/order mismatch)

**Oracle.** `sources/oracle-ConversationContent.tsx:123-147` constructs one `.heroWorkspaceRow` containing `WorkspaceChip`, the workspace slot, `conversation.hero.agentPreset`, and options. `sources/oracle-ConversationRoot.module.css:690-700` gives that row `display:flex; align-items:center; gap:2px; margin-top:4px; padding:0 16px 0 20px`. `sources/oracle-AgentPresetSeat.module.css:1-2` explicitly says the chip sits “beside the workspace picker” and mirrors its geometry. The oracle expected accessibility order in `apps/web/tests/expected/agent-preset-selection/hero.expected.md` is `Choose workspace` then `Standard mode`.

**Rust at central commit.** `sources/rust-main-b94d.rs:16884-16899` closes the workspace row after the picker overlay. Only after that, at `sources/rust-main-b94d.rs:16901`, it appends `self.agent_preset_seat.clone()` as the next child of the outer vertical flex stack (`flex_col().items_center()`), followed by the composer at line 16902. The seat itself is a column root/chip (`sources/rust-agent-preset-views-b94d.rs:332-431`), so it is centered as a separate vertical row rather than horizontally adjacent in the 2px-gap hero row.

**Reproduction.** Launch a fresh native GPUI desktop profile with agent presets available and no active session. Oracle: workspace chip and `Standard mode` are adjacent in one horizontal row immediately above the composer. Rust: workspace chip occupies the row, while `Standard mode` is a separate centered row below it (or the row vertical spacing is otherwise wrong when the seat appears).

### HSLG-002 — session-row trailing/resting and hover action composition is missing (critical)

**Oracle.** `sources/oracle-Rows.tsx:650-678` renders two distinct trailing states for every nonblank session: `.rowResting` with `primaryStatus.trailingLabel ?? timeLabel(...)`, `sidebar.session.row.trailing`, and at most one noninteractive `PinnedIndicator`; and `.rowActions` with the `contextMenu.button` factory plus quick-action slots. `sources/oracle-Rows.module.css:253-324` hides `.rowActions` by default, shows it only on hover/menu-open/keyboard focus (or coarse pointers), and simultaneously hides `.rowResting`.

**Rust at central commit.** `sources/rust-u165c-view-b94d.rs:1135-1214` appends an archive/unarchive button and a pin/unpin button unconditionally for every nonblank row. There is no timestamp/status trailing text, no trailing slot, and no context-menu/More trigger. For a pinned row, lines 1173-1201 already render a pin-fill action and lines 1203-1213 append a second pin-fill “indicator”, so a pinned row carries duplicate pin glyphs even at rest.

**Reproduction.** Seed or create a nonblank pinned session and open the workspace sidebar without hovering the row. Oracle shows the compact relative time plus one noninteractive pin glyph and no archive/pin/More buttons. Rust permanently shows archive and pin actions and a second pin glyph, while omitting the time and More menu. Hovering cannot repair the missing resting state because no hover-gated rowActions/rowResting split exists.

### HSLG-003 — session activity priority and running marker do not match StateDot (major)

**Oracle.** `sources/oracle-Rows.tsx:340-351` prioritizes pending interaction, then running/subagent activity, then unread completion. `sources/oracle-StateDot.tsx:39-66` defines solid states as a 10px layout dot with a 6px core, but `ongoing` as a 14px SVG spinner with track and arc. `sources/oracle-StateDot.module.css:34-66` animates that spinner's rotation and dash over a shared 1.5s period.

**Rust at central commit.** `sources/rust-u165c-view-b94d.rs:2516-2527` checks `failed` and `completed` before `running`, so a running session that is also unread/failed loses the running state contrary to the oracle. Lines 2539-2562 render running as the generic `loading-outline` SVG at 10px with simple whole-glyph rotation; lines 2568-2574 render all other states as bare 6px circles with no 10px outer StateDot layout semantics.

**Reproduction.** Put a session in running+unread (or running+failed) state. Oracle displays the ongoing spinner because running outranks completion; Rust displays the completion/failure dot. For any running session, compare the glyph: oracle is a 14px track+arc spinner; Rust is a different 10px loading icon.

### HSLG-004 — workspace expand triangle is oversized (minor)

**Oracle.** `sources/oracle-Rows.tsx:228-233` renders `IconTriangleRightFillRegular` without an explicit size. `packages/client/ui-primitives/src/icons/index.tsx:18-20` uses the glyph default from artwork; `packages/client/ui-primitives/src/icons/artwork.ts:42` defines `triangle-right-fill` size `14`.

**Rust at central commit.** `sources/rust-u165c-view-b94d.rs:1662-1668` renders the same `triangle-right-fill` asset at `.size(px(16.0))`.

**Reproduction.** Hover a workspace/project row in grouped mode. The replacement triangle is 16px in Rust versus 14px in the oracle, disturbing the 16x20 leading slot's vertical/horizontal alignment.

### HSLG-005 — session-row radius and inset geometry do not match the oracle border model (major alignment mismatch)

**Oracle.** `sources/oracle-Rows.module.css:1-11` applies `border-radius: var(--dsw-radius-md)` to project/session rows, a transparent `--dsh-sidebar-paint-inset` border on both inline sides, `background-clip: padding-box`, base padding `0 8px`, and left padding `row-padding - paint-inset + indent`. The concrete row padding variables are 12px row padding and 3px paint inset, so content starts 12px inside the outer row while the painted fill starts after the 3px transparent border. `.sessionRow` is 32px high (`lines 123-126`).

**Rust at central commit.** `sources/rust-u165c-view-b94d.rs:1097-1107` sets 32px height but uses `.rounded(px(radius::SM))`; `sources/rust-ui-core-metrics-b94d.rs:4-7` defines `SM=8` and `MD=12`. It calculates left padding as `sidebar::ROW_PADDING - view_ring_inset() + indent`, and `sources/rust-u165c-view-b94d.rs:2644-2648` makes `view_ring_inset()` the 2px focus ring width, not the oracle's 3px paint inset. No transparent inline border/background-clip model exists. Consequently the painted row starts 3px too far outward and the leading content is 2px left of the oracle position (before considering the radius mismatch).

**Reproduction.** Select a session row in the sidebar. Compare its rounded highlight and leading icon x-position against the oracle. Rust uses an 8px rather than 12px corner radius and shifts the row paint/content because it substitutes a 2px focus-ring compensation for the oracle's transparent 3px paint inset.

### HSLG-006 — flat session list adds margin before the first row (minor)

**Oracle.** `sources/oracle-WorkspaceBrowser.module.css:396-400` uses the sibling selector `.flatList > * + *`, so the 2px margin exists only between rows, never before the first row.

**Rust at central commit.** `sources/rust-u165c-view-b94d.rs:1100` applies unconditional `.mt(px(ROW_GAP))` inside every session row, and flat mode inserts every row directly through `sources/rust-u165c-view-b94d.rs:2277-2301`. The first flat row therefore receives 2px top margin even though it has no preceding sibling.

**Reproduction.** Switch the workspace browser to flat ordering with at least one session. Oracle's first row starts at the list top; Rust's first row is 2px lower.

## Runtime capture status

The fresh central GUI was captured after serialized acquisition of `/tmp/dsh40-ui-lock`; the lock was not stolen.

- lock acquired: `2026-11-29T03:58:50Z`
- GPUI launch: `2026-11-29T03:58:50Z` (fresh `/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui`, pid 12449)
- window geometry at capture: x=160, y=190, width=1280, height=820
- screenshot timestamp: `2026-11-29T03:59:03Z`
- cleanup/lock release: `2026-11-29T03:59:06Z`
- Rust screenshot: `screenshots/rust-window-start.png`, sha256 `7623fa665b4574a87674f550688a9f8d465bea653e0384c0be072889dfea0ac6`
- focused sidebar crop: `screenshots/rust-sidebar-rows-crop.png`, sha256 `23b15344c087a71d372072607a6bf48e0533c0f2db2e802eeabf9bb0dc56540d`

Runtime visual corroboration: the seeded `workspace-target` workspace, blank `New Session`, and nonblank `Untitled` session appear. The nonblank row visibly carries three persistent trailing glyphs at rest (archive plus duplicate pin glyphs) and no timestamp/More control, corroborating HSLG-002. The hero area in this first-run isolated profile is partly occluded by the product's own Preview Notice onboarding overlay, so this screenshot is not used as positive hero-row proof; HSLG-001 is established mechanically from exact central source hierarchy. No runtime evidence contradicts that static defect.

The original `/tmp/dsh40-hslg-seed` runtime state was removed after capture. Only screenshots, small scripts/logs, JSON, PNG oracle evidence, and source extracts remain in the artifact.

## Exact commands and logs

- `logs/static-checks.log` — commit, oracle, manifest, hash, and extraction command summary.
- `logs/seed-rpc.json` — exact isolated Host RPC responses used to seed the visual session/workspace state.
- `seed-host.py` — small reproducible fd-3 control/RPC seeding script; contains no credentials.
- `capture-runtime.sh` and `logs/runtime-capture.log` — UI-lock, launch, screenshot, process cleanup timestamps once runtime capture completes.
- `sources/` — exact line-numbered oracle and central Rust evidence files.

## Runtime pollution and constraints

No product source was edited, no branch was switched, no commit/push/PR was made, no dependency install was run, and no cargo build/test was run in this lane. Temporary runtime state is confined to `/tmp/dsh40-hslg-seed`; GUI use is serialized through `/tmp/dsh40-ui-lock` and the lock is never stolen.
