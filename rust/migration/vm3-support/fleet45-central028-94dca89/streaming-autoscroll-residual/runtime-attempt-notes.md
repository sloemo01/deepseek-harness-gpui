# Runtime attempt notes — streaming-autoscroll-residual

No `dsh`, `dsh-gpui`, or app process was launched by this lane because the serialized runtime lock never became available to this lane during the validation window.

A lane-local acquisition wrapper using atomic `mkdir /tmp/dsh45-runtime-lock` waited in the background. It never stole or removed another lane's lock. It was terminated at `2026-11-29T06:14:34Z` after static oracle comparison had already produced decisive fail evidence and the shared lock had been owned by another fleet45 lane at every sample. The wrapper had not acquired the lock and had not started any child app process; process `9326` was gone after termination.

Observed owner samples, copied from exact command output timestamps:

- `2026-11-29T06:07:10Z`: `lane=memory-base-light pid=13468 acquired=2026-11-29T06:06:38Z`
- `2026-11-29T06:08:53Z`: same memory owner still present
- `2026-11-29T06:10:42Z`: `lane=sync-session-multiclient-residual pid=4795 acquired=2026-11-29T06:10:02Z`
- `2026-11-29T06:11:10Z`: `lane=right-sidebar-start-cards-residual pid=13688 acquired=2026-11-29T06:11:03Z`
- `2026-11-29T06:12:03Z`: `lane=settings-chat-effects-popovers pid=17447 acquired=2026-11-29T06:11:57Z`
- `2026-11-29T06:12:42Z`: `lane=file-rwe-tools-residual pid=36768 acquired_at=2026-11-29T06:12:19Z`
- `2026-11-29T06:14:34Z`: `lane=tool-rows-residual pid=36164 acquired=2026-11-29T06:12:59.135621Z`

Because there was no launch, there are no screenshots, no launch time, and no runtime behavioral claims. The binary was hash-verified before the attempted serialized launch (`binary-verification.txt`); the exact binary was never substituted with an older one.

The lane did verify that the organization NVIDIA endpoint was reachable without writing the secret anywhere: `nvidia-probe.txt` records HTTP 200 at `2026-11-29T06:14:49Z`. This does not overcome the serialized-lock blocker and is not app runtime evidence.

Exact-candidate static source additionally shows why a deterministic local mock remains impossible without changing product source: `rust/apps/web/src/backend.rs:3130-3133` unconditionally composes `TurnCompositionServices::nvidia_nim_with_api_key_resolver(...)`; see `rust-backend-hardcoded-model-adapter.txt`. This matches the fleet44 runtime blocker and is unchanged at 94dca89.
