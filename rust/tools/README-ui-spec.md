# UI spec extraction

`extract-ui-spec.mjs` dumps exact computed styles and layout geometry for every
visible element of an oracle surface into JSON. This is the measurement step of
UI parity work: clone spacing, typography, radii, and colors from these values
mechanically; use screenshots only to verify.

Usage:

```sh
node rust/tools/extract-ui-spec.mjs <oracle-url-with-token> <out.json> [wait-ms] [--scheme light|dark] [--region all|surface|shell|header|chrome]
python3 rust/tools/diff-ui-specs.py oracle.json clone.json [--tol-px 2] [--report out.md] [--region ...] [--strict]
```

Requires playwright-core resolvable at the path in the script header (the
oracle repo's node_modules) and a Chrome install. Capture each surface in both
themes; store reference specs under `rust/tools/ui-specs/`.

## Region segregation — stop chasing shell state noise

Every extracted row is tagged with a `region`:

- `shell` — the left sidebar: session/workspace inventory and navigation chrome
- `header` — the top bar (workspace/session pickers)
- `surface` — the actual surface content a lane is cloning

Detection is structural-first (`nav`/`aside`/`header` landmarks) with a
geometric fallback (full-height left column, thin top bar), so it works across
the React oracle and the Leptos clone, which share no class names. Verified
symmetric: both implementations detect shellRight=280 / headerBottom=40 at the
standard 1440px viewport.

Shell and header content is dominated by backend STATE (session lists,
workspace names, timestamps) that no oracle/clone capture pair can reproduce —
diffs there are noise, not style defects. `diff-ui-specs.py` therefore:

- splits every report into **surface deltas (real findings)** vs
  **shell/header noise**,
- exits nonzero only when surface deltas exist (`--strict` restores the old
  any-delta-fails behavior),
- supports `--region surface` to drop non-surface rows before matching
  entirely, and the extractor supports the same flag at capture time.

Measured on home (both themes): of 51 total diff lines, 48 were shell/header
state noise; only 3 surfaced in the surface region — and of those, two were
inventory-text mismatches (workspace/model names) rather than style defects.

Shell chrome itself (the `new session` button, nav rows) is still cloneable —
compare it deliberately with `--region shell` in matched-inventory states, not
as a byproduct of surface capture pairs.

## Text identity is nested/effective, not direct-node-only

Row text identity comes from direct text nodes when present, and otherwise
from text carried by rect-less descendant chains (`display:contents` or
zero-size wrappers). The oracle renders localized strings inside localization
wrapper elements that bear no rect of their own, so direct-text-node-only
capture dropped visible oracle rows entirely and the differ reported their
symmetric clone rows as phantom `missing-in-oracle` deltas (plugins surface:
4 phantom rows that manual reconciliation showed were identical rects).
Rect-bearing descendants still own their text as their own rows, so capture
stays symmetric across oracle and clone DOM shapes.

Click steps support `{"selector": ...}`, `{"text": ...}`, `{"eval": ...}`, and
`{"xy": [x, y]}` (mouse click, e.g. center-focus or dismiss before navigating).

The diff report enumerates oracle-only rows (text, region, rect) under
`## Oracle-only rows` — they were previously counted but never listed, which
made phantom-vs-real reconciliation guesswork.
