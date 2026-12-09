#!/usr/bin/env python3
"""Compare a goal-9 baseline ledger with a goal-10 recheck ledger.

Usage:
    g10_recheck_analyze.py <ledger.jsonl> <recheck-g10.jsonl> <analysis.json> <analysis.md> [--alpha 0.05]
    g10_recheck_analyze.py --self-test

Rows are matched only on the exact (repo, dir) tuple. If a ledger contains the same key more
than once, the last JSONL row is used because these ledgers are append-only; all duplicate keys
are reported. Compatibility transitions are calculated on rows valid in both ledgers. Rows that
become valid or invalid are reported separately rather than being silently treated as compatible
or incompatible.

The exact confidence intervals are Clopper-Pearson beta-quantile intervals. The implementation
uses only the Python standard library so the analyzer can run on the harness VM without the
application environment or credentials.
"""

import argparse
import html
import json
import math
import os
import sys
import tempfile
from collections import Counter, defaultdict

SCHEMA_VERSION = 1
CANONICAL_STRATA = ("eager", "lazy_candidate", "host_inert", "deferred_candidate", "client_only")
MISSING_STRATUM = "<missing>"
SELFTEST_DIR = "g10_recheck_selftest"


class InputError(ValueError):
    """Raised when a ledger row cannot be interpreted safely."""


# ---------- exact Clopper-Pearson intervals ----------

def _betacf(a, b, x):
    """Continued fraction for the incomplete beta function (Numerical Recipes)."""
    max_iter = 200
    eps = 3e-14
    fpmin = 1e-300
    qab = a + b
    qap = a + 1.0
    qam = a - 1.0
    c = 1.0
    d = 1.0 - qab * x / qap
    if abs(d) < fpmin:
        d = fpmin
    d = 1.0 / d
    h = d
    for m in range(1, max_iter + 1):
        m2 = 2 * m
        aa = m * (b - m) * x / ((qam + m2) * (a + m2))
        d = 1.0 + aa * d
        if abs(d) < fpmin:
            d = fpmin
        c = 1.0 + aa / c
        if abs(c) < fpmin:
            c = fpmin
        d = 1.0 / d
        h *= d * c
        aa = -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2))
        d = 1.0 + aa * d
        if abs(d) < fpmin:
            d = fpmin
        c = 1.0 + aa / c
        if abs(c) < fpmin:
            c = fpmin
        d = 1.0 / d
        delta = d * c
        h *= delta
        if abs(delta - 1.0) < eps:
            break
    return h


def regularized_beta_cdf(x, a, b):
    """Return I_x(a, b), the regularized incomplete beta function."""
    if a <= 0 or b <= 0:
        raise ValueError("beta parameters must be positive")
    if x <= 0.0:
        return 0.0
    if x >= 1.0:
        return 1.0
    log_bt = (
        math.lgamma(a + b)
        - math.lgamma(a)
        - math.lgamma(b)
        + a * math.log(x)
        + b * math.log1p(-x)
    )
    bt = math.exp(log_bt)
    if x < (a + 1.0) / (a + b + 2.0):
        return bt * _betacf(a, b, x) / a
    return 1.0 - bt * _betacf(b, a, 1.0 - x) / b


def beta_ppf(probability, a, b):
    """Invert the beta distribution by bisection to double-precision resolution."""
    if not 0.0 <= probability <= 1.0:
        raise ValueError("beta probability must be in [0, 1]")
    if probability == 0.0:
        return 0.0
    if probability == 1.0:
        return 1.0
    lo = 0.0
    hi = 1.0
    for _ in range(100):
        mid = (lo + hi) / 2.0
        if regularized_beta_cdf(mid, a, b) < probability:
            lo = mid
        else:
            hi = mid
    return (lo + hi) / 2.0


def clopper_pearson_interval(successes, total, alpha=0.05):
    """Return the exact Clopper-Pearson two-sided interval for a binomial proportion.

    The return value is None for an empty denominator. Otherwise it is a dictionary with
    lower/upper bounds in [0, 1], the confidence level, and the method name.
    """
    if not isinstance(successes, int) or not isinstance(total, int):
        raise ValueError("successes and total must be integers")
    if successes < 0 or total < 0 or successes > total:
        raise ValueError("invalid binomial count: %d/%d" % (successes, total))
    if not 0.0 < alpha < 1.0:
        raise ValueError("alpha must be in (0, 1)")
    if total == 0:
        return None
    if successes == 0:
        lower = 0.0
    else:
        lower = beta_ppf(alpha / 2.0, successes, total - successes + 1)
    if successes == total:
        upper = 1.0
    else:
        upper = beta_ppf(1.0 - alpha / 2.0, successes + 1, total - successes)
    return {
        "method": "Clopper-Pearson exact beta interval",
        "confidence": 1.0 - alpha,
        "lower": lower,
        "upper": upper,
    }


# ---------- ledger loading ----------

def read_ledger(path):
    """Read and minimally validate a JSONL ledger.

    The durable harness schema requires exact repo/dir keys and a boolean valid field. Valid
    rows must also carry a boolean compatible field. Internal line numbers are added as
    _line_number and never alter matching.
    """
    rows = []
    try:
        fh = open(path, "r", encoding="utf-8")
    except OSError as error:
        raise InputError("%s: cannot open: %s" % (path, error))
    with fh:
        for line_number, line in enumerate(fh, 1):
            if not line.strip():
                raise InputError("%s:%d: blank line is not valid JSONL" % (path, line_number))
            try:
                row = json.loads(line)
            except json.JSONDecodeError as error:
                raise InputError("%s:%d: invalid JSON: %s" % (path, line_number, error))
            if not isinstance(row, dict):
                raise InputError("%s:%d: row must be a JSON object" % (path, line_number))
            for field in ("repo", "dir"):
                if not isinstance(row.get(field), str):
                    raise InputError("%s:%d: %s must be a string" % (path, line_number, field))
            if not row["repo"]:
                raise InputError("%s:%d: repo must not be empty" % (path, line_number))
            if not isinstance(row.get("valid"), bool):
                raise InputError("%s:%d: valid must be boolean" % (path, line_number))
            if row["valid"] and not isinstance(row.get("compatible"), bool):
                raise InputError("%s:%d: valid rows must carry boolean compatible" % (path, line_number))
            copied = dict(row)
            copied["_line_number"] = line_number
            rows.append(copied)
    return rows


def key_of(row):
    return (row["repo"], row["dir"])


def index_rows(rows):
    """Index rows by exact key, using the last occurrence and returning duplicate details."""
    occurrences = defaultdict(list)
    for row in rows:
        occurrences[key_of(row)].append(row)
    indexed = {}
    duplicates = []
    for key in sorted(occurrences):
        rows_for_key = occurrences[key]
        indexed[key] = rows_for_key[-1]
        if len(rows_for_key) > 1:
            duplicates.append({
                "repo": key[0],
                "dir": key[1],
                "occurrences": len(rows_for_key),
                "line_numbers": [row["_line_number"] for row in rows_for_key],
                "used_line_number": rows_for_key[-1]["_line_number"],
            })
    return indexed, duplicates


# ---------- row extraction helpers ----------

def ratio(part, whole):
    return None if whole == 0 else float(part) / float(whole)


def stratum_of(row):
    value = row.get("stratum")
    return value if isinstance(value, str) and value else MISSING_STRATUM


def ordered_strata(values):
    present = set(values)
    ordered = [s for s in CANONICAL_STRATA if s in present]
    ordered.extend(sorted(s for s in present if s not in CANONICAL_STRATA))
    return ordered


def list_of_strings(value):
    if not isinstance(value, list):
        return []
    return [str(item) for item in value]


def install_sha(row):
    install = row.get("install")
    if not isinstance(install, dict):
        return None
    sha = install.get("sha")
    return sha if isinstance(sha, str) and sha else None


def invalid_reason(row):
    reason = row.get("invalid_reason")
    if reason is None and isinstance(row.get("install"), dict):
        reason = row["install"].get("reason")
    return str(reason) if reason is not None else "<missing>"


def sorted_counter(counter):
    return {key: counter[key] for key in sorted(counter)}


def entry_state_counts(rows, side):
    counts = Counter()
    for row in rows:
        entries = row.get("entries")
        if not isinstance(entries, dict):
            continue
        for entry in entries.values():
            if isinstance(entry, dict):
                value = entry.get(side)
                counts[str(value) if value is not None else "<missing>"] += 1
    return sorted_counter(counts)


def diagnostic_lazy_off(row):
    value = row.get("diagnostic_lazy_off")
    if not isinstance(value, dict):
        return None
    mismatched = list_of_strings(value.get("mismatched"))
    compatible = value.get("compatible") if isinstance(value.get("compatible"), bool) else None
    return {
        "compatible": compatible,
        "mismatched": mismatched,
        "loader_attributed": compatible is True and not mismatched,
    }


def sha_status(baseline_row, recheck_row):
    baseline_sha = install_sha(baseline_row)
    recheck_sha = install_sha(recheck_row)
    if baseline_sha is None and recheck_sha is None:
        return "both_missing"
    if baseline_sha is None:
        return "baseline_missing"
    if recheck_sha is None:
        return "recheck_missing"
    if baseline_sha == recheck_sha:
        return "same"
    return "changed"


def side_summary(row):
    diagnostic = diagnostic_lazy_off(row)
    entries = row.get("entries")
    native_fail_lines = list_of_strings(row.get("native_fail_lines"))
    oracle_fail_lines = list_of_strings(row.get("oracle_fail_lines"))
    return {
        "valid": row["valid"],
        "compatible": row.get("compatible") if row["valid"] else None,
        "invalid_reason": None if row["valid"] else invalid_reason(row),
        "oracle_all_active": row.get("oracle_all_active") is True,
        "mismatched": list_of_strings(row.get("mismatched")),
        "entry_count": len(entries) if isinstance(entries, dict) else 0,
        "no_plugin_entries": row.get("no_plugin_entries") is True,
        "neither_loaded": row.get("neither_loaded") is True,
        "mounted_inert": list_of_strings(row.get("mounted_inert")),
        "sha": install_sha(row),
        "native_fail_line_count": len(native_fail_lines),
        "oracle_fail_line_count": len(oracle_fail_lines),
        "diagnostic_lazy_off": diagnostic,
    }


def comparison_row(key, baseline_row, recheck_row):
    return {
        "repo": key[0],
        "dir": key[1],
        "stratum": stratum_of(baseline_row),
        "recheck_stratum": stratum_of(recheck_row),
        "baseline_rank": baseline_row.get("rank"),
        "baseline": side_summary(baseline_row),
        "recheck": side_summary(recheck_row),
        "sha_status": sha_status(baseline_row, recheck_row),
    }


def key_list_row(key, row, source):
    return {
        "repo": key[0],
        "dir": key[1],
        "stratum": stratum_of(row),
        "valid": row["valid"],
        "compatible": row.get("compatible") if row["valid"] else None,
        "invalid_reason": None if row["valid"] else invalid_reason(row),
        "source_line_number": row["_line_number"],
        "source": source,
    }


# ---------- statistics ----------

def compatibility_stat(rows, alpha):
    compatible = sum(1 for row in rows if row.get("compatible") is True)
    total = len(rows)
    return {
        "rows": total,
        "compatible": compatible,
        "incompatible": total - compatible,
        "rate": ratio(compatible, total),
        "exact_confidence_interval": clopper_pearson_interval(compatible, total, alpha),
    }


def paired_compatibility_stat(pairs, alpha):
    total = len(pairs)
    baseline_compatible = sum(1 for _, baseline, _ in pairs if baseline.get("compatible") is True)
    recheck_compatible = sum(1 for _, _, recheck in pairs if recheck.get("compatible") is True)
    baseline_rate = ratio(baseline_compatible, total)
    recheck_rate = ratio(recheck_compatible, total)
    delta = None if total == 0 else recheck_rate - baseline_rate
    return {
        "rows": total,
        "baseline_compatible": baseline_compatible,
        "baseline_incompatible": total - baseline_compatible,
        "recheck_compatible": recheck_compatible,
        "recheck_incompatible": total - recheck_compatible,
        "baseline_rate": baseline_rate,
        "recheck_rate": recheck_rate,
        "delta_rate": delta,
        "delta_percentage_points": None if delta is None else delta * 100.0,
        "baseline_exact_confidence_interval": clopper_pearson_interval(baseline_compatible, total, alpha),
        "recheck_exact_confidence_interval": clopper_pearson_interval(recheck_compatible, total, alpha),
    }


def rate_stat(successes, total, alpha, success_name):
    return {
        "rows": total,
        success_name: successes,
        "rate": ratio(successes, total),
        "exact_confidence_interval": clopper_pearson_interval(successes, total, alpha),
    }


# ---------- analysis sections ----------

def build_coverage(baseline_rows, recheck_rows, baseline, recheck, baseline_dupes, recheck_dupes):
    baseline_keys = set(baseline)
    recheck_keys = set(recheck)
    matched_keys = baseline_keys & recheck_keys
    missing_keys = baseline_keys - recheck_keys
    extra_keys = recheck_keys - baseline_keys
    baseline_valid_keys = {key for key, row in baseline.items() if row["valid"]}
    baseline_invalid_keys = baseline_keys - baseline_valid_keys
    recheck_valid_keys = {key for key, row in recheck.items() if row["valid"]}
    recheck_invalid_keys = recheck_keys - recheck_valid_keys

    def covered_count(keys):
        return len(keys & recheck_keys)

    return {
        "row_counting": "counts below use unique exact (repo, dir) keys after applying the duplicate policy",
        "baseline_rows": len(baseline_rows),
        "recheck_rows": len(recheck_rows),
        "baseline_unique_keys": len(baseline_keys),
        "recheck_unique_keys": len(recheck_keys),
        "matched_keys": len(matched_keys),
        "baseline_key_coverage": ratio(len(matched_keys), len(baseline_keys)),
        "recheck_key_match_rate": ratio(len(matched_keys), len(recheck_keys)),
        "baseline_valid_keys": len(baseline_valid_keys),
        "baseline_valid_covered": covered_count(baseline_valid_keys),
        "baseline_valid_coverage": ratio(covered_count(baseline_valid_keys), len(baseline_valid_keys)),
        "baseline_invalid_keys": len(baseline_invalid_keys),
        "baseline_invalid_covered": covered_count(baseline_invalid_keys),
        "baseline_invalid_coverage": ratio(covered_count(baseline_invalid_keys), len(baseline_invalid_keys)),
        "recheck_valid_keys": len(recheck_valid_keys),
        "recheck_invalid_keys": len(recheck_invalid_keys),
        "missing_in_recheck": {
            "count": len(missing_keys),
            "rows": [key_list_row(key, baseline[key], "baseline") for key in sorted(missing_keys)],
        },
        "extra_in_recheck": {
            "count": len(extra_keys),
            "rows": [key_list_row(key, recheck[key], "recheck") for key in sorted(extra_keys)],
        },
        "missing_valid_baseline_rows": [
            key_list_row(key, baseline[key], "baseline") for key in sorted(missing_keys & baseline_valid_keys)
        ],
        "duplicate_keys": {
            "baseline_count": len(baseline_dupes),
            "recheck_count": len(recheck_dupes),
            "baseline": baseline_dupes,
            "recheck": recheck_dupes,
        },
    }


def build_validity(baseline, recheck, matched_keys, alpha):
    baseline_valid = [row for row in baseline.values() if row["valid"]]
    baseline_invalid = [row for row in baseline.values() if not row["valid"]]
    recheck_valid = [row for row in recheck.values() if row["valid"]]
    recheck_invalid = [row for row in recheck.values() if not row["valid"]]

    matrix = {
        "baseline_valid": {"recheck_valid": 0, "recheck_invalid": 0},
        "baseline_invalid": {"recheck_valid": 0, "recheck_invalid": 0},
    }
    rows_by_transition = {
        "valid_valid": [],
        "valid_invalid": [],
        "invalid_valid": [],
        "invalid_invalid": [],
    }
    for key in sorted(matched_keys):
        brow = baseline[key]
        rrow = recheck[key]
        first = "baseline_valid" if brow["valid"] else "baseline_invalid"
        second = "recheck_valid" if rrow["valid"] else "recheck_invalid"
        matrix[first][second] += 1
        transition = ("%s_%s" % ("valid" if brow["valid"] else "invalid", "valid" if rrow["valid"] else "invalid"))
        rows_by_transition[transition].append(comparison_row(key, brow, rrow))

    valid_valid = matrix["baseline_valid"]["recheck_valid"]
    baseline_valid_matched = valid_valid + matrix["baseline_valid"]["recheck_invalid"]
    baseline_invalid_matched = matrix["baseline_invalid"]["recheck_valid"] + matrix["baseline_invalid"]["recheck_invalid"]

    return {
        "baseline": {
            "valid": len(baseline_valid),
            "invalid": len(baseline_invalid),
            "valid_rate": ratio(len(baseline_valid), len(baseline_valid) + len(baseline_invalid)),
            "valid_exact_confidence_interval": clopper_pearson_interval(len(baseline_valid), len(baseline_valid) + len(baseline_invalid), alpha),
            "invalid_reasons": sorted_counter(Counter(invalid_reason(row) for row in baseline_invalid)),
        },
        "recheck": {
            "valid": len(recheck_valid),
            "invalid": len(recheck_invalid),
            "valid_rate": ratio(len(recheck_valid), len(recheck_valid) + len(recheck_invalid)),
            "valid_exact_confidence_interval": clopper_pearson_interval(len(recheck_valid), len(recheck_valid) + len(recheck_invalid), alpha),
            "invalid_reasons": sorted_counter(Counter(invalid_reason(row) for row in recheck_invalid)),
        },
        "matched": {
            "rows": len(matched_keys),
            "matrix": matrix,
            "valid_in_both": valid_valid,
            "baseline_valid_rows": baseline_valid_matched,
            "baseline_invalid_rows": baseline_invalid_matched,
            "remained_valid_rate": ratio(valid_valid, baseline_valid_matched),
            "became_valid_rows": rows_by_transition["invalid_valid"],
            "became_invalid_rows": rows_by_transition["valid_invalid"],
            "valid_in_both_rows": rows_by_transition["valid_valid"],
            "invalid_in_both_rows": rows_by_transition["invalid_invalid"],
        },
    }


def compatibility_by_stratum(baseline_valid, recheck_valid, valid_both_pairs, alpha):
    values = [stratum_of(row) for row in baseline_valid]
    values.extend(stratum_of(row) for row in recheck_valid)
    values.extend(stratum_of(baseline) for _, baseline, _ in valid_both_pairs)
    result = []
    for stratum in ordered_strata(values):
        baseline_rows = [row for row in baseline_valid if stratum_of(row) == stratum]
        recheck_rows = [row for row in recheck_valid if stratum_of(row) == stratum]
        pair_rows = [pair for pair in valid_both_pairs if stratum_of(pair[1]) == stratum]
        result.append({
            "stratum": stratum,
            "baseline_valid": compatibility_stat(baseline_rows, alpha),
            "recheck_valid": compatibility_stat(recheck_rows, alpha),
            "paired_valid_both": paired_compatibility_stat(pair_rows, alpha),
        })
    return result


def build_compatibility(baseline, recheck, valid_both_pairs, alpha):
    baseline_valid = [row for row in baseline.values() if row["valid"]]
    recheck_valid = [row for row in recheck.values() if row["valid"]]
    return {
        "denominators": {
            "baseline_valid": "all unique valid rows in the baseline ledger, including rows absent from recheck",
            "recheck_valid": "all unique valid rows in the recheck ledger, including rows absent from baseline",
            "paired_valid_both": "exact-key rows valid in both ledgers; this is the apples-to-apples recheck denominator",
        },
        "overall": {
            "baseline_valid": compatibility_stat(baseline_valid, alpha),
            "recheck_valid": compatibility_stat(recheck_valid, alpha),
            "paired_valid_both": paired_compatibility_stat(valid_both_pairs, alpha),
        },
        "per_stratum": compatibility_by_stratum(baseline_valid, recheck_valid, valid_both_pairs, alpha),
    }


def build_transitions(valid_both_pairs, alpha):
    categories = {
        "stable_compatible": [],
        "regressed": [],
        "fixed": [],
        "stable_incompatible": [],
    }
    for key, baseline, recheck in valid_both_pairs:
        before = baseline.get("compatible") is True
        after = recheck.get("compatible") is True
        if before and after:
            label = "stable_compatible"
        elif before and not after:
            label = "regressed"
        elif not before and after:
            label = "fixed"
        else:
            label = "stable_incompatible"
        categories[label].append(comparison_row(key, baseline, recheck))
    counts = {name: len(rows) for name, rows in categories.items()}
    matrix = {
        "compatible->compatible": counts["stable_compatible"],
        "compatible->incompatible": counts["regressed"],
        "incompatible->compatible": counts["fixed"],
        "incompatible->incompatible": counts["stable_incompatible"],
    }
    baseline_compatible = counts["stable_compatible"] + counts["regressed"]
    baseline_incompatible = counts["fixed"] + counts["stable_incompatible"]
    return {
        "cohort": "exact-key rows valid in both ledgers",
        "rows": len(valid_both_pairs),
        "matrix": matrix,
        "counts": counts,
        "fixed_rate_among_baseline_incompatible": rate_stat(counts["fixed"], baseline_incompatible, alpha, "fixed"),
        "regressed_rate_among_baseline_compatible": rate_stat(counts["regressed"], baseline_compatible, alpha, "regressed"),
        "fixed_rows": categories["fixed"],
        "regressed_rows": categories["regressed"],
    }


def build_oracle_active(baseline, recheck, valid_both_pairs, alpha):
    baseline_oracle = [row for row in baseline.values() if row["valid"] and row.get("oracle_all_active") is True]
    recheck_oracle = [row for row in recheck.values() if row["valid"] and row.get("oracle_all_active") is True]
    baseline_active_pairs = [pair for pair in valid_both_pairs if pair[1].get("oracle_all_active") is True]
    recheck_active_pairs = [pair for pair in valid_both_pairs if pair[2].get("oracle_all_active") is True]
    both_active_pairs = [pair for pair in valid_both_pairs if pair[1].get("oracle_all_active") is True and pair[2].get("oracle_all_active") is True]
    either_active_pairs = [pair for pair in valid_both_pairs if pair[1].get("oracle_all_active") is True or pair[2].get("oracle_all_active") is True]

    per_stratum = []
    strata = ordered_strata(stratum_of(pair[1]) for pair in valid_both_pairs)
    for stratum in strata:
        stratum_pairs = [pair for pair in valid_both_pairs if stratum_of(pair[1]) == stratum]
        per_stratum.append({
            "stratum": stratum,
            "paired_baseline_oracle_active": paired_compatibility_stat(
                [pair for pair in stratum_pairs if pair[1].get("oracle_all_active") is True], alpha),
            "paired_recheck_oracle_active": paired_compatibility_stat(
                [pair for pair in stratum_pairs if pair[2].get("oracle_all_active") is True], alpha),
            "paired_oracle_active_in_both": paired_compatibility_stat(
                [pair for pair in stratum_pairs if pair[1].get("oracle_all_active") is True and pair[2].get("oracle_all_active") is True], alpha),
        })

    return {
        "definition": "Oracle-active means oracle_all_active is true; paired cohorts also require valid in both ledgers",
        "baseline_valid_oracle_active": compatibility_stat(baseline_oracle, alpha),
        "recheck_valid_oracle_active": compatibility_stat(recheck_oracle, alpha),
        "paired_counts": {
            "valid_in_both": len(valid_both_pairs),
            "baseline_oracle_active": len(baseline_active_pairs),
            "recheck_oracle_active": len(recheck_active_pairs),
            "oracle_active_in_both": len(both_active_pairs),
            "oracle_active_in_either": len(either_active_pairs),
        },
        "paired_baseline_oracle_active": paired_compatibility_stat(baseline_active_pairs, alpha),
        "paired_recheck_oracle_active": paired_compatibility_stat(recheck_active_pairs, alpha),
        "paired_oracle_active_in_both": paired_compatibility_stat(both_active_pairs, alpha),
        "paired_oracle_active_in_either": paired_compatibility_stat(either_active_pairs, alpha),
        "per_stratum": per_stratum,
    }


def ledger_diagnostics(rows):
    diagnostic_rows = []
    compatible_true = compatible_false = compatible_unknown = 0
    mismatched_empty = mismatched_nonempty = loader_attributed = 0
    for row in rows:
        diagnostic = diagnostic_lazy_off(row)
        if diagnostic is None:
            continue
        diagnostic_rows.append(row)
        if diagnostic["compatible"] is True:
            compatible_true += 1
        elif diagnostic["compatible"] is False:
            compatible_false += 1
        else:
            compatible_unknown += 1
        if diagnostic["mismatched"]:
            mismatched_nonempty += 1
        else:
            mismatched_empty += 1
        if diagnostic["loader_attributed"]:
            loader_attributed += 1

    mismatch_entry_counts = Counter()
    rows_with_mismatches = 0
    for row in rows:
        mismatched = list_of_strings(row.get("mismatched"))
        if mismatched:
            rows_with_mismatches += 1
            mismatch_entry_counts.update(mismatched)

    native_counts = [len(list_of_strings(row.get("native_fail_lines"))) for row in rows]
    oracle_counts = [len(list_of_strings(row.get("oracle_fail_lines"))) for row in rows]
    native_present = [count > 0 for count in native_counts]
    oracle_present = [count > 0 for count in oracle_counts]

    return {
        "rows": len(rows),
        "valid_rows": sum(1 for row in rows if row["valid"]),
        "diagnostic_lazy_off": {
            "rows_with_diagnostic": len(diagnostic_rows),
            "compatible_true": compatible_true,
            "compatible_false": compatible_false,
            "compatible_missing_or_non_boolean": compatible_unknown,
            "mismatched_empty": mismatched_empty,
            "mismatched_nonempty": mismatched_nonempty,
            "loader_attributed": loader_attributed,
            "mismatch_persisted_or_unresolved": len(diagnostic_rows) - loader_attributed,
        },
        "mismatches": {
            "rows_with_mismatched_entries": rows_with_mismatches,
            "mismatched_entry_total": sum(mismatch_entry_counts.values()),
            "entry_counts": sorted_counter(mismatch_entry_counts),
        },
        "failure_lines": {
            "rows_with_native_fail_lines": sum(native_present),
            "rows_with_oracle_fail_lines": sum(oracle_present),
            "rows_with_both_native_and_oracle_fail_lines": sum(1 for n, o in zip(native_present, oracle_present) if n and o),
            "rows_with_native_only_fail_lines": sum(1 for n, o in zip(native_present, oracle_present) if n and not o),
            "rows_with_oracle_only_fail_lines": sum(1 for n, o in zip(native_present, oracle_present) if o and not n),
            "rows_with_neither_fail_line": sum(1 for n, o in zip(native_present, oracle_present) if not n and not o),
            "native_fail_line_total": sum(native_counts),
            "oracle_fail_line_total": sum(oracle_counts),
        },
        "outcome_markers": {
            "oracle_all_active": sum(1 for row in rows if row.get("oracle_all_active") is True),
            "no_plugin_entries": sum(1 for row in rows if row.get("no_plugin_entries") is True),
            "neither_loaded": sum(1 for row in rows if row.get("neither_loaded") is True),
            "mounted_inert_rows": sum(1 for row in rows if list_of_strings(row.get("mounted_inert"))),
            "mounted_inert_entries": sum(len(list_of_strings(row.get("mounted_inert"))) for row in rows),
        },
        "entry_states": {
            "oracle": entry_state_counts(rows, "oracle"),
            "native": entry_state_counts(rows, "native"),
        },
    }


def build_diagnostics(baseline, recheck, matched_keys):
    presence = {"both": 0, "baseline_only": 0, "recheck_only": 0, "neither": 0}
    for key in matched_keys:
        baseline_has = diagnostic_lazy_off(baseline[key]) is not None
        recheck_has = diagnostic_lazy_off(recheck[key]) is not None
        if baseline_has and recheck_has:
            presence["both"] += 1
        elif baseline_has:
            presence["baseline_only"] += 1
        elif recheck_has:
            presence["recheck_only"] += 1
        else:
            presence["neither"] += 1
    return {
        "baseline": ledger_diagnostics(list(baseline.values())),
        "recheck": ledger_diagnostics(list(recheck.values())),
        "matched_diagnostic_presence": presence,
    }


def build_sha_drift(baseline, recheck, matched_keys):
    categories = ("same", "changed", "baseline_missing", "recheck_missing", "both_missing")
    all_counts = Counter()
    valid_counts = Counter()
    changed_rows = []
    missing_rows = []
    for key in sorted(matched_keys):
        brow = baseline[key]
        rrow = recheck[key]
        status = sha_status(brow, rrow)
        all_counts[status] += 1
        if brow["valid"] and rrow["valid"]:
            valid_counts[status] += 1
        row = comparison_row(key, brow, rrow)
        if status == "changed":
            changed_rows.append(row)
        elif status != "same":
            missing_rows.append(row)
    return {
        "definition": "Comparison of install.sha captured by each ledger; no network or upstream repository is queried",
        "matched_rows": len(matched_keys),
        "all_matched": {name: all_counts[name] for name in categories},
        "valid_in_both": {name: valid_counts[name] for name in categories},
        "changed_rows": changed_rows,
        "missing_sha_rows": missing_rows,
    }


def build_field_drift(baseline, recheck, matched_keys):
    changed = []
    for key in sorted(matched_keys):
        before = stratum_of(baseline[key])
        after = stratum_of(recheck[key])
        if before != after:
            changed.append({
                "repo": key[0],
                "dir": key[1],
                "baseline_stratum": before,
                "recheck_stratum": after,
            })
    return {
        "stratum": {
            "changed_count": len(changed),
            "changed_rows": changed,
            "paired_stratum_source": "baseline",
        }
    }


# ---------- top-level analysis ----------

def analyze_ledgers(baseline_rows, recheck_rows, baseline_path, recheck_path, alpha=0.05):
    if not 0.0 < alpha < 1.0:
        raise ValueError("alpha must be in (0, 1)")
    baseline, baseline_dupes = index_rows(baseline_rows)
    recheck, recheck_dupes = index_rows(recheck_rows)
    matched_keys = sorted(set(baseline) & set(recheck))
    valid_both_pairs = [
        (key, baseline[key], recheck[key])
        for key in matched_keys
        if baseline[key]["valid"] and recheck[key]["valid"]
    ]

    warnings = []
    for label, rows in (("baseline", baseline_rows), ("recheck", recheck_rows)):
        missing = sum(1 for row in rows if stratum_of(row) == MISSING_STRATUM)
        if missing:
            warnings.append({
                "type": "missing_stratum",
                "ledger": label,
                "rows": missing,
                "message": "%d %s row(s) have no usable stratum and are grouped as %s" % (missing, label, MISSING_STRATUM),
            })
    field_drift = build_field_drift(baseline, recheck, matched_keys)
    if field_drift["stratum"]["changed_count"]:
        warnings.append({
            "type": "stratum_changed",
            "rows": field_drift["stratum"]["changed_count"],
            "message": "stratum changed for one or more exact-key pairs; paired per-stratum results use the baseline stratum",
        })

    transitions = build_transitions(valid_both_pairs, alpha)
    return {
        "schema_version": SCHEMA_VERSION,
        "inputs": {
            "baseline_jsonl": baseline_path,
            "recheck_jsonl": recheck_path,
            "alpha": alpha,
            "confidence": 1.0 - alpha,
        },
        "definitions": {
            "key": "exact (repo, dir) tuple; no repo-only, case-folding, path-normalizing, or monorepo fallback matching",
            "duplicate_policy": "last JSONL row for each exact key wins; duplicate keys are reported",
            "fixed": "baseline compatible=false and recheck compatible=true among rows valid in both ledgers",
            "regressed": "baseline compatible=true and recheck compatible=false among rows valid in both ledgers",
            "oracle_active": "oracle_all_active is true",
            "compatibility_interval": "two-sided exact Clopper-Pearson beta interval",
        },
        "warnings": warnings,
        "coverage": build_coverage(baseline_rows, recheck_rows, baseline, recheck, baseline_dupes, recheck_dupes),
        "validity": build_validity(baseline, recheck, matched_keys, alpha),
        "compatibility": build_compatibility(baseline, recheck, valid_both_pairs, alpha),
        "compatibility_transitions": transitions,
        "fixed_rows": transitions["fixed_rows"],
        "regressed_rows": transitions["regressed_rows"],
        "oracle_active": build_oracle_active(baseline, recheck, valid_both_pairs, alpha),
        "diagnostics": build_diagnostics(baseline, recheck, matched_keys),
        "upstream_sha_drift": build_sha_drift(baseline, recheck, matched_keys),
        "field_drift": field_drift,
    }


def analyze_files(baseline_path, recheck_path, alpha=0.05):
    baseline_rows = read_ledger(baseline_path)
    recheck_rows = read_ledger(recheck_path)
    return analyze_ledgers(baseline_rows, recheck_rows, baseline_path, recheck_path, alpha)


# ---------- markdown rendering ----------

def md_escape(value):
    text = html.escape(str(value), quote=False).replace("\n", "<br>")
    return text.replace("|", "\\|").replace("`", "\\`")


def key_label(row):
    return "%s (`%s`)" % (md_escape(row["repo"]), md_escape(row["dir"]))


def percent(value, digits=1):
    if value is None:
        return "n/a"
    return ("%.*f%%" % (digits, value * 100.0))


def pp(value):
    if value is None:
        return "n/a"
    return "%+.1f pp" % value


def ci_text(interval):
    if interval is None:
        return "n/a"
    return "[%s, %s]" % (percent(interval["lower"]), percent(interval["upper"]))


def confidence_label(analysis):
    confidence = analysis["inputs"]["confidence"] * 100.0
    if abs(confidence - round(confidence)) < 1e-9:
        return "%d%%" % round(confidence)
    return "%.2f%%" % confidence


def proportion_cell(successes, total, interval):
    if total == 0:
        return "0/0 (n/a)"
    return "%d/%d (%s) %s" % (successes, total, percent(ratio(successes, total)), ci_text(interval))


def stat_cell(stat, paired=False, side=None):
    if paired:
        if side == "baseline":
            successes = stat["baseline_compatible"]
            interval = stat["baseline_exact_confidence_interval"]
        elif side == "recheck":
            successes = stat["recheck_compatible"]
            interval = stat["recheck_exact_confidence_interval"]
        else:
            raise ValueError("side must be baseline or recheck")
    else:
        successes = stat["compatible"]
        interval = stat["exact_confidence_interval"]
    return proportion_cell(successes, stat["rows"], interval)


def sha_short(sha):
    if not sha:
        return "missing"
    return "`%s`" % md_escape(sha[:12])


def sha_pair_text(row):
    return "%s → %s" % (sha_short(row["baseline"]["sha"]), sha_short(row["recheck"]["sha"]))


def mismatch_text(side):
    mismatched = side["mismatched"]
    if not mismatched:
        return "none"
    return ", ".join("`%s`" % md_escape(item) for item in mismatched)


def append_transition_rows(lines, title, rows):
    lines.append("### %s" % title)
    lines.append("")
    if not rows:
        lines.append("None.")
        lines.append("")
        return
    lines.append("| Row | Stratum | Baseline mismatch | Recheck mismatch | SHA |")
    lines.append("| --- | --- | --- | --- | --- |")
    for row in rows:
        lines.append("| %s | %s | %s | %s | %s |" % (
            key_label(row),
            md_escape(row["stratum"]),
            mismatch_text(row["baseline"]),
            mismatch_text(row["recheck"]),
            sha_pair_text(row),
        ))
    lines.append("")


def append_key_rows(lines, title, rows, limit=20):
    lines.append("### %s" % title)
    lines.append("")
    if not rows:
        lines.append("None.")
        lines.append("")
        return
    lines.append("| Row | Stratum | Valid | Compatible / reason |")
    lines.append("| --- | --- | --- | --- |")
    for row in rows[:limit]:
        outcome = str(row["compatible"]) if row["valid"] else md_escape(row["invalid_reason"])
        lines.append("| %s | %s | %s | %s |" % (
            key_label(row), md_escape(row["stratum"]), row["valid"], outcome))
    if len(rows) > limit:
        lines.append("| … | … | … | %d more rows in JSON output |" % (len(rows) - limit))
    lines.append("")


def render_markdown(analysis):
    confidence = confidence_label(analysis)
    coverage = analysis["coverage"]
    validity = analysis["validity"]
    compatibility = analysis["compatibility"]
    transitions = analysis["compatibility_transitions"]
    oracle = analysis["oracle_active"]
    diagnostics = analysis["diagnostics"]
    sha_drift = analysis["upstream_sha_drift"]

    lines = [
        "# Goal-10 baseline recheck analysis",
        "",
        "- Baseline ledger: `%s`" % md_escape(analysis["inputs"]["baseline_jsonl"]),
        "- Recheck ledger: `%s`" % md_escape(analysis["inputs"]["recheck_jsonl"]),
        "- Matching: exact `(repo, dir)` keys only. Duplicate keys use the last JSONL row and are counted below.",
        "- Compatibility transition cohort: rows valid in both ledgers. Validity changes are reported separately.",
        "- Intervals: exact Clopper-Pearson %s intervals." % confidence,
        "",
        "## Coverage",
        "",
        "- Baseline rows: %d raw, %d unique keys." % (coverage["baseline_rows"], coverage["baseline_unique_keys"]),
        "- Recheck rows: %d raw, %d unique keys." % (coverage["recheck_rows"], coverage["recheck_unique_keys"]),
        "- Exact-key matches: %d; missing in recheck: %d; extra in recheck: %d." % (
            coverage["matched_keys"], coverage["missing_in_recheck"]["count"], coverage["extra_in_recheck"]["count"]),
        "",
        "| Coverage cohort | Covered | Denominator | Coverage |",
        "| --- | ---: | ---: | ---: |",
        "| All baseline keys | %d | %d | %s |" % (
            coverage["matched_keys"], coverage["baseline_unique_keys"], percent(coverage["baseline_key_coverage"])),
        "| Valid baseline keys | %d | %d | %s |" % (
            coverage["baseline_valid_covered"], coverage["baseline_valid_keys"], percent(coverage["baseline_valid_coverage"])),
        "| Invalid baseline keys | %d | %d | %s |" % (
            coverage["baseline_invalid_covered"], coverage["baseline_invalid_keys"], percent(coverage["baseline_invalid_coverage"])),
        "| Recheck keys matching baseline | %d | %d | %s |" % (
            coverage["matched_keys"], coverage["recheck_unique_keys"], percent(coverage["recheck_key_match_rate"])),
        "",
        "Duplicate keys: baseline %d, recheck %d." % (
            coverage["duplicate_keys"]["baseline_count"], coverage["duplicate_keys"]["recheck_count"]),
        "",
    ]
    append_key_rows(lines, "Baseline keys missing in recheck", coverage["missing_in_recheck"]["rows"])
    append_key_rows(lines, "Extra recheck keys", coverage["extra_in_recheck"]["rows"])

    lines.extend([
        "## Validity",
        "",
        "| Ledger | Valid | Invalid | Valid share | Exact CI |",
        "| --- | ---: | ---: | ---: | --- |",
        "| Baseline | %d | %d | %s | %s |" % (
            validity["baseline"]["valid"], validity["baseline"]["invalid"],
            percent(validity["baseline"]["valid_rate"]), ci_text(validity["baseline"]["valid_exact_confidence_interval"])),
        "| Recheck | %d | %d | %s | %s |" % (
            validity["recheck"]["valid"], validity["recheck"]["invalid"],
            percent(validity["recheck"]["valid_rate"]), ci_text(validity["recheck"]["valid_exact_confidence_interval"])),
        "",
        "Validity transition matrix over %d exact-key matches:" % validity["matched"]["rows"],
        "",
        "| Baseline / Recheck | Valid | Invalid | Row total |",
        "| --- | ---: | ---: | ---: |",
        "| Valid | %d | %d | %d |" % (
            validity["matched"]["matrix"]["baseline_valid"]["recheck_valid"],
            validity["matched"]["matrix"]["baseline_valid"]["recheck_invalid"],
            validity["matched"]["baseline_valid_rows"]),
        "| Invalid | %d | %d | %d |" % (
            validity["matched"]["matrix"]["baseline_invalid"]["recheck_valid"],
            validity["matched"]["matrix"]["baseline_invalid"]["recheck_invalid"],
            validity["matched"]["baseline_invalid_rows"]),
        "",
    ])
    if validity["baseline"]["invalid_reasons"]:
        lines.append("Baseline invalid reasons: %s." % ", ".join(
            "%s (%d)" % (md_escape(k), v) for k, v in validity["baseline"]["invalid_reasons"].items()))
        lines.append("")
    if validity["recheck"]["invalid_reasons"]:
        lines.append("Recheck invalid reasons: %s." % ", ".join(
            "%s (%d)" % (md_escape(k), v) for k, v in validity["recheck"]["invalid_reasons"].items()))
        lines.append("")
    append_key_rows(lines, "Rows that became invalid in recheck", [
        {"repo": row["repo"], "dir": row["dir"], "stratum": row["stratum"], "valid": False,
         "compatible": None, "invalid_reason": row["recheck"]["invalid_reason"]}
        for row in validity["matched"]["became_invalid_rows"]
    ])
    append_key_rows(lines, "Rows that became valid in recheck", [
        {"repo": row["repo"], "dir": row["dir"], "stratum": row["stratum"], "valid": True,
         "compatible": row["recheck"]["compatible"], "invalid_reason": None}
        for row in validity["matched"]["became_valid_rows"]
    ])

    overall = compatibility["overall"]
    paired = overall["paired_valid_both"]
    lines.extend([
        "## Compatibility",
        "",
        "Rates use valid-row denominators. The paired rows are the exact-key rows valid in both ledgers.",
        "",
        "Headline paired comparison: recheck **%d/%d (%s)** versus baseline **%d/%d (%s)**, delta **%s**." % (
            paired["recheck_compatible"], paired["rows"], percent(paired["recheck_rate"]),
            paired["baseline_compatible"], paired["rows"], percent(paired["baseline_rate"]),
            pp(paired["delta_percentage_points"])),
        "",
        "| Cohort | Rows | Compatible | Rate | Exact CI |",
        "| --- | ---: | ---: | ---: | --- |",
        "| Baseline valid, all | %d | %d | %s | %s |" % (
            overall["baseline_valid"]["rows"], overall["baseline_valid"]["compatible"],
            percent(overall["baseline_valid"]["rate"]), ci_text(overall["baseline_valid"]["exact_confidence_interval"])),
        "| Recheck valid, all | %d | %d | %s | %s |" % (
            overall["recheck_valid"]["rows"], overall["recheck_valid"]["compatible"],
            percent(overall["recheck_valid"]["rate"]), ci_text(overall["recheck_valid"]["exact_confidence_interval"])),
        "| Paired baseline outcome | %d | %d | %s | %s |" % (
            paired["rows"], paired["baseline_compatible"], percent(paired["baseline_rate"]),
            ci_text(paired["baseline_exact_confidence_interval"])),
        "| Paired recheck outcome | %d | %d | %s | %s |" % (
            paired["rows"], paired["recheck_compatible"], percent(paired["recheck_rate"]),
            ci_text(paired["recheck_exact_confidence_interval"])),
        "",
        "Paired compatibility delta (recheck minus baseline): **%s**." % pp(paired["delta_percentage_points"]),
        "",
        "### Compatibility by stratum",
        "",
        "Paired rows are assigned by baseline stratum. Cells show compatible/valid, rate, and exact interval.",
        "",
        "| Stratum | Baseline valid | Recheck valid | Paired baseline | Paired recheck | Delta |",
        "| --- | --- | --- | --- | --- | ---: |",
    ])
    for row in compatibility["per_stratum"]:
        lines.append("| %s | %s | %s | %s | %s | %s |" % (
            md_escape(row["stratum"]),
            stat_cell(row["baseline_valid"]),
            stat_cell(row["recheck_valid"]),
            stat_cell(row["paired_valid_both"], paired=True, side="baseline"),
            stat_cell(row["paired_valid_both"], paired=True, side="recheck"),
            pp(row["paired_valid_both"]["delta_percentage_points"]),
        ))
    lines.append("")

    lines.extend([
        "## Compatibility transition matrix",
        "",
        "Cohort: %d rows valid in both ledgers." % transitions["rows"],
        "",
        "| Baseline / Recheck | Compatible | Incompatible | Row total |",
        "| --- | ---: | ---: | ---: |",
        "| Compatible | %d stable | %d regressed | %d |" % (
            transitions["matrix"]["compatible->compatible"], transitions["matrix"]["compatible->incompatible"],
            transitions["matrix"]["compatible->compatible"] + transitions["matrix"]["compatible->incompatible"]),
        "| Incompatible | %d fixed | %d stable | %d |" % (
            transitions["matrix"]["incompatible->compatible"], transitions["matrix"]["incompatible->incompatible"],
            transitions["matrix"]["incompatible->compatible"] + transitions["matrix"]["incompatible->incompatible"]),
        "",
        "Fixed among baseline-incompatible rows: %s. Regressed among baseline-compatible rows: %s." % (
            proportion_cell(
                transitions["fixed_rate_among_baseline_incompatible"]["fixed"],
                transitions["fixed_rate_among_baseline_incompatible"]["rows"],
                transitions["fixed_rate_among_baseline_incompatible"]["exact_confidence_interval"]),
            proportion_cell(
                transitions["regressed_rate_among_baseline_compatible"]["regressed"],
                transitions["regressed_rate_among_baseline_compatible"]["rows"],
                transitions["regressed_rate_among_baseline_compatible"]["exact_confidence_interval"]),
        ),
        "",
    ])
    append_transition_rows(lines, "Fixed rows", analysis["fixed_rows"])
    append_transition_rows(lines, "Regressed rows", analysis["regressed_rows"])

    lines.extend([
        "## Oracle-active subset",
        "",
        oracle["definition"] + ".",
        "",
        "- Baseline valid oracle-active: %s." % stat_cell(oracle["baseline_valid_oracle_active"]),
        "- Recheck valid oracle-active: %s." % stat_cell(oracle["recheck_valid_oracle_active"]),
        "- Paired valid-in-both rows: %d; oracle-active in baseline %d, recheck %d, both %d, either %d." % (
            oracle["paired_counts"]["valid_in_both"], oracle["paired_counts"]["baseline_oracle_active"],
            oracle["paired_counts"]["recheck_oracle_active"], oracle["paired_counts"]["oracle_active_in_both"],
            oracle["paired_counts"]["oracle_active_in_either"]),
        "",
        "| Paired oracle-active cohort | Baseline outcome | Recheck outcome | Delta |",
        "| --- | --- | --- | ---: |",
    ])
    for label, key in (
        ("Baseline oracle-active", "paired_baseline_oracle_active"),
        ("Recheck oracle-active", "paired_recheck_oracle_active"),
        ("Oracle-active in both", "paired_oracle_active_in_both"),
        ("Oracle-active in either", "paired_oracle_active_in_either"),
    ):
        stat = oracle[key]
        lines.append("| %s | %s | %s | %s |" % (
            label,
            stat_cell(stat, paired=True, side="baseline"),
            stat_cell(stat, paired=True, side="recheck"),
            pp(stat["delta_percentage_points"]),
        ))
    lines.append("")

    lines.extend([
        "## Diagnostics",
        "",
        "| Count | Baseline | Recheck |",
        "| --- | ---: | ---: |",
    ])
    bd = diagnostics["baseline"]
    rd = diagnostics["recheck"]
    diagnostic_rows = [
        ("Rows with lazy-off diagnostic", bd["diagnostic_lazy_off"]["rows_with_diagnostic"], rd["diagnostic_lazy_off"]["rows_with_diagnostic"]),
        ("Lazy-off diagnostic compatible", bd["diagnostic_lazy_off"]["compatible_true"], rd["diagnostic_lazy_off"]["compatible_true"]),
        ("Lazy-off diagnostic incompatible", bd["diagnostic_lazy_off"]["compatible_false"], rd["diagnostic_lazy_off"]["compatible_false"]),
        ("Mismatch attributed to lazy loader", bd["diagnostic_lazy_off"]["loader_attributed"], rd["diagnostic_lazy_off"]["loader_attributed"]),
        ("Rows with mismatched entries", bd["mismatches"]["rows_with_mismatched_entries"], rd["mismatches"]["rows_with_mismatched_entries"]),
        ("Mismatched entry total", bd["mismatches"]["mismatched_entry_total"], rd["mismatches"]["mismatched_entry_total"]),
        ("Rows with native failure lines", bd["failure_lines"]["rows_with_native_fail_lines"], rd["failure_lines"]["rows_with_native_fail_lines"]),
        ("Rows with oracle failure lines", bd["failure_lines"]["rows_with_oracle_fail_lines"], rd["failure_lines"]["rows_with_oracle_fail_lines"]),
        ("Rows with native-only failure lines", bd["failure_lines"]["rows_with_native_only_fail_lines"], rd["failure_lines"]["rows_with_native_only_fail_lines"]),
        ("Neither-loaded rows", bd["outcome_markers"]["neither_loaded"], rd["outcome_markers"]["neither_loaded"]),
        ("No-plugin-entry rows", bd["outcome_markers"]["no_plugin_entries"], rd["outcome_markers"]["no_plugin_entries"]),
        ("Mounted-inert rows", bd["outcome_markers"]["mounted_inert_rows"], rd["outcome_markers"]["mounted_inert_rows"]),
    ]
    for label, before, after in diagnostic_rows:
        lines.append("| %s | %d | %d |" % (label, before, after))
    lines.extend([
        "",
        "Lazy-off diagnostic presence across exact-key matches: both %d, baseline only %d, recheck only %d, neither %d." % (
            diagnostics["matched_diagnostic_presence"]["both"], diagnostics["matched_diagnostic_presence"]["baseline_only"],
            diagnostics["matched_diagnostic_presence"]["recheck_only"], diagnostics["matched_diagnostic_presence"]["neither"]),
        "",
        "### Oracle entry states",
        "",
        "| Ledger | State counts |",
        "| --- | --- |",
        "| Baseline | %s |" % md_escape(json.dumps(bd["entry_states"]["oracle"], sort_keys=True)),
        "| Recheck | %s |" % md_escape(json.dumps(rd["entry_states"]["oracle"], sort_keys=True)),
        "",
        "### Native entry states",
        "",
        "| Ledger | State counts |",
        "| --- | --- |",
        "| Baseline | %s |" % md_escape(json.dumps(bd["entry_states"]["native"], sort_keys=True)),
        "| Recheck | %s |" % md_escape(json.dumps(rd["entry_states"]["native"], sort_keys=True)),
        "",
    ])

    lines.extend([
        "## Upstream SHA drift",
        "",
        sha_drift["definition"] + ".",
        "",
        "| SHA category | All matched rows | Valid in both |",
        "| --- | ---: | ---: |",
    ])
    for category in ("same", "changed", "baseline_missing", "recheck_missing", "both_missing"):
        lines.append("| %s | %d | %d |" % (
            category.replace("_", " "), sha_drift["all_matched"][category], sha_drift["valid_in_both"][category]))
    lines.append("")
    if sha_drift["changed_rows"]:
        lines.extend([
            "### Rows with changed upstream SHA",
            "",
            "| Row | Stratum | Baseline SHA | Recheck SHA | Compatibility |",
            "| --- | --- | --- | --- | --- |",
        ])
        for row in sha_drift["changed_rows"]:
            lines.append("| %s | %s | %s | %s | %s → %s |" % (
                key_label(row), md_escape(row["stratum"]), sha_short(row["baseline"]["sha"]), sha_short(row["recheck"]["sha"]),
                row["baseline"]["compatible"], row["recheck"]["compatible"]))
        lines.append("")
    else:
        lines.extend(["No matched row changed upstream SHA.", ""])

    if analysis["warnings"]:
        lines.extend(["## Warnings", ""])
        for warning in analysis["warnings"]:
            lines.append("- %s" % md_escape(warning["message"]))
        lines.append("")

    return "\n".join(lines).rstrip() + "\n"


# ---------- output and self-test ----------

def write_text_atomic(path, text):
    directory = os.path.dirname(os.path.abspath(path)) or "."
    os.makedirs(directory, exist_ok=True)
    fd, temporary = tempfile.mkstemp(prefix=".tmp-g10-analysis-", dir=directory, text=True)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            fh.write(text)
        os.replace(temporary, path)
    except Exception:
        try:
            os.unlink(temporary)
        except OSError:
            pass
        raise


def write_outputs(analysis, markdown, json_path, markdown_path):
    machine = json.dumps(analysis, indent=2, sort_keys=True, allow_nan=False) + "\n"
    write_text_atomic(json_path, machine)
    write_text_atomic(markdown_path, markdown)


def assert_close(actual, expected, tolerance=2e-12, label="value"):
    if abs(actual - expected) > tolerance:
        raise AssertionError("%s: got %.17g, expected %.17g" % (label, actual, expected))


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def binomial_upper_tail(x, n, p):
    """Probability that Bin(n, p) is at least x, computed directly for self-tests."""
    return sum(math.comb(n, k) * (p ** k) * ((1.0 - p) ** (n - k)) for k in range(x, n + 1))


def binomial_lower_tail(x, n, p):
    """Probability that Bin(n, p) is at most x, computed directly for self-tests."""
    return sum(math.comb(n, k) * (p ** k) * ((1.0 - p) ** (n - k)) for k in range(0, x + 1))


def tuple_keys(rows):
    return sorted((row["repo"], row["dir"]) for row in rows)


def run_selftest(script_dir):
    # Independent references for common exact intervals. The 0/10 and 10/10 values also have
    # closed forms 1-alpha^(1/n) and alpha^(1/n); the interior values agree with binom.test.
    assert_close(clopper_pearson_interval(0, 10)["upper"], 0.30849710781876083, label="0/10 upper")
    assert_close(clopper_pearson_interval(1, 10)["lower"], 0.002528578544461757, label="1/10 lower")
    assert_close(clopper_pearson_interval(1, 10)["upper"], 0.4450161170281953, label="1/10 upper")
    assert_close(clopper_pearson_interval(5, 10)["lower"], 0.18708602844739852, label="5/10 lower")
    assert_close(clopper_pearson_interval(5, 10)["upper"], 0.8129139715526015, label="5/10 upper")
    assert_close(clopper_pearson_interval(10, 10)["lower"], 0.6915028921812392, label="10/10 lower")
    assert_close(clopper_pearson_interval(1, 2)["lower"], 0.012579117093425053, label="1/2 lower")
    assert_close(clopper_pearson_interval(1, 2)["upper"], 0.9874208829065749, label="1/2 upper")

    # For integer x/n the beta-quantile definition is exactly equivalent to these binomial
    # tail equations. Checking them directly exercises the numerical inverter over a grid.
    for n in range(1, 16):
        for x in range(n + 1):
            interval = clopper_pearson_interval(x, n)
            if x:
                assert_close(binomial_upper_tail(x, n, interval["lower"]), 0.025, label="CP lower tail")
            if x < n:
                assert_close(binomial_lower_tail(x, n, interval["upper"]), 0.025, label="CP upper tail")

    fixture_dir = os.path.join(script_dir, SELFTEST_DIR)
    baseline_path = os.path.join(fixture_dir, "ledger.jsonl")
    recheck_path = os.path.join(fixture_dir, "recheck-g10.jsonl")
    expected_path = os.path.join(fixture_dir, "expected-summary.json")
    if not all(os.path.exists(path) for path in (baseline_path, recheck_path, expected_path)):
        raise AssertionError("self-test fixtures are missing in %s" % fixture_dir)
    with open(expected_path, encoding="utf-8") as fh:
        expected = json.load(fh)

    with tempfile.TemporaryDirectory() as temporary:
        json_path = os.path.join(temporary, "analysis.json")
        markdown_path = os.path.join(temporary, "analysis.md")
        analysis = analyze_files(baseline_path, recheck_path)
        markdown = render_markdown(analysis)
        write_outputs(analysis, markdown, json_path, markdown_path)
        loaded = json.load(open(json_path, encoding="utf-8"))
        rendered_markdown = open(markdown_path, encoding="utf-8").read()

        cov = loaded["coverage"]
        exp_cov = expected["coverage"]
        require(cov["baseline_rows"] == exp_cov["baseline_rows"], "fixture baseline raw row count")
        require(cov["baseline_unique_keys"] == exp_cov["baseline_unique_keys"], "fixture baseline unique key count")
        require(cov["recheck_unique_keys"] == exp_cov["recheck_unique_keys"], "fixture recheck unique key count")
        require(cov["matched_keys"] == exp_cov["matched_keys"], "exact-key matched count")
        require(cov["missing_in_recheck"]["count"] == exp_cov["missing_count"], "missing key count")
        require(cov["extra_in_recheck"]["count"] == exp_cov["extra_count"], "extra key count")
        require(cov["duplicate_keys"]["baseline_count"] == exp_cov["duplicate_baseline_count"], "duplicate baseline key count")
        require(cov["baseline_valid_covered"] == exp_cov["baseline_valid_covered"], "valid baseline coverage numerator")
        require(cov["baseline_valid_keys"] == exp_cov["baseline_valid_keys"], "valid baseline coverage denominator")

        # The same repo with dir '.' must not satisfy the exact key for dir 'subdir'.
        require(tuple_keys(cov["missing_in_recheck"]["rows"]) == [tuple(row) for row in exp_cov["missing_keys"]],
                "exact-key missing rows")
        require(tuple_keys(cov["extra_in_recheck"]["rows"]) == [tuple(row) for row in exp_cov["extra_keys"]],
                "exact-key extra rows")

        matrix = loaded["compatibility_transitions"]["matrix"]
        require(matrix == expected["transition_matrix"], "compatibility transition matrix")
        require(tuple_keys(loaded["fixed_rows"]) == [tuple(row) for row in expected["fixed_rows"]], "fixed rows")
        require(tuple_keys(loaded["regressed_rows"]) == [tuple(row) for row in expected["regressed_rows"]], "regressed rows")
        require(all(row["repo"] != "example/duplicate" for row in loaded["fixed_rows"]), "duplicate last row must win")

        validity_matrix = loaded["validity"]["matched"]["matrix"]
        require(validity_matrix == expected["validity_matrix"], "validity transition matrix")

        exp_comp = expected["compatibility"]
        paired = loaded["compatibility"]["overall"]["paired_valid_both"]
        require(paired["rows"] == exp_comp["paired_rows"], "valid-in-both denominator")
        require(paired["baseline_compatible"] == exp_comp["paired_baseline_compatible"], "paired baseline compatible")
        require(paired["recheck_compatible"] == exp_comp["paired_recheck_compatible"], "paired recheck compatible")
        require(abs(paired["delta_rate"] - exp_comp["paired_delta_rate"]) < 1e-15, "paired compatibility delta")
        strata = {row["stratum"]: row for row in loaded["compatibility"]["per_stratum"]}
        for stratum, rows in exp_comp["paired_rows_by_stratum"].items():
            require(strata[stratum]["paired_valid_both"]["rows"] == rows, "%s paired denominator" % stratum)
        require(strata["lazy_candidate"]["paired_valid_both"]["recheck_compatible"] == exp_comp["lazy_candidate_recheck_compatible"],
                "lazy regression stratum")

        oracle = loaded["oracle_active"]
        exp_oracle = expected["oracle_active"]
        require(oracle["paired_counts"]["valid_in_both"] == exp_oracle["valid_in_both"], "oracle paired denominator")
        require(oracle["paired_counts"]["baseline_oracle_active"] == exp_oracle["baseline_oracle_active"], "baseline oracle-active count")
        require(oracle["paired_counts"]["recheck_oracle_active"] == exp_oracle["recheck_oracle_active"], "recheck oracle-active count")
        require(oracle["paired_counts"]["oracle_active_in_both"] == exp_oracle["oracle_active_in_both"], "oracle-active-in-both count")
        require(oracle["paired_baseline_oracle_active"]["recheck_compatible"] == exp_oracle["paired_baseline_oracle_active_recheck_compatible"],
                "oracle subset recheck compatible")

        diag = loaded["diagnostics"]
        exp_diag = expected["diagnostics"]
        require(diag["baseline"]["diagnostic_lazy_off"]["rows_with_diagnostic"] == exp_diag["baseline_rows_with_diagnostic"],
                "baseline diagnostic count")
        require(diag["baseline"]["diagnostic_lazy_off"]["loader_attributed"] == exp_diag["baseline_loader_attributed"],
                "baseline loader attribution")
        require(diag["recheck"]["diagnostic_lazy_off"]["rows_with_diagnostic"] == exp_diag["recheck_rows_with_diagnostic"],
                "recheck diagnostic count")
        require(diag["matched_diagnostic_presence"]["both"] == exp_diag["matched_presence_both"], "diagnostic presence both")
        require(diag["baseline"]["outcome_markers"]["neither_loaded"] == exp_diag["baseline_neither_loaded"], "neither-loaded count")

        require(loaded["upstream_sha_drift"]["all_matched"] == expected["sha_drift_all_matched"], "SHA drift counts")
        require(loaded["upstream_sha_drift"]["valid_in_both"] == expected["sha_drift_valid_in_both"],
                "valid-both SHA drift counts")

        for heading in (
            "## Coverage", "## Validity", "## Compatibility", "## Compatibility transition matrix",
            "### Fixed rows", "### Regressed rows", "## Oracle-active subset", "## Diagnostics",
            "## Upstream SHA drift",
        ):
            require(heading in rendered_markdown, "markdown heading missing: %s" % heading)
        require("example/fixed" in rendered_markdown and "example/regressed" in rendered_markdown,
                "markdown fixed/regressed rows")
        require("Clopper-Pearson" in rendered_markdown, "markdown interval method")

        bad_path = os.path.join(temporary, "bad.jsonl")
        with open(bad_path, "w", encoding="utf-8") as fh:
            fh.write('{"repo":"example/bad"}\n')
        try:
            read_ledger(bad_path)
        except InputError:
            pass
        else:
            raise AssertionError("malformed ledger row was not rejected")

    return {"fixtures": fixture_dir}


def build_parser():
    parser = argparse.ArgumentParser(
        description="Compare goal-10 recheck JSONL against the original goal-9 ledger using exact (repo, dir) keys.",
        epilog="The analyzer writes both machine-readable JSON and a markdown report. Use --self-test to run the bundled fixture checks.",
    )
    parser.add_argument("baseline", nargs="?", help="original ledger.jsonl")
    parser.add_argument("recheck", nargs="?", help="recheck-g10.jsonl")
    parser.add_argument("json_out", nargs="?", help="output path for machine-readable analysis JSON")
    parser.add_argument("markdown_out", nargs="?", help="output path for markdown report")
    parser.add_argument("--alpha", type=float, default=0.05, help="two-sided interval alpha (default: 0.05)")
    parser.add_argument("--self-test", action="store_true", help="run fixture-based standard-library self-test and exit")
    return parser


def main(argv=None):
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.self_test:
        result = run_selftest(os.path.dirname(os.path.abspath(__file__)))
        print("self-test passed (fixtures: %s)" % result["fixtures"])
        return 0
    missing = [name for name in ("baseline", "recheck", "json_out", "markdown_out") if getattr(args, name) is None]
    if missing:
        parser.error("the following arguments are required: %s" % ", ".join(missing))
    try:
        input_paths = {os.path.realpath(args.baseline), os.path.realpath(args.recheck)}
        output_paths = {os.path.realpath(args.json_out), os.path.realpath(args.markdown_out)}
        if len(output_paths) != 2:
            raise ValueError("JSON and markdown output paths must be different")
        if input_paths & output_paths:
            raise ValueError("output paths must not overwrite either input ledger")
        analysis = analyze_files(args.baseline, args.recheck, args.alpha)
        markdown = render_markdown(analysis)
        write_outputs(analysis, markdown, args.json_out, args.markdown_out)
    except (InputError, ValueError, OSError) as error:
        print("g10_recheck_analyze: error: %s" % error, file=sys.stderr)
        return 2
    print("wrote %s and %s" % (args.json_out, args.markdown_out))
    return 0


if __name__ == "__main__":
    sys.exit(main())
