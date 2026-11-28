# Static inspection evidence — memory-budget-validation

Baseline inspected read-only: `/Users/devin/dsh-main-7e08` at `7e08ea26f59d760bd27f63eba118d3a09d0a669a`.

## PS-001 composition evidence

`rust/apps/dsh/src/runtime_boot.rs` still makes the TypeScript/Node compatibility bridge part of the production desktop composition path:

- lines 225-232: `RuntimeLegacyResolver` exists expressly so unmigrated product plugins can run at the compatibility boundary.
- lines 437-445: only `@deepseek-ai/dsh-plugin-manager` and `@deepseek-ai/dsh-plugin-manager/tools` are registered as launcher-native factories in the application composition root.
- lines 446-451: all other product rows fall through to `RuntimeLegacyResolver`.
- lines 481-490: `boot_with(..., bridge(), ...)` passes the `NodeJsBridge` into profile activation.

Consequence for the memory budget: the desktop Host is not a pure native process at this baseline. Once the product boots, required product plugins are activated through a Node.js worker/legacy bridge. That is a structural RSS contributor and it also makes native-only base/light-use acceptance impossible to claim. This lane does not implement plugin-factory migration because that seam is centrally owned by vm4/vm5 implementation lanes.

## WTB-002 session-switch polling evidence

`rust/apps/dsh-gpui/src/main.rs` at the baseline:

- `install_session_runtime` is invoked for initial session creation and every workspace session selection.
- lines 288-330: every invocation awaits `reference.ready()` and then installs a detached 100 ms polling task.
- lines 303-320: the task exits only when updating the whole `ChatRuntime` entity fails (normally view/application destruction), not when that session is superseded.
- lines 292-299 and 311-315: neither the initial installation nor poll application checks whether the session is still current, so an older session can overwrite the active transcript after a switch.

This confirms WTB-002 in the current central baseline by direct source inspection. It is independent of the already pushed first-wave `vm3rem/memory-transcript-boundedness` work, whose diff is limited to transcript row projection in `rust/apps/dsh-gpui/src/main.rs` and `rust/crates/client/ui-chat/src/units/u115a/transcript.rs` and does not touch this polling/install lifetime.

## Adjacent boundedness evidence, not fixed in this lane

- `rust/crates/api/session-controller/src/units/u003/session.rs` has explicit page-window machinery (`PAGE_MESSAGES = 50`, `HISTORY_PAGE_OPTIONS.max_messages = 500`, and `buffer_older`).
- `rust/apps/dsh-gpui/src/remote.rs:893-897` implements `buffer_older` as a no-op shadow-buffer discard, with a comment that pages can be reread through `prepend`.
- Active-session growth/eviction policy is a central session-controller/projection seam. This lane did not invent a parallel architecture or duplicate first-wave transcript-row bounding.
