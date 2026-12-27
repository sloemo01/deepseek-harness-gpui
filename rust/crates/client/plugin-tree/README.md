# Native plugin trees

This macOS-only crate owns a JavaScriptCore context and extracts a forest of
keyed stacks, text and buttons directly from JavaScript values. Each
evaluation returns a protected result; extraction copies its strings into
Rust without serializing the tree to JSON. Keys are unique among siblings,
and the extractor rejects invalid fields and bounds the source, depth, total
node count and individual string size.

The context exposes no DSH host capabilities. The API is synchronous and
JavaScript evaluation, including getters invoked during extraction, has no
execution deadline. Use only trusted code until deadline enforcement and
containment are verified. The crate is not linked into the application yet.

## Replacement spike

The original Swift source is unavailable. This diagnostic uses the same
workload shape: 40 synthetic plugins, 2,400 declared functions, and 120 slot
trees (one 50-row sidebar, composer button and overlay per plugin). It builds
210,593 bytes of source outside the timed region. Each fresh process times
context creation, evaluation (including JS input conversion) and validated
extraction. It samples resident memory while the context and result remain
live. It does not render GPUI, exercise events or measure startup marks.

From `rust/` on macOS:

```sh
cargo test --release --locked -p dsh-client-plugin-tree
cargo build --release --locked -p dsh-client-plugin-tree --example spike
for run in {1..10}; do target/release/examples/spike; done
```

Unsigned arm64 release CLI on the macOS 26.6.2 VM, 10 fresh processes:

| Metric | Median | p90 | Min–max |
| --- | ---: | ---: | ---: |
| Context creation (ms) | 1.737 | 2.466 | 1.434–2.707 |
| Evaluation (ms) | 8.210 | 10.473 | 6.797–11.882 |
| Extraction (ms) | 0.934 | 1.162 | 0.884–1.286 |
| Total (ms) | 10.928 | 14.138 | 9.150–15.364 |
| Process RSS (KiB) | 15,632 | 15,648 | 15,584–15,680 |

This is an independent replacement measurement, not a comparison against the
Swift spike: source, extraction, and memory accounting differ. Process RSS
is not physical footprint. The first-frame and plugin-count launch gates
remain unmeasured by this diagnostic.
