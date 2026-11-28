# Conversion-quality integrated delta

Status: **complete-with-gaps**  
Integrated baseline: `57a22bc1c9747bb065bf72aa8a7435697f503641` (`57a22bc1c9`)  
Pre-integration pipeline baseline: `4e26708c6bbcd74823115e1e50aa333a6556a00e`  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

## Bottom line

The old pipeline reports split cleanly into two kinds of evidence:

1. **Pipeline/source-extraction semantics remain valid.** `rust/tools` changed zero files from `4e26708c6` to `57a22bc1c9`, and `pipeline-ir-construct-coverage` explicitly reran its validation at the integrated head.
2. **Implementation-dependent pre-integration placeholder conclusions are often stale.** Broad principal scopes were filled during integration, but the integrated head now shows a different blocker: fine-grained unit compression and incomplete ownership traceability.

Exact integrated static counts:

- **662** manifest target-scope rows, **472** implementation units.
- **222/662 (33.53%)** rows are placeholder-only, covering **310,418/691,152 oracle LOC (44.91%)**.
- Principal `lanes.json` rows: **418/427 (97.89%)** substantive static, **0 placeholder-only**.
- Nonprincipal fine rows: **222/235 (94.47%)** placeholder-only, covering **94.19%** of nonprincipal oracle LOC.
- **430** rows are substantive static but unverified; **374** of those have inline test markers. No broad compile/test was run here.

## Required reading order

1. `integrated-delta-report.json` — machine-readable audit, report classifications, counts, samples, blockers.
2. `staleness-matrix.csv` — compact row-level classification with oracle/Rust evidence, severity, ownership, expected behavior, and validation oracle.
3. `revalidation-plan.md` — actionable ordered plan.
4. `integrated-head-static-scan.json` — raw static target-scope scan.
5. `scan_integrated_head.py` / `generate_delta_artifacts.py` — reproducible artifact generators.

## Critical caveats

- This is static validation support. It does **not** prove compilation or behavior.
- `substantive-static-unverified` means non-placeholder Rust exists; it is not parity.
- A placeholder-only unit can have some behavior compressed into a sibling. That does not clear the defect unless ownership metadata explicitly maps the oracle files to the implementing Rust files.
- Nehal-required agent presets, built-in plugins, models/providers, General settings, and Settings/More are all still incomplete or unvalidated at product runtime level.
