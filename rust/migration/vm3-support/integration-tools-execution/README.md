# Integration readiness: tools/execution

Lane: `integration-tools-execution` (`fs`, `shell`, `subprocess`, `sandbox`, `terminal`, `ssh`, `lsp`, `web`, `mcp`, `ptc-runtime`).

Method: read-only static inspection of the GPUI rewrite clone, the TypeScript oracle, copied ownership files, and remote branch objects. **No cargo compilation and no git mutation was run.** Machine-readable evidence is in `integration-readiness.json`; the per-scope table is `scope-inventory.csv`.

## Bottom line

Integration is **not ready**. The blocking problem is not merely missing leaf code: the visible execution/tool work uses temporary contracts that are incompatible with the oracle's canonical tool, filesystem, subprocess, shell, sandbox, cancellation, and service-lifecycle seams. A compile of the scaffold would be false confidence because placeholders compile while carrying no behavior.

Verified at the inspected revisions:

- `origin/devin/lane-ui-conversation-tools` = `911ba90ca7340061a778cba9bb7c537b03b8959f`; `origin/devin/lane-core-runtime` = `f3a28d24eb6f857d1bcc82d21c8e8bd038e7d4a9`; `origin/main` = `0d376f500048e17aebc1cd098b1e34ea8d4f93a0`.
- 54 relevant crate migration unit scopes cover 43,208 oracle LOC: 46 have exact entries in `flat_scope_ownership`; 8 further chunk scopes are marked in the JSON as `inferred_from_package_rollup` because ownership assignments roll whole packages up to their first unit scope. On the visible `ui-conversation-tools` branch, 27 scopes have changes and **27 scopes are still exact placeholders** (`integration-readiness.json: verified_facts.placeholder_scopes`).
- Expected implementation refs for `vm2-execution-runtime`, `vm2-fs-shell-terminal`, and `support-app-profiles` were **not visible** among remote refs in `/Users/devin/repos/deepseek-harness-gpui`.
- `lane-ui-conversation-tools` nevertheless changed five scopes reassigned to support owners: `fs/fs-local/u112a`, `fs/tool-fs/u107a`, `mcp/mcp-client/u106a`, `shell/tool-bash/u111a`, and `subprocess/subprocess-local/u104a`. Ownership evidence: `ownership/shared-support-assignments.json` lines 1652-1657 and 1789-1797. Treat those files as overlap evidence, not as authoritative support-lane output.

## Dependency-informed integration order

This is inference from the oracle package dependency graph (reproduced exactly in `integration-readiness.json: verified_facts.oracle_dependency_levels`) plus the capability contracts. Do not use file presence under `src/units` as the readiness test.

| Gate | Integrate | Why this order |
| --- | --- | --- |
| 0 | Canonical cross-lane contracts: LLM `ToolSchema`, core tool registry/executor, error/brand/ID/session/cancellation primitives | Every model-facing tool currently depends on a temporary facade. This must be settled before leaf adapters can be registered. Oracle evidence: `packages/llm/llm/src/types.ts` lines 513-528 declares `ToolSchema` in `dsh-llm`; `packages/core/tools/src/contracts.ts` lines 27-38 defines the registered `ToolDefinition` execution shape. |
| 1 | Primitive execution vocabulary: `fs-patch`, `subprocess`, `sandbox`, `terminal`, `lsp`, `web`, `mcp-resources`, `mcp-account`, `ptc-runtime`, `win32-process` | These are the level-zero/low-dependency seams in the oracle graph. They must expose service semantics, not only data structs. |
| 2 | Local providers and protocol adapters: `fs-local`, `subprocess-local`, `sandbox-local`/`sandbox-windows-acl`, `bash-local`, `pwsh-local`, `lsp-stdio`, `web-fetch-http`, `web-deepseek-api`, `web-search-deepseek`, `mcp-client`, `ptc-runtime-node` | These supply replaceable providers behind the primitive contracts. `lsp-stdio` explicitly requires an interactive subprocess provider (`rust/crates/lsp/lsp-stdio/src/units/u109a/README.md` lines 3-5). |
| 3 | Policy and confinement adapters: `sandbox-policy`, `fs-observation-policy`, `fs-sandbox`, `bash-sandbox`, `pwsh-sandbox`, `shell-env` | Policy resolution and enforcement must be per call and structured before tools can safely consume them. |
| 4 | Terminal provider and persistent shells: `terminal-bash`, then `tool-bash-persistent`/`tool-pwsh-persistent` | `terminal` explicitly does not supply the platform PTY backend (`rust/crates/terminal/terminal/src/units/u114b/README.md` lines 3-5). |
| 5 | Model-facing tools in the canonical registry: `tool-fs`, `tool-fs-search`, `tool-str-replace-editor`, `tool-bash`, `tool-pwsh`, `tool-lsp`, `tool-web`, MCP manager/resources | Register only after gate 0, so these are `ToolDefinition`/`ToolHandler` implementations rather than private facade implementations. |
| 6 | SSH composition: `ssh`, then `subprocess-ssh`, `fs-ssh`, `sandbox-ssh`, `ssh-helper-runtime` | Oracle `packages/ssh/ssh/package.json` depends on local fs/subprocess/sandbox providers; `ssh-helper-runtime` additionally depends on PTC runtime/node. All five SSH scopes are placeholders on the visible branch. |

## Compile readiness findings

No compile failure is claimed here because compilation was intentionally not run on the constrained VM. The compile blockers below are integration/composition blockers established statically:

1. **The integrated head is not assemble-visible.** The support branches owning the largest execution scopes are absent from visible remote refs. Without them, the only visible versions of five support-owned scopes are overlap implementations inside `lane-ui-conversation-tools`.
2. **A green scaffold compile is not meaningful.** The integration plan says most generated crates expose a `units` module and depend only on preludes, so a green check can coexist with unwired behavior (`rust/migration/fusion/rust-gpui-integration-plan.md` lines 19-23). Concrete examples on the visible branch: `rust/crates/ssh/ssh/Cargo.toml`, `rust/crates/ptc-runtime/ptc-runtime-node/Cargo.toml`, `rust/crates/terminal/terminal-bash/Cargo.toml`, `rust/crates/fs/tool-fs-search/Cargo.toml`, and `rust/crates/shell/tool-pwsh/Cargo.toml` each declare only `dsh-prelude` in `[dependencies]` while their unit `mod.rs` remains a placeholder.
3. **Composition cannot link required providers.** `InteractiveProvider` is only a trait/fixture seam in `subprocess/u111c` (`interactive.rs` lines 23-27); `lsp-stdio` says it does not supply a local/SSH adapter (`README.md` line 5). `terminal` says it does not supply a platform PTY backend (`README.md` line 5). `terminal-bash`, both PTC crates, and all SSH crates are placeholders.
4. **Compilation of assembled crates will force dependency/manifest reconciliation.** Example: placeholder manifests currently omit oracle-required edges such as PTC-node's dependencies on fs/subprocess/sandbox (`packages/ptc-runtime/ptc-runtime-node/package.json` lines 44-52). Those are not compile errors today only because the Rust units are empty.

## Contract blockers

These are the highest-risk mismatches to resolve before or during the first integrated compile-fix pass.

| Severity | Blocker | Evidence | Required resolution |
| --- | --- | --- | --- |
| Critical | **Temporary tool facade is incompatible with canonical tools.** Nine visible tool implementations import `dsh_fs_fs::units::u113a::tool_facade`; examples include `shell/tool-bash/u111a/mod.rs` line 2, `fs/tool-fs/u107a/mod.rs` line 4, `mcp/mcp-manager/u109b/tool.rs` line 3, and `web/tool-web/u114c/search.rs` line 3. The facade's `Tool::execute(input, context) -> Result<Value, ToolError>` is at `fs/fs/u113a/tool_facade.rs` lines 69-75 and uses central `dsh_core::tools::ToolSchema` with `input_schema` (`core/src/lib.rs` lines 212-220). | Oracle `ToolSchema` is `name/description/parameters` in `dsh-llm` (`packages/llm/llm/src/types.ts` lines 517-528); core-runtime's Rust `ToolSchema` also has `parameters` and `mode` (`core/tools/u022a/mod.rs` lines 36-45), and `ToolHandler::execute(call_id,args) -> ToolExecutionOutcome` is lines 180-186. | Choose the canonical LLM/core contract owner, delete/adapt the fs facade, and port every tool to the registry's `ToolDefinition`/`ToolHandler` shape before integration. |
| Critical | **Filesystem seam is too narrow and synchronous.** Rust `FileSystem` has synchronous resolve/stat/list/read/write/edit only (`fs/fs/src/operations.rs` lines 157-176). | Oracle methods are async and include cancellation plus streaming/range reads, patch, delete, move, process paths, file URIs, containment, and per-call sandbox policy (`packages/fs/fs/src/index.ts` lines 149-190 and 198-350). | Redesign the Rust trait around async execution worlds and complete mutation/read operations before SSH or sandboxed FS integration. |
| Critical | **Shell seam loses structured policy and async preparation.** Rust `ShellRequest.sandbox_policy` is `Option<String>` (`shell/shell/src/execution.rs` lines 28-40), `execute` synchronously returns `io::Result<Box<dyn RunningProcess>>` (lines 124-143), and `bash-sandbox` accepts any matching mode string without comparing workspace roots/session identity (`bash-sandbox/u112b/mod.rs` lines 13-35). | Oracle `ShellExecRequest.sandboxPolicy` is a structured `SandboxExecutionPolicy` (`packages/shell/shell/src/types.ts` lines 61-104, 111-137); policy carries mode, workspace root, additional roots, and session id (`packages/sandbox/sandbox/src/index.ts` lines 48-68) and is per call (lines 78-84). | Carry the structured policy through shell execution and make provider preparation/remote execution async; do not reduce policy identity to a mode string. |
| Critical | **Cancellation is split into incompatible types.** `subprocess` defines its own watch-based `CancellationToken` (`subprocess/subprocess/src/execution.rs` lines 10-38). The fs tool facade reexports `tokio_util::sync::CancellationToken` (`fs/fs/u113a/tool_facade.rs` line 7) and stores it in `ToolContext` (lines 9-13). `terminal/backend.rs` uses the subprocess token at line 2, while `terminal/u114b/mod.rs` line 5 reexports the fs facade token. | The oracle consistently uses `AbortSignal` across subprocess/shell/fs/LSP/web contracts. | Define one Rust cancellation abstraction at the core boundary and adapt it once into process/PTY/network primitives. |
| High | **Service registration/lifecycle is absent.** Rust traits are plain `Send + Sync` traits or structs; oracle services register one implementation on Cordis context (`subprocess` lines 95-127, `shell` lines 36-67, `fs` lines 104-107 in their `src/index.ts`). LSP/Web/terminal registries need effect-scoped registration/disposal. | Integration plan requires service definitions independent of concrete providers and provider registration at profile boot (`rust/migration/fusion/rust-gpui-integration-plan.md` lines 31-32). | Land Cordis/service lifecycle adapters before wiring profiles; otherwise tools can compile but never run. |
| High | **MCP stdio bypasses the subprocess capability.** `mcp-client/u106a/stdio.rs` directly imports `tokio::process::{Child, Command}` lines 15-17 and spawns with `Command::new(...).spawn()` lines 250-260. | Oracle MCP client supports stdio and Streamable HTTP, reconnects, OAuth, credentials, and lifecycle/status (`packages/mcp/mcp-client/src/index.ts` lines 61-140; status union in `types.ts` lines 27-83). The Rust manager itself lists reconnect/backoff, authorization, HTTP transport, legacy SDK negotiation, credential redaction, and attachment/model admission as not connected (`mcp-manager/u109b/README.md` lines 7-9). | Route process creation through the subprocess seam and treat current stdio client as local-only until the missing support-owned implementation arrives. |
| High | **Web has providers but no runtime selection service.** Rust `web/u109b/mod.rs` ends after provider traits/types (lines 38-90). | Oracle `WebRuntime` owns config, registration/disposal, provider-changed events, provider selection, readiness, capping, search and fetch (`packages/web/web/src/index.ts` lines 104-150 and 198-250). | Port the runtime before `tool-web` can be product-integrated. |
| High | **Terminal runtime has no production backend.** `terminal/u114b` defines backend traits lines 135-154, but `terminal-bash/u113c/mod.rs` is a placeholder; the crate README states the runtime does not supply the backend (lines 3-5). | Oracle terminal service owns registration, owner authorization, publication, and cleanup (`packages/terminal/terminal/src/index.ts` lines 87-162). | Integrate `terminal-bash` only after subprocess PTY semantics exist. |
| High | **SSH and PTC execution are absent.** All six SSH scopes and both PTC scopes are placeholders in the visible branch; `ptc-runtime-node` is a 4,137-LOC support-owned scope. | Oracle PTC service requires hostile-program isolation, owner release, environment initialization lifecycle, resolve/run split, and disposal quiescence (`packages/ptc-runtime/ptc-runtime/src/index.ts` lines 80-164). | These are late-gate items; do not claim execution parity until PTC-node and SSH helper composition land. |
| Medium | **Implemented Bash result is not oracle-faithful.** `Foreground.aborted` is always serialized as `false` (`shell/tool-bash/u111a/mod.rs` line 168), even though cancellation is forwarded at lines 153-157. Truncated output renders `full output: (unavailable)` at lines 63-72 while the model description promises a path when available (lines 15-16). | Oracle shell results explicitly classify first-cause `timedOut`/`aborted` and surface spill paths (`packages/shell/shell/src/types.ts` lines 139-180). | Reconcile output retention/spill and first-cause cancellation before snapshot parity. |

## Missing/placeholder implementation hotspots

The exact 19 placeholder list is machine-readable. Highest-impact examples:

- `rust/crates/subprocess/win32-process/src/units/u114b` — Windows process primitive placeholder.
- `rust/crates/subprocess/subprocess-local/src/units/u104b` and `u104c` — remaining local subprocess chunks, support-owned by package rollup.
- `rust/crates/sandbox/sandbox-windows-acl/src/units/u108a`, `u108b`, and `u108c` — Windows ACL sandbox placeholders, support-owned by package rollup.
- `rust/crates/terminal/terminal-bash/src/units/u113c` — PTY backend placeholder, support-owned.
- `rust/crates/ptc-runtime/ptc-runtime/src/units/u107b` and `ptc-runtime-node/u105a`/`u105b`/`u105c` — runtime contract/backend placeholders.
- `rust/crates/mcp/mcp-client/src/units/u106b` — MCP OAuth/probe/status/tool-loading chunk placeholder, support-owned by package rollup.
- `rust/crates/fs/tool-fs/src/units/u107b` — second filesystem-tool chunk placeholder, support-owned by package rollup.
- All SSH scopes — remote execution composition placeholders.
- `rust/crates/shell/shell/src/units/u109b`, `shell-env/u114a`, all PowerShell scopes, `fs/tool-fs-search/u110a`, `fs/tool-str-replace-editor/u112b`, and `mcp/mcp-account/u107b`.

## Validation performed here

Commands run only inside this support lane or as read-only inspection:

```sh
python3 rust/migration/vm3-support/integration-tools-execution/build_integration_readiness.py
python3 -m py_compile rust/migration/vm3-support/integration-tools-execution/build_integration_readiness.py rust/migration/vm3-support/integration-tools-execution/validate_integration_readiness.py
python3 rust/migration/vm3-support/integration-tools-execution/validate_integration_readiness.py
```

Validation result: `validated 54 scopes, 5 support overlaps, 27 placeholders`.

## Artifact guide

- `integration-readiness.json` — full scope inventory, branch visibility, oracle package dependency levels/edges, machine-readable contract blockers, overlap and placeholder lists.
- `scope-inventory.csv` — spreadsheet-friendly scope summary.
- `build_integration_readiness.py` — regenerates JSON/CSV from read-only repository state.
- `validate_integration_readiness.py` — structural consistency validator for the generated artifacts.
