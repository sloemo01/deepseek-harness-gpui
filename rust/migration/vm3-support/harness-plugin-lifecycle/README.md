# Harness plugin lifecycle validation support

Lane: `harness-plugin-lifecycle`. This directory contains read-only validation support for the native Rust/GPUI rewrite. It does not implement production code and does not edit any owned implementation scope.

## Artifacts

- `plugin-lifecycle-semantics.json` — 43 oracle-derived lifecycle invariants, current Rust target observations, static parity gaps, and scan declarations. Every item separates `verified_fact` from `inference` and carries path/line citations.
- `validation-fixtures.json` — 22 implementation-neutral behavior fixtures (`F01`-`F22`) covering registration effects, disposal ordering, dependency activation/reload, isolation/intercept metadata, waterfall behavior, update semantics, and failure containment.
- `validation-checklist.csv` — one row per invariant with fixture ids, primary oracle evidence, and the current target status assigned during this inspection.
- `validate_plugin_lifecycle.py` — self-contained stdlib-only structural validator and static scanner. It checks artifact cross-references and evidence line ranges, then scans only the declared Rust files/directories. Syntax-checked with `python3 -m py_compile`; it was not used to compile the Rust tree.

Run the validator when the artifact directory and both checkouts are present:

```sh
python3 validate_plugin_lifecycle.py
```

Add `--require-parity-markers` only after the implementation owner expects the missing Cordis parity mechanisms to exist; the current inspected tree still has intentional scan failures/gaps.

## Verified oracle facts that must shape validation

These are direct facts from the TypeScript oracle, not guesses:

1. **Registrations are effects.** `ctx.effect()` executes immediately, accepts disposer/promise/iterable/async-iterable effect results, rejects invalid shapes, is single-shot, and rejects use on disposed or unloading fibers with `INACTIVE_EFFECT` (`vendor/cordis/src/fiber.ts:98-123`, `384-450`, `452-589`). `ctx.on()`, `ctx.provide()`, accessors, and mixins are fiber-owned effects (`vendor/cordis/src/events.ts:267-327`; `vendor/cordis/src/reflect.ts:303-349`, `378-430`).
2. **Cleanup ordering is narrower than “everything is sequential LIFO.”** Disposers collected by one effect run sequentially in reverse registration order (`vendor/cordis/src/fiber.ts:455-469`). Independent top-level effects are started through `Promise.all` after `DisposableList.clear()` reverses insertion order (`vendor/cordis/src/fiber.ts:742-752`; `vendor/cordis/src/utils.ts:28-32`), so their completion order is concurrent unless a dependency edge exists.
3. **Provider teardown waits for dependents.** A provider fiber cannot finish unloading while its provisions have dependents; consumer cleanup can still read the service, then provider cleanup runs (`vendor/cordis/src/fiber.ts:734-768`; `vendor/cordis/src/reflect.ts:333-347`). The oracle test expects `consumer,provider` for both provider dispose and restart (`scripts/cordis-core-lifecycle.spec.ts:74-100`).
4. **Service dependencies are dynamic.** `inject` arrays/objects normalize to dependency maps (`vendor/cordis/src/registry.ts:12-19`, `62-89`). A fiber waits in `PENDING` until all required implementations are available from ACTIVE providers and optional checks pass; implementation uids form the dependency epoch (`vendor/cordis/src/fiber.ts:625-668`). `notify()` re-checks matching fibers when services change (`vendor/cordis/src/reflect.ts:351-376`).
5. **Isolation does not fall back.** `ctx.isolate()` creates an independent service scope; even a scope pinned to the parent label does not read the ancestor injected implementation before a local provider exists (`vendor/cordis/src/context.ts:111-130`; oracle tests `scripts/cordis-core-rc12.spec.ts:72-106` and `scripts/cordis-core-lifecycle.spec.ts:102-120`).
6. **Waterfall is one-shot around-middleware.** Listeners wrap downstream listeners and the fallback; omitting `next()` vetoes them, `prepend` affects ordering, and repeated `next()` throws `next() called multiple times` (`vendor/cordis/src/events.ts:240-265`; `docs/cordis-primer.md:29-35`; `scripts/cordis-core-lifecycle.spec.ts:178-188`).
7. **Config/update lifecycles are waterfalls.** `internal/config` applies synchronous standard-schema validation and raises branded `ValidationError` (`vendor/cordis/src/events.ts:156-160`; `vendor/cordis/src/fiber.ts:18-92`). `internal/update` listeners can veto restart and retain the current instance; effective config publication ignores stale or rejected completions (`vendor/cordis/src/events.ts:139-159`; `vendor/cordis/src/fiber.ts:805-840`; tests `scripts/cordis-core-lifecycle.spec.ts:122-176`).
8. **The six-state fiber machine is normative.** States are `PENDING`, `LOADING`, `ACTIVE`, `FAILED`, `DISPOSED`, `UNLOADING` (`vendor/cordis/src/fiber.ts:169-184`). Derived state and `internal/status` behavior are at `vendor/cordis/src/fiber.ts:602-623`. Pending and failed fibers must settle to `DISPOSED` (`scripts/cordis-core-rc12.spec.ts:108-121`).
9. **Failure containment has exact boundaries.** Startup failure is logged, stored in the fiber, and rethrown by `fiber.await()` (`vendor/cordis/src/fiber.ts:703-731`, `770-781`). Independent top-level teardown failures are logged while other top-level cleanup is attempted (`vendor/cordis/src/fiber.ts:742-752`). In contrast, the per-effect reverse chain has no per-disposer catch (`vendor/cordis/src/fiber.ts:455-469`), so do not claim containment inside one effect. `parallel` alone aggregates listener failures into an event-named `AggregateError` (`vendor/cordis/src/events.ts:193-265`; `scripts/cordis-core-rc12.spec.ts:123-130`).
10. **Loader entries add a second lifecycle layer.** Effective `disabled` state includes ancestor entries and `!!js` evaluation against the loader context; disabling disposes the entry fiber (`vendor/loader/src/config/entry.ts:92-153`). Loader uses the pre-dependency `internal/plugin` publication point to attach entry metadata and merge entry `inject`; direct root-fiber self-disposal persists `disabled=true` only after excluding loader removal, HMR/plugin deletion, parent unload, tree teardown, and loader-driven disable paths (`vendor/loader/src/index.ts:149-195`; test `scripts/cordis-entry-commit.spec.ts:46-64`). Volatile-only config changes commit references in place without remounting and emit `loader/volatile-update` only after all values are committed (`vendor/loader/src/config/entry.ts:155-211`; tests `scripts/loader-volatile-update.spec.ts:43-131`).

## Explicit inference / decision point

`INF-001` is labeled inference in the JSON: the cited `_reload` error path stores `_error`, changes the runner epoch to `INACTIVE`, and therefore reaches the unload branch in the final epoch comparison. Cleanup registered before a startup throw should consequently be attempted before `fiber.await()` settles. Validate exact timing explicitly (`F12`); do not treat the timing as a direct oracle-test assertion even though the control-flow evidence is strong.

## Current Rust target observations

Read-only inspection found two distinct areas:

- `rust/crates/vendor/cordis/src/units/u097a/mod.rs:1-3` is still a generated placeholder; `rust/crates/vendor/cordis/src/lib.rs:1-7` is only the compatibility module layout.
- A substantive simplified implementation exists at `rust/crates/cordis/src`. It has sequential LIFO effect-bag cleanup with panic containment (`lib.rs:21-48`), cancellation before effect teardown and inactive-effect errors (`lib.rs:127-149`, `205-218`), duplicate-service rejection and automatic removal (`lib.rs:151-191`), mount-failure rollback and newest-first shutdown (`lib.rs:220-282`), and a typed one-shot waterfall helper (`waterfall.rs:4-96`, tested at `130-144`). The JS compatibility bridge implements reverse-order JS disposal, activation rollback, and reverse shutdown (`js_bridge/node_worker.rs:727-742`, `841-868`, `881-900`) and preflights missing dependencies before activation (`js_bridge/mod.rs:628-678`).
- A textual scan for `Runtime::new`, `Runtime::default`, `use ...cordis::Runtime`, and `dsh_cordis::Runtime` found constructor uses only in cordis crate test modules (`lib.rs:335`, `js_bridge/mod.rs:930`, `js_bridge/mod.rs:1035`, `waterfall.rs:133`); no production integration was observed by that scan.

The same inspection found no current native equivalent for the six-state fiber machine, dynamic waiting/reload on injected services, dependency retention across teardown, service isolation/intercept metadata, `internal/config`/`internal/update`, a general emit/parallel/serial/bail event bus, failed-fiber recovery, or the Loader entry-tree lifecycle beyond narrow JS bridge preflight/interpolation pieces. Those are listed as machine-readable `GAP-*` entries in `plugin-lifecycle-semantics.json`; they are validation gaps in the inspected checkout, not instructions to edit owned implementation directories.

## Recommended validation order

1. Establish the core effect/disposal fixtures `F01`-`F04` and failure-boundary fixture `F17`.
2. Validate dynamic dependency fixtures `F05`-`F10` before relying on mount-order smoke tests.
3. Validate waterfall/update fixtures `F11`, `F14`-`F16`; these protect HMR and config-editor behavior.
4. Validate fiber lifecycle/failure fixtures `F12`-`F13` and dispatch failures `F18`.
5. Validate Loader entry semantics with `F20`-`F22`, including self-dispose persistence, volatile in-place config updates, and group reconciliation containment.
6. Only then map composition-level boot/HMR expectations with `F19`.
