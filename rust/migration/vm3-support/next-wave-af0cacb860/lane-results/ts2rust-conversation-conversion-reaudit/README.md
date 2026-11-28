# TS2RUST conversation conversion re-audit

Baseline Rust commit: `af0cacb8601f8c28673c0b7deee0ba4a57e9cebc` (`/Users/devin/dsh-main-af0c`)  
Oracle commit: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`/Users/devin/repos/deepseek-harness`)  
Fix branch: `vm3rem4/ts2rust-conversation-conversion-reaudit` at `148d5707aaed3a332fc1ba5baf0317a785938b6f`

## Result

- TS2RUST-FE4A6A311B-006 remains user-visible: stats pill Rust code exists but is orphan code; the production GPUI composer has no reference or dock entries.
- TS2RUST-FE4A6A311B-007 is partially remediated in the orphan adapter (bounded virtualization exists) but remains user-visible: production has no integrated turn rail. The adapter still misplaces the rail and never dispatches focus state.
- TS2RUST-FE4A6A311B-010 remains confirmed: u115a/u116b assistant implementations are 92.9773% line-similar and duplicate 9 function names; u115a hand-rolls workspace-path logic instead of using the canonical utility.
- A pipeline/tooling defect was fixed locally in commit `148d5707aaed3a332fc1ba5baf0317a785938b6f`: `ts2rust-extract.mjs` now fails before writing IR when TypeScript parse diagnostics exist.

Artifacts: `audit-report.json`, `reference-scan.json`, `validation.log`, `fix-commit.patch`.
No cargo target was created; validation was static plus focused Node extractor executions.
