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
