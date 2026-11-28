# VM3 pipeline bootstrap/resolution validation

Lane: `pipeline-bootstrap-resolution`  
Status: **complete-with-gaps**  
Validated rewrite baseline: `/Users/devin/repos/deepseek-harness-gpui` branch `gpui-rust-rewrite` at `4e26708c6bbcd74823115e1e50aa333a6556a00e` (the baseline was updated during validation from `c8ed07f78ff309cfa816c45d374160afc6086b74`).  
Oracle checkout: `/Users/devin/repos/deepseek-harness`.

## Headline results

- **Upstream bootstrap fix validated:** `rust/tools/ts2rust-extract.mjs:13-15` now resolves `typescript` through `createRequire(<oracle root>/package.json)`. The rewrite-local `node_modules/typescript` symlink is absent and is no longer needed.
- **End-to-end bundle smoke passed:** exit 0 from cwd `/tmp`; 2/2 source files (100%) extracted into IR and rendered into the expected bundle files.
- **Smoke input extraction:** 3/3 imports (100%), 1/1 variable initializer (100%), 1/1 TSX function body (100%), and 1/1 JSX root (100%) were present in the IR.
- **Smoke export-name fidelity:** only 3/4 exported declarations (75%) had correct names; the exported const in `packages/shell/shell-env/src/error.ts` was emitted as `FirstStatement`.
- **Smoke skeleton mechanical coverage:** 2/4 top-level declarations (50%) appeared in skeleton output. The class and exported const were dropped.
- **Smoke skeleton semantic risk:** 2/2 rendered declarations (100%) require correction: the backend indexed-access type becomes an invented Rust identifier, and the TSX destructured props parameter is flattened/mistyped.
- **Targeted fixture:** 12/12 top-level declarations (100%) produced IR declaration objects, but only 7/12 logical export facets (58.3%, name-only) were correctly named and only 6/12 declarations (50%) appeared in skeleton output.
- **Determinism:** canonical IR matched in 3/3 identical runs after removing `generatedAt`, but raw IR differed in 3/3 runs because `generatedAt` is wall-clock metadata. Skeleton output was byte-identical in 2/2 repeated runs from one fixed IR.
- **cwd independence:** extraction succeeded from both `/tmp` and the rewrite checkout when `--root` and `--out` were absolute; content was canonically identical.
- **CLI/failure matrix:** 15 validation cases recorded. Bundle argparse behavior is mostly sound; extractor and skeleton argument handling have high-severity failure modes.
- **Oracle evidence:** no checked-in pipeline-specific tests or expected-output fixtures were found under `rust/tools`/nearby validation paths. Adjacent TypeScript behavior tests exist but are not linked into the pipeline.

## Commands used

Main end-to-end smoke, run from `/tmp`:

```sh
python3 /Users/devin/repos/deepseek-harness-gpui/rust/tools/ts2rust_bundle.py \
  --assignments /tmp/ts2rust-validation-vm3/assignments-smoke.json \
  --lane pipeline-smoke \
  --repo-root /Users/devin/repos/deepseek-harness \
  --tools-root /Users/devin/repos/deepseek-harness-gpui \
  --out /tmp/ts2rust-validation-vm3/bundle-new
```

Result: exit 0. The input files were:

1. `packages/shell/shell-env/src/error.ts` (1,013 bytes, 28 newline-terminated lines)
2. `packages/client/ui-tool/src/client/tool/components/ExitCodeBadge.tsx` (541 bytes, 17 newline-terminated lines)

Direct extraction/cwd comparison:

```sh
cd /tmp && node /Users/devin/repos/deepseek-harness-gpui/rust/tools/ts2rust-extract.mjs \
  --root /Users/devin/repos/deepseek-harness \
  --out /tmp/ts2rust-validation-vm3/cwd-new-tmp.json \
  packages/shell/shell-env/src/error.ts \
  packages/client/ui-tool/src/client/tool/components/ExitCodeBadge.tsx

cd /Users/devin/repos/deepseek-harness-gpui && node /Users/devin/repos/deepseek-harness-gpui/rust/tools/ts2rust-extract.mjs \
  --root /Users/devin/repos/deepseek-harness \
  --out /tmp/ts2rust-validation-vm3/cwd-new-repo.json \
  packages/shell/shell-env/src/error.ts \
  packages/client/ui-tool/src/client/tool/components/ExitCodeBadge.tsx
```

Both exited 0. Canonical SHA-256 after removing only `generatedAt` was identical for 3/3 runs: `1bc28aed35c0a65a371f368f906819f42d141c9154905282b5b3ed4db03b854f`.

Dependency failure reproduction without oracle dependencies:

```sh
node /Users/devin/repos/deepseek-harness-gpui/rust/tools/ts2rust-extract.mjs \
  --root /tmp/ts2rust-validation-vm3/empty-oracle \
  --out /tmp/ts2rust-validation-vm3/unused.json \
  packages/shell/shell-env/src/error.ts
```

Result: exit 1, raw `Error: Cannot find module 'typescript'` with require stack `/tmp/ts2rust-validation-vm3/empty-oracle/package.json`. The oracle used for successful runs has `typescript` declared at `/Users/devin/repos/deepseek-harness/package.json:312` and installed as version 6.0.3.

CLI matrix harness:

```sh
python3 /tmp/ts2rust-validation-vm3/run-cli-matrix.py
```

The harness captured subprocess argv, cwd, exit codes and first stdout/stderr lines. Key observations:

- Extractor no args from oracle cwd: exit 2, `no source files provided`.
- Extractor `--help`: exit 2, same message; no help exists.
- Extractor `--bogus` without a value: exit 0, silently ignored.
- Extractor `--root` without a value: exit 1, raw `path.validateString` failure.
- Skeleton no args or `--help`: exit 1, raw `EISDIR` because `path.resolve('')` makes the missing-argument guard unreachable.
- Bundle missing/unknown arguments: exit 2 with useful argparse diagnostics.
- Bundle nonexistent lane: exit 1 with concise `lane not found: not-a-lane`.

## Important targeted evidence

The compact source fixture is preserved as `coverage-fixture.ts` in this artifact directory. It is not generated IR or generated skeleton output.

Representative extraction/rendering mismatches observed:

- `packages/shell/shell-env/src/error.ts:10` exports `SHELL_ENV_ERROR_CODES`; IR exports contain `FirstStatement` instead.
- `packages/shell/shell-env/src/error.ts:13` (`typeof SHELL_ENV_ERROR_CODES[number]`) renders as the undefined Rust identifier `TypeofSHELLENVERRORCODESNumber`.
- `packages/shell/shell-env/src/error.ts:16-28` class `ShellEnvError` is present in IR but absent from skeleton output.
- `packages/client/ui-tool/src/client/tool/components/ExitCodeBadge.tsx:10` props `({ label }: { label: string })` render as `pub fn exit_code_badge(label: serde_json::Value) -> serde_json::Value`, losing the props-object shape and string type.
- Fixture interface method `run(input: string): Promise<void>` lacks structured params in IR and is omitted from the rendered struct.
- Fixture enum values `Ready = 'ready'` / `Failed = 'failed'` render without exact serde renames.
- Fixture export alias and star export lines produce raw `ExportDeclaration` text but no structured export facets.

## Artifact index

- `coverage-report.json` — machine-readable metrics, environment, commands, validation cases and determinism evidence.
- `gap-matrix.json` — row-per-gap matrix plus key validation rows; distinguishes extractor coverage, skeleton/rendering, semantic conversion, bootstrap/dependency, determinism, CLI and missing-test/oracle evidence.
- `patch-recommendations.md` — prioritized patch proposal with exact unified-diff fragments where precise.
- `coverage-fixture.ts` — compact targeted source fixture used to expose declaration/export/rendering gaps.
- `structured-output.json` — final structured summary mirrored from the subagent result.

No production implementation files, crate manifests, migration ownership files, `rust/tools` files, or TypeScript oracle files were modified. Temporary validation output was confined to `/tmp/ts2rust-validation-vm3` and was removed after the final artifacts were written.
