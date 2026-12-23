# Client-half parity schema notes

The machine-readable contracts are in `schema/`. This file records the
semantic invariants that matter to reviewers.

## Canonical evidence

`dsh.client-half-evidence/v1` is the comparator input. One document represents
one side (`oracle` or `native`), one scenario, and one row. Important fields:

- `slots[]`: structural slot observations. A row may represent a rendered DOM
  observation, a bridge catalog registration, a native `pluginSurfaces` entry,
  or an unhosted registration. `state` and `hosting` preserve that difference.
- `collection`: completeness claims made by the driver. Empty `slots` is not
  meaningful unless `slots_complete` is true.
- `capture_provenance`: all probe/capture inputs with explicit kind. Bare
  strings without kinds are demoted to `diagnostic_capture`.
- `visual_evidence`: the best visual reference plus every capture. On native,
  the exact GPUI/WKWebView caveat is mandatory.
- `theme.tokens`: normalized CSS custom properties relevant to the client half.
- `redaction`: must say `applied: true`. The normalizer redacts before text
  hashing.

## Slot comparison semantics

The comparator is structural, not pixel-based. It pairs entries by
`module`/`entry_id` where available, but only within the same slot key group.
Entries without identities may be paired by ordinal, again without crossing key
boundaries, and the report labels that pairing as `ordinal_without_owner`.

For each pair it compares:

- negative vs nonnegative state (`unhosted`, `failed`, `hidden` versus
  `registered`/`rendered`);
- hosting state when both sides know it;
- `order` and relative ordering among matched entries;
- label;
- normalized content text hash;
- visibility;
- bounds within 1 CSS px;
- normalized scalar theme fields and theme tokens, reported as a `theme`
  comparison row;
- evidence gaps when a dimension exists on only one side.

Statuses:

- `match`: compared dimensions agree and no structural evidence gap was found;
  still not a parity pass;
- `match_limited`: no mismatch, but at least one dimension was missing on either
  or both sides, or the render-state evidence strength differed;
- `content_mismatch`, `state_mismatch`, `order_mismatch`: a structural mismatch;
- `missing_in_native` / `missing_in_oracle`: presence mismatch;
- `not_comparable`: evidence does not support a meaningful comparison.

The structural verdict is `match`, `match_limited`, `mismatch`, or
`not_comparable`. It is never a final client-half parity verdict.

## Visual and overall verdicts

- native visual readiness requires `kind=os_screencapture`;
- oracle visual readiness requires `kind=os_screencapture` or
  `kind=browser_viewport_capture`;
- when both exist, `visual_verdict` is only `manual_review_required`;
- otherwise it is `not_comparable`.

`overall_verdict` is:

- `mismatch` when structural evidence shows a mismatch;
- `manual_review_required` when structural evidence is consistent enough and
  both visual references exist with no blocking reason;
- `not_comparable` otherwise.

There is intentionally no `pass` value. The comparator validates reports and
rejects that value.

## Provenance kinds

| Kind | Authority |
|---|---|
| `os_screencapture` | user-visible capture; required for native visual evidence |
| `browser_viewport_capture` | oracle web visual reference |
| `gpui_frame_capture` | GPUI pixels only; excludes WKWebView plugin surfaces |
| `diagnostic_capture` | unspecified/non-authoritative image or capture artifact |
| `dom_probe` | oracle structure/text/theme evidence |
| `native_diagnostic` | native structure/surface-state evidence |
| `bridge_catalog_probe` | registration/catalog evidence |
| `manual_observation` | human observation notes |
| `artifact_reference` | non-authoritative supporting artifact |
