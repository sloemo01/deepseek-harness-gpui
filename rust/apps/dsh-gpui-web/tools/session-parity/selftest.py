#!/usr/bin/env python3
"""Run the goal-10.6 Session wire-parity fixture self-test."""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from session_parity.cli import main

raise SystemExit(main(["selftest"]))
