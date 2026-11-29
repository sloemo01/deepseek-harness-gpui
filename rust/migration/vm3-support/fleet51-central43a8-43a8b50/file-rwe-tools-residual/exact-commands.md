# Exact/representative commands used

Timestamps are UTC. All extraction was read-only.

```sh
# Exact source identity
cd /Users/devin/repos/deepseek-harness-gpui
git rev-parse 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0
cd /Users/devin/dsh-central-baea && git rev-parse HEAD
cd /Users/devin/repos/deepseek-harness && git rev-parse HEAD

# Binary freshness
shasum -a256 /Users/devin/dsh-fleet51-runtime/dsh /Users/devin/dsh-fleet51-runtime/dsh-gpui
stat -f '%N %m %z %SB' /Users/devin/dsh-fleet51-runtime/dsh /Users/devin/dsh-fleet51-runtime/dsh-gpui
cat /Users/devin/dsh-fleet51-runtime/build-manifest.json

# Exact-candidate static extraction (each output captured in candidate-rwe-excerpts.txt)
cd /Users/devin/repos/deepseek-harness-gpui
git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:rust/apps/dsh/src/desktop_remote.rs | nl -ba | sed -n '748,824p'
git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:rust/apps/web/src/backend.rs | nl -ba | sed -n '2460,2498p;2715,2765p'
git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:rust/apps/web/src/command_plane.rs | nl -ba | sed -n '870,930p'
git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:rust/apps/dsh/src/desktop.rs | nl -ba | sed -n '160,190p'
git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:rust/crates/core/tools/src/units/u022a/js_mirror.rs | nl -ba | sed -n '248,316p'
git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:rust/crates/cordis/src/js_bridge/mod.rs | nl -ba | sed -n '400,470p'
git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:rust/crates/cordis/src/js_bridge/node_worker.rs | nl -ba | sed -n '5888,5925p'

# Exact-candidate registration/dependency greps (captured in source-identity-and-registration.txt)
git grep -n -E 'native_fs_tool|FsTool::new|dsh_fs_tool_fs' 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0 -- rust/apps rust/crates/api
git grep -n 'dsh-fs-tool-fs\|dsh_fs_tool_fs' 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0 -- 'rust/**/Cargo.toml' 'rust/**/*.rs'
git grep -n 'prompt_section_captures' 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0 -- rust

# Oracle extraction (captured in oracle-rwe-excerpts.txt)
cd /Users/devin/repos/deepseek-harness
nl -ba packages/fs/tool-fs/src/read.ts | sed -n '1,260p'
nl -ba packages/fs/tool-fs/src/write.ts | sed -n '1,180p'
nl -ba packages/fs/tool-fs/src/edit.ts | sed -n '1,170p'
nl -ba packages/fs/tool-fs/src/read-render.ts | sed -n '1,235p'
nl -ba packages/fs/fs-observation-policy/src/index.ts | sed -n '1,95p'

# Serialized runtime launch/probe, with NVIDIA_NIM_API_KEY supplied only as a secret environment binding.
# Wrapper itself performs atomic mkdir /tmp/dsh51-runtime-lock, writes owner/pid, launches the driver,
# kills the process tree, and removes the lock.
/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/file-rwe-tools-residual/run_locked.sh

# Postmortem extraction and validation
python3 - <<'PY'
# (inline scripts in this session parsed runtime-events-first-run.jsonl and durable SQLite projection,
# wrote runtime-analysis.json and result.json, and verified result.json parses)
PY

# Cleanup
rm -rf /tmp/dsh51-rwe-cleanhome
# driver cleanup had already removed /tmp/dsh51-rwe-<runtime random root>; final check:
ls -d /tmp/dsh51-rwe-* 2>/dev/null || true
```

Key measured timestamps: binary verified 2026-11-29T09:26:24Z; lock acquired 2026-11-29T09:33:17Z; launch 2026-11-29T09:33:17Z; ready 2026-11-29T09:33:18Z; settled 2026-11-29T09:33:20Z; lock released 2026-11-29T09:33:22Z.
