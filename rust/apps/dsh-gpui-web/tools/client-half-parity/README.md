# Goal 10.5 client-half parity harness scaffold

**Status: scaffold only.** This directory contains documentation, schemas,
normalizers, a structural comparator, artifact-layout helpers, redaction, and
self-test fixtures for goal 10.5. It contains **no oracle/native driver** and
**no market-row results**. Every scenario in `scenarios/client-half-scenarios.json`
is `planned`/`not_run`; nothing here is evidence that a parity row passes.

## Load-bearing capture-plane caveat

> **GPUI frame capture records only the GPUI-composited frame and excludes
> WKWebView plugin surfaces; OS-level screencapture is authoritative for
> user-visible native plugin UI.**

This is not just documentation. The normalizer writes the caveat into native
canonical evidence, provenance marks every `gpui_frame_capture` as
`excludes_wkwebview_plugin_surfaces=true`, and the comparator refuses to treat
native visual evidence as comparable unless an `os_screencapture` artifact is
present. GPUI frames may still be kept as diagnostics, but blank or missing
plugin pixels in such a frame are not proof of a user-visible absence.

## What is implemented

- canonical evidence/report/scenario JSON contracts under `schema/`;
- scenario catalog for the goal-10.5 minimum client-half surfaces, with zero
  materialized rows;
- artifact layout helpers (`runs/<run>/rows/<row>/...`) separating raw,
  redacted, normalized, capture, and comparison artifacts;
- oracle/native normalization into redacted canonical evidence;
- structural comparison of slot identity, key, ordering, state, hosting,
  labels, text hashes, visibility, bounds, and normalized theme tokens/fields
  when those data are present;
- capture-provenance modeling for `os_screencapture`,
  `browser_viewport_capture`, `gpui_frame_capture`, diagnostic captures, and
  probe artifacts;
- JSON/log redaction before hashing and comparison;
- stdlib-only `unittest` self-tests and synthetic fixtures.

## What is deliberately not implemented

- no app, browser, host, or `screencapture` launch;
- no market plugin install or goal-9 ledger re-run;
- no pixel comparison and no automatic visual verdict;
- no persisted-state comparison;
- no claim that absence of evidence is evidence of absence;
- no `pass` verdict. The comparator's `overall_verdict` enum is only
  `mismatch`, `manual_review_required`, or `not_comparable`.

A future human-written report may record a row as passing only after reviewing
structural evidence, authoritative visual evidence, and persisted-state checks.
This scaffold never performs or fabricates that review.

## Quick self-test

From this directory on the VM:

```bash
python3 -m unittest -v test_client_half_parity.py
```

The tests use only synthetic fixtures in `fixtures/` and temporary directories.
They do not launch apps or read the user's real profiles.

## CLI shape for later drivers

The CLI manipulates files only:

```bash
# Normalize driver output. The input path examples are fixtures, not real rows.
python3 -m client_half_parity normalize oracle \
  fixtures/raw/oracle-probe.json /tmp/oracle-evidence.json \
  --scenario-id client-half.settings-section --row-id fixture/example

python3 -m client_half_parity normalize native \
  fixtures/raw/native-diagnostics.json /tmp/native-evidence.json \
  --scenario-id client-half.settings-section --row-id fixture/example

# Compare canonical evidence. Overall is never "pass".
python3 -m client_half_parity compare \
  /tmp/oracle-evidence.json /tmp/native-evidence.json /tmp/report.json \
  --markdown /tmp/report.md

# Validate canonical evidence, reports, and the scenario catalog.
python3 -m client_half_parity validate /tmp/report.json

# Redact a JSON artifact or UTF-8 log.
python3 -m client_half_parity redact raw-log-or-json redacted-output

# Initialize an explicit planned-not-run artifact manifest.
python3 -m client_half_parity init-run ARTIFACT_ROOT RUN_ID --row owner/repo
```

## Driver contract for later work

A real driver should provide these fields so the comparator does not have to
guess:

| Field | Why |
|---|---|
| `collection.slotsComplete` / `slots_complete` | distinguishes a complete empty probe from missing instrumentation |
| slot `module` and/or `entry_id` | avoids weak ordinal pairing |
| slot `key`, `label`, `order` | compares keyed/list structure |
| rendered `text`/`innerText`, visibility, bounds | compares content rather than registration only |
| explicit capture `kind` | prevents a frame capture from being promoted to visual evidence |
| native `os_screencapture` path/hash/window | required for native user-visible visual evidence |
| oracle `os_screencapture` or `browser_viewport_capture` | oracle visual reference for manual cross-plane review |

Accepted native raw shapes include current diagnostic keys `pluginSurfaces`
and `pluginUnhosted`, plus bridge-style `catalog` rows. Accepted oracle raw
shapes include `slots`/DOM probe rows, bridge-style `catalog` rows, theme token
maps, and capture provenance. See `SCHEMA.md` for the canonical shape.

## Redaction boundary

JSON and text artifacts are redacted for common credentials, bearer tokens,
secret-bearing URL parameters, environment assignments, and user home paths.
Normalization redacts before computing text hashes. **Image pixels are not
redacted.** Raw captures belong in the private raw/capture areas and require
manual review/cropping before publication.

## Directory contents

- `client_half_parity/` - stdlib-only Python package
- `schema/` - JSON Schema contracts
- `scenarios/client-half-scenarios.json` - planned scenario catalog, zero rows
- `fixtures/` - synthetic raw/expected self-test data
- `test_client_half_parity.py` - self-tests
- `ARTIFACT_LAYOUT.md` - artifact tree and publication rules
- `SCHEMA.md` - schema invariants and comparator semantics
