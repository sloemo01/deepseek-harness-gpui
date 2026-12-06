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
