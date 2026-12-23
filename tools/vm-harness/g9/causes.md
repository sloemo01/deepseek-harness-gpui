# Goal 9 mismatch causes (working notes)

1. Version-gated bundle: native prints "package is not installed and no native embedded bundle exists"
   (rust/apps/dsh/src/runtime_boot.rs:259) where the oracle prints the version-gate refusal. Outcome same
   (neither loads); message misleading. Row: powerrrrrrrr/dsh-live-loop.
2. dsh-ctxfold: native apply fails "unsupported JSON schema: schema.additionalProperties must be explicitly
   true or false". The message is the TS JsonSchemaError from defineTool. The plugin does
   require("@deepseek-ai/dsh-tools") with an identity fallback, and its output schema omits additionalProperties.
   Hypothesis: native resolution (legacy-runtime-resolution-loader, apps/cli/src/profile_resolution.rs) lets the
   CJS require reach the runtime dsh-tools; the oracle's does not, so the oracle uses the identity fallback.
   Verify with a fixture that reports typeof require("@deepseek-ai/dsh-tools").defineTool on both sides.
3. little-thing/claude-code-mode reference/dsh-session-fork-tree: host eager (has host code). Oracle active,
   native no-fiber with no log line, the same with DSH_NATIVE_LAZY_LOAD=off. A silent drop; re-run keeping the
   home to trace it.

## Traced after goal 9 (2026-12-09), with probe fixtures (tools/vm-harness/g9/probe*_setup.sh)

- dsh-helloworld (CONFIRMED): `!!js` config expressions get a different `baseUrl`.
  Oracle: the declaring tree's base, here the profile dir (`file://…/profiles/desktop/`), so
  `createRequire(baseUrl).resolve('<plugin>/package.json')` finds the profile package.
  Native: one global anchor, `DSH.app/Contents/Resources/node_modules/@deepseek-ai/dsh/package.json`
  (`config_eval_anchor`, rust/apps/cli/src/profile_resolution.rs:98; applied in node_worker.rs handleEval),
  so the same expression fails with MODULE_NOT_FOUND.
- dsh-ctxfold (symptom measured, mechanism inferred; hypothesis in item 2 was wrong): both apps resolve `@deepseek-ai/dsh-tools`
  to the real module, and both builds of defineTool reject the schema. The difference is timing: in the
  oracle, ctxfold's top-level CommonJS `require('@deepseek-ai/dsh-tools')` throws
  "Cannot require() ES Module …/dsh-tools/lib/index.js because it is not yet fully loaded" (measured; that
  the host is still evaluating the module at that moment is inferred from Node's message, not traced), so the plugin falls back to its identity
  defineTool and registers 7 tools. Native loads plugins in a worker after dsh-tools has finished loading,
  so the require succeeds and the strict check throws during apply. A `require` made later, inside
  apply, succeeds in both apps.
  Full error (probe3, 4 of 4 oracle runs): ERR_REQUIRE_ESM_RACE_CONDITION, "not yet fully loaded. This may be
  caused by a race condition if the module is simultaneously dynamically import()-ed via Promise.all()". The
  oracle-host harness forks the oracle's own `dsh-desktop-host` entry, so the real desktop host very likely hits
  the same race: ctxfold works in the original at startup (through its own fallback) and fails in native.
  Decision: the race itself is not emulated. The user-approved resolution is a deterministic lenient
  `@deepseek-ai/dsh-tools` shim in the native resolution loader: strict validation still runs first; only
  object nodes that omit `additionalProperties` are retried as explicit open objects. Packaged proof is
  `ctxfold-lenient-proof.json`; the documented difference is that native normalized schemas carry
  `additionalProperties: true` where the oracle fallback leaves the key omitted.
- dsh-helloworld fix: probe (fromProfileProduct/fromProfileSelf) showed that native's resolution loader serves
  both product packages and the profile plugin's own package when the anchor is the profile directory, so the
  `!!js` anchor under a profile is now the profile directory (rust/apps/cli/src/profile_resolution.rs).
- fork-tree (TRACED, item 3 was not silent): native logs `fork-tree: missing required services: sessionController`
  (the line names the entry id, which the goal-9 matcher did not look for). Native never provides a
  JS-visible `sessionController`; `SessionControllerHandle` is defined but provided nowhere outside tests.
  The plugin calls `list`, `inspect`, `projections` and `rename`. Bridging the Rust session controller to
  the JS worker is session parity work (goal 10); 1 of 115 sampled plugins needs it.
- helloworld packaged proof (after the anchor fix): `c1_base.sh` diff of the base home, 249 entries before
  and after, none changed, no `!!js` failures; the real potterhe/dsh-helloworld row re-run with
  `c1_recheck.py` is compatible with no failure lines and no "agent preset activation failed"
  (ledger `recheck-c1.jsonl`).
- helloworld fix, not proven: the change also drops the materialized-payload and npm-closure anchors; only
  the packaged desktop profile was tested. Closure-less binary distributions and the web profile are untested.
- dsh-ultracode (TRACED): the plugin finds its base preset through `ctx.loader.entries()`, matching
  `options.name` and `options.config.id`, then reads `entry.ctx.baseUrl`. Native's worker loader view
  (node_worker.rs hydrateBridgeLoaderEntries, fed by the activation.rs `loader` JSON) carries no
  `options.config` and `ctx` is null, so it finds 0 declarations and mounts its `ultracode-unavailable`
  fallback, which fails. Probe4 (types and sizes only): oracle 52 entries carry config, 68,673 bytes in total,
  `!!js` nodes appear as `__jsExpr` keys; native 34 entries, 466 bytes, preset rows have none. Shipping configs
  in the current per-row `loader` JSON would cost about 8.6 MB (Rust, ~125 row scopes) plus 4.6 MB (worker,
  67 legacy mounts) per boot, so it is deferred to the on-demand loader, which redesigns what each worker
  receives (send once).
- dsh-plugin-auto-update: native is the permissive side (allows `root` without inject); no plugin breaks for
  the user, so it is recorded and not tightened.
- Reserve recheck (out of sample, 30 rows not used to find the fixes, `c1_recheck.py --reserve 6`, compat
  default): 19 of 20 valid rows compatible (eager 5/5, lazy_candidate 4/5, host_inert 6/6,
  deferred_candidate 4/4). 10 invalid: 6 no dsh.bundle, 2 pnpm exit 1, 2 observer output missing.
- dsh-hello-publisher (TRACED, reserve): the oracle's `ToolRegistry.register` refuses a tool without
  `output { schema, render, presentationMeta? }` and the row fails; native's worker `tools.register` had no
  such check and the row went active. Fixed by porting the output, `timeoutMs` and reserved `run_code`
  checks into the worker. Not ported: the oracle's `assertSupportedJsonSchema` subset check on
  `output.schema` (about 400 lines in packages/core/tools/src/json-schema.ts); native still accepts schemas
  outside that subset.
- Orphaned workers (found while checking the VM): 11 `runtime/bin/node` workers from killed g9 runs were
  still alive with parent pid 1, about 2.2 GB in total, some 6 hours old. The worker does not exit when its
  host dies. Goal 12 hardening item; goal 11 must clear these before measuring RAM.
- hello-publisher packaged proof (binary built from 9f8f21cc0): the row is `failed` in both apps with the
  same "must declare output" message; base home 249/249 unchanged and tools diff empty in the default mode.
