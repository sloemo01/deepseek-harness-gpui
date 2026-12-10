# Session-lazy listener-slot reservation — oracle-verified spec

Design spec produced by the advisor session on 2026-12-10, answering how the
session-lazy tier of the on-demand loader reserves listener slots at boot and
binds them at wake. Implementation deferred until the asleep path and worker
recycling land. Oracle citations are vendor/cordis/src/events.ts and fiber.ts.

---

Part 1 of 3: ordering semantics and visibility (questions 1 and 2). Oracle lines are `vendor/cordis/src/events.ts` unless noted.

## 1. Oracle ordering

- **One array per event name**, on the root event service, shared by every context (line 131).
- **`on` appends; `prepend` inserts at the head** of that one array at that moment (268-271). A later `prepend` lands ahead of an earlier one. It affects nothing else.
- **So order is the time order of `ctx.on` calls**, not composition order as such. Rows normally apply in composition order, but a row waiting on `inject`, or calling `ctx.on` after an `await` inside `apply`, registers later than rows below it.
- **Each dispatch works on a filtered copy** (168-171). A listener added during a dispatch is not called in it.
- **The filter reads `hook.ctx`**, the registering context, unless the hook is `global` (170).
- **Errors:** `emit`, `bail`, `serial` and `waterfall` let a throw escape to the emitter and skip the remaining listeners (207-264). `parallel` runs all and throws an `AggregateError` (193-199).
- **Special case:** a non-global `internal/update` listener goes to a per-fiber list (139-145).

**Mapping to native.** The worker already copies this model: `lifecycleListeners` plus `registerEventListener` (`node_worker.rs:2909-2925`) and the same filtered copy in `resolveEventDispatch`. So the slot lives in the worker's array, not in the Rust plane. Three consequences:

- **A slot is a replayed registration.** Perform the recorded `on` at the row's boot turn with a stub callback. The array is then identical to an awake boot, and wake only swaps the callback in.
- **No worker, no array.** With worker recycling, a freshly spawned worker must process rows in boot order: real `apply` for rows that wake, stub registration for rows that stay asleep.
- **Registrations after an `await` have no fixed oracle position.** Record whether each `on` happened in the synchronous part of `apply`. For the late ones, the row's slot is the best available position; note it as a known difference.

Not checked: the order between listeners of Rust-native plugins and worker listeners for the same event. That is a separate existing question, not created by this design.

## 2. Visibility

- **`internal/listener` fires on every `ctx.on`**, as a `bail`, with the name, the listener function and the options, and `this` set to the registering context (306). A listener of it can return a value and take over the registration (307).
- **The oracle has no placeholder equivalent.** An observer would receive the stub function at boot, and nothing at wake.
- **Rule:** if any worker plugin listens to `internal/listener`, turn session-lazy off for that process and run those rows at boot. A plugin that hooks `internal/*` is already resident by the tier rule.
- **`internal/dispatch` observers** see dispatches, not registrations (165-167), so stubs are invisible to them.
- **Effect labels.** Each `on` is an effect labelled `ctx.on("name")` (309) and shows in the fiber's effect list. The stand-in entry should list the same labels.

---



---

Part 2 of 3: the gate and reentrancy (question 3).

## 3. Wake-before-event

**Where the gate lives.** Put it in the one host function every live session passes through, before the session object exists: the activation step behind create, resume, fork and resolve (`LiveAgentHost::activate_session` and the persistence create/resume it calls). Do not put it at the RPC layer, since prompt, fork, schedule firing, `resolveAgent` and remote resume all reach a session by different RPCs.

- The gate awaits one shared "session tier awake" future. It is single-flight, and free once completed.
- It must finish before the first event is appended, because plugins hook `session/created`, `agent/created` and the seq 0 events.
- "Fully applied" means `apply` returned and its pending async effects settled, the same point at which a recording is taken.
- Start the wake in the background once input is ready, so the gate usually finds it done.
- Rows wake in boot order.

**Reentrancy: listeners or `apply` bodies that emit while applying.**

In the oracle, an event emitted during a row's `apply` reaches only the listeners registered at that moment, which are the rows that applied earlier.

- **Stubs are no-ops until bound.** While row k wakes, later session-lazy rows are still stubs, so they receive nothing. That matches the oracle, where they had not registered yet.
- **Earlier rows are already bound**, so they receive it. That also matches.
- **The mismatch is resident rows below row k.** They are awake and would receive an event that in the oracle fired before they existed.
- **Rule:** have the guard record emits made during `apply`. A plugin that emits anything during `apply` is resident. Then no wake can emit, and the mismatch cannot occur.
- **Events arriving for a stub outside a wake.** The allow-list makes this impossible before the gate: session-scoped events cannot fire with no session. If one does, treat it as a bug and log it; do not queue.

**A related trap.** The gate blocks session creation on plugin code. An `apply` that never settles would block every session. See the timeout rule in part 3.

---

Part 3 of 3: wake failure and recording contents (questions 4 and 5).

## 4. Wake failure

**What the oracle does when `apply` throws** (`vendor/cordis/src/fiber.ts`):
- The error is logged and stored, and the fiber reports `FAILED` (604, 714-722).
- The fiber then unloads, which disposes everything it registered before the throw, listeners included (724-730, 742).
- It does not retry. A failed fiber recovers only through a config update (655-656, 812).
- Other plugins and later events are unaffected: the event proceeds without it.

**Lazy-era states:** `stubbed` → `waking` → `active` or `failed`.

On `failed`:
- Dispose whatever the partial `apply` registered, and remove all of the row's stubs. Events then proceed without it, as in the oracle.
- Do not turn the slot into a listener that throws. In the oracle a throw from an `emit` listener skips the listeners after it, which would break other plugins.
- Mark the entry failed with the same diagnostic text, emit the status change, and log it.
- Remove any tools or commands that were served from the recording.
- Discard the recording and run the row at boot from now on, so the next boot shows the failure at boot like the oracle.
- No retry in this process.
- Session creation continues.

Two differences from the oracle remain and should be written down: the row showed active from boot until first session, and its recorded tools were advertised during that time.

**Timeout.** The oracle waits for the loader with no limit. Do not continue without a plugin that is merely slow: a row hooking `approval/request`, `tools/pre-execute` or the `fs/*-intent` events is a policy hook, and skipping it weakens enforcement. Wait, and if a hard limit is reached, fail that session creation with a clear error.

## 5. What the recording carries per listener

- Event name. A symbol name cannot be recorded, so that plugin is resident.
- `prepend` and `global`.
- `on` or `once`.
- Ordinal across all of the plugin's `on` calls during `apply`, not per event name, so interleaved registrations replay in order.
- Whether it happened in the synchronous part of `apply` or after an `await`.
- Which context registered it. The filter reads `hook.ctx`, so a listener registered on a nested fiber, an isolated context or a preset scope needs that context rebuilt for the stub. Simplest rule: anything not registered on the row's own entry context makes the plugin resident.
- Whether it was disposed again before `apply` settled; if so, leave it out.

Per plugin, also record: whether it emitted during `apply`, and whether any `on` happened after `apply` settled.

**Binding at wake.** Match each real `ctx.on` to its stub by ordinal, and check name and options. The real call must not append a second hook or fire `internal/listener` again. On any mismatch (extra, missing or different), register normally, discard the recording, and run the row at boot next time.