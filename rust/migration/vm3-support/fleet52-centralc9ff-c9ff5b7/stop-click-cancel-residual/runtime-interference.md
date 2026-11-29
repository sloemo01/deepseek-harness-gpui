# Runtime serialization interference log

- 2026-11-29T10:05:01Z: no-queue validator verified exact binaries and began waiting for `/tmp/dsh52-runtime-lock`.
- 2026-11-29T10:06:24.377553Z: no-queue validator acquired the lock as pid 68807 and launched exact candidate `dsh-gpui` pid 85173.
- 2026-11-29T10:06:49.081719Z: backend reported Ready.
- 2026-11-29T10:06:51.087619Z: validator aborted before GUI driving because the lock owner file no longer contained its pid. At that time the visible owner was `lane=memory-base-light pid=61369 acquired=2026-11-29T10:06:44Z`.
- The validator did not delete or steal another lane's lock; it killed only its own process tree and skipped release because it was not the owner. This first no-queue attempt is invalid runtime evidence and is retained only as interference evidence.
- 2026-11-29T10:06:58Z: queue validator started and entered the same non-stealing mkdir wait.
- 2026-11-29T10:09:28.988023Z through 10:10:06.705322Z: queue validator completed one clean serialized NVIDIA-backed run. That run is retained under `nim-run1-nonstreaming/` because the model had not produced visible assistant output before the click; it is useful negative control evidence but insufficient for the lane's live-streaming requirement.
- 2026-11-29T10:12:55Z: validators were rerun with a lane-local deterministic OpenAI-compatible streaming fixture configured on `127.0.0.1:49352`. Exact run evidence shows the c9ff desktop backend still routed primary and title requests to its built-in `nvidia-nim` route (`request/header` in the session excerpts), and `mock-server.log` contains only server-start lines. Treat the mock as an inert validation input, not as evidence; the successful streaming evidence below is real NVIDIA-backed streaming.
