"""Goal 10.6 Session wire-parity harness scaffold.

The package compares already-captured oracle and native Session wire traffic. It
intentionally contains no host startup, app launcher, downloader, or process
control integration.
"""

CAPTURE_FORMAT = "dsh.session-wire-capture/v1"
SCENARIO_FORMAT = "dsh.session-parity.scenario/v1"
REPORT_FORMAT = "dsh.session-parity.report/v1"
PROOF_MANIFEST_FORMAT = "dsh.session-proof-manifest/v1"

__all__ = [
    "CAPTURE_FORMAT",
    "SCENARIO_FORMAT",
    "REPORT_FORMAT",
    "PROOF_MANIFEST_FORMAT",
]
