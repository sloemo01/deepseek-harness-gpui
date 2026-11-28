#!/usr/bin/env python3
"""Produce the localization coverage diff between the TypeScript oracle and the
Rust/GPUI rewrite.

Outputs:
- l10n_diff_report.json  machine-readable full report
- REPORT.md              human summary tables

Fact labelling:
- [verified]  direct comparison of extracted keys/values from source files.
- [inference] package-level namespace attribution (documented in README.md).
"""
import json
import pathlib

HERE = pathlib.Path(__file__).resolve().parent
TS = json.loads((HERE / "ts_inventory.json").read_text())
TSV = json.loads((HERE / "ts_values.json").read_text())
RS = json.loads((HERE / "rust_inventory.json").read_text())

LANGS = ["en", "zh", "ja", "es", "fr", "de", "ru", "pt"]

report = {"generated_table": {}, "ts_language_completeness": {}, "namespaces": {}, "unit_comparisons": {}}

# ---------------------------------------------------------------- generated table vs TS
NS_TS_FILES = {
    "common": {lang: f"packages/client/locale/src/locales/{lang}.ts" for lang in LANGS},
    "sidebar": {lang: "packages/client/ui-sidebar/src/client/locales.ts" for lang in LANGS},
    "conversation": {lang: "packages/client/ui-conversation/src/client/locales.ts" for lang in LANGS},
}

# build ts key->value per ns/lang; dict name inside file == lang for the multi-dict files,
# and for common each file holds one dict named after its language.
ts_kv = {}  # (ns, lang) -> {key: value}
ts_keys = {}
unresolved_refs = []
for ns, langmap in NS_TS_FILES.items():
    for lang, rel in langmap.items():
        filedata = TSV.get(rel, {})
        kv = {}
        for dictname, entries in filedata.items():
            if dictname.lower() != lang and ns == "common":
                # common files: dict name matches file lang; tolerate any single dict
                pass
            if ns != "common" and dictname.lower() != lang:
                continue
            for key, ent in entries.items():
                if "value" in ent:
                    kv[key] = ent["value"]
                else:
                    unresolved_refs.append({"ns": ns, "lang": lang, "key": key, "ref": ent.get("ref")})
        ts_kv[(ns, lang)] = kv

# rust generated rows per ns/lang
rs_kv = {}
for row in RS["generated_rows"]:
    rs_kv.setdefault((row["ns"], row["lang"]), {})[row["key"]] = row["msg"]

gen_report = {}
for ns in NS_TS_FILES:
    zh_keys = set(ts_kv.get((ns, "zh"), {}))
    nsr = {"ts_zh_key_count": len(zh_keys), "langs": {}, "missing_in_rust": {}, "extra_in_rust": {}, "value_mismatches": {}}
    for lang in LANGS:
        tsl = ts_kv.get((ns, lang), {})
        rsl = rs_kv.get((ns, lang), {})
        missing = sorted(set(tsl) - set(rsl))
        extra = sorted(set(rsl) - set(tsl))
        mism = []
        for key in sorted(set(tsl) & set(rsl)):
            if tsl[key] != rsl[key]:
                mism.append({"key": key, "ts": tsl[key], "rust": rsl[key]})
        nsr["langs"][lang] = {"ts_keys": len(tsl), "rust_keys": len(rsl),
                              "missing_in_rust": len(missing), "extra_in_rust": len(extra),
                              "value_mismatches": len(mism)}
        if missing:
            nsr["missing_in_rust"][lang] = missing
        if extra:
            nsr["extra_in_rust"][lang] = extra
        if mism:
            nsr["value_mismatches"][lang] = mism
    # zh-source-of-truth coverage in rust zh
    rs_zh = rs_kv.get((ns, "zh"), {})
    nsr["zh_keys_missing_in_rust_zh"] = sorted(zh_keys - set(rs_zh))
    gen_report[ns] = nsr
report["generated_table"] = gen_report
report["unresolved_ts_refs"] = unresolved_refs

# ---------------------------------------------------------------- TS-side language completeness
ts_completeness = {}
for rel, fdata in TS["files"].items():
    dicts = fdata["dicts"]
    zh_keys = None
    en_keys = None
    for name, d in dicts.items():
        if d["lang"] == "zh":
            zh_keys = set(d["keys"])
        if d["lang"] == "en":
            en_keys = set(d["keys"])
    base = zh_keys or en_keys
    if not base:
        continue
    gaps = {}
    for name, d in dicts.items():
        if d["lang"] in (None, "zh"):
            continue
        missing = sorted(base - set(d["keys"]))
        extra = sorted(set(d["keys"]) - base)
        if missing or extra:
            gaps[name] = {"missing_vs_zh": missing, "extra_vs_zh": extra}
    if gaps:
        ts_completeness[rel] = gaps
report["ts_language_completeness"]["files_with_gaps"] = ts_completeness
report["ts_language_completeness"]["file_count_with_gaps"] = len(ts_completeness)
report["ts_language_completeness"]["file_count_total"] = len(TS["files"])

# ---------------------------------------------------------------- namespace inventory
# verified: register call sites; inference: ns literal resolution + key attribution by package
ns_const_lookup = {}
for nc in TS.get("ns_consts", []):
    ns_const_lookup[(nc["file"], nc["ident"])] = nc["ns"]

TS_ROOT = pathlib.Path("/Users/devin/repos/deepseek-harness")
_ident_cache = {}

def resolve_ident(pkg, ident):
    """Inference: find `const IDENT = 'ns'` anywhere in the package's client src."""
    key = (pkg, ident)
    if key in _ident_cache:
        return _ident_cache[key]
    import re as _re
    found = None
    pkg_dir = TS_ROOT / "packages" / "client" / pkg / "src"
    if pkg_dir.is_dir():
        for f in sorted(pkg_dir.rglob("*.ts")):
            if "node_modules" in f.parts:
                continue
            try:
                text = f.read_text(encoding="utf-8")
            except Exception:
                continue
            m = _re.search(_re.escape(ident) + _re.escape(" = '") + r"([^']+)'", text)
            if m:
                found = m.group(1)
                break
    _ident_cache[key] = found
    return found

registers = []
for reg in TS["registers"]:
    ns = reg["ns_literal"]
    if ns is None:
        ident = reg["arg"].split(".")[-1].strip()
        ns = ns_const_lookup.get((reg["file"], ident))
        if ns is None and ident.isupper() or ns is None and ident == "namespace" or ns is None and ident.endswith("_NS") or ns is None and ident == "NS":
            ns = resolve_ident(reg["package"], ident)
    registers.append({**reg, "ns_resolved": ns})

# package-level zh key unions (inference: attributed to the package's namespaces)
pkg_keys = {}
for rel, fdata in TS["files"].items():
    pkg = fdata["package"]
    keys = pkg_keys.setdefault(pkg, set())
    for name, d in fdata["dicts"].items():
        if d["lang"] == "zh":
            keys.update(d["keys"])
# fallback: packages with no zh use en
for rel, fdata in TS["files"].items():
    pkg = fdata["package"]
    if pkg not in pkg_keys:
        keys = pkg_keys.setdefault(pkg, set())
        for name, d in fdata["dicts"].items():
            if d["lang"] == "en":
                keys.update(d["keys"])

# unique namespaces and counts
ns_map = {}
for reg in registers:
    ns = reg["ns_resolved"]
    if ns:
        ns_map.setdefault(ns, {"packages": set(), "register_files": set()})
        ns_map[ns]["packages"].add(reg["package"])
        ns_map[ns]["register_files"].add(reg["file"])
ns_out = {}
for ns, info in sorted(ns_map.items()):
    pkgs = sorted(info["packages"])
    key_count = sum(len(pkg_keys.get(p, set())) for p in pkgs)
    ns_out[ns] = {"packages": pkgs, "approx_key_count": key_count,
                  "register_files": sorted(info["register_files"])}
report["namespaces"]["resolved"] = ns_out
report["namespaces"]["unresolved_register_sites"] = [r for r in registers if not r["ns_resolved"]]
report["namespaces"]["register_site_count"] = len(registers)

# rust namespaces: generated table ns + NAMESPACE consts in scanned files + unit crates
rust_ns = {}
for row in RS["generated_rows"]:
    rust_ns.setdefault(row["ns"], set()).add("crates/ui-prelude/src/generated/locales.rs")
report["namespaces"]["rust_generated_ns"] = sorted(rust_ns)

# ---------------------------------------------------------------- unit comparisons
# inference: crate package name matches TS package name; compare zh key sets.
def ts_pkg_zh_keys(pkg):
    keys = set()
    got_zh = False
    for rel, fdata in TS["files"].items():
        if fdata["package"] != pkg:
            continue
        for name, d in fdata["dicts"].items():
            if d["lang"] == "zh":
                got_zh = True
                keys.update(d["keys"])
    if not got_zh:
        for rel, fdata in TS["files"].items():
            if fdata["package"] != pkg:
                continue
            for name, d in fdata["dicts"].items():
                if d["lang"] == "en":
                    keys.update(d["keys"])
    return keys


unit_comp = {}
for rel, consts in RS.get("scanned_tables", {}).items():
    # crate path crates/client/<pkg>/...
    parts = rel.split("/")
    pkg = parts[2] if len(parts) > 2 else None
    if not pkg:
        continue
    ts_keys = ts_pkg_zh_keys(pkg)
    entry = {"ts_package": pkg, "ts_zh_or_en_keys": len(ts_keys), "tables": {}}
    for cname, entries in consts["pair_tables"].items():
        rust_keys = set(entries)
        entry["tables"][cname] = {
            "rust_key_count": len(rust_keys),
            "missing_in_rust": sorted(ts_keys - rust_keys),
            "extra_in_rust": sorted(rust_keys - ts_keys),
        }
    for t in consts["triple_rows"]:
        rust_keys = {r["key"] for r in t["rows"]}
        entry["tables"][t["const"]] = {
            "rust_key_count": len(rust_keys),
            "missing_in_rust": sorted(ts_keys - rust_keys),
            "extra_in_rust": sorted(rust_keys - ts_keys),
        }
    for kname, keys in consts["key_arrays"].items():
        rust_keys = set(keys)
        entry["tables"][kname] = {
            "rust_key_count": len(rust_keys), "keys_only_no_messages": True,
            "missing_in_rust": sorted(ts_keys - rust_keys),
            "extra_in_rust": sorted(rust_keys - ts_keys),
        }
    unit_comp[rel] = entry

# enum tables
for unit, e in RS.get("enum_tables", {}).items():
    parts = unit.split("/")
    pkg = parts[2] if len(parts) > 2 else None
    ts_keys = ts_pkg_zh_keys(pkg)
    rust_keys = set(e["keys"])
    unit_comp[unit + "/keys.rs"] = {
        "ts_package": pkg, "ts_zh_or_en_keys": len(ts_keys),
        "tables": {"enum_keys": {
            "rust_key_count": len(rust_keys),
            "missing_in_rust": sorted(ts_keys - rust_keys),
            "extra_in_rust": sorted(rust_keys - ts_keys),
        }},
    }
report["unit_comparisons"] = unit_comp

# aggregated rollup: union of all rust keys per client crate package vs ts package keys
pkg_rollup = {}
crate_keys = {}
for rel, consts in RS.get("scanned_tables", {}).items():
    parts = rel.split("/")
    pkg = parts[2] if len(parts) > 2 else None
    if not pkg:
        continue
    keys = crate_keys.setdefault(pkg, set())
    for cname, entries in consts["pair_tables"].items():
        if cname in ("ZH", "zh"):  # count once per table set; langs mirror each other
            keys.update(entries)
    for t in consts["triple_rows"]:
        keys.update(r["key"] for r in t["rows"] if r["lang"] == "zh")
    for kname, arr in consts["key_arrays"].items():
        keys.update(arr)
for unit, e in RS.get("enum_tables", {}).items():
    parts = unit.split("/")
    pkg = parts[2] if len(parts) > 2 else None
    if pkg:
        crate_keys.setdefault(pkg, set()).update(e["keys"])
# pair tables captured only under ZH above; also union EN-named for files keyed differently
for rel, consts in RS.get("scanned_tables", {}).items():
    parts = rel.split("/")
    pkg = parts[2] if len(parts) > 2 else None
    if not pkg:
        continue
    keys = crate_keys.setdefault(pkg, set())
    for cname, entries in consts["pair_tables"].items():
        keys.update(entries)  # union across langs is the same set; cheap and safe

for pkg, keys in sorted(crate_keys.items()):
    ts_keys = ts_pkg_zh_keys(pkg)
    pkg_rollup[pkg] = {
        "ts_key_count": len(ts_keys),
        "rust_key_count": len(keys),
        "missing_in_rust": sorted(ts_keys - keys),
        "extra_in_rust": sorted(keys - ts_keys),
    }
report["package_rollup"] = pkg_rollup

(HERE / "l10n_diff_report.json").write_text(json.dumps(report, indent=1, ensure_ascii=False))

# ---------------------------------------------------------------- markdown summary
lines = ["# L10n coverage diff summary", ""]
lines.append("## Generated table drift (verified: common/sidebar/conversation)")
lines.append("")
lines.append("| namespace | lang | ts keys | rust keys | missing in rust | extra in rust | value mismatches |")
lines.append("|---|---|---|---|---|---|---|")
for ns, nsr in gen_report.items():
    for lang in LANGS:
        l = nsr["langs"][lang]
        lines.append(f"| {ns} | {lang} | {l['ts_keys']} | {l['rust_keys']} | {l['missing_in_rust']} | {l['extra_in_rust']} | {l['value_mismatches']} |")
lines.append("")
for ns, nsr in gen_report.items():
    if nsr["zh_keys_missing_in_rust_zh"]:
        lines.append(f"- **{ns}**: {len(nsr['zh_keys_missing_in_rust_zh'])} zh source-of-truth keys absent from the Rust zh table")
lines.append("")
lines.append("## TS oracle internal completeness")
lines.append(f"- files with language gaps vs zh/en base: {report['ts_language_completeness']['file_count_with_gaps']} of {report['ts_language_completeness']['file_count_total']}")
lines.append("")
lines.append("## Namespace coverage")
lines.append(f"- resolved TS namespaces: {len(ns_out)}; register sites: {len(registers)}; unresolved sites: {len(report['namespaces']['unresolved_register_sites'])}")
lines.append(f"- rust generated-table namespaces: {report['namespaces']['rust_generated_ns']}")
lines.append("")
lines.append("| namespace | packages | approx keys | in rust generated table |")
lines.append("|---|---|---|---|")
for ns, info in ns_out.items():
    lines.append(f"| {ns} | {', '.join(info['packages'])} | {info['approx_key_count']} | {'yes' if ns in rust_ns else 'no'} |")
lines.append("")
lines.append("## Per-unit comparisons (inference: package-level key attribution)")
lines.append("")
lines.append("| rust table file | ts package | ts keys | rust keys | missing in rust | extra in rust |")
lines.append("|---|---|---|---|---|---|")
for rel, comp in sorted(unit_comp.items()):
    for tname, t in comp["tables"].items():
        lines.append(f"| {rel} :: {tname} | {comp['ts_package']} | {comp['ts_zh_or_en_keys']} | {t['rust_key_count']} | {len(t['missing_in_rust'])} | {len(t['extra_in_rust'])} |")

lines.append("")
lines.append("## Aggregated per-package rollup (inference: crate package == TS package)")
lines.append("")
lines.append("| package | ts keys | rust keys (union) | missing in rust | extra in rust |")
lines.append("|---|---|---|---|---|")
for pkg, roll in sorted(pkg_rollup.items()):
    lines.append(f"| {pkg} | {roll['ts_key_count']} | {roll['rust_key_count']} | {len(roll['missing_in_rust'])} | {len(roll['extra_in_rust'])} |")

(HERE / "REPORT.md").write_text("\n".join(lines) + "\n")
print("wrote l10n_diff_report.json and REPORT.md")
for ns, nsr in gen_report.items():
    tot_miss = sum(l["missing_in_rust"] for l in nsr["langs"].values())
    tot_mism = sum(l["value_mismatches"] for l in nsr["langs"].values())
    print(ns, "missing:", tot_miss, "mismatches:", tot_mism)
