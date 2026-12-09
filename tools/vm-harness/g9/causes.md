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
  Decision: not emulated. The oracle desktop pins Electron ^44.11.5, whose Node supports require() of ES
  modules, so the fallback depends on load order in the oracle-host harness (system Node v24.23.0), not on a
  resolution rule. Copying it would mean copying a race; reported as a harness limit.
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
