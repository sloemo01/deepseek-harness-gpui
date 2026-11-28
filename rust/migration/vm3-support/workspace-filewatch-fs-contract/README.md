# Workspace / filewatch / filesystem contract extraction

Lane: `workspace-filewatch-fs-contract`  
Oracle checkout: `/Users/devin/repos/deepseek-harness`  
Read-only Rust target checkout: `/Users/devin/repos/deepseek-harness-gpui`  
Generated artifacts are compile-free analysis fixtures, not production code.

## Scope and ownership facts

The migration manifest assigns the oracle surfaces used here as follows (all line citations are in `/Users/devin/repos/deepseek-harness-gpui/rust/migration/manifest.json` unless noted):

- `u008b`: `packages/api/workspace-files` -> `rust/crates/api/workspace-files/src/units/u008b` (manifest lines 908-963).
- `u112a`: `packages/fs/fs-local` and `packages/fs/fs-observation-policy` -> their matching Rust unit directories (lines 17141-17186).
- `u113a`: `packages/fs/fs` -> `rust/crates/fs/fs/src/units/u113a` (lines 17292-17318).
- `u162b`: `packages/client/ui-sidebar-files` watch/tree face modules -> `rust/crates/client/ui-sidebar-files/src/units/u162b` (lines 25971-26010).
- `u162c`: search rules/store/workspace-tree modules -> `rust/crates/client/ui-sidebar-files/src/units/u162c` (lines 26014-26043).

No production implementation files, manifests, tests, workspace files, or ownership files were edited.

## Verification rule used in this lane

- **Oracle-verified fact** means the behavior is explicitly stated in cited TypeScript production source and/or TypeScript tests. The fixture validator checks that every quoted evidence string occurs in the cited line range.
- **Static Rust scan result** means only that tokens/files are present or absent in the current checkout. A static pass is not behavioral proof; a static fail is reliable evidence that the scanned capability surface is absent at this snapshot.
- **Inference** is labeled as inference where used. This README does not treat opaque implementation choices (for example the exact string form of an `FsVersion`) as parity requirements when the oracle declares them opaque.

## Oracle contract summary

### 1. Filesystem service and errors

Verified facts:

- `FsTargetKey` and `FsVersion` are opaque. Consumers must not parse a target key or interpret a version; backend implementations own them (`packages/fs/fs/src/types.ts:11-45`).
- `FsObservation` distinguishes `present` with a version from `absent`; absence authorizes only guarded creation, not edit (`packages/fs/fs/src/types.ts:47-55`).
- `FsInfo` is target metadata after following resolution (`file | directory | other`), while `FsPathInfo` is a no-follow final-path probe that can report `symlink` (`packages/fs/fs/src/types.ts:70-98`).
- The full stable error vocabulary has 16 codes: `FS_NOT_FOUND`, `FS_NOT_DIRECTORY`, `FS_NOT_TEXT`, `FS_NOT_REGULAR_FILE`, `FS_TOO_LARGE`, `FS_PERMISSION_DENIED`, `FS_SANDBOX_DENIED`, `FS_IO_ERROR`, `FS_STALE_VERSION`, `FS_NOT_OBSERVED`, `FS_AMBIGUOUS_EDIT`, `FS_EDIT_NOT_FOUND`, `FS_ABORTED`, `FS_PATCH_MISMATCH`, `FS_SAME_TARGET`, `FS_ALREADY_EXISTS` (`packages/fs/fs/src/types.ts:189-210`).
- Errno classification is exact: `ENOENT`/`ENOTDIR` -> `FS_NOT_FOUND`, `EACCES`/`EPERM` -> `FS_PERMISSION_DENIED`, `EISDIR` -> `FS_NOT_REGULAR_FILE`, all other errno values -> `FS_IO_ERROR`; existing `FsError` and non-errno defects pass through (`packages/fs/fs/src/errno.ts:18-32`).
- The service seam includes more than read/write/edit: `watch`, `resolve`, `processPath`, `fileUrl`, containment, `stat`, `lstat`, whole and streaming text reads, bounded raw reads and byte windows, directory listing, write, edit, patch, delete and move (`packages/fs/fs/src/index.ts:104-378`). The base watch implementation is an unsupported-provider `FS_IO_ERROR` rejection (`packages/fs/fs/src/index.ts:110-122`).

### 2. Local path and symlink behavior

Verified facts:

- Resolution realpaths existing files so symlink aliases share one target key while retaining separate display spellings (`packages/fs/fs-local/tests/fsio.spec.ts:63-72`).
- For an absent target, the backend realpaths the nearest existing ancestor and appends the missing suffix; this keeps identity stable across later creation, including below a symlinked root (`packages/fs/fs-local/src/fsio.ts:179-228`, tested at `packages/fs/fs-local/tests/fsio.spec.ts:79-93`).
- POSIX parent traversal after a symlink is physical, not lexical; `lexical/link/../created.txt` resolves under the physical parent. Missing-directory traversal is `FS_NOT_FOUND` (`packages/fs/fs-local/tests/fsio.spec.ts:130-141`).
- Blank paths are `FS_NOT_FOUND`; a file-valued ancestor is structured `FS_NOT_FOUND` on resolution but absence (`null`/`undefined`) during probes (`packages/fs/fs-local/tests/fsio.spec.ts:95-97`, `143-151`, `193-196`).
- `lstat`/`probeNoFollow` reports a final symlink as `symlink` before normal resolution follows it (`packages/fs/fs-local/tests/fsio.spec.ts:199-211`).
- Writing through a file symlink edits the real target and preserves the link; staleness is shared across aliases (`packages/fs/fs-local/tests/filesystem.spec.ts:851-873`).

### 3. Atomic writes, versions and line endings

Verified facts:

- Writes stage UTF-8 content in a private sibling staging directory, write and sync an owner-only temp file, then publish by rename/secure replacement. POSIX staging modes are directory `0700` and file `0600`; existing POSIX file mode is restored. Windows copies an existing target DACL before writing and uses secure replacement (`packages/fs/fs-local/src/fsio.ts:588-689`, tests at `packages/fs/fs-local/tests/fsio.spec.ts:725-825`).
- `createIfAbsent` publication itself is no-clobber hard-link publication. A competitor file preserves its bytes and produces `FS_NOT_OBSERVED`; a competing directory or dangling symlink produces `FS_NOT_REGULAR_FILE` (`packages/fs/fs-local/src/fsio.ts:652-657`, tests at `packages/fs/fs-local/tests/filesystem.spec.ts:468-511`).
- Mutations serialize per `targetKey`, not globally. Concurrent writes/edits at one version have exactly one winner; losers receive `FS_STALE_VERSION`; locks release after success and failure (`packages/fs/fs-local/src/index.ts:108-146`, tests at `packages/fs/fs-local/tests/filesystem.spec.ts:688-701`, `800-848`).
- Omitting the write/edit guard is unconditional bare-provider behavior, not an implicit third union arm (`packages/fs/fs/src/types.ts:117-126`; tests at `packages/fs/fs-local/tests/filesystem.spec.ts:547-560`, `734-741`).
- Overwrite diff bases are optional presentation data. They are LF-normalized, measured in UTF-8 bytes, and declined (`before: null`) when either side is at or above the exclusive configured limit, when the prior file is binary/non-UTF-8, or when the bounded descriptor read is raced (`packages/fs/fs-local/src/index.ts:217-248`; tests at `packages/fs/fs-local/tests/filesystem.spec.ts:582-660`).
- Literal edits check staleness before matching, normalize diff text to LF, restore dominant CRLF storage without doubling CR, and report `FS_EDIT_NOT_FOUND` / `FS_AMBIGUOUS_EDIT` for literal-match failures (`packages/fs/fs-local/src/index.ts:257-284`, `packages/fs/fs-local/src/fsio.ts:709-739`, tests at `packages/fs/fs-local/tests/filesystem.spec.ts:713-787`).
- The default overwrite diff basis cap is 10 MiB, configurable as a positive safe integer capped by runtime allocation/string limits (`packages/fs/fs-local/src/index.ts:51-68`, validation at `113-121`).

### 4. Reads and large-file semantics

Verified facts:

- Whole text reads require a regular file, reject NUL bytes in the first 8192 bytes as binary, and strictly decode UTF-8 (`packages/fs/fs-local/src/fsio.ts:389-404`; tests at `packages/fs/fs-local/tests/fsio.spec.ts:340-357`).
- `streamText` has the same regular-file/binary/UTF-8 semantics but never holds the whole file in memory and handles cross-chunk UTF-8 decoding (`packages/fs/fs-local/src/fsio.ts:488-523`).
- `readBytes` uses an inclusive cap: exact-size succeeds, oversize fails `FS_TOO_LARGE`, and growth after stat is detected without unbounded buffering (`packages/fs/fs-local/src/fsio.ts:417-448`). `readByteRange` transfers at most the requested window and returns empty at/past EOF (`packages/fs/fs-local/src/fsio.ts:450-486`).
- Workspace text `read` caps the selected page, not the file. A page over `maxBytes` fails `workspace-file/too-large`; exact cap succeeds; a small page in a much larger file succeeds (`packages/api/workspace-files/tests/read.spec.ts:186-213`). Page NUL detection is per page, so a page ending before a later NUL can succeed (`lines 222-236`).
- Workspace `readBytes` separates a complete-file cap (`maxFileBytes`) from byte-window caps (`maxBytes`); raw NUL and invalid UTF-8 bytes round-trip without text validation (`packages/api/workspace-files/src/index.ts:288-320`; tests at `packages/api/workspace-files/tests/read-bytes.spec.ts:48-121`).

### 5. Filesystem observation policy

Verified facts:

- Observation state is keyed first by opaque owner identity (`agent.session`) and then by target key. One owner's observation does not authorize another owner (`packages/fs/fs-observation-policy/src/index.ts:21-54`; tests at `packages/fs/fs-observation-policy/tests/policy.spec.ts:158-177`).
- Write intent: unseen or confirmed absent -> `createIfAbsent`; confirmed present -> `replaceIfVersion` at the observed version (`packages/fs/fs-observation-policy/src/index.ts:61-71`).
- Edit/delete intent: unseen/no owner -> `FS_NOT_OBSERVED`; confirmed absent -> `FS_NOT_FOUND`; present supplies the CAS version (`packages/fs/fs-observation-policy/src/index.ts:73-97`).
- A mutation's emitted present observation refreshes the basis, so a follow-up edit needs no reread (`packages/fs/fs-observation-policy/tests/policy.spec.ts:116-155`).
- The intent waterfalls are single-slot first-wins decisions and the policy deliberately does not call `next()` (`packages/fs/fs-observation-policy/src/index.ts:115-141`; tests at `packages/fs/fs-observation-policy/tests/policy.spec.ts:179-217`).

### 6. Watching and change-feed behavior

Verified facts:

- Local file/missing-file watching uses the parent directory at depth 0 and filters events to the exact file; directory watching uses the directory itself at depth 0, so only direct entries invalidate. Initial events are ignored and close is asynchronous (`packages/fs/fs-local/src/index.ts:75-97`; tests at `packages/fs/fs-local/tests/watch.spec.ts:39-87`).
- Cancellation before watcher readiness either acquires no watcher or closes an acquired watcher; initialization errors close before rejection, and later non-`Error` watcher errors normalize to `Error` (`packages/fs/fs-local/tests/watch.spec.ts:89-145`).
- Host `workspaceFiles.changes` emits `ready` only after watcher initialization. Instrumented `fs/observed` invalidations and watcher invalidations share a per-generation queue; each pulled invalidation is freshly statted rather than replaying its observed version (`packages/api/workspace-files/src/changes.ts:39-109`; tests at `packages/api/workspace-files/tests/changes.spec.ts:110-263`).
- Change frames carry current `{absolutePath, version}` or `{absolutePath, absent: true}`. Unrelated target keys are filtered before stat; multiple generations of one target remain independent (`packages/api/workspace-files/src/types.ts:178-205`; tests at `packages/api/workspace-files/tests/changes.spec.ts:181-289`).
- Directory watches are workspace-contained and outside directories reject before watcher acquisition. Outside files are allowed under the same read authority as file reads (`packages/api/workspace-files/tests/changes.spec.ts:405-430`).
- Watch initialization failure becomes `workspace-file/watch-unsupported` with path details and does not disable normal reads. Runtime watcher failure rejects the stream and close is awaited (`packages/api/workspace-files/src/changes.ts:78-89`; tests at `packages/api/workspace-files/tests/changes.spec.ts:293-403`).
- The Client `ChangeFeed` shares one Host stream per Session+requested path, opens on first follower, disposes on last leave, accepts ready frames, normalizes `\` to `/` for host-path filtering, and makes successor streams wait for predecessor close (`packages/api/workspace-files/src/client/change-feed.ts:1-293`).

### 7. Workspace listing, reading and search ignore rules

Verified facts:

- Host directory listing includes hidden entries. Child symlinks are reported as their destination type; dangling links are `other`. A final directory symlink/junction can be listed only when it resolves to a directory inside the workspace, and the returned workspace path is the canonical target path (`packages/api/workspace-files/src/index.ts:335-368`; tests at `packages/api/workspace-files/tests/list.spec.ts:27-80`).
- Listing rejects outside absolute paths, `..` escape, and symlinks resolving outside the workspace with `workspace-file/outside-workspace`; entries are cut only above `maxEntries` with `truncated: true` (`packages/api/workspace-files/tests/list.spec.ts:82-140`).
- Workspace file reads/stat use an `lstat` final-component gate: every final symlink is `workspace-file/not-regular-file`, even one pointing back inside the workspace; outside regular files are allowed under backend read authority (`packages/api/workspace-files/src/index.ts:496-519`; tests at `packages/api/workspace-files/tests/read.spec.ts:139-166`).
- Search uses packaged ripgrep with `--no-config`, `--files`, `--sort=path`, `--null`, `--path-separator=/`, optional `--hidden` and `--no-ignore` (`packages/api/workspace-files/tests/search-rg.spec.ts:72-80`).
- Native ignore handling includes repository detection, nested and parent `.gitignore`, `.git/info/exclude`, global excludes and `.ignore`; `respectGitignore: false` passes `--no-ignore`. The service does not interpret `core.ignorecase` (`packages/api/workspace-files/src/types.ts:144-150`; tests at `packages/api/workspace-files/tests/search.spec.ts:113-144`, `search-rg.spec.ts:119-146`).
- VCS internals for `.git`, `.svn`, `.hg`, `.bzr`, `.jj` and `.sl` are always excluded. Symlinks and empty directories do not appear; directories in results are inferred ancestors of files (`packages/api/workspace-files/src/search.ts:35-53`; tests at `packages/api/workspace-files/tests/search-rg.spec.ts:82-117`).
- User exclusion rules are literal: names without `/` match at every depth; paths with `/` are exact root-relative paths; glob metacharacters are escaped. Results sort by depth then workspace-relative path; result cap sets `truncated`, excessive scanned files or rg exit 2 sets `incomplete` (`packages/api/workspace-files/src/search.ts:38-53`, `112-120`; tests at `search.spec.ts:92-110`, `search-rg.spec.ts:88-98`).
- Files panel defaults exclude common VCS/package/build/OS metadata paths, default `showHidden` false and `respectGitignore` true. Typed rules reject empty/NUL/absolute/parent/glob forms; stored invalid or duplicate rules are dropped (`packages/client/ui-sidebar-files/src/client/search-rules.ts:42-233`).

### 8. File-tree refresh semantics

Verified facts:

- `DirectoryNode` opens one watch per expanded directory. The initial list starts only after watch readiness; ready/change invalidations mark the node dirty (`packages/client/ui-sidebar-files/src/client/directory-node.ts:27-35`, `118-155`; tests at `tests/directory-node.client.spec.ts:74-91`).
- Notifications during a read coalesce into exactly one subsequent reread. Automatic refresh off leaves nodes dirty without rereading; re-enabling refreshes dirty nodes. Manual refresh consumes dirty state without turning automatic refresh on (`packages/client/ui-sidebar-files/src/client/directory-node.ts:88-109`, `134-155`; tests at `tests/directory-node.client.spec.ts:160-219`).
- Collapse aborts the child subtree and awaits in-flight reads plus watch release. If a parent relists a child as removed or as a file, the child subtree closes (`tests/directory-node.client.spec.ts:93-158`).
- `watch-unsupported` is not a directory failure: the tree still performs the initial list and manual refresh remains available (`packages/client/ui-sidebar-files/src/client/directory-node.ts:124-130`; tests at `tests/directory-node.client.spec.ts:264-281`). Other stream failures are reported after an initial fallback list (`tests/directory-node.client.spec.ts:283-304`).
- A ready directory retains its last entries while refreshing. A failed refresh against a previously ready level keeps entries and attaches the failure; a first failure becomes `failed`. Successful relisting prunes state for directories that disappeared or became non-directories (`packages/client/ui-sidebar-files/src/client/store.ts:73-85`, `325-380`).
- Hidden entries are a presentation filter, not a Host listing filter. When hidden entries are off, entries beginning with `.` and cached levels below hidden directories are omitted; a nonempty directory that becomes empty only through filtering reports omitted hidden entries (`packages/client/ui-sidebar-files/src/client/workspace-tree.ts:1-15`, `60-120`).
- Tree keys are UI keys, not canonical filesystem identities: child keys strip trailing separators and join with `/`; Windows drive/UNC reveal matching is case-insensitive and uses listing spelling (`packages/client/ui-sidebar-files/src/client/store.ts:169-247`, `packages/client/ui-sidebar-files/src/client/workspace-tree.ts:40-58`).

## Current Rust target snapshot (compile-free static scan)

Report: `validation-report.json`. At generation time it had **102/102 oracle evidence citations passing** and **10/12 Rust surface checks failing**. The scan is static and does not compile or execute Rust.

Verified current target facts from direct reads:

- `rust/crates/fs/fs/src/operations.rs` currently defines only 12 of the 16 oracle error variants; `Aborted`, `PatchMismatch`, `SameTarget` and `AlreadyExists` are absent at lines 7-21. Its trait currently exposes only `resolve`, `stat`, `lstat`, `list_dir`, `read_text`, `read_bytes`, `write_text` and `edit_text` at lines 157-176; watch, process path/file URL/containment, streaming, byte windows, patch, delete and move are absent there.
- `rust/crates/fs/fs-local/src/local.rs` currently has one `mutations: Mutex<()>` field at lines 15-19 and a single global lock helper at lines 87-94, whereas the oracle behavior is per-target-key serialization. The same file does contain canonicalization, staging/tempfile and no-clobber publication signals (`canonicalize` lines 47-84; `tempdir`/`persist_noclobber` lines 431-451), so the static scan marks those narrow presence checks as passing only.
- `rust/crates/fs/fs-local/src/local.rs` strips a leading BOM after UTF-8 decoding at lines 413-415. The TypeScript oracle's strict decoder at `packages/fs/fs-local/src/fsio.ts:352-359` performs no BOM stripping. This is a verified behavior divergence unless a later documented contract deliberately changes it.
- `rust/crates/api/workspace-files/src/units/u008b/mod.rs`, `rust/crates/fs/fs-observation-policy/src/units/u112a/mod.rs`, `rust/crates/client/ui-sidebar-files/src/units/u162b/mod.rs`, and `rust/crates/client/ui-sidebar-files/src/units/u162c/mod.rs` are still three-line placeholders at this snapshot.
- No Rust static evidence was found for the workspace watch feed, ripgrep ignore invocation, `DirectoryNode` dirty/coalescing lifecycle, or search preferences in the corresponding crates. See `validation-report.json` for exact missing-token groups.

Migration inference (not an oracle fact): the highest-risk ordering is to complete the core `FileSystem` seam and local backend semantics first, then Host `workspaceFiles` watch/list/search behavior, then the native tree lifecycle. The Host and UI behavior depends on correct identity, watch, containment, large-read, and error semantics; implementing UI first would hide rather than remove those dependencies.

## Artifact inventory

- `contract-matrix.json` — seven contract areas mapped to oracle citations, fixture IDs, target crates and target units.
- `fixtures/workspace-filewatch-fs-contract.fixtures.json` — 32 machine-readable behavioral fixtures with 102 validated oracle evidence citations.
- `validate_contract_surface.py` — self-contained compile-free validator. It validates every evidence quote against the oracle checkout and scans the Rust target surface.
- `validation-report.json` — report generated at this snapshot.

Run:

```sh
python3 rust/migration/vm3-support/workspace-filewatch-fs-contract/validate_contract_surface.py \
  --output rust/migration/vm3-support/workspace-filewatch-fs-contract/validation-report.json
```

Use `--no-fail` when the goal is to refresh a report despite known Rust gaps. Without `--no-fail`, the command currently exits nonzero because target surfaces are incomplete; that is the intended validation signal, not a script failure.

## Commands actually run here

- `python3 -m py_compile .../validate_contract_surface.py` — passed.
- `python3 .../validate_contract_surface.py --output .../validation-report.json --no-fail` — generated report; evidence validation passed, surface scan reported known gaps.

No Rust compilation, broad build, git mutation, or production-file edit was performed.
