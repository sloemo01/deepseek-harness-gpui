#!/usr/bin/env python3
"""Diff two UI spec dumps (oracle vs clone) mechanically.

Matches elements by normalized text content and reports numeric differences in
geometry and computed style — no human eyeballing. Exit code 1 if any mismatch
exceeds tolerance, so it can gate CI/fleet validation.

Usage: diff-ui-specs.py oracle.json clone.json [--tol-px 2] [--report out.md]
       [--region all|surface|shell|header|chrome] [--strict]

Region segregation: spec rows carry a `region` tag (shell = sidebar/navigation
chrome, header = top bar, surface = actual surface content). Shell and header
content is dominated by backend STATE (session/workspace inventories) that no
capture pair can reproduce — it is noise, not a style defect. The report splits
deltas into surface deltas (real findings) vs shell/header noise, and the exit
code is nonzero only when real findings exist. --strict restores the old
behavior (any delta fails). --region filters rows before matching entirely.
"""
import json
import re
import sys

HASH_PREFIX = re.compile(r"\b[A-Za-z0-9_-]{4,10}_([A-Za-z][A-Za-z0-9-]*)\b")
ANIM_PROPS = {"animationName", "animation", "transitionProperty"}


def _strip_hash(m):
    prefix, name = m.group(0)[: -len(m.group(1)) - 1], m.group(1)
    # only strip when the prefix looks like a CSS-module hash (contains a digit);
    # plain names like fade_in are left untouched
    return name if any(c.isdigit() for c in prefix) else m.group(0)


def norm_hash(value):
    """Strip CSS-module hash prefixes: Gf1jrG_wide-in -> wide-in (hash noise, never a delta)."""
    if not isinstance(value, str):
        return value
    return HASH_PREFIX.sub(_strip_hash, value)


def norm(text):
    return " ".join((text or "").split())[:80].lower()


def load(path):
    with open(path) as f:
        return json.load(f)


def style_number(value):
    if not isinstance(value, str) or not value.endswith("px"):
        return None
    try:
        return float(value[:-2])
    except ValueError:
        return None


def compare_rows(oracle_row, clone_row, tol):
    deltas = []
    for key in ("x", "y", "w", "h"):
        ov, cv = oracle_row["rect"].get(key), clone_row["rect"].get(key)
        if ov is not None and cv is not None and abs(ov - cv) > tol:
            deltas.append((f"rect.{key}", ov, cv, abs(ov - cv)))
    for prop in sorted(set(oracle_row["style"]) | set(clone_row["style"])):
        ov = oracle_row["style"].get(prop)
        cv = clone_row["style"].get(prop)
        if prop in ANIM_PROPS or "imation" in prop or "transition" in prop.lower():
            ov, cv = norm_hash(ov), norm_hash(cv)
        if ov == cv:
            continue
        on, cn = style_number(ov or ""), style_number(cv or "")
        if on is not None and cn is not None:
            if abs(on - cn) > tol:
                deltas.append((prop, ov, cv, abs(on - cn)))
        elif prop in ("fontFamily",):
            continue  # font stacks serialize differently; compare family presence manually
        else:
            deltas.append((prop, ov, cv, None))
    return deltas


def main():
    oracle_path, clone_path = sys.argv[1], sys.argv[2]
    tol = 2.0
    report_path = None
    min_x = None
    region = "all"
    strict = False
    args = sys.argv[3:]
    for i, a in enumerate(args):
        if a == "--tol-px" and i + 1 < len(args):
            tol = float(args[i + 1])
        if a == "--report" and i + 1 < len(args):
            report_path = args[i + 1]
        if a == "--min-x" and i + 1 < len(args):
            min_x = float(args[i + 1])
        if a == "--region" and i + 1 < len(args):
            region = args[i + 1]
        if a == "--strict":
            strict = True
    oracle = load(oracle_path)
    clone = load(clone_path)
    if min_x is not None:
        # Positional fallback for specs captured before region tagging existed.
        for spec in (oracle, clone):
            spec["elements"] = [
                row for row in spec["elements"]
                if row["rect"]["x"] + row["rect"]["w"] / 2 >= min_x
            ]
    if region != "all":
        def region_match(row):
            r = row.get("region", "unknown")
            if region == "chrome":
                return r in ("shell", "header")
            return r == region
        for spec in (oracle, clone):
            spec["elements"] = [row for row in spec["elements"] if region_match(row)]
    # identity key: normalized text. Duplicate texts (sidebar session titles,
    # nav labels repeated in page headings) resolve to the positionally nearest
    # oracle row so cross-context collisions do not fabricate geometry deltas.
    oracle_texts = {}
    for row in oracle["elements"]:
        t = norm(row.get("text"))
        if t:
            oracle_texts.setdefault(t, []).append(row)
    matched, missing, diffs = 0, 0, []
    oracle_matched_ids = set()
    for row in clone["elements"]:
        t = norm(row.get("text"))
        if not t:
            continue
        row_region = row.get("region", "unknown")
        candidates = oracle_texts.get(t)
        if not candidates:
            missing += 1
            diffs.append({"text": t, "issue": "missing-in-oracle-or-unmatched", "clone_rect": row["rect"], "region": row_region})
            continue
        if len(candidates) == 1:
            oracle_row = candidates[0]
        else:
            cx, cy = row["rect"]["x"], row["rect"]["y"]
            oracle_row = min(
                candidates,
                key=lambda r: abs(r["rect"]["x"] - cx) + abs(r["rect"]["y"] - cy),
            )
        matched += 1
        oracle_matched_ids.add(id(oracle_row))
        for prop, ov, cv, mag in compare_rows(oracle_row, row, tol):
            diffs.append({"text": t, "prop": prop, "oracle": ov, "clone": cv, "delta": mag, "region": row_region})
    # Oracle-only rows: text-bearing oracle rows no clone row matched. These
    # were previously counted but never enumerated, which made phantom-vs-real
    # reconciliation guesswork — list them explicitly for debugging.
    oracle_only_rows = [
        row for row in oracle["elements"]
        if norm(row.get("text")) and id(row) not in oracle_matched_ids
    ]
    oracle_only = len(oracle_only_rows)
    # state-landmark check: mismatched captures produce noise, not findings.
    # warn loudly when element counts diverge strongly or landmark text overlap is poor.
    state_warnings = []
    oc, cc = len(oracle["elements"]), len(clone["elements"])
    if cc and not (0.5 <= oc / cc <= 2.0):
        state_warnings.append(
            f"element-count mismatch oracle={oc} clone={cc} — likely different app state; capture pairs atomically in the same surface/sidebar/session state")
    oracle_keys = set(oracle_texts)
    clone_keys = {norm(r.get("text")) for r in clone["elements"] if norm(r.get("text"))}
    if oracle_keys and clone_keys:
        overlap = len(oracle_keys & clone_keys) / max(len(oracle_keys | clone_keys), 1)
        if overlap < 0.4:
            state_warnings.append(
                f"landmark-text overlap only {overlap:.0%} — specs likely captured in different states; do not chase these deltas")
    # When the caller explicitly scopes the comparison at shell/header/chrome,
    # those rows ARE the subject of the comparison — count them as real.
    noise_regions = {"shell", "header"} if region == "all" else set()
    real = [d for d in diffs if d.get("region") not in noise_regions]
    noise = [d for d in diffs if d.get("region") in noise_regions]
    def fmt(d):
        if "issue" in d:
            return f"- `{d['text'][:50]}`: {d['issue']}"
        mag = f" (delta {d['delta']:.1f}px)" if isinstance(d.get("delta"), (int, float)) else ""
        return f"- `{d['text'][:50]}` {d['prop']}: oracle={d['oracle']} clone={d['clone']}{mag}"
    lines = [
        f"# UI spec diff",
        f"",
        f"- matched elements: {matched}",
        f"- clone-only/unmatched: {missing}",
        f"- oracle-only text rows: {max(oracle_only, 0)}",
        f"- numeric/style deltas: {len(diffs)} (surface/real: {len(real)}, shell/header noise: {len(noise)})",
        f"",
    ]
    for w in state_warnings:
        lines.append(f"**STATE-MISMATCH WARNING**: {w}")
    if state_warnings:
        lines.append("")
    lines.append(f"## Surface deltas (real findings — fix these): {len(real)}")
    lines.append("")
    for d in real[:200]:
        lines.append(fmt(d))
    lines.append("")
    lines.append(f"## Shell/header noise (state-dependent — do NOT chase): {len(noise)}")
    lines.append("")
    for d in noise[:100]:
        lines.append(fmt(d))
    lines.append("")
    lines.append(f"## Oracle-only rows (visible in oracle, unmatched in clone): {len(oracle_only_rows)}")
    lines.append("")
    for row in oracle_only_rows[:150]:
        r = row["rect"]
        lines.append(
            f"- `{norm(row.get('text'))[:50]}` region={row.get('region', 'unknown')} "
            f"rect=({r['x']:.0f},{r['y']:.0f} {r['w']:.0f}x{r['h']:.0f})"
        )
    report = "\n".join(lines)
    if report_path:
        with open(report_path, "w") as f:
            f.write(report)
    print(report[:1500])
    failing = diffs if strict else real
    if noise and not strict:
        print(f"note: {len(noise)} shell/header deltas segregated as state noise (exit code ignores them; --strict to include)")
    sys.exit(1 if failing else 0)


if __name__ == "__main__":
    main()
