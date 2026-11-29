# exact candidate 2af33fae601a4cfcadca2582fa313f4737286564 rust/crates/plan/plan-mode/src/units/u032b/README.md
# sha256 8ad3e731f837031bb7d48949973a702164afe301c5eba7aff02a4afb1d31b6a3

## lines 25-40
   25	
   26	The neighboring runtime crates are generated placeholders in this workspace, so this unit deliberately does not
   27	invent their public APIs. Integrators implement these narrow traits by delegating to the canonical lanes when they
   28	land:
   29	
   30	| Facade | Owning lane | Contract |
   31	| --- | --- | --- |
   32	| `PlanSessionFacade` | core `session` + `agent` + session projection | Supplies a unique session key, reads `PlanUnitState` for that session, reports the open-turn fold, durably appends `plan/mode`, injects notices into the session surface, and steers command-carried user messages. Append errors must propagate and must not clear pending state. |
   33	| `PlanReviewChannel` | `user-questions` | Sends the review request after adding caller agent identity and cancellation signal; maps `UserQuestionError` code `ASK_CANCELLED` to `UserQuestionFailure::Cancelled` and propagates all other failures. |
   34	| `TurnConcluder` | core tool executor | Invokes the execution context's `concludeTurn()` for a dismissed review. |
   35	| registration glue | commands/tools/system-prompt/session-projection lanes | Register `/plan`, `exit_plan_mode`, prompt sections, and `PLAN_PROJECTION_DEFINITION`; call `mark_projection_ready` only after projection registration completes, invoke `on_boundary` only for accepted in-turn pre-step decisions, and call `dispose` with the plugin fiber. |
   36	
   37	The TS `WeakMap<Session, ...>` is represented by `HashMap<PlanSessionKey, ...>`; facade implementations must use the
   38	stable unique session identity, not an arbitrary display name.
   39	
   40	## Validation
