"""Goal 10.5 client-half parity harness scaffold.

The package normalizes oracle/native probe output, redacts JSON/log artifacts,
compares structural slot evidence, and records capture-plane provenance.  It
contains no application drivers and never marks a parity row passed.
"""

from .comparator import PASS_POLICY, compare_evidence, compare_files, format_markdown
from .layout import artifact_layout, create_row_layout, init_run, slugify
from .normalize import normalize_evidence, normalize_native, normalize_oracle
from .provenance import VISUAL_AUTHORITY_POLICY, WKWEBVIEW_CAVEAT
from .redact import redact_file, redact_json, redact_string
from .schema import validate_document, validate_evidence, validate_report, validate_scenario_catalog

__version__ = "0.1.0-scaffold"

__all__ = [
    "PASS_POLICY",
    "VISUAL_AUTHORITY_POLICY",
    "WKWEBVIEW_CAVEAT",
    "artifact_layout",
    "compare_evidence",
    "compare_files",
    "create_row_layout",
    "format_markdown",
    "init_run",
    "normalize_evidence",
    "normalize_native",
    "normalize_oracle",
    "redact_file",
    "redact_json",
    "redact_string",
    "slugify",
    "validate_document",
    "validate_evidence",
    "validate_report",
    "validate_scenario_catalog",
]
