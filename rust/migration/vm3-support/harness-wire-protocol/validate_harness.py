#!/usr/bin/env python3
"""Run the wire-protocol harness validation with this repository's fixed read-only roots."""

from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))

import wire_protocol_harness  # noqa: E402


if __name__ == "__main__":
    raise SystemExit(wire_protocol_harness.main(["validate"]))
