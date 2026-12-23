#!/bin/bash
# g7_probe.sh <source home> <probe home>: packaged proof of client-half
# deferral in the slim plugin runtime. Copies <source home> (a DSH.app plus
# profile whose app already carries the build under test) to <probe home>,
# installs six fixture client halves (footer: opening screen, eager control,
# inert, right-sidebar tab, plugins-page slot, settings section), launches once so boot
# refreshes the tier index, then launches again, opens Settings through the
# More menu, and prints the bridge's per-stage activation lines and each
# fixture's apply marker. Extra env (e.g. DSH_CLIENT_DEFER=off) may follow.
set -e
SRC=$(cd "$1" && pwd); H="$2"; shift 2
rm -rf "$H"; cp -cR "$SRC" "$H" 2>/dev/null || true; H=$(cd "$H" && pwd)
P="$H/profile/home/profiles/desktop"
NAMES="dsh-probe-c-inert dsh-probe-c-settings dsh-probe-c-tab dsh-probe-c-eager dsh-probe-c-footer dsh-probe-c-plugins"
mk() { # name body
  local name="$1" body="$2" dir="$P/node_modules/$1"
  mkdir -p "$dir"
  cat > "$dir/package.json" <<JSON
{"name":"$name","version":"1.0.0","type":"module","main":"index.js",
 "exports":{".":"./index.js","./client":"./client.js","./package.json":"./package.json"},
 "dsh":{"bundle":{"patch":"./cordis.patch.yml"},"client":{"inject":[],"platform":"web"}}}
JSON
  echo "export function apply(ctx) {}" > "$dir/index.js"
  printf -- "- insert:\n    - id: %s\n      name: '%s'\n" "$name" "$name" > "$dir/cordis.patch.yml"
  # The marker posts through the bridge's slot-error channel, which the
  # native log prints; it is test-only.
  cat > "$dir/client.js" <<JS
window.__ModuleLoader__.load({
  id: "$name",
  factory: (require) => {
    var module = { exports: {} }
    var exports = module.exports
$body
    var applyBody = exports.apply
    exports.apply = function (ctx) {
      var h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.dshBridge
      h && h.postMessage(JSON.stringify({ kind: "slotError", key: "probe-applied:$name", message: "at=" + Math.round(performance.now()) + "ms", abdicated: false }))
      return applyBody.call(this, ctx)
    }
    return module.exports
  },
})
JS
}
mk dsh-probe-c-inert 'exports.apply = function apply(ctx) {}'
# The same empty apply as a plain ES module: the form the inert proof accepts.
# No marker (a marker would make it not inert); proof is its absence from
# every activated list.
echo "export function apply(ctx) {}" > "$P/node_modules/dsh-probe-c-inert/client.js"
mk dsh-probe-c-plugins 'exports.inject = ["slots"]
exports.apply = function apply(ctx) {
  ctx.slots.inject("plugins.detail.probe", () => ctx.slots.register({ name: "plugins.detail.probe", id: "probe-plugins" }, function ProbePlugins() { return null }))
}'
mk dsh-probe-c-settings 'exports.inject = ["slots"]
exports.apply = function apply(ctx) {
  ctx.slots.inject("settings.section", () => ctx.slots.register({ name: "settings.section", id: "probe-settings", label: "Probe settings (deferred)" }, function ProbeSettings() { return null }))
}'
mk dsh-probe-c-tab 'exports.inject = ["slots"]
exports.apply = function apply(ctx) {
  ctx.slots.inject("sidebar.right.tab.probe", () => ctx.slots.register({ name: "sidebar.right.tab.probe", id: "probe-tab" }, function ProbeTab() { return null }))
}'
mk dsh-probe-c-eager 'exports.inject = ["slots"]
exports.apply = function apply(ctx) {
  window.addEventListener("keydown", function onKey() {})
  ctx.slots.inject("settings.section", () => ctx.slots.register({ name: "settings.section", id: "probe-eager", label: "Probe eager (control)" }, function ProbeEager() { return null }))
}'
mk dsh-probe-c-footer 'exports.inject = ["slots"]
exports.apply = function apply(ctx) {
  ctx.slots.inject("sidebar.footer.action", () => ctx.slots.register({ name: "sidebar.footer.action", id: "probe-footer" }, function ProbeFooter() { return null }))
}'
python3 - "$P/package.json" $NAMES <<'PY'
import json, sys
path, names = sys.argv[1], sys.argv[2:]
d = json.load(open(path))
for n in names:
    d.setdefault("dependencies", {})[n] = "1.0.0"
    bundles = d["dsh"]["profile"]["bundles"]
    n in bundles or bundles.append(n)
json.dump(d, open(path, "w"), indent=2)
PY
cat > "$H/replay.json" <<'JSON'
[{"size":[1440,900]},{"wait":12000},
 {"click":[60,865]},{"wait":1200},
 {"click":[82,741]},{"wait":5000},{"shot":"g7-settings"},
 {"wait":1500}]
JSON
run() { # seconds
  pkill -f "$H/DSH.app" || true; sleep 1
  rm -f "$H/profile/dsh-native.log"
  "$HOME/bin/cua" "source $HOME/.config/commandcode/env.sh; $* DSH_BENCH_NONCE=$RANDOM DSH_LOG=info DSH_NATIVE_FRAME_DIR='$H/frames' DSH_NATIVE_REPLAY='$H/replay.json' nohup '$H/DSH.app/Contents/MacOS/launch' > /dev/null 2>&1 &" >/dev/null
  sleep "$SECS"
  pkill -f "$H/DSH.app" || true; sleep 1
}
EXTRA="$*"
SECS=20 run "$EXTRA"
SECS=28 run "$EXTRA"
grep -E "plugin bridge: (mounting|client halves|client half failed)|probe-applied" "$H/profile/dsh-native.log" | sed -E 's/.*plugin_bridge_native: //'
