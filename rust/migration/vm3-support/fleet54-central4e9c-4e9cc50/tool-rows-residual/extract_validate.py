#!/usr/bin/env python3
# Superseded compatibility wrapper: fleet54 exact extraction lives in validate_static.py.
import runpy, pathlib
runpy.run_path(str(pathlib.Path(__file__).with_name("validate_static.py")), run_name="__main__")
