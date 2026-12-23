# Goal 12.2 — worker crash recovery

Probe method: packaged app (`tools/vm-harness/g10` base profile, sound-notify installed), SIGKILL
the node worker process after `activation settled`, then navigate Settings in the replay and watch
`ps` plus the host log for 45 s.

## Measured before the fix

| behavior | evidence |
|---|---|
| Host process survives the kill; no wedge | GUI alive through a 45 s watch in every run |
| In-flight bridge calls fail fast, no hang | log: `config-editor: JS bridge transport error: node worker exited during inspect` |
| New worker spawns on demand | fresh `runtime/bin/node … worker-*.mjs` pid 0.1 s after the kill |
| Authorization flows withdrawn | log: `plugin worker exited: withdrawing its authorization flows flows=1` |
| Activations in the dead worker | **nothing marked them failed/inactive** — the loader projection kept showing dead entries as live, and nothing re-activated them in the replacement worker (zero reactivation activity in 45 s of idle watch) |

The transport layer was already sound: write failure or reader death retires the worker, pending
calls error instead of hanging, and the next `call_worker` spawns a fresh worker. The gap was purely
the activation lifecycle: the mirror never learned the activations were gone.

## Fix

`WorkerCrashMarker` (rust/apps/dsh/src/runtime_boot.rs): a `JsHostServiceHandler` registered on the
node bridge after activation settles, holding every `ActivationKind::Legacy` activation id. On
`worker_exited` it calls `LoaderService::mark_failure` for each — `fiber_live=false` plus an honest
failure diagnostic ("plugin worker crashed; the activation's registrations are gone. Reload the
profile to reactivate it."), the exact mirror surface the client renders. Uses the loader service's
public API only; no vendor/loader change. `worker_exited` may fire twice for one death (the
end-of-stream and write-error paths both report it, documented in node_worker.rs); the marking is
idempotent.

## Packaged proof after the fix

- Log at kill+0 s: `WARN dsh::runtime_boot: plugin worker exited: bridge activations marked failed
  in the loader projection entries=63`.
- The Settings window opened by the replay after the kill renders fully and stays interactive
  (frames/009-after.png in the probe home): the host is not wedged and host-side settings describe
  keeps serving.
- The client runtime in the webview keeps capturing probe payloads post-kill (171 registrations,
  22 configForms namespaces — host-side surfaces unaffected).
- Authorization flows withdrawn as before.

Not in scope, by design: re-activating dead plugins inside the replacement worker (the on-demand
loader lifecycle owns wake/rewake), and retracting mirrored tool registrations — invocations of a
dead activation's callbacks already fail fast at the transport because the fresh worker does not
know the callback.
