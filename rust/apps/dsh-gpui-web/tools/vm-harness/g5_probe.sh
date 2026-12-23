#!/bin/bash
# g5_probe.sh <home>: packaged proof that worker-held host resources are
# released on plugin dispose and on worker exit.
# The dsh-probe-g5 row (1) registers a ctx.effect whose teardown flushes the
# session handle it opens next, (2) opens or creates session
# probe-g5-session for write and never closes it, (3) registers an
# authorization flow and drops the disposer. Phases: boot; remove the row
# (dispose: teardown flush must still work, then handle and flow released);
# re-add it (re-applied row must reopen the writer and re-register the flow);
# kill this app's node worker (worker exit must release both). Restores the
# profile and deletes the probe session afterwards.
DIR=$(cd "$1" && pwd)
P="$DIR/profile/home/profiles/desktop"
cp "$P/cordis.patch.yml" /tmp/g5.patch.yml.bak
mkdir -p "$P/node_modules/dsh-probe-g5"
cat > "$P/node_modules/dsh-probe-g5/package.json" <<'JSON'
{"name":"dsh-probe-g5","version":"1.0.0","type":"module","main":"index.js"}
JSON
cat > "$P/node_modules/dsh-probe-g5/index.js" <<'JS'
import { appendFileSync } from 'node:fs';
export const name = 'dsh-probe-g5';
export const inject = ['sessionPersistence', 'authorization'];
const log = (line) => appendFileSync('/tmp/dsh-probe-g5', `${new Date().toISOString()} pid=${process.pid} ${line}\n`);
export async function apply(ctx) {
  const id = 'probe-g5-session';
  let handle;
  ctx.effect(() => async () => {
    try {
      await handle?.flush();
      log('teardown flush ok');
    } catch (error) {
      log(`teardown flush failed: ${error?.message}`);
    }
  });
  try {
    handle = await ctx.sessionPersistence.open(id, 'write');
    log('open write ok');
  } catch (error) {
    log(`open write failed: ${error?.message}`);
    if (!String(error?.message).includes('not found')) return;
    handle = await ctx.sessionPersistence.create({
      version: 4, id, createdAt: Date.now(), isSeeded: false, cwd: '/tmp',
    });
    await handle.append([{ type: 'turn/start', seq: 0, time: Date.now(), data: { turn: 0 } }]);
    await handle.flush();
    log('create write ok (handle left open)');
  }
  try {
    ctx.authorization.registerFlow({
      key: 'probe/g5', label: 'Probe G5', methods: [{ id: 'token', label: 'Token' }],
      async run() {},
    });
    log('registerFlow called (disposer dropped)');
  } catch (error) {
    log(`registerFlow threw: ${error?.message}`);
  }
}
JS
rm -f /tmp/dsh-probe-g5
printf "\n- insert:\n    - id: probe-g5\n      name: dsh-probe-g5\n" >> "$P/cordis.patch.yml"
pkill -f "$DIR/DSH.app"; sleep 1
: > "$DIR/profile/dsh-native.log"
echo '[{"size":[1440,900]},{"wait":90000}]' > "$DIR/replay.json"
"$HOME/bin/cua" "source $HOME/.config/commandcode/env.sh; DSH_BENCH_NONCE=$RANDOM DSH_LOG=info DSH_NATIVE_REPLAY='$DIR/replay.json' nohup '$DIR/DSH.app/Contents/MacOS/launch' > /dev/null 2>&1 &" >/dev/null
sleep 25
echo "phase: remove row"; cp /tmp/g5.patch.yml.bak "$P/cordis.patch.yml"
sleep 18
echo "phase: re-add row"; printf "\n- insert:\n    - id: probe-g5\n      name: dsh-probe-g5\n" >> "$P/cordis.patch.yml"
sleep 18
APP=$(pgrep -f "$DIR/DSH.app/Contents/MacOS/dsh-native" | head -1)
WORKER=$(pgrep -P "$APP" -f "node" | head -1)
echo "phase: kill worker pid=$WORKER (parent dsh-native pid=$APP)"
[ -n "$WORKER" ] && kill "$WORKER"
sleep 8
pkill -f "$DIR/DSH.app"; sleep 1
cp /tmp/g5.patch.yml.bak "$P/cordis.patch.yml"
rm -rf "$P/node_modules/dsh-probe-g5"
echo "--- probe"; cat /tmp/dsh-probe-g5
echo "--- host"; grep -a -E "profile reloaded live|plugin worker exited|probe/g5" "$DIR/profile/dsh-native.log" | sed -E 's/\(\/Users[^)]*\)//g; s/\x1b\[[0-9;]*m//g' | cut -c1-200 | tail -8
rm -rf "$DIR/profile/home/sessions/--tmp--/probe-g5-session"; rmdir "$DIR/profile/home/sessions/--tmp--" 2>/dev/null
grep -c probe-g5 "$P/cordis.patch.yml"
