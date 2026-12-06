# Native launch plugin cohort

The cohort adds these packages to the canonical frozen store's Desktop profile:

| Package | Version | Source | Coverage |
| --- | --- | --- | --- |
| `dsh-our-free-model` | 3.0.0 | `git+https://github.com/ebony-vinyl/dsh-our-free-model.git#04976f4ca43f419f740f2da75305075c494c531f` | Provider/model |
| `huashu-design` | 3.5.0 | `git+https://github.com/alchaincyf/huashu-design.git#40db3790f842e0cba5898127e7f5b18c558b31aa` | Design/content-generation skill |
| `@fixture/live-client` | 0.0.1 | `apps/web/tests/fixtures/plugins/fixture-live-client` | Deterministic client slot contributions |

Run from `rust/`, with Node, pnpm, Python 3.10+, and access to GitHub and
the configured package registry:

```sh
cargo build --release --locked -p dsh -p dsh-gpui-web \
  --features dsh-gpui-web/agentation --bin dsh --bin dsh-native

tools=apps/dsh-gpui-web/tools
store="$HOME/repos/dsh-wk/.env/reference/store"
cohort="$HOME/dsh-plugin-cohort"
session=session-fa18a59c-0c5b-4145-9d05-ad4944e64a7f
python3 "$tools/setup-plugin-cohort.py" --host target/release/dsh \
  --fixture-store "$store" --output "$cohort"

python3 "$tools/launch-bench.py" --release --host supervised --runs 10 --rss \
  --fixture-store "$store" --fixture-session "$session" --jsonl "$HOME/baseline.jsonl"
python3 "$tools/launch-bench.py" --release --host supervised --runs 10 --rss \
  --plugin-cohort "$cohort" --fixture-session "$session" --jsonl "$HOME/cohort.jsonl"
```

Use a new output directory and run the benchmarks sequentially on an idle
macOS machine. Cold measurements invoke `sudo -n /usr/sbin/purge`.

Both fixture workloads require `shell.live` (first presented scene with an
open sidebar containing reconciled Host session rows), `input.ready`, and
`content.live` (first rendered transcript rows for the opened session).
The first frame alone is not an acceptance signal. Add `--cold` to the
release cohort command with a new JSONL path to check only cold acceptance.
All runs must emit all three marks, and each p90 must be strictly below its
limit: 557 ms for `input.ready`, 605 ms for `content.live`, and 557 ms for
`shell.live`. The shell limit is a proxy; there is no separate measured
opencode-rune sidebar timing. Beating these limits alone does not establish
a large margin. All cold marks are measured from spawn, not from a click.

`warm-gate.py` also requires `shell.live` in every run and reports its
launch-to-sidebar median and p90 without a separate warm time limit. It
retains the 250 ms composer and 300 ms click-to-content median limits.

Setup copies the store without its credential files. It uses an isolated
backend profile to search a local format-1 Marketplace index, checks the Git
specs, and installs those specs and the local `file:` fixture through
`pluginManager/installBundle`. The installer writes to the backend management
profile, not the Desktop loader's profile. The script therefore copies the
installed packages and selects the bundles in the copied Desktop profile,
without overwriting existing dependencies. This is a benchmark fixture, not a
profile for subsequent package-manager operations. A fixture-only overlay
points the huashu-design skill provider at the copied Desktop package directory:
the plugin's relative Node resolution does not find its package from the Rust
Host's skill-provider module.

The script restarts the Desktop Host on the resulting profile, checks its
activation log, and records the versions and sources in `plugin-cohort.json`.
This confirms Host activation, not rendering or interaction of Web-only plugin
UI. RSS is a point-in-time measurement at the end of the observation window
(five seconds by default). Host-tree RSS sums the client's descendants and
can double-count shared pages; it is not physical footprint.

## Installed-plugin count control

`setup-plugin-count.py` creates a new private store from the same frozen
source for each count. Each synthetic package is an installed, enabled Desktop
bundle with an empty Cordis patch and no client entry. This isolates the cost
of installed bundle discovery and composition from JS activation and visible
UI. A visible Tier-1 cohort is a separate treatment; neither this control nor
the marketplace cohort measures it.

From `rust/`, with the same release pair for all runs:

```sh
py=/opt/homebrew/bin/python3.12
tools=apps/dsh-gpui-web/tools
# Set store to the frozen source and out to an existing private output directory.
for n in 0 50; do
  "$py" "$tools/setup-plugin-count.py" --fixture-store "$store" \
    --output "$out/count-$n" --plugin-count "$n"
done
# Use new JSONL paths. Repeat the 0 control and alternate cohort order.
for n in 0 50; do
  env -u DSH_PLUGIN_TREE "$py" "$tools/launch-bench.py" --release --host supervised \
    --runs 10 --rss --observe-seconds 8 --plugin-cohort "$out/count-$n" \
    --plugin-count "$n" --jsonl "$out/home-$n-first.jsonl"
done
```

Run the same comparison separately with `--fixture-session` for the frozen
session. Record the exact build SHA and per-mode median, p90 and sample count.
Use repeated 0-vs-0 blocks to establish the run-to-run band for each mark and
mode before comparing 0 against 50. If the band is too wide to decide, report
the comparison as inconclusive rather than treating it as a pass.
