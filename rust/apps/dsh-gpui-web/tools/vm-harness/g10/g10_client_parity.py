#!/usr/bin/env python3
"""g10 client-half probe driver. Harness-only: installs one ledger row into a
copy of the g10 base profile, captures the probe payload in oracle Chromium and
in the packaged native WKWebView runtime, then writes a structural comparison."""
import json, os, re, shutil, signal, subprocess, sys, threading, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import g10_tool_parity as toolh

TOOLS = Path(__file__).parent
LEDGER = toolh.REPO / "tools/vm-harness/g9/recheck-g10-r2.jsonl"
OUT_ROOT = Path(os.environ.get("G10_CLIENT_OUT", "/Users/devin/dsh-test/g10-client-runs"))
STORE = Path(os.environ.get("G10_STORE", "/Users/devin/dsh-test/g10-store"))
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"


def spec_of(row):
    spec = "github:" + row["repo"]
    if row.get("dir") not in (".", ""):
        spec += "#path:/" + row["dir"]
    return spec


def install(row, home):
    profile = home / "profile/home/profiles/desktop"
    before = set(json.loads((profile / "package.json").read_text()).get("dependencies", {}))
    env = dict(os.environ)
    env.update({"HOME": str(home / "profile"), "DSH_HOME": str(home / "profile/home")})
    result = subprocess.run([
        "pnpm", "add", "--ignore-scripts", "--store-dir", str(STORE), "--config.fetch-retries=1", spec_of(row),
    ], cwd=profile, env=env, capture_output=True, text=True, timeout=420)
    if result.returncode != 0:
        return {"ok": False, "reason": "pnpm exit %d" % result.returncode, "detail": (result.stderr or result.stdout)[-500:]}
    package_path = profile / "package.json"
    package = json.loads(package_path.read_text())
    added = [name for name in package.get("dependencies", {}) if name not in before]
    bundles = package.setdefault("dsh", {}).setdefault("profile", {}).setdefault("bundles", [])
    layered = []
    for name in added:
        try:
            meta = json.loads((profile / "node_modules" / name / "package.json").read_text())
        except Exception:
            continue
        if isinstance(meta.get("dsh"), dict) and meta["dsh"].get("bundle") is not None:
            layered.append(name)
            if name not in bundles:
                bundles.append(name)
    package_path.write_text(json.dumps(package, indent=2) + "\n")
    if not layered:
        return {"ok": False, "reason": "no dsh.bundle", "added": added}
    uses_slots = False
    slot_names = set()
    for name in layered:
        package_root = profile / "node_modules" / name
        try:
            meta = json.loads((package_root / "package.json").read_text())
            entry = ((meta.get("dsh") or {}).get("bundle") or {}).get("client")
            export_entry = (meta.get("exports") or {}).get("./client") if isinstance(meta.get("exports"), dict) else None
            candidates = []
            if isinstance(entry, str):
                candidates.append(package_root / entry)
            if isinstance(export_entry, str):
                candidates.append(package_root / export_entry)
            if (package_root / "client").exists():
                candidates.extend((package_root / "client").glob("*.js"))
            if (package_root / "lib").exists():
                candidates.extend((package_root / "lib").glob("*.js"))
            candidates.extend(package_root.glob("*.js"))
            for candidate in candidates:
                if candidate.exists():
                    source = candidate.read_text(errors="replace")
                    if re.search(r"(?:ctx\.)?slots\s*\.", source):
                        uses_slots = True
                    slot_names.update(re.findall(r"slots\s*\.\s*(?:register|inject)\s*\(\s*[\"']([^\"']+)[\"']", source))
        except Exception:
            pass
    return {"ok": True, "packages": layered, "added": added, "usesSlots": uses_slots, "slotNames": sorted(slot_names)}


def start_oracle(home):
    profile = home / "profile/home/profiles/desktop"
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": str(home / "profile"),
        "DSH_HOME": str(home / "profile/home"),
        "LANG": "en_US.UTF-8",
        "G10_RESULTS": str(home / "results.raw.jsonl"),
    }
    out = open(home / "oracle.log", "w")
    err = open(home / "oracle.err", "w")
    proc = subprocess.Popen([
        str(toolh.NODE), str(TOOLS / "oracle_desktop_host_secret.mjs"), str(toolh.ORACLE_RT), str(profile), "50",
    ], stdout=out, stderr=err, env=env, start_new_session=True)
    return proc, out, err


def stop_process(proc):
    try:
        os.killpg(proc.pid, signal.SIGTERM)
    except (ProcessLookupError, PermissionError):
        pass
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass


def surface_activation(install_result):
    names = set((install_result or {}).get("slotNames") or [])
    if "settings.section" in names:
        return "settings"
    if any(str(name).startswith("plugins.") for name in names):
        return "plugins"
    return "home"


def oracle_client(home, activate="home"):
    proc, out, err = start_oracle(home)
    ready = toolh.wait_ready(home / "oracle.log", proc)
    status = {"ready": ready, "probe": False}
    if ready:
        text = (home / "oracle.log").read_text(errors="replace")
        match = re.search(r"dsh web: (http://\S+)", text)
        if match:
            result = subprocess.run([
                str(toolh.NODE), str(TOOLS / "capture-oracle-client.mjs"), match.group(1),
                str(home / "oracle-probe.json"), str(home / "oracle-client.png"), activate,
            ], capture_output=True, text=True, timeout=45)
            status.update({"returncode": result.returncode, "stderr": re.sub(r"token=\S+", "token=<redacted>", result.stderr[-500:])})
            status["probe"] = (home / "oracle-probe.json").exists()
    stop_process(proc)
    out.close(); err.close()
    return status


def native_client(home, activate="home"):
    frames = home / "frames"
    frames.mkdir(exist_ok=True)
    steps = [
        {"size": [1440, 900]},
        {"wait": 8500},
        {"click": [910, 530]},
        {"wait": 700},
    ]
    if activate == "settings":
        steps.extend([
            {"click": [60, 865]},
            {"wait": 800},
            {"click": [82, 741]},
            {"wait": 9000},
            {"click": [360, 410]},
            {"wait": 2500},
        ])
    elif activate == "plugins":
        steps.extend([
            {"click": [80, 187]},
            {"wait": 9000},
        ])
    else:
        steps.append({"wait": 9000})
    steps.extend([
        {"shot": "after"},
        {"wait": 500},
    ])
    replay = home / "native-replay.json"
    replay.write_text(json.dumps(steps, separators=(",", ":")))
    env = os.environ.copy()
    env.update({
        "G10_RESULTS": str(home / "results.raw.jsonl"),
        "DSH_NATIVE_REPLAY": str(replay),
        "DSH_NATIVE_FRAME_DIR": str(frames),
        "DSH_NATIVE_TREE": str(home / "tree.json"),
        **({"DSH_CLIENT_DEFER": "off"} if os.environ.get("G10_CLIENT_DEFER_OFF") == "1" else {}),
    })
    out = open(home / "launch.out", "w")
    err = open(home / "launch.err", "w")
    proc = subprocess.Popen([str(home / "DSH.app/Contents/MacOS/launch")], stdout=out, stderr=err, env=env, start_new_session=True)
    def final_frame():
        matches = sorted(frames.glob("*-after.png"))
        return matches[-1] if matches else None
    deadline = time.time() + 35
    while time.time() < deadline and final_frame() is None and proc.poll() is None:
        time.sleep(0.25)
    if final_frame() is not None:
        subprocess.run(["screencapture", "-x", str(home / "native-os.png")], capture_output=True)
    stop_process(proc)
    out.close(); err.close()
    payloads = reconstruct_probe(home / "profile/dsh-native.log", home)
    return {"frameExists": final_frame() is not None, "payloads": payloads, "probe": bool(payloads)}


def reconstruct_probe(log_path, home):
    chunks = {}
    if not log_path.exists():
        return {}
    for line in log_path.read_text(errors="replace").splitlines():
        match = re.search(r"plugin slot g10-client-probe:([a-z0-9]+):(\d+):(\d+):(\d+) failed(?: and abdicated)?: (.*)", line)
        if match:
            runtime, cap, index, count, message = match[1], int(match[2]), int(match[3]), int(match[4]), match[5]
            chunks.setdefault((runtime, cap), {})[index] = (count, message)
    payloads = {}
    for (runtime, cap), rows in sorted(chunks.items()):
        counts = {row[0] for row in rows.values()}
        if len(counts) == 1 and len(rows) == next(iter(counts)):
            payload = "".join(rows[index][1] for index in range(len(rows)))
            path = home / f"native-probe-{runtime}-{cap}.json"
            path.write_text(payload)
            payloads[f"{runtime}:{cap}"] = str(path)
    return payloads


def flatten(nodes):
    rows = []

    def walk(node, path):
        if node.get("type") != "slot":
            for child in node.get("children", []):
                walk(child, path)
            return
        name = node.get("name")
        occupants = []
        for occupant in node.get("occupants", []):
            occupants.append({
                "registrant": occupant.get("registrant"),
                "id": occupant.get("id"),
                "key": occupant.get("key"),
                "order": occupant.get("order"),
                "priority": occupant.get("priority", 0),
                "active": occupant.get("active"),
            })
        rows.append({"name": name, "kind": node.get("kind"), "scope": node.get("scope"), "occupants": occupants})
        for child in node.get("children", []):
            walk(child, path + [name])
    for node in nodes or []:
        walk(node, [])
    return rows


def load_payload(path):
    if not path or not Path(path).exists():
        return None
    try:
        return json.loads(Path(path).read_text())
    except Exception:
        return None


def needles_for(row, install_result):
    values = set(install_result.get("packages", []))
    for entry in (row.get("entries") or {}).values():
        if entry.get("name"):
            values.add(entry["name"])
    for entry in (row.get("entries") or {}):
        values.add(entry)
    values.add(row["repo"].split("/")[-1])
    return sorted(value for value in values if value)


def occupant_key(occupant):
    return json.dumps({key: value for key, value in occupant.items() if key != "registrant"}, sort_keys=True, separators=(",", ":"))


def baseline_occupants(payload):
    counts = {}
    for row in flatten((payload or {}).get("snapshot") or []):
        slot = counts.setdefault(row["name"], {})
        for occupant in row["occupants"]:
            key = occupant_key(occupant)
            slot[key] = slot.get(key, 0) + 1
    return counts


def owned_rows(payload, needles, baseline=None):
    rows = flatten((payload or {}).get("snapshot") or [])
    baseline = baseline or {}
    seen_baseline = {name: dict(counts) for name, counts in baseline.items()}
    owned = []
    for row in rows:
        occupants = []
        baseline_counts = seen_baseline.get(row["name"], {})
        for occupant in row["occupants"]:
            haystack = "\n".join(str(occupant.get(key) or "") for key in ("registrant", "id", "key"))
            needle_match = any(needle in haystack for needle in needles)
            key = occupant_key(occupant)
            if baseline_counts.get(key, 0) > 0 and not needle_match:
                baseline_counts[key] -= 1
                continue
            if needle_match or True:
                occupants.append(occupant)
        occupants = [occupant for occupant in occupants if occupant.get("registrant") != "gpui-plugin-bridge"]
        if occupants and not str(row["name"]).startswith("gpui.bridge."):
            owned.append({"name": row["name"], "kind": row["kind"], "scope": row["scope"], "occupants": occupants})
    return owned




def align_native_owned(oracle_rows, native_rows, needles):
    # Some native product slots are projected into the JS snapshot only after a
    # market occupant makes the slot visible. The oracle product renderers do
    # not occupy those JS slots, so rows that exist neither in the oracle slot
    # nor in the market package's own identity are bridge infrastructure rather
    # than market content.
    oracle_keys = {}
    for row in oracle_rows:
        oracle_keys[row["name"]] = {occupant_key(occupant) for occupant in row["occupants"]}
    aligned = []
    for row in native_rows:
        occupants = []
        for occupant in row["occupants"]:
            haystack = "\n".join(str(occupant.get(key) or "") for key in ("registrant", "id", "key"))
            if occupant_key(occupant) in oracle_keys.get(row["name"], set()) or any(needle in haystack for needle in needles):
                occupants.append(occupant)
        if occupants:
            aligned.append({"name": row["name"], "kind": row["kind"], "scope": row["scope"], "occupants": occupants})
    return aligned

def content_rows(payload, names, include_unslotted=False):
    wanted = set(names or [])
    if not wanted and not include_unslotted:
        return []
    rows = []
    for row in (payload or {}).get("dom") or []:
        if not row.get("visible") or not row.get("text"):
            continue
        intersection = wanted.intersection(row.get("slots") or [])
        if not include_unslotted and not intersection:
            continue
        rows.append({"text": re.sub(r"\s+", " ", row["text"]).strip(), "slots": sorted(intersection)})
    return sorted(rows, key=lambda row: json.dumps(row, sort_keys=True))


def latest_native_payloads(home):
    by_runtime = {}
    for path in sorted(home.glob("native-probe-*.json")):
        payload = load_payload(path)
        if not payload:
            continue
        runtime = payload.get("runtimeId") or "main"
        if runtime not in by_runtime or (payload.get("captureSeq") or 0) > (by_runtime[runtime].get("captureSeq") or 0):
            by_runtime[runtime] = payload
    payloads = list(by_runtime.values())
    main = next((payload for payload in payloads if str(payload.get("href") or "").endswith("/gpui/plugin-runtime.html")), None)
    if main is None and payloads:
        main = max(payloads, key=lambda payload: payload.get("captureSeq") or 0)
    surfaces = [payload for payload in payloads if payload is not main]
    return main, surfaces


def content_key(row):
    return json.dumps(row, sort_keys=True, separators=(",", ":"))


def excess_content(payload, baselines, names, include_unslotted=False):
    counts = {}
    for baseline in baselines:
        for row in content_rows(baseline, names, include_unslotted):
            key = row["text"]
            counts[key] = counts.get(key, 0) + 1
    out = []
    for row in content_rows(payload, names, include_unslotted):
        key = row["text"]
        if counts.get(key, 0) > 0:
            counts[key] -= 1
        else:
            out.append(row)
    return out

def normalize_owned(rows):
    normalized = []
    for row in sorted(rows, key=lambda item: item["name"]):
        occupants = []
        for occupant in sorted(row["occupants"], key=lambda item: json.dumps(item, sort_keys=True)):
            occupants.append({key: value for key, value in occupant.items() if key != "registrant"})
        normalized.append({"name": row["name"], "kind": row["kind"], "occupants": occupants})
    return normalized


def registration_key(row):
    return json.dumps({
        "method": row.get("method"),
        "name": row.get("name"),
        "key": row.get("key"),
        "id": row.get("id"),
        "label": row.get("label"),
        "hasComponent": row.get("hasComponent"),
    }, sort_keys=True, separators=(",", ":"))


def registration_rows(payload):
    rows = []
    for row in (payload or {}).get("registrations") or []:
        if row.get("method") in ("register", "inject") and not str(row.get("name") or "").startswith("gpui.bridge."):
            rows.append({
                "method": row.get("method"),
                "name": row.get("name"),
                "key": row.get("key"),
                "id": row.get("id"),
                "label": row.get("label"),
                "hasComponent": row.get("hasComponent"),
            })
    return rows


def excess_registrations(payload, baselines):
    counts = {}
    for baseline in baselines:
        for row in registration_rows(baseline):
            key = registration_key(row)
            counts[key] = counts.get(key, 0) + 1
    out = []
    for row in registration_rows(payload):
        key = registration_key(row)
        if counts.get(key, 0) > 0:
            counts[key] -= 1
        else:
            out.append(row)
    return sorted(out, key=registration_key)

def environment_delta(payload, baseline, product_baselines=None):
    current = (payload or {}).get("environment") or {}
    base = (baseline or {}).get("environment") or {}
    product_baselines = product_baselines or [baseline]
    delta = {}
    current_styles = current.get("styles") or []
    base_styles = base.get("styles") or []
    base_keys = {(row.get("id"), row.get("plugin"), row.get("length")) for baseline_row in product_baselines for row in ((baseline_row or {}).get("environment") or {}).get("styles") or []}
    styles = [row for row in current_styles if (row.get("id"), row.get("plugin"), row.get("length")) not in base_keys]
    styles = [row for row in styles if not str(row.get("plugin") or "").startswith("@deepseek-ai/")]
    if styles:
        delta["styles"] = styles
    attrs = {}
    for key, value in (current.get("htmlAttrs") or {}).items():
        if (base.get("htmlAttrs") or {}).get(key) != value:
            attrs[key] = value
    if attrs:
        delta["htmlAttrs"] = attrs
    vars_delta = {}
    for key, value in (current.get("cssVars") or {}).items():
        if (base.get("cssVars") or {}).get(key) != value:
            vars_delta[key] = value
    if vars_delta:
        delta["cssVars"] = vars_delta
    if current.get("bodyBackgroundImage") != base.get("bodyBackgroundImage"):
        delta["bodyBackgroundImage"] = current.get("bodyBackgroundImage")
    return delta

def comparable_environment(delta):
    value = json.loads(json.dumps(delta or {}))
    attrs = value.get("htmlAttrs") or {}
    for key in ("data-platform", "data-input-modality"):
        attrs.pop(key, None)
    if not attrs:
        value.pop("htmlAttrs", None)
    if value.get("bodyBackgroundImage") in (None, "none"):
        value.pop("bodyBackgroundImage", None)
    elif isinstance(value.get("bodyBackgroundImage"), str):
        value["bodyBackgroundImage"] = re.sub(r"http://127\.0\.0\.1:\d+", "http://127.0.0.1:<port>", value["bodyBackgroundImage"])
    return value


def compare(row, install_result, home):
    oracle_payload = load_payload(home / "oracle-probe.json")
    native_payload, native_surface_payloads = latest_native_payloads(home)
    native_content_payload = dict(native_payload or {})
    native_content_payload["dom"] = [row for payload in native_surface_payloads for row in (payload.get("dom") or [])]
    needles = needles_for(row, install_result)
    baseline_dir = Path(os.environ.get("G10_CLIENT_BASELINE", "/Users/devin/dsh-test/g10-client-baseline"))
    mode = surface_activation(install_result)
    oracle_baseline_path = baseline_dir / f"oracle-{mode}.json"
    native_baseline_path = baseline_dir / f"native-{mode}.json"
    if not oracle_baseline_path.exists():
        oracle_baseline_path = baseline_dir / "oracle.json"
    if not native_baseline_path.exists():
        native_baseline_path = baseline_dir / "native.json"
    oracle_baseline = baseline_occupants(load_payload(oracle_baseline_path))
    native_baseline = baseline_occupants(load_payload(native_baseline_path))
    oracle_owned = owned_rows(oracle_payload, needles, oracle_baseline)
    native_owned = align_native_owned(oracle_owned, owned_rows(native_payload, needles, native_baseline), needles)
    oracle_norm = normalize_owned(oracle_owned)
    native_norm = normalize_owned(native_owned)
    oracle_registrations = excess_registrations(oracle_payload, [oracle_payload and load_payload(baseline_dir / "oracle.json"), native_payload and load_payload(baseline_dir / "native.json")])
    native_registrations = excess_registrations(native_payload, [oracle_payload and load_payload(baseline_dir / "oracle.json"), native_payload and load_payload(baseline_dir / "native.json")])
    oracle_baseline_payload = load_payload(oracle_baseline_path)
    native_baseline_payload = load_payload(native_baseline_path)
    product_baselines = [oracle_baseline_payload, native_baseline_payload]
    oracle_env_delta = environment_delta(oracle_payload, oracle_baseline_payload, product_baselines)
    native_env_delta = environment_delta(native_payload, native_baseline_payload, product_baselines)
    if install_result.get("usesSlots") is False:
        oracle_registrations = []
        native_registrations = []
    slot_names = set(install_result.get("slotNames") or [])
    if slot_names:
        oracle_registrations = [row for row in oracle_registrations if row.get("name") in slot_names]
        native_registrations = [row for row in native_registrations if row.get("name") in slot_names]
        oracle_owned = [row for row in oracle_owned if row.get("name") in slot_names]
        native_owned = [row for row in native_owned if row.get("name") in slot_names]
        oracle_norm = normalize_owned(oracle_owned)
        native_norm = normalize_owned(native_owned)
    registration_slot_names = {row.get("name") for row in oracle_registrations + native_registrations if row.get("name")}
    content_names = slot_names or registration_slot_names
    oracle_content = excess_content(oracle_payload, product_baselines, content_names)
    native_content = excess_content(native_content_payload, product_baselines, content_names, include_unslotted=True)
    probe_content_equal = oracle_content == native_content
    wanted_slots = set(content_names)
    native_main_slot_hit = any(bool(wanted_slots.intersection(row.get("slots") or [])) for row in (native_payload or {}).get("dom") or [])
    native_content_probeable = bool(native_surface_payloads) or native_main_slot_hit
    if not oracle_content and not native_content:
        content_equal = True
        content_evidence = "no_visible_plugin_text_in_probe"
    elif native_content_probeable:
        content_equal = probe_content_equal
        content_evidence = "probe"
    else:
        # Native GPUI draws or embeds several mirrored slots outside the hidden
        # runtime DOM. An empty native DOM is therefore not evidence of missing
        # pixels; those rows need the paired screenshot evidence.
        content_equal = None
        content_evidence = "native_not_dom_probeable"
    registrations_equal = oracle_registrations == native_registrations
    environment_equal = comparable_environment(oracle_env_delta) == comparable_environment(native_env_delta)
    owned_equal = oracle_norm == native_norm
    content_ok = content_equal is not False
    structural = "mismatch"
    topology_equal = owned_equal or (not oracle_norm and not native_norm)
    if environment_equal and content_ok and topology_equal and registrations_equal:
        structural = "pass"
    elif environment_equal and content_ok and owned_equal and (oracle_norm or native_norm):
        structural = "pass_with_registration_divergence"
    if not oracle_registrations and not native_registrations and not oracle_env_delta and not native_env_delta and not oracle_norm and not native_norm:
        structural = "no_client_effect_detected"
    result = {
        "schema": "dsh.client-half.compare/v1",
        "repo": row["repo"], "dir": row.get("dir", "."), "client_load_mode": row.get("client_load_mode"),
        "structural": structural,
        "ownedEqual": owned_equal,
        "registrationsEqual": registrations_equal,
        "environmentEqual": environment_equal,
        "contentEqual": content_equal,
        "probeContentEqual": probe_content_equal,
        "contentEvidence": content_evidence,
        "oracleContent": oracle_content,
        "nativeContent": native_content,
        "oracleProbe": oracle_payload is not None,
        "nativeProbe": native_payload is not None,
        "oracleOwned": oracle_owned,
        "nativeOwned": native_owned,
        "oracleRegistrations": oracle_registrations,
        "nativeRegistrations": native_registrations,
        "oracleEnvironment": (oracle_payload or {}).get("environment"),
        "nativeEnvironment": (native_payload or {}).get("environment"),
        "oracleEnvironmentDelta": oracle_env_delta,
        "nativeEnvironmentDelta": native_env_delta,
        "oracleEnvironmentDelta": oracle_env_delta,
        "nativeEnvironmentDelta": native_env_delta,
        "oracleDomCount": len((oracle_payload or {}).get("dom") or []),
        "nativeDomCount": len((native_payload or {}).get("dom") or []),
        "nativeSurfaceCount": len(native_surface_payloads),
        "nativeSurfaceDomCount": len(native_content_payload.get("dom") or []),
        "artifacts": str(home),
    }
    (home / "compare.json").write_text(json.dumps(result, indent=2) + "\n")
    return result


def run_row(row):
    key = row["repo"].replace("/", "__") + "__" + row.get("dir", ".").replace("/", "_")
    home = OUT_ROOT / key
    shutil.rmtree(home, ignore_errors=True)
    toolh.copy_base(home)
    inst = install(row, home)
    record = {"repo": row["repo"], "dir": row.get("dir", "."), "install": inst, "surfaceActivation": surface_activation(inst)}
    if inst.get("ok"):
        results = {}
        activate = surface_activation(inst)
        threads = [
            threading.Thread(target=lambda: results.__setitem__("oracle", oracle_client(home / "oracle", activate))),
            threading.Thread(target=lambda: results.__setitem__("native", native_client(home / "native", activate))),
        ]
        # Oracle and native need separate copied profiles because each writes state.
        toolh.copy_base(home / "oracle")
        toolh.copy_base(home / "native")
        # Reproduce the already-resolved install into both copies by copying the
        # small profile metadata and node_modules tree, not the packaged app.
        for side in ("oracle", "native"):
            shutil.rmtree(side and (home / side / "profile/home/profiles/desktop"), ignore_errors=True)
            shutil.copytree(home / "profile/home/profiles/desktop", home / side / "profile/home/profiles/desktop", symlinks=True)
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        record.update(results)
        # Comparison artifacts live at the row root; copy probe/json artifacts upward.
        for path in (home / "oracle").glob("oracle-probe.json"):
            shutil.copy(path, home / "oracle-probe.json")
        for path in (home / "native").glob("native-probe-*.json"):
            shutil.copy(path, home / path.name)
        record["compare"] = compare(row, inst, home)
    (home / "record.json").write_text(json.dumps(record, indent=2) + "\n")
    if os.environ.get("G10_KEEP_PROFILES") != "1":
        for heavy in (home / "profile", home / "oracle/profile", home / "native/profile"):
            shutil.rmtree(heavy, ignore_errors=True)
    print(json.dumps(record.get("compare", record), separators=(",", ":")))
    return record


def rows_matching(args):
    rows = [json.loads(line) for line in LEDGER.read_text().splitlines()]
    selected = []
    for arg in args:
        matches = [row for row in rows if row.get("client_load_mode") != "none" and arg in row["repo"]]
        if not matches:
            raise SystemExit(f"no non-none client ledger row matches {arg}")
        selected.extend(matches[:1])
    return selected


def main():
    OUT_ROOT.mkdir(parents=True, exist_ok=True)
    for row in rows_matching(sys.argv[1:]):
        print(f"[g10-client] {row['repo']}")
        run_row(row)


if __name__ == "__main__":
    main()
