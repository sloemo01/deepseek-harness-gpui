# rc.4 plugin surface gate

From `rust/`, using the workspace's locked offline Cargo environment and Node on PATH:

```sh
cargo test --locked --offline -p dsh-cordis --test plugin_surface
```

The integration target is intentional: `cargo test --lib` alone does **not** run it. The default test needs neither the original install nor a running host. It compares today's native evidence to the checked-in original contract, not to an old native snapshot. `known-gaps.txt` lists exact reviewed differences, one sorted row per gap. Any new gap fails, and fixing one requires removing the stale exception in the same change. `-- --show-output` also shows the full list on a successful run. Set `DSH_PARITY_STRICT=1` to fail on **any** gap, including reviewed ones. A green default run means no regression, not parity.

## Evidence

- `host/` and `client/`: the published Cordis catalogs. Compare service names, method vs property names, remote wire names, event names and declared modes. These are declarations, not proof of implementation. Overloads with the same name collapse; signatures and behavior are not compared.
- `runtime/service`, `runtime/member`, `runtime/property`: the real Node bridge in a synthetic native scope. The probe supplies service names and selected provider markers, **without starting legacy JavaScript owners**. It inspects member descriptors rather than trusting a truthy proxy, and does not invoke the inspected operations or getters. Data-only providers, dynamic proxies and services supplied by a legacy plugin may therefore appear as gaps. This is not the earlier running-app inventory: neither the gap list nor its complement tells you which services a configured app would expose. The probe does not verify profile activation, provider availability or method behavior.
- `runtime/event` and `runtime/remote`: independent source evidence for host event production and remote wiring, not end-to-end delivery or dispatch. `session/event` checks the persisted event vocabulary separately. Client declarations do not imply a working renderer.
- `route/`: original web registrations vs native route evidence, including the HTTP verb or upgrade. A wildcard row is a distinct obligation, never evidence for an individual endpoint.

Nine page calls of rc.4 are gaps on purpose: `execHostOption/{clearSelection,setSelection,state}` and the worktree calls of `forgePanel`. The packages of 0.4.0-rc.2 no longer have them. Its own pages call `execHostOption/createWorkspace` and `worktreeUi` instead, which the app answers.

A gap means the specified evidence was not found, not necessarily that no implementation exists. Each channel is checked separately: a catalog gap cannot hide a worker regression. Review omissions against source and retain focused behavior tests.

## Reviewing changes

Set `DSH_RC4_STAGE` to the absolute stage **root** containing `node_modules/@deepseek-ai/`. The test reads the original packages again and requires exact agreement with `oracle.txt` and `routes.txt`. A bad path, wrong runner/session version or changed set fails; the stage never silently falls back to the snapshots. The generated runner catalogs and session vocabulary also have source pins in `oracle.rs`: changed formatting can otherwise hide a new entry from the parser. To refresh, review those source changes and the extraction logic before updating any source pin. Check additions and removals against the original packages, then update the sorted snapshots (LF, final newline) and their SHA-256 pins in `mod.rs` (`shasum -a 256 oracle.txt routes.txt` here). Rerun with the stage set to verify the result. Do not derive either snapshot from DSH.

For an independent gap review, redirect this diagnostic's stdout to a temporary file outside the checkout:

```sh
cargo test --locked --offline -p dsh-cordis --test plugin_surface -- --ignored --exact plugin_surface::capture_plugin_surface_gaps --nocapture
```

Read the rows between `BEGIN_PLUGIN_SURFACE_GAPS` and `END_PLUGIN_SURFACE_GAPS`. No test writes either snapshot or the exception list. Do not pipe this result into `known-gaps.txt`; review and explain any proposed exceptions first.
