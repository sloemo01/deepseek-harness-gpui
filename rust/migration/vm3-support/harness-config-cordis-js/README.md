# cordis.yml / `!!js` compatibility harness

Support lane: `harness-config-cordis-js`. This directory is validation and harness material only. It does not implement production Rust migration units and it does not edit `rust/crates/*/src/units` ownership scopes.

## Artifacts

- `compatibility-requirements.json` — 33 normative compatibility requirements with source citations, fixture case ids, exactness expectations, and one known coverage gap.
- `fixtures/cordis-js-fixtures.json` — 66 language-neutral cases covering YAML parsing, entry validation, interpolation, disabled entries, patch composition, plugin resolution, overlay files, and startup error policy.
- `validate_fixtures.py` — dependency-free Python validator. It checks fixture structure, runs a deterministic Python oracle for entry validation and patch composition, and dispatches all operations to implementation adapters.
- `oracle_adapter.mts` / `oracle_adapter.sh` — read-only adapter backed by the TypeScript oracle checkout at `/Users/devin/repos/deepseek-harness`. It is a reference harness, not production code.
- `fixtures/project/` — local ESM, CommonJS, package-export, subpath, and broken-dependency plugin fixtures.
- `implementation-review-e113d008.json` — static comparison of the integrated Rust baseline `e113d00851` against the oracle requirements; findings are explicitly marked as source-level inference, not runtime proof.
- `fixtures/overlays/` — valid, non-array, and unknown-tag overlay fixtures.

## Verification performed on this VM

```sh
python3 validate_fixtures.py --selftest
# selftest: 19 passed, 0 failed, 47 delegated-to-adapter

python3 validate_fixtures.py \
  --adapter-cmd ./oracle_adapter.sh \
  --allow-unsupported
# adapter: 66 passed, 0 failed, 0 missing, 0 unsupported-skipped
```

`oracle_adapter.sh` intentionally runs against the read-only TypeScript oracle. Under tsx `Loader.internal` exists, so the fallback `.cordis/resolve.mjs` path is not exercised by the adapter; it was separately probe-verified against `fixtures/project`, and the generated `.cordis/` directory was removed because it is not fixture content.

For a Rust implementation adapter, implement the batch protocol declared in `fixtures/cordis-js-fixtures.json`: read one JSON object from stdin, write one JSON object to stdout, and return one result per case. `<FIXTURE_ROOT>` in input is already substituted by the Python driver. Unsupported operations may return `{"status":"unsupported","reason":"..."}` when the driver is invoked with `--allow-unsupported`.

## Critical compatibility facts

1. Include YAML is YAML 1.2 core schema plus exactly the scalar tag `!!js` (`tag:yaml.org,2002:js`). `!js` is invalid. Parse warnings such as unknown tags are promoted to errors. Empty input parses to `undefined`, but an Include config file must still be a top-level array.
2. `!!js` parses to raw `{ "__jsExpr": source }` data. Evaluation happens later through `with (ctx) { return eval(expr) }`. JavaScript grammar matters: a bare `{}` expression is an empty block and evaluates to `undefined`; `({})` is a truthy object.
3. Raw TypeScript interpolation preserves `undefined` object properties and array elements. It does not convert them to `null`, omit object keys, or collapse array positions. Expression results are inserted as-is and are not recursively reinterpreted.
4. Include/Group carriers preserve nested row expressions. Only non-carrier row fibers interpolate their own config, after injection readiness.
5. `disabled` accepts booleans or expression nodes. Group entries report themselves enabled, but descendants inherit the group's raw disabled value. A throwing disabled expression is an entry failure, not a disabled entry.
6. Overlay patches are flattened in exact layer order and applied in one pass. Patch `name` is a guard, `config` replacement is wholesale, `null` is assigned rather than treated as deletion, inserts are cloned and appended, nested ids are globally targetable, and replacement group configs can write generated ids back into the patch object.
7. Plugin resolution distinguishes failure of the configured entry module from a nested dependency failure. Only the former becomes `ModuleNotFoundError`. `cordis:` builtins bypass filesystem resolution. CommonJS exports are unwrapped according to `unwrapExports`.
8. Overlay files fail loudly once present: malformed YAML, unknown tags, and non-arrays are errors. Only an absent optional overlay means no layer. Inserted filesystem plugin names are anchored beside the overlay; assertion patch names remain literal.
9. Startup audit warnings and fatal errors are separate policies. Optional inactive entries warn and successful siblings continue; enabled required entries that fail import/activation reject startup. Required entries absent from the tree or disabled are ignored.

## Static Rust-review warning at baseline `e113d00851`

The integrated implementation baseline was re-checked after the orchestrator advanced `/Users/devin/repos/deepseek-harness-gpui` to `e113d00851`. The strongest source-level concern remains raw `undefined`: `/Users/devin/repos/deepseek-harness-gpui/rust/crates/cordis/src/js_bridge/mod.rs:133-158` and `:450-500` appear to encode `undefined` as `null` in arrays and omit object properties whose interpolated value is `undefined`, while `node_worker.rs:623-646` has a similar nested-value sanitizing boundary. That is not the oracle's raw interpolation semantics.

`implementation-review-e113d008.json` records nine additional static-source risks, including nonfinite YAML numbers, duplicate-key acceptance, stringified validation indexes, generated ids for anonymous base/insert rows, patch validation timing, group-disabled activation, required-id-absent startup policy, startup phase structure, and narrowed plugin resolution scope. These are static inferences, not Rust runtime probes; prioritize fixture cases `interpolate-preserves-undefined-keys-and-array-slots`, `patch-anonymous-base-rows-are-not-assigned-ids`, `patch-anonymous-insert-rows-are-not-assigned-ids`, `disabled-group-itself-enabled-but-children-inherit`, and `startup-required-id-absent-is-ignored`.

The official migration target units were intentionally not edited: `rust/crates/vendor/include/src/units/u102a`, `rust/crates/vendor/loader/src/units/u101b`, and `rust/crates/boot/app-boot/src/units/u093a`.

## Source-of-truth oracle files

Primary TypeScript oracle sources:

- `/Users/devin/repos/deepseek-harness/vendor/include/src/index.ts:23-63` — YAML tag, parser error promotion, empty document behavior.
- `/Users/devin/repos/deepseek-harness/vendor/include/src/index.ts:415-453` — Include file parse/validation behavior.
- `/Users/devin/repos/deepseek-harness/vendor/include/src/patch.ts:20-182` — id generation and exact patch algorithm.
- `/Users/devin/repos/deepseek-harness/vendor/loader/src/config/utils.ts:3-32` — evaluation, interpolation, expression-node detection.
- `/Users/devin/repos/deepseek-harness/vendor/loader/src/config/utils.ts:122-162` — entry validation.
- `/Users/devin/repos/deepseek-harness/vendor/loader/src/config/entry.ts:92-112` — disabled inheritance and truthiness.
- `/Users/devin/repos/deepseek-harness/vendor/loader/src/config/tree.ts:226-273` — import resolution and error classification.
- `/Users/devin/repos/deepseek-harness/vendor/loader/src/resolve.ts:1-105` — project-scoped `.cordis/resolve.mjs` resolver.
- `/Users/devin/repos/deepseek-harness/packages/boot/app-boot/src/index.ts:523-625` — overlay loading and inserted-path anchoring.
- `/Users/devin/repos/deepseek-harness/packages/boot/app-boot/src/index.ts:1107-1235` — startup inactive-entry collection and audit policy.
- `/Users/devin/repos/deepseek-harness/packages/boot/app-boot/src/profile-context.ts:75-85` — patch layer order.

## Known gap

Runtime update/remount behavior when a disabled expression changes is covered by oracle tests (`packages/boot/app-boot/tests/user-patches.spec.ts:270-337`) but is not yet a machine fixture operation. The corpus otherwise passed completely against the oracle adapter.
