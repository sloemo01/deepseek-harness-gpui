# UI spec extraction

`extract-ui-spec.mjs` dumps exact computed styles and layout geometry for every
visible element of an oracle surface into JSON. This is the measurement step of
UI parity work: clone spacing, typography, radii, and colors from these values
mechanically; use screenshots only to verify.

Usage:

```sh
node rust/tools/extract-ui-spec.mjs <oracle-url-with-token> <out.json> [wait-ms]
```

Requires playwright-core resolvable at the path in the script header (the
oracle repo's node_modules) and a Chrome install. Capture each surface in both
themes; store reference specs under `rust/tools/ui-specs/`.
