"""Command-line interface for the client-half parity scaffold.

Every subcommand is file/layout manipulation only.  The CLI deliberately has
no driver command and never launches the oracle, native app, browser, or
`screencapture`.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

from .comparator import compare_files, format_markdown
from .layout import artifact_layout, create_row_layout, init_run
from .normalize import normalize_evidence
from .provenance import WKWEBVIEW_CAVEAT
from .redact import redact_file
from .schema import SchemaError, validate_document


def _read_json(path: str) -> dict[str, Any]:
    with open(path, encoding="utf-8") as handle:
        value = json.load(handle)
    if not isinstance(value, dict):
        raise ValueError(f"{path} does not contain a JSON object")
    return value


def _write_json(path: str, value: Any) -> None:
    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def _scenario_options(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--scenario-id")
    parser.add_argument("--row-id")
    parser.add_argument("--plugin-repo")
    parser.add_argument("--plugin-package")
    parser.add_argument("--client-load-mode")


def _scenario_kwargs(args: argparse.Namespace) -> dict[str, Any]:
    return {
        "scenario_id": args.scenario_id,
        "row_id": args.row_id,
        "plugin_repo": args.plugin_repo,
        "plugin_package": args.plugin_package,
        "client_load_mode": args.client_load_mode,
    }


def cmd_normalize(args: argparse.Namespace) -> int:
    raw = _read_json(args.input)
    document = normalize_evidence(raw, args.side, **_scenario_kwargs(args))
    _write_json(args.output, document)
    print(f"normalized {args.side} evidence -> {args.output}")
    return 0


def cmd_compare(args: argparse.Namespace) -> int:
    report = compare_files(args.oracle, args.native)
    _write_json(args.output, report)
    if args.markdown:
        Path(args.markdown).parent.mkdir(parents=True, exist_ok=True)
        Path(args.markdown).write_text(format_markdown(report), encoding="utf-8")
    print(f"comparison report -> {args.output} ({report['overall_verdict']})")
    return 0


def cmd_redact(args: argparse.Namespace) -> int:
    kind = redact_file(args.input, args.output)
    print(f"redacted {kind} -> {args.output}")
    return 0


def cmd_validate(args: argparse.Namespace) -> int:
    document = _read_json(args.input)
    schema = validate_document(document)
    print(f"valid {schema}: {args.input}")
    return 0


def cmd_init_run(args: argparse.Namespace) -> int:
    rows = args.row or []
    result = init_run(args.root, args.run_id, rows)
    print(f"initialized planned-not-run manifest -> {result['manifest']}")
    return 0


def cmd_layout(args: argparse.Namespace) -> int:
    paths = create_row_layout(args.root, args.run_id, args.row_id, args.scenario_id) if args.create else artifact_layout(args.root, args.run_id, args.row_id, args.scenario_id)
    print(json.dumps({key: str(value) for key, value in paths.items()}, indent=2, sort_keys=True))
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="client-half-parity",
        description="Goal 10.5 client-half parity artifact normalizer/comparator scaffold",
        epilog=WKWEBVIEW_CAVEAT + " This CLI never launches an app or claims that a row passes.",
    )
    parser.set_defaults(func=None)
    sub = parser.add_subparsers(dest="command")

    normalize = sub.add_parser("normalize", help="normalize oracle/native driver JSON into canonical redacted evidence")
    normalize.add_argument("side", choices=("oracle", "native"))
    normalize.add_argument("input")
    normalize.add_argument("output")
    _scenario_options(normalize)
    normalize.set_defaults(func=cmd_normalize)

    compare = sub.add_parser("compare", help="compare two canonical evidence documents")
    compare.add_argument("oracle")
    compare.add_argument("native")
    compare.add_argument("output")
    compare.add_argument("--markdown", help="optional human-review Markdown output path")
    compare.set_defaults(func=cmd_compare)

    redact = sub.add_parser("redact", help="redact a JSON artifact or UTF-8 text log")
    redact.add_argument("input")
    redact.add_argument("output")
    redact.set_defaults(func=cmd_redact)

    validate = sub.add_parser("validate", help="validate a canonical evidence, report, or scenario-catalog document")
    validate.add_argument("input")
    validate.set_defaults(func=cmd_validate)

    init = sub.add_parser("init-run", help="create a planned-not-run artifact manifest and directories")
    init.add_argument("root")
    init.add_argument("run_id")
    init.add_argument("--row", action="append", help="planned row id; repeatable")
    init.set_defaults(func=cmd_init_run)

    layout = sub.add_parser("layout", help="print (or create with --create) the artifact layout for one row/scenario")
    layout.add_argument("root")
    layout.add_argument("run_id")
    layout.add_argument("row_id")
    layout.add_argument("scenario_id")
    layout.add_argument("--create", action="store_true")
    layout.set_defaults(func=cmd_layout)
    return parser


def main(argv: Any = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.func is None:
        parser.print_help()
        return 2
    try:
        return int(args.func(args))
    except (OSError, ValueError, SchemaError) as error:
        print(f"client-half-parity: error: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
