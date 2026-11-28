# V12 browser interactive transcript controls — oracle comparison

## Exact TypeScript source references

| Surface | Oracle source | Mechanically derived Rust surface |
| --- | --- | --- |
| Remote Events stream | `packages/api/gateway/src/stream-protocol.ts` (`$events`, `$events/result`, `{args:{}}`, ready/emit/waterfall/cancel frames) | `rust/crates/client/ui-core/src/interaction.rs` (`parse_remote_event_downlink`, result/rejection builders); `rust/crates/client/web/src/browser_app.rs` (`spawn_remote_event_listener`) |
| Waterfall result lifecycle | `packages/api/gateway/src/client/remote-events.ts` | bounded pending interactions plus unary `$events/result` posts in `browser_app.rs` |
| ApprovalCard | `packages/client/ui-approval/src/client/ApprovalCard.tsx` | `approval_keyboard_effect`, `ApprovalKeyboardEvent`, `ApprovalDecision` in `interaction.rs`; Leptos `BrowserApprovalCard` in `browser_app.rs` |
| ApprovalPanel production behavior | `packages/client/ui-approval/src/client/ApprovalPanel.tsx` | allow-once/reject only, escalation fallback title, call-id correlation metadata, disabled state while answer is in flight |
| Question types/wire shape | `packages/interaction/user-questions/src/types.ts` | `QuestionItem`, `QuestionOption`, structured batch encoder in `interaction.rs` |
| QuestionComposer | `packages/client/ui-user-questions/src/client/QuestionComposer.tsx` | initial recommended selections, choose/edit/skip transitions, answer encoding, Enter/Shift+Enter/IME sentinel, pager/actions, hide-vs-cancel close behavior |
| PlanReview narrowing/panel | `packages/client/ui-user-questions/src/client/contract/slots.ts`; `PlanReviewPanel.tsx` | `plan_review_of`; Leptos `BrowserPlanReviewCard` with discuss/approve actions |
| Question reply | `packages/client/ui-user-questions/src/client/question-reply.ts`; `QuestionReplyView.tsx` | `question_reply_pairs` / `question_reply_values`; `question-reply` transcript surface and right-aligned `<dl>` rendering |
| PlanCard | `packages/client/ui-plan/src/client/plan.ts`; `PlanCard.tsx` | plan-review intent and plan markdown extraction are implemented; transcript PlanCard/document preview remains partial (see gaps) |
| Typed errors/max tokens | `packages/client/ui-chat/src/client/chat/MessageItem.tsx` | typed `turn-error` and `turn-max-tokens` rows with warning/error state and locale-owned titles/hints |
| Retry recovery | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx`; `input/hub.ts` | `browser_retryable_failure` + composer primary `input.continue` path in `browser_app.rs` |

## Behavior matrix

| Oracle behavior | Browser Rust status |
| --- | --- |
| Open exactly one logical `$events` stream with payload `{args:{}}` | Implemented over `/api/remote.mux` logical streams; reconnects after stream failure |
| First ready frame supplies client id before posting results | Implemented |
| Malformed frames are rejected rather than partially interpreted | Implemented in neutral parser |
| Cancel frame removes a pending interaction without posting a late result | Implemented |
| Stream generation loss aborts local answerers | Implemented by clearing pending interactions and client id before reconnect |
| Pending interactions bounded | Implemented (`MAX_PENDING_INTERACTIONS = 16`) |
| Approval Enter/Escape keyboard answer | Implemented through exact pure predicate ordering |
| Approval ignores editable targets, activation targets, modifiers, repeat, composition/keyCode 229 | Pure predicate implemented; DOM adapter supplies editable/activation/native-composing/repeat/keyCode facts |
| Approval buttons disable during submission and re-enable when result delivery fails | Implemented |
| Production approval panel has no Always affordance | Implemented (no `onAlways` production caller in oracle) |
| Approval displayReason markdown/text/plain localized object | Implemented with safe Leptos Markdown (no raw HTML) |
| Single/multi-select question transitions | Implemented |
| Custom answer clears single-select selection; single-select option clears custom answer | Implemented |
| Skip clears selection/custom and encodes `selected: []` | Implemented |
| Batch answer strips custom whitespace and suppresses selected for single-select custom answers | Implemented |
| Enter continues; Shift+Enter and IME composition do not | Implemented |
| Plan-review narrowing (one question, detail, single-select, <=2 options, approve label match) | Implemented exactly in neutral logic |
| Plan review Discuss hides tool-call-backed cards and cancels non-call cards; Approve submits selected approve label | Implemented |
| Question close hides call-backed cards, cancels unkeyed cards | Implemented |
| Question replies render structured Q&A, skipped fallback, raw fallback for malformed JSON | Implemented (copy/time action not yet complete) |
| Max-token warning row exact title/hint | Implemented |
| Typed turn error row title/body | Partially implemented; current browser event projection carries message but not the complete typed failure taxonomy |
| Retry primary Continue generating eligibility and click | Implemented approximation: idle session, empty draft, no pending interaction, recent typed failure/max-token; host queue/history/subagent/phase facts are not yet projected |
| PlanCard click opens document preview | Not implemented; right sidebar currently has no document preview seam |

## Locale ownership

Interactive copy uses the generated locale catalog (`approval:*`, `question:*`, `chat:*`, `conversation:*`, `common:*`). No approval/question/plan copy was added to `shell_copy.json`, and no hardcoded product copy is intended in the DOM. Two internal validation feedback strings in the first wasm adapter implementation are English placeholders and are listed as a parity gap below.

## Safety/CSP

All markdown is rendered through the existing neutral parser and Leptos `Markdown` adapter. No `innerHTML`, raw HTML interpretation, or string HTML interpolation was introduced. Transcript/control state is bounded: pending interactions are capped at 16 and the existing transcript projection budget is unchanged.

## Honest remaining gaps

1. Timed questions do not yet consume the remote `remote.userQuestions.attachWait` projection, so server-derived deadlines, continued-after-timeout RPC answering, and exact countdown freeze semantics are incomplete. The local countdown state machine exists, but no deadline feed reaches it yet.
2. The question composer is functional but not pixel-complete: oracle long-text expansion, minimize/maximize controls, recommended badges, exact pager chevrons, countdown controls/status, tooltip/copy affordances, and full error-copy keys remain incomplete.
3. The DOM keyboard adapter does not yet track the oracle's compositionstart/compositionend sticky state; it does consume `isComposing` and keyCode 229.
4. Question tool rows do not yet expose the exact reopen affordance for hidden call-backed cards.
5. Plan transcript cards are not yet exact `PlanCard` rows and do not open a right-sidebar document preview because the browser shell lacks that preview seam.
6. `turn/error` currently displays the generic turn-error title because the browser transcript projection does not retain the complete typed failure object needed for `ACCOUNT_SIGNED_OUT`/`INTERRUPTED` and auth/quota title-message mapping.
7. Retry eligibility lacks the object-layer continuation failure sequence, queue, history-open, subagent, and input-phase facts. It is deliberately conservative but is not yet exact.
8. User-question `intent.kind = "approval"` falls through the generic flow; no production oracle special renderer for that intent was found.
9. Runtime browser evidence was not captured in this pass.
