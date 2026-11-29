# Exact validation commands

All timestamps UTC. Working artifacts were written only under the lane artifact directory. Candidate/oracle source reads used `git show <exact-commit>:<path>`; the mutable parent checkout was not used for candidate facts.

```sh
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/right-sidebar-panels-residual
cat /Users/devin/dsh-fleet60-runtime/build-manifest.json
ls -l /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
shasum -a 256 /Users/devin/dsh-fleet60-runtime/dsh /Users/devin/dsh-fleet60-runtime/dsh-gpui
python3 driver/static_validate.py
python3 driver/outer_run.py
# outer_run.py acquired mkdir lock /tmp/dsh60-runtime-lock, then ran:
python3 driver/runtime_validate_inner.py
python3 driver/postprocess_crops.py
python3 driver/quick_more_terminal_probe_inner.py
python3 driver/postprocess_quick_crops.py
python3 driver/build_observations.py
python3 driver/build_report.py
python3 driver/write_artifact_manifest.py
```

Runtime launch inside `runtime_validate_inner.py` / `quick_more_terminal_probe_inner.py` was exactly the manifest binary `/Users/devin/dsh-fleet60-runtime/dsh-gpui` with isolated `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, `DSH_DESKTOP_PROJECT_DIR`, and `DSH_DESKTOP_USER_DATA_DIR` under `/tmp`; `DSH_DESKTOP_HOST` was `/Users/devin/dsh-fleet60-runtime/dsh`. No cargo builds, test suites, dependency installs, product-source edits, commits, pushes, or PR operations were run.

Representative exact static commands are recorded in `logs/commands.log`, including:

```sh
git -C /Users/devin/repos/deepseek-harness-gpui show d6e23593aa48c69ef4e823a842eaddb61d2ad200:rust/apps/dsh-gpui/src/main.rs
git -C /Users/devin/repos/deepseek-harness-gpui show d6e23593aa48c69ef4e823a842eaddb61d2ad200:rust/apps/dsh-gpui/src/shortcuts.rs
git -C /Users/devin/repos/deepseek-harness-gpui show d6e23593aa48c69ef4e823a842eaddb61d2ad200:rust/crates/client/ui-sidebar-browser/src/units/u169b/webkit.rs
git -C /Users/devin/repos/deepseek-harness show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:packages/client/ui-sidebar-browser/src/client/index.ts
git -C /Users/devin/repos/deepseek-harness show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx
```
