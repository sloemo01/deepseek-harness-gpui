# Runtime validation plan (prepared before binary availability)

- Verify `/Users/devin/dsh-fleet40-runtime/build-manifest.json` central_commit, binary path, built_at, sha256 and mtime before launch.
- Serialize GUI driving through `mkdir /tmp/dsh40-ui-lock`; remove it in all exits.
- Launch `dsh-gpui` with isolated `DSH_DESKTOP_INSTANCE_DIR=/tmp/dsh40-streaming-autoscroll-instance`, isolated workspace `/tmp/dsh40-streaming-autoscroll-workspace`, and `NVIDIA_NIM_API_KEY` bound only to the process environment.
- Record launch timestamp; capture initial screenshot and window bounds.
- Submit prompt 1 asking for many numbered lines, capture early/mid streaming screenshots.
- Scroll upward during streaming, capture release state; continue streaming and observe whether new rows/chunks force bottom.
- Scroll back to the floor manually, capture repin; after completion submit prompt 2 and capture whether the second response streams below the first and remains tail-owned.
- Compare visual rows/controls with oracle behavior; exact static oracle references are already extracted.
