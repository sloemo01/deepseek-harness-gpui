# Static analysis — memory-base-light

Generated UTC: `2026-11-29T06:57:43Z`  
Exact candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
Method: `git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; no checkout mutation.

## Candidate memory contract

- `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18`: total RSS budget `150.0` MiB; quiescent growth budget `16.0` MiB.
- `rust/migration/validation/README.md:32-35`: launch real `dsh-gpui`/`dsh`, sample complete process tree with `ps`, enforce 150 MiB base/light-use budget, verify cleanup.

## Runtime-relevant exact-candidate findings

- `rust/apps/dsh/src/runtime_boot.rs:447-455`: legacy payload materialization uses `DSH_NODE_EXECUTABLE` or literal `node` from PATH.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:138-145`: missing TypeScript triggers `npm install ... typescript@...` through `DSH_NPM_EXECUTABLE` or literal `npm`.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:388-392`: external runtime dependencies trigger PATH `npm install`.
- `rust/apps/dsh/src/runtime_boot.rs:1018-1027` constructs a Node compatibility bridge; `1085-1123` materializes payload before bridge construction; `1240-1244` settles/residency-reports compatibility workers.

## Mechanical oracle comparison

The TypeScript oracle has no fresh-boot whole-process-tree RSS benchmark. Mechanical packaging/runtime contract comparison uses `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110,116,125,127`: Desktop carries independent Node.js and pnpm distributions, and the application must run without a system Node.js or pnpm installation. The exact candidate's PATH `node`/`npm` defaults mechanically diverge from that contract and explain the legacy-payload memory/startup risk. See `oracle-desktop-readme-excerpt.txt` and `source-excerpts.txt`.

## fleet45-to-candidate diff for memory-relevant source

```text
rust/apps/dsh/src/runtime_boot.rs | 1 +
 1 file changed, 1 insertion(+)
```

numstat:

```text
1	0	rust/apps/dsh/src/runtime_boot.rs
```

The only diff is one added `None` argument in a runtime_boot test call; the materializer, memory budget constants, and validation README are unchanged. Runtime measurements in this lane determine final residual/fixed classification.
