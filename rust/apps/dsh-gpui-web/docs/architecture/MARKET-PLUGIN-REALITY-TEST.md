# Market plugin reality test — 2026-12-07

Empirical results from downloading real market plugins and running them in the
packaged DSH.app (dist profile, embedded node + npm closure 0.2.2-rc.5) on a
clean VM. Plugins installed from GitHub per market install commands.

## Verdict table

| plugin | mechanism | result |
|---|---|---|
| dsh-composer-expand 0.1.5 | `slots.inject("conversation.input.right")` — a real slot | WORKS natively after wiring the `conversation.input.left/right/activity/dock` seats: the Expand button renders in the composer row (78×24 px measured), Expand grows the composer to 70vh, Collapse restores it |
| dsh-status-rotator 0.38.0 | querySelector DOM patching of the web client (`[data-slot="conversation.composer.bar"]` etc.) | Cannot work natively by design — no DOM. Reported on its plugin page: "Unsupported in native app" badge plus the DOM-patching reason |
| dsh-whale-widget-bowl 0.5.0 | `webserver/index-inject` boot-HTML overlay | Unsupported hook — needs the injection bridge design (larger). Reported on its plugin page: "Unsupported in native app" badge plus the index-inject reason |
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

7. **Session-scoped tab titles blanked every plugin surface**: the runtime
   outlet rendered the `sidebar.right.pane.tab.title` mirror (a strict session
   slot) outside the Session scope. The resulting `SlotAssemblyError` aborted the
   whole outlet render, so every native plugin surface measured 0×0, including
   the composer seats with `composer-expand` already registered in `catalog()`.
   FIXED: titles render inside the shown Session's scope.
8. **SVG clip paths blanked in plugin surfaces (brand badge)**: the official
   `sidebar.brand.name` wordmark drew its "HARNESS" badge as a solid black bar
   once a Session opened. The runtime keeps the product UI and tab titles in
   `visibility:hidden` containers, and SVG `url(#id)` references resolve to the
   first element with that id in the document, the hidden copy. Its clip-path
   shapes inherit `hidden`, so the clip is empty and the clipped badge letters
   paint nothing. This affects any plugin whose SVG uses id-referenced clip
   paths, masks, or gradients. FIXED: hidden containers use `opacity:0` plus
   `inert` instead of `visibility:hidden`.
9. **Inline seat frames grew scrollbars (brand badge clipped)**: the brand name
   frame measured exactly 156×24, but the inline-flex surface root sat on the
   text baseline, so the line box's descender overflowed the frame height. The
   standalone web view then showed scrollbars, which took width and cut off the
   right end of the "HARNESS" badge. The page body also painted the theme's
   white background over the sidebar fill. FIXED: inline surface roots (brand
   name, composer rows, header utilities) align to the top, and standalone
   surface pages make `html` and `body` transparent.
10. **Hand-installed desktop plugins missing from the native Plugins page**: the
   desktop backend composed its own plugin management over a separate profile
   directory and answered `pluginManager.listBundles` from the
   composition-derived inventory (a fixed bundle order with `installed: false`
   everywhere). Packages the desktop profile declares never appeared, so neither
   their state nor a compatibility report could reach the user. FIXED: the
   backend honors `compose_plugin_manager: false`, so the booted profile's own
   plugin manager answers.

## Unsupported-mechanism reporting

The native plugin page scans each installed non-official package's JavaScript
(`node_modules/<name>`, depth 4, files up to 4 MiB, nested `node_modules`
skipped) once per name and version:

- DOM patching: a file uses `querySelector` together with a `[data-slot=`
  selector, so it patches Web client slot elements the native app never renders.
  Plugins querying only the hosted composer stand-ins (`dsh-composer-expand`)
  stay supported.
- Boot HTML injection: a file references `webserver/index-inject`.

A match adds an "Unsupported in native app" badge beside the version and a
reason line after the package's components, and logs a warning.

## Positive results

- Packaged DSH.app boots self-contained on a clean VM: host + node runtime +
  web serving, no checkout needed.
- Real model turn end-to-end with Command Code deepseek/deepseek-v4.1-flash:
  4s completion, telemetry, session persistence — reality test passed.
- Market plugins install cleanly into a profile when git-deps don't need
  prepare (3 of 5 tried).
