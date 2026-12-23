# Checkpoint behaviour proof — packaged crash recovery

Measured: 2026-12-08 08:55–08:59 VM-local
Repository: `sloemo01/deepseek-harness-gpui`
Branch: `claude/inspiring-dirac-t3bb9n`
Measured code head: `ece3c43b93ce54c0699ca2ba66de5ec6d20c2092`
Binary SHA-256 in both packaged test apps: `2d9f4762a602b28e2b0c780ca2470c363981da79b9e718c86109113466f4797b`

The test homes were the owner-isolated copies `/Users/devin/dsh-test/devin-cs` (the claude-style/full-client shape of `native-cs`) and `/Users/devin/dsh-test/devin-stock` (the stock shape of `native-stock`). No plugin code was changed for this measurement.

## Method

For each home:

1. Rebuilt the release `dsh-native`, copied that exact binary into the home's `DSH.app`, signed the local bundle ad hoc, and launched it.
2. Started a new session and sent a foreground shell prompt ending in a unique marker:
   - native-cs copy: `checkpoint-cs-kill1`
   - native-stock copy: `checkpoint-stock-kill2`
3. Waited until the decoded `session.v4.jsonl.zstd` plaintext reached the bash `job/registered` record for `sleep 30 && printf <marker>`, then killed the packaged `dsh-native` process and its Node worker.
4. Relaunched the same packaged home and opened the interrupted session.
5. Decoded the session log again and compared it with the pre-kill plaintext.

In both runs the pre-kill plaintext had 21 records: the header plus events through sequence 19. Sequence 18 was the bash `tool/call`; sequence 19 was `job/registered`; no result for that call was present. The bash arguments contained no `run_in_background` override.

## Results

| home | session | pre-kill plaintext | exact prefix after resume | appended on resume | matching user messages | visible state |
|---|---|---|---|---|---:|---|
| native-cs copy | `session-b9df6de6-fae6-4d94-a611-36f5b58d1d8f` | 21 records, SHA-256 `018120dceb00427ab68a870aaa71ba3405c06e237fd3ce625ee81e6ae43b8615` | yes | seq20 interrupted `tool/result` (`TOOL_OUTCOME_UNKNOWN`), seq21 `step/end`, seq22 interrupted `turn/end` | 1 | Stopped |
| native-stock copy | `session-8099bf0d-b1d7-439e-90d1-ff57e4b5102e` | 21 records, SHA-256 `9065071625058bb1cf98f69ba6dccc1047da31de31c21159717408ad758bf723` | yes | seq20 interrupted `tool/result` (`TOOL_OUTCOME_UNKNOWN`), seq21 `step/end`, seq22 interrupted `turn/end` | 1 | Stopped |

The post-resume plaintext in both runs was the exact pre-kill plaintext plus only the three recovery records above. No pre-kill message was lost, and the user message carrying the marker occurred exactly once. The packaged UI rendered the prompt once, marked the turn `Stopped`, and showed the interrupted tool result.

Machine-readable evidence:

- [`checkpoint-proof/native-cs-proof.json`](checkpoint-proof/native-cs-proof.json)
- [`checkpoint-proof/native-stock-proof.json`](checkpoint-proof/native-stock-proof.json)

Packaged-app post-resume evidence:

![native-cs interrupted session after packaged relaunch](checkpoint-proof/native-cs-postresume.png)

![native-stock interrupted session after packaged relaunch](checkpoint-proof/native-stock-postresume.png)

## Verdict

PASS. No product-code fix was needed for this behaviour. Recovery does not silently continue the killed side-effecting tool call; it records `TOOL_OUTCOME_UNKNOWN` and closes the turn as interrupted, which is the correct conservative behaviour.
