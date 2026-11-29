#!/usr/bin/env python3
"""Render final lane evidence files from static-matrix.json."""
import json
from datetime import datetime, timezone
from pathlib import Path

ART = Path(__file__).resolve().parent
matrix = json.loads((ART / "static-matrix.json").read_text())
now = datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")
manifest_log = (ART / "manifest-poll.log").read_text() if (ART / "manifest-poll.log").exists() else ""
manifest_present = (ART / "build-manifest.json").exists()

def rel_rows(status):
    return [row for row in matrix["checks"] if row["status"] == status]

fail_rows = rel_rows("fail")
pass_rows = rel_rows("pass")

lines = []
lines.append("# composer-icons-geometry validation evidence")
lines.append("")
lines.append(f"- Lane: `composer-icons-geometry`")
lines.append(f"- Central commit under validation: `{matrix['central_commit']}`")
lines.append(f"- TypeScript oracle commit: `{matrix['oracle_commit']}` (`origin/master`, clean checkout)")
lines.append(f"- Rust parent checkout HEAD during validation: `57a22bc1c9747bb065bf72aa8a7435697f503641`; it was **not** switched. Every Rust comparison read the exact central commit object `{matrix['central_commit']}`.")
lines.append(f"- Evidence generated: `{now}`")
lines.append("- Validation mode: static mechanical source comparison plus oracle visual reference. No product source was edited; no commits/pushes/PRs; no cargo build or broad test suite was run.")
lines.append("")
lines.append("## Runtime freshness / screenshot status")
lines.append("")
lines.append("The fleet runtime manifest was absent at every poll completed before this report, so no fresh `dsh-gpui` binary was launched and no Rust screenshot is claimed as evidence for the central commit. The UI lock was never acquired because this lane did not drive the GUI.")
lines.append("")
lines.append("```text")
lines.append(manifest_log.strip() or "no poll log present")
lines.append("```")
lines.append("")
if manifest_present:
    lines.append("A manifest appeared before finalization; inspect `build-manifest.json` in this directory.")
else:
    lines.append("No `/Users/devin/dsh-fleet40-runtime/build-manifest.json` existed at the final poll. Consequently `binary_built_at`, launch timestamps, and Rust screenshot timestamps are empty rather than stale.")
lines.append("")
lines.append("An oracle screenshot is included as `oracle-hero-composer-4b399c39.png` (1440×900). Its visible title/version badge reads `0.2.3-alpha.2+4b399c9`, matching oracle commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; it was copied from the sibling hero geometry lane's capture at 2026-11-28 19:42:17 local time and its SHA-256 is recorded beside it. It corroborates the blue/info send-button treatment and default hero geometry, but the pass/fail verdicts below are grounded in the mechanical source comparison.")
lines.append("")
lines.append("## Pass/fail matrix")
lines.append("")
lines.append("| status | check | oracle reference | Rust reference | finding |")
lines.append("|---|---|---|---|---|")
for row in matrix["checks"]:
    finding = row["rust_observed"] if row["status"] == "fail" else row["impact"]
    lines.append(f"| {row['status'].upper()} | `{row['id']}` | `{row['oracle_ref']}` | `{row['rust_ref']}` | {finding} |")
lines.append("")
lines.append(f"Totals: {len(pass_rows)} pass, {len(fail_rows)} fail/defect.")
lines.append("")
lines.append("## Defect reproduction notes")
lines.append("")
for index, row in enumerate(fail_rows, 1):
    lines.append(f"### D{index}: {row['id']}")
    lines.append("")
    lines.append(f"- Oracle expectation: {row['oracle_expected']}")
    lines.append(f"- Rust observation: {row['rust_observed']}")
    lines.append(f"- User-visible impact: {row['impact']}")
    lines.append(f"- Reproduction: {row['reproduction']}")
    lines.append(f"- Oracle reference: `{row['oracle_ref']}`")
    lines.append(f"- Rust reference: `{row['rust_ref']}`")
    lines.append("")
lines.append("## Additional residuals not counted")
lines.append("")
lines.append("- Tooltip parity was not counted in the defect total: oracle plus/send/stop controls use delayed portal tooltips (`InputBar.tsx:508-520,548-594`), while the Rust circular button hides its label in a hidden child (`input_bar.rs:664`) and no tooltip behavior was found in this static pass.")
lines.append("- The Rust card uses an explicit 0.5px border (`input_bar.rs:816-819`) whereas the oracle uses layout-free elevation stroke/border 0 (`InputBar.module.css:64-72`). This was not counted because GPUI border-box behavior needs runtime measurement.")
lines.append("- Runtime screenshots and pixel measurements remain required once the builder lane publishes a manifest for the exact central commit.")
lines.append("")
lines.append("## Exact source extraction and comparison commands")
lines.append("")
lines.append("```sh")
lines.extend([
    "git -C /Users/devin/repos/deepseek-harness rev-parse HEAD",
    "git -C /Users/devin/repos/deepseek-harness-gpui rev-parse origin/gpui-rust-rewrite",
    "git -C /Users/devin/repos/deepseek-harness show HEAD:packages/client/ui-conversation/src/client/skeleton/InputBar.tsx | nl -ba",
    "git -C /Users/devin/repos/deepseek-harness show HEAD:packages/client/ui-conversation/src/client/skeleton/InputBar.module.css | nl -ba",
    "git -C /Users/devin/repos/deepseek-harness show HEAD:packages/client/ui-conversation/src/client/skeleton/ConversationRoot.module.css | nl -ba",
    "git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs | nl -ba",
    "git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:rust/crates/client/ui-core/src/layout/metrics.rs | nl -ba",
    "git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:rust/crates/client/ui-core/src/theme/palette.rs | nl -ba",
    "git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:rust/crates/ui-prelude/src/composer_view.rs | nl -ba",
    "python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/composer-icons-geometry/static_compare.py",
])
lines.append("```")
lines.append("")
lines.append("Full numbered source extracts are the `oracle-*.txt` and `rust-*.txt` files in this artifact directory. The mechanical matrix is `static-matrix.json`; its sanity extraction flags all passed (see `static_compare.log`).")

(ART / "evidence.md").write_text("\n".join(lines) + "\n")

result = {
    "lane": "composer-icons-geometry",
    "status": "fail",
    "central_commit": matrix["central_commit"],
    "oracle_commit": matrix["oracle_commit"],
    "generated_at": now,
    "artifact_dir": str(ART),
    "comparison_mode": "static mechanical exact-git-object comparison; runtime blocked/unavailable because fleet manifest absent",
    "binary_built_at": "",
    "binary_sha256": "",
    "binary_mtime": "",
    "launch_timestamp": "",
    "rust_screenshot_timestamp": "",
    "oracle_screenshot": {
        "path": str(ART / "oracle-hero-composer-4b399c39.png"),
        "sha256_file": str(ART / "oracle-hero-composer-4b399c39.png.sha256"),
        "source": "sibling hero-session-list-geometry lane capture; visible build metadata matches oracle commit 4b399c39",
        "source_mtime_local": "2026-11-28 19:42:17",
    },
    "defect_count": len(fail_rows),
    "pass_count": len(pass_rows),
    "matrix_file": str(ART / "static-matrix.json"),
    "evidence_file": str(ART / "evidence.md"),
    "manifest_present": manifest_present,
    "manifest_poll_log": manifest_log.strip().splitlines(),
    "defects": fail_rows,
    "passes": pass_rows,
    "no_product_source_edits": True,
    "no_cargo_build_by_this_lane": True,
    "ui_lock_used": False,
}
(ART / "result.json").write_text(json.dumps(result, indent=2) + "\n")
print(json.dumps({"status": "fail", "defect_count": len(fail_rows), "evidence": str(ART / "evidence.md")}, indent=2))
