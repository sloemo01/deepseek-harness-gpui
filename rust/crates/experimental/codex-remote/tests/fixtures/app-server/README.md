# Codex app-server JSON schemas (subset)

From [openai/codex](https://github.com/openai/codex) at commit `806d9732c974bc8a51b8317c1bd8985544fe627c`
(`codex-rs/app-server-protocol/schema/json`), Apache License 2.0, with prose stripped. Only the answers,
notifications and requests a phone gets from DSH are kept. `src/bridge_tests.rs` checks against them that a phone can
decode everything DSH sends it.
