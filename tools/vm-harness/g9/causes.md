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
- dsh-ctxfold (CONFIRMED, hypothesis in item 2 was wrong): both apps resolve `@deepseek-ai/dsh-tools`
  to the real module, and both builds of defineTool reject the schema. The difference is timing: in the
  oracle, ctxfold's top-level CommonJS `require('@deepseek-ai/dsh-tools')` throws
  "Cannot require() ES Module …/dsh-tools/lib/index.js because it is not yet fully loaded" (the host is
  still evaluating that module when profile plugins load), so the plugin falls back to its identity
  defineTool and registers 7 tools. Native loads plugins in a worker after dsh-tools has finished loading,
  so the require succeeds and the strict check throws during apply. A `require` made later, inside
  apply, succeeds in both apps.
