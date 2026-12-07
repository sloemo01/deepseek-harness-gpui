# Market plugin reality test — 2026-12-07

Empirical results from downloading real market plugins and running them in the
packaged DSH.app (dist profile, embedded node + npm closure 0.2.2-rc.5) on a
clean VM. Plugins installed from GitHub per market install commands.

## Verdict table

| plugin | mechanism | result |
|---|---|---|
| dsh-composer-expand 0.1.5 | `slots.inject("conversation.input.right")` — a real slot | Not rendered: native wires only `conversation.input.overlay` (+ plan in dock). FIXABLE — wire the composer/input slot family |
| dsh-status-rotator 0.38.0 | querySelector DOM patching of the web client (`[data-slot="conversation.composer.bar"]` etc.) | Cannot work natively by design — no DOM. Must be reported unsupported with reason |
| dsh-whale-widget-bowl 0.5.0 | `webserver/index-inject` boot-HTML overlay | Unsupported hook — needs the injection bridge design (larger) |
| dsh-pin-window 1.0.0 | Windows title-bar pin via win32 | Wrong platform; also host-side endpoints absent |

## Migration bugs found

1. **Provider config profile mismatch (FIXED in test setup, needs product fix)**:
   the desktop host boots the `desktop` profile, but docs/CLI habits target `web`.
   `profiles/desktop/cordis.patch.yml` is where provider config must live for the
   native app; with it in `web` only, the composer shows "No models available".
2. **CLI refuses desktop installs**: `dsh plugin --profile desktop add ...` fails
   with "profile desktop is managed exclusively by the Electron application" —
   market CLI install instructions cannot reach the desktop app at all.
3. **Fresh-home first boot fails silently**: a home without the profile template
   (package.json/pnpm-workspace.yaml/cordis.yml) never spawns the host; no
   user-facing error. First boot should materialize the template.
4. **pnpm git-dep prepare blocking**: some market plugins (dsh-spotlight,
   dsh-zh-ui) fail install with ERR_PNPM_GIT_DEP_PREPARE_NOT_ALLOWED.
5. **Baked compile-time checkout path**: bare `dsh` binary falls back to
   `env!("CARGO_MANIFEST_DIR")` ancestors for install discovery — breaks anywhere
   but the build machine. Packaged app works because the launch script sets
   DSH_RUNTIME_DIR; dev/binary-only use does not.
6. **npm closure `latest` is a moving target**: build-dsh-app.sh defaults
   DSH_NPM_CLOSURE_VERSION=latest — the dmg is not reproducible, and closure
   0.2.2-rc.5 vs binary 0.2.3-alpha.2 are mismatched.

## Positive results

- Packaged DSH.app boots self-contained on a clean VM: host + node runtime +
  web serving, no checkout needed.
- Real model turn end-to-end with Command Code deepseek/deepseek-v4.1-flash:
  4s completion, telemetry, session persistence — reality test passed.
- Market plugins install cleanly into a profile when git-deps don't need
  prepare (3 of 5 tried).
