# V4 web shell oracle comparison

Date: 2026-09-29
Branch: `vm5-visual4/V4-web-shell-continuation`

This comparison uses the TypeScript/React oracle read-only from `/Users/devin/repos/deepseek-harness/packages` and the Rust/Leptos implementation in `rust/crates/client/web/src/browser_app.rs` plus `browser_shell.css`. It is static/host-independent evidence: no live browser screenshot is claimed because the central f02a/9f90 composition still lacks the complete browser backend composition and the terminal endpoint. Measurements below are exact source-derived comparisons, not visual approximations.

## Preview Notice acknowledgement path

| Surface | Oracle evidence | Rust evidence | Parity result |
| --- | --- | --- | --- |
| Hidden states | `WelcomeNotice.tsx:52` returns `null` while `idle`, `loading`, or `acknowledged` | `browser_app.rs:632-656`; visible only when `welcome_acknowledged == Some(false)` | matched |
| Durable write | `welcome-store.ts:68-85` calls `scope.set('welcomeNoticeVersion','2026-09-28.1')`, then derives/readbacks and reports failure when the acknowledgement is absent | `browser_settings.rs:8-61` plus `browser_app.rs` mutation/readback wiring writes `{ op:'set', path:['welcomeNoticeVersion'], value:'2026-09-28.1' }` through `settings/mutate`, then accepts only an exact-version readback in the returned namespace | matched client behavior |
| Namespace unavailable | `welcome-store.ts:100-105` marks error/unacknowledged | `browser_app.rs` `read_welcome_settings` plus `browser_settings.rs:13-37`; missing namespace makes `welcome_available=false` and `acknowledged=false` | matched |
| Retry error copy | `WelcomeNotice.tsx:64` renders localized `welcomeError` with `role="alert"` | `browser_app.rs:646-648`; same role and localized key | matched |
| Saving state | `WelcomeNotice.tsx:69` disables only while saving | `browser_app.rs:649` disables only while `welcome_saving` | matched |

Exact unary request produced by the Rust client for revision `N`:

```http
POST /api/settings/mutate HTTP/1.1
content-type: application/json

{
  "type": "client-request",
  "rpcId": "browser-<uuid>",
  "method": "settings/mutate",
  "payload": {
    "args": {
      "ns": "ui-settings-general",
      "ops": [{
        "op": "set",
        "path": ["welcomeNoticeVersion"],
        "value": "2026-09-28.1"
      }],
      "expectedRevision": N
    }
  }
}
```

The gateway contract confirms this exact envelope: `parse_client_request` requires `method` to equal the endpoint (`rust/crates/api/gateway/src/unary.rs:122-148`), and `parse_remote_call` requires exactly one object `args` field (`unary.rs:352+`). Dismissal is not inferred from HTTP success; success requires `result.value.value.welcomeNoticeVersion == '2026-09-28.1'`. If Host persistence does not retain that exact value, the Rust client now keeps the dialog open with the oracle error state instead of falsely dismissing it. Live request/response proof remains blocked by backend composition and is listed as unresolved.

## Preview Notice geometry and copy

| Metric/token/copy | Oracle source | Rust source | Result |
| --- | --- | --- | --- |
| Dialog width | `OnboardingModal.module.css:1-5`: `width: min(600px, 100%)`, max height 100%, padding 0 | `browser_shell.css:5751` | exact |
| Content layout/padding | `OnboardingModal.module.css:7-14`: column flex, min-height 0, 28px padding, overflow-y auto | `browser_shell.css:5752-5759` | exact |
| Title | `OnboardingModal.module.css:16-23`: margin 0, 20/28, weight 500, primary label token, no outline | `browser_shell.css:5760-5767` | exact |
| Body spacing | `OnboardingModal.module.css:25-27`: 8px top | `browser_shell.css:5768` | exact |
| Mobile padding | `OnboardingModal.module.css:29-33`: 24px below 560px | `browser_shell.css:5800-5802` | exact |
| Paragraph split | `WelcomeNotice.tsx:57-63`: `t('welcomeBody').split('\n\n')` | `browser_app.rs:644` | exact |
| English body/title/continue/error | locale-owned oracle copy | `shell_copy.json:606+` | exact copied strings for English; localized keys exist for supported shell locales |

## Frame geometry and width persistence

| Metric/behavior | Oracle source | Rust source | Result |
| --- | --- | --- | --- |
| Center minimum | `columns.ts:11`: 400 | `browser_app.rs:rightbar_track`, 400.0 | exact |
| Sidebar min/max/default/collapsed | `columns.ts:13-19`: 264/420/280/56 | `browser_app.rs:148-151` | exact |
| Drawer and auto-collapse breakpoints | `columns.ts:21-25`: 768/1024 | `browser_app.rs:152-153` and resize logic | exact constants and narrow override semantics implemented |
| Sidebar drag clamp | `stores.ts:103-106`; `columns.ts:40-42` rounds then clamps | `browser_geometry.rs:17-19` and mousemove drag handler | exact numeric behavior |
| Rightbar min/max/default | `columns.ts:27-31`: 300 / 70% / first-open 45% | `browser_app.rs:154-156` | exact constants |
| Rightbar first-open preference | `stores.ts:129-135`: `rightbar ??= max(300, round(viewport * .45))` | click handler now initializes `rightbar_width` before opening; drag preserves it across close/reopen | matched |
| Right track removal | `columns.ts:55-63`: remove/shrink right track before center drops below 400 | `browser_geometry.rs:29-43` | exact numeric track solve |
| Drag interaction | `AppFrame.tsx:66-124`: pointer capture and rAF-throttled pointer deltas | `browser_app.rs` uses window mousemove/mouseup without pointer capture/rAF | behaviorally incomplete |

## Right sidebar / terminal panel

| Surface | Oracle evidence | Rust evidence | Result |
| --- | --- | --- | --- |
| Multiple rectangles/panels | Oracle is a dockkit composition with tabs/panes/floating panels | `browser_app.rs:659-717`; terminal/browser/tools tabs and pane rectangles added | partial structural parity, not full dockkit parity |
| Right panel geometry | `SidebarRight` occupies frame-right panel with token surfaces and strip | `browser_shell.css:5812+` implements right-anchored absolute panel, 36px strip, hairline border | partial exact geometry |
| Terminal endpoint failure | Oracle terminal controller exposes unary `terminal/shells(agentId)` | `browser_app.rs:564-586` probes that endpoint and keeps failure inside terminal pane (`Failed(String)` capped at 512 chars) | correct bounded unavailable behavior; no blank rectangle/global disconnect |
| Empty shells | Successful shell discovery with no open terminal means terminal pane is empty rather than showing a fake shell | `browser_app.rs:570-583` | correct empty state |

## Remaining known mismatches

1. Session rows/statuses/context menus/pin/archive/rename/search are not yet wired in the Leptos browser shell. The repository already has a detailed native navigation projection in `rust/crates/client/web/src/navigation.rs`, but this lane has not yet connected it to `browser_app.rs`.
2. Active conversation switches `data-phase` from `hero` to `active` and moves the composer out of the hero card, but the transcript area is still a bounded empty surface; prompt events are not yet projected.
3. Menu portal collision/typeahead/submenu behavior is not complete.
4. Composer catalog layout is preserved from the existing shell but has not been fully compared control-by-control.
5. Directory picker path editor/two-pane navigation/hidden/open-cancel/new-folder behavior is not complete.
6. Right sidebar is not yet a full oracle dockkit clone: no drag-reorder tabs, floating panes, per-session layout persistence, or exact panel occupancy model.
8. Live browser screenshots and exact live `settings/mutate` / `terminal/shells` request-response captures are blocked until the backend composition lane exposes the endpoints; this file deliberately does not claim live proof.
