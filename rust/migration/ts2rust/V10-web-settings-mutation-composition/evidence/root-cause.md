# V10 root cause: browser settings were read-only shell data

Base audited: `79f9f666bd07bdb561e93df4d15481bf9028ec9e` (tree-identical retarget of `32d8902bccb40ea8e27aa8feb2c7bedb4a56f841`).

## Finding

The Rust/WASM browser host did not compose the migrated settings feature surface. At startup `browser_app.rs` called `settings/describe` directly and copied only three effective values (`ui-theme`, `ui-chat.performanceUsage`, and `locale.preference`) into shell signals. There was no mounted Settings trigger/dialog, no object-shaped mutation path, no mutation pending state, no revision fence owned by the browser client, and no readback validation. Composer submission always wrote `"mode":"queue"`, so even a manually edited `ui-conversation.busyEnter` value could not affect visible behavior.

The backend was not the blocker. `rust/apps/web/src/backend.rs` already exposes revision-checked `settings/update`, `settings/replace`, and path-based `settings/mutate`, returns the authoritative namespace readback, persists the document, publishes `settings/document-updated`, and routes `session/prompt` `steer` to live steering. `dsh-client-ui-core` already owns the exact chat/theme/locale/composer rules.

## Implemented repair

1. `webclient/settings.rs` now owns canonical object-shaped `settings/mutate` writes. Writes are bounded, serialized FIFO per controller, fenced with the newest accepted namespace revision unless the caller supplies a stricter revision, validated against the returned object readback, installed into the bounded describe mirror, and recovered with `settings/describe` after refusals or invalid readbacks.
2. `browser_app.rs` now composes those controller writes with ui-core types rather than duplicating enum/business behavior in the shell. It mounts the Settings launcher/dialog and the General rows represented by migrated feature logic: language, appearance, work details, collapse timing, folded replies, performance/usage, busy Enter, font sizes, and font families.
3. Accepted write readbacks and recovery describes are adopted through one typed host-settings adoption path. Theme custom properties, document language, transcript presentation attributes, performance/usage display, and composer busy-Enter state all derive from the same authoritative mirror.
4. `session/prompt` now resolves `queue`/`steer` through `resolve_submit_mode` from ui-core. Plain Enter and the primary Send button use the configured behavior while running; Ctrl/Cmd+Enter uses the accelerated opposite behavior; non-running or non-steer-capable submission remains queue.
5. The Settings shell reproduces the oracle's sidebar connection pill beside the trigger: connecting is held visible for at least 800 ms, successful recovery is confirmed for 2 seconds, disconnected exposes a reconnect action, and row controls are disabled while their exact field write is pending or the document is read-only.

## Bounds

The implementation does not retain unbounded UI state. Settings describe remains capped by the pre-existing 64-namespace/1 MiB budgets; each mutation value is capped at 64 KiB; a controller retains at most 64 pending write jobs; mutation batches are limited to 32 path operations and 32 non-empty path segments. Transcript/settings/catalog streaming ownership and budgets from the base lane were not changed.
