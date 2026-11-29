# Runtime probe plan

1. Verify `/Users/devin/dsh-fleet40-runtime/build-manifest.json` has central commit `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`; verify SHA-256, size, and mtime for `bin/dsh` and `bin/dsh-gpui` before launch (`binary-verification.json`).
2. Serialize all GUI driving through `mkdir /tmp/dsh40-ui-lock`; write this lane's owner only after acquiring the directory; never delete another lane's lock.
3. Launch the manifest `dsh-gpui` with `DSH_HOME=/tmp/dsh40-thinking-dshhome`, `DSH_DESKTOP_INSTANCE_DIR=/tmp/dsh40-thinking-instance`, `DSH_DESKTOP_USER_DATA_DIR=/tmp/dsh40-thinking-user-data`, `HOME=/tmp/dsh40-thinking-home`, `DSH_WORKSPACE=/tmp/dsh40-thinking-workspace`, and cwd `/tmp/dsh40-thinking-workspace`.
4. The DSH home contains one small text-only seeded v3 session derived from the oracle `seeded-history` fixture. The normalized request/header line is omitted because snapshot token strings are not valid durable tool schemas; transcript row display does not require it. IDs are replaced with local UUID-like test identities.
5. Capture the session list, open the seeded session, capture collapsed Think rows and the completed-turn footer, click Think and the footer, capture state transitions, and compare with oracle snapshots/source.
6. Record launch and each screenshot timestamp in `runtime/timestamps.log`; retain stdout/stderr logs. Do not copy isolated homes, backend state, or binaries into the artifact directory.
7. Kill the GPUI process, release the lock, and remove temporary runtime state after validation.
