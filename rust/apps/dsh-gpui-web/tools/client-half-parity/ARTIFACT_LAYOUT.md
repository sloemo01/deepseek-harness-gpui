# Client-half parity artifact layout

The harness separates evidence by trust and publication state. Later drivers
must use this layout (or record an explicit migration from it) so reviewers can
tell private raw data from redacted comparable evidence.

```text
ARTIFACT_ROOT/
  runs/
    <run-id>/
      manifest.json
      matrix/
        client-half-matrix.jsonl
      rows/
        <row-id>/
          oracle/
            raw/                  # private driver output; never publish unreviewed
            redacted/             # redacted JSON/text artifacts
            normalized/           # canonical evidence JSON (redacted)
            captures/
              os/                 # optional OS-level oracle/window capture
              browser/            # browser viewport capture, oracle reference
          native/
            raw/                  # private driver output; never publish unreviewed
            redacted/             # redacted JSON/text artifacts
            normalized/           # canonical evidence JSON (redacted)
            captures/
              os/                 # authoritative native user-visible captures
              gpui-diagnostic-only/# GPUI frames; WKWebView plugin surfaces absent
          comparisons/
            <scenario-id>/
              report.json
              report.md
```

`init-run` creates only a manifest and top-level matrix directory. `layout
--create` creates row/scenario directories. Neither command launches anything.

## Naming

- `<run-id>`: date/build/purpose slug chosen by the future driver, for example
  `2026-12-10-a5bb0d18f-client-half`.
- `<row-id>`: the goal-9 ledger row/plugin identity, path-sanitized by
  `slugify` (for example `owner/repo` becomes `owner-repo`).
- `<scenario-id>`: one id from `scenarios/client-half-scenarios.json`.
- Captures should be named `<scenario-id>.png` plus a millisecond or step
  suffix when more than one capture exists.

## Capture trust rules

1. `native/captures/os/` is the only default location for authoritative native
   user-visible images.
2. `native/captures/gpui-diagnostic-only/` may contain useful GPUI diagnostics,
   but every file there inherits the caveat: GPUI frame capture excludes
   WKWebView plugin surfaces. A blank plugin area in that directory is not a
   user-visible negative result.
3. Oracle browser viewport captures are usable oracle references because the
   oracle client is browser-rendered, but cross-plane visual comparison still
   requires manual review for viewport, scale, theme, timing, and occlusion.
4. Screenshot pixels are not redacted by the scaffold. Treat all images as
   private until manually reviewed or cropped.

## Matrix rows

`matrix/client-half-matrix.jsonl` is for later driver/human summaries. Suggested
fields:

```json
{
  "schema": "dsh.client-half-matrix-row/v1",
  "row_id": "owner/repo",
  "scenario_id": "client-half.settings-section",
  "status": "not_comparable",
  "structural_report": "rows/owner-repo/comparisons/client-half.settings-section/report.json",
  "human_visual_review": "pending",
  "persisted_state_review": "pending",
  "notes": []
}
```

Allowed scaffold/driver statuses should remain `planned_not_run`,
`not_comparable`, `mismatch`, or `manual_review_required`. A pass is meaningful
only as a later explicit human verdict after structural, visual, and persisted
state review; do not write such rows from this scaffold.

## Manifest

`manifest.json` created by `init-run` has:

- `schema: dsh.client-half-run/v1`
- `status: planned_not_run`
- every requested row as `planned_not_run` with `evidence_materialized: false`
- the exact WKWebView/GPUI capture caveat
- the no-pass policy

This prevents an empty scaffold run from being misread as a successful parity
sweep.
