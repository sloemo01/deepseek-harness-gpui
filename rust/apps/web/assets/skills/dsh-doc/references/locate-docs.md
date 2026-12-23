# Locate documentation and sources

Answer for the running installation, not an unrelated checkout in the current working directory. Keep lookups read-only and cite the files and version used.

Decide first which question it is:

- **The application itself**, such as its window, menus, settings pages, files, speed or how it is built: read `references/native-app.md`. The documentation bundled with the packages describes the original application's window, not this one's.
- **The plugin system**, such as a plugin, service, event, tool, preset or configuration key: use the bundled packages below.

## Identify the installation

Print only the needed variables: `printf '%s\n' "$DSH_PROFILE" "$DSH_INSTALL_DIR" "$DSH_NODE_EXECUTABLE"`. In the macOS application `DSH_PROFILE` is `desktop`, and `DSH_INSTALL_DIR` is the `@deepseek-ai/dsh` package directory inside the application bundle. `DSH_PROFILE_DIR` holds the user's profile and added plugins, not the installation. Standard and Creator are agent modes, not installation layouts.

When `cordis_inspect` is available, its Host `Runtime` provider's `getVersion` returns the running DSH version. Otherwise verify that `DSH_INSTALL_DIR/package.json` names `@deepseek-ai/dsh` and use its `version`. It is the version of the plugin packages, which plugins are checked against; it is not a version of the Rust code. Copies of `@deepseek-ai/dsh` under the profile's `node_modules` may be stale. If a variable is missing, use the loaded skill's location or an inspected package directory, and report what remains unlocated. Do not change the profile to obtain tools.

## Read the bundled packages

The bundle holds ordinary files, so the read, grep and glob tools work on them.

- `DSH_INSTALL_DIR/docs/user/index.md`: user documentation of the original application. Use it for how a feature behaves; check where it appears in this application against `references/native-app.md`.
- `DSH_INSTALL_DIR/docs/`: plugin architecture, events, services and configuration.
- `DSH_INSTALL_DIR/docs/upgrade-guide/README.md`: the index of this version's upgrade guides.
- A package's directory: its `README.md`, then the owning file under `src/` when present; `lib/` contains built code. A configuration-only bundle may instead expose its patch files.

With Inspect available, `Config.listConfigs` filtered by `name` lists mounted entries; querying an `entry` supplies `packageDir`. Otherwise resolve a package from the installation:

```sh
"$DSH_NODE_EXECUTABLE" -e "console.log(require('node:path').dirname(require.resolve(process.argv[1] + '/package.json', { paths: [process.env.DSH_INSTALL_DIR] })))" @deepseek-ai/dsh-tool-bash
```

Do not resolve from the shell's cwd, a Node from `PATH` or a global npm prefix. A package unavailable from this anchor may be a user-added plugin.

A package's source shows the plugin API and, for a package that runs as JavaScript, its behavior. DSH has Rust versions of some packages; for those the source describes the intended behavior, and the Rust code decides.

## Source checkout

The runtime context names DSH's source checkout when there is one. DSH's own code is in its `rust` folder; start with `rust/AGENTS.md`. The checkout can differ from the running application, so say which of the two an answer comes from. The top-level `packages` and `docs` folders hold the original's source for the same packages the application bundles.

## Bounded lookup

Read one file at a time and search only a narrow known directory. Do not scan or dump whole package trees. Use the file-read tool's offsets for larger files. Read the upgrade index before selecting guides as `references/upgrading.md` describes. If a file is missing, state that limitation rather than substituting another version's documentation or source.
