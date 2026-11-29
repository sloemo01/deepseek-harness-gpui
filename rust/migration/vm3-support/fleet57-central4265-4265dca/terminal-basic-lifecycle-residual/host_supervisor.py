#!/usr/bin/env python3
"""Headless end-to-end driver for terminal validation lane terminal-basic.
Emulates the desktop shell control channel (fd 3, NDJSON), then drives the
Host unary RPC + websocket mux exactly as the native GPUI client does."""
import socket, subprocess, os, sys, json, time, base64, secrets, uuid, select

ART = "/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/terminal-basic-lifecycle-residual"
LOG = os.path.join(ART, "runtime-events.jsonl")
DSH = "/Users/devin/dsh-fleet57-runtime/dsh"
# Exact read-only candidate source worktree used for the fleet57 build. Unlike
# fleet56, central 71192adb resolves product plugin packages through the
# runtime root plus the legacy payload cache, so an empty synthetic runtime is
# no longer a valid production-shaped launcher input.
RUNTIME_DIR = "/Users/devin/dsh-central-baea"
PROJECT_DIR = "/tmp/dsh57-terminal-basic-lifecycle-host/project"
WS_DIR = "/tmp/dsh57-terminal-basic-lifecycle-host/workspace"

events = []
def log(kind, data):
    events.append({"t": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "kind": kind, "data": data})
    with open(LOG, "w") as f:
        for e in events:
            f.write(json.dumps(e) + "\n")

os.makedirs(PROJECT_DIR, exist_ok=True)
os.makedirs(WS_DIR, exist_ok=True)
runtime_head = subprocess.check_output(["git", "-C", RUNTIME_DIR, "rev-parse", "HEAD"], text=True).strip()
runtime_dirty = bool(subprocess.check_output(["git", "-C", RUNTIME_DIR, "status", "--porcelain=v1"], text=True).strip())
log("runtime-source", {"root": RUNTIME_DIR, "head": runtime_head, "clean": not runtime_dirty})
if runtime_head != "4265dcaee0524760e053106a80a1dab890e3831f" or runtime_dirty:
    raise RuntimeError("runtime source root is not the exact clean candidate")

# Initialize the project profile exactly like ensure_project_profile.
pkg = os.path.join(PROJECT_DIR, "package.json")
if not os.path.exists(pkg):
    with open(pkg, "w") as f:
        json.dump({"name": "dsh-profile-project", "private": True, "dependencies": {},
                   "dsh": {"profile": {"bundles": ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"]}}}, f, indent=2)
        f.write("\n")
ws = os.path.join(PROJECT_DIR, "pnpm-workspace.yaml")
if not os.path.exists(ws):
    open(ws, "w").write("packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n")
patch = os.path.join(PROJECT_DIR, "cordis.patch.yml")
if not os.path.exists(patch):
    open(patch, "w").write("[]\n")

secret = base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip("=")
assert len(secret) == 43

parent, child = socket.socketpair()
cfd = child.fileno()

def preexec():
    pass

env = dict(os.environ)
env["DSH_HOME"] = "/tmp/dsh57-terminal-basic-lifecycle-host/home"
os.makedirs(env["DSH_HOME"], exist_ok=True)
# Seed the immutable legacy plugin payload generation by symlink, exactly as a
# production-shaped lane-private Harness home; do not copy the large payload.
shared_generation = "/tmp/dsh57-terminal-basic-lifecycle-payload-seed/d1d6fde956ba7769e3b77646"
lane_generation = os.path.join(env["DSH_HOME"], "legacy-plugin-payload", "d1d6fde956ba7769e3b77646")
shared_marker = os.path.join(shared_generation, ".dsh-payload-complete.json")
payload_seed = {"method": None}
if os.path.isdir(shared_generation) and os.path.exists(shared_marker):
    os.makedirs(lane_generation, exist_ok=True)
    for leaf in ("node_modules", "package.json", "package-lock.json"):
        target = os.path.join(shared_generation, leaf)
        link = os.path.join(lane_generation, leaf)
        if os.path.exists(target) and not os.path.lexists(link):
            os.symlink(target, link, target_is_directory=os.path.isdir(target))
    with open(shared_marker) as marker_file:
        marker = json.load(marker_file)
    old_root = marker.get("root", "")
    marker["root"] = lane_generation
    for package in marker.get("packages", []):
        if isinstance(package.get("dir"), str):
            package["dir"] = package["dir"].replace(old_root, lane_generation, 1)
    with open(os.path.join(lane_generation, ".dsh-payload-complete.json"), "w") as marker_file:
        json.dump(marker, marker_file, indent=2)
        marker_file.write("\n")
    payload_seed = {"method": "symlinked clonefile generation plus path-rewritten marker", "shared": shared_generation, "lane": lane_generation}
log("legacy-payload-seed", payload_seed)
out_fd = os.open("/tmp/dsh57-terminal-basic-lifecycle-host/host-stdout.log", os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
err_fd = os.open("/tmp/dsh57-terminal-basic-lifecycle-host/host-stderr.log", os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
pid = os.posix_spawn(DSH, [DSH, "desktop-host", RUNTIME_DIR, PROJECT_DIR], env,
                     file_actions=[
                         (os.POSIX_SPAWN_DUP2, cfd, 3),
                         (os.POSIX_SPAWN_DUP2, out_fd, 1),
                         (os.POSIX_SPAWN_DUP2, err_fd, 2),
                     ])
os.close(out_fd)
os.close(err_fd)
class Proc:
    def __init__(self, pid):
        self.pid = pid
        self.returncode = None
    def poll(self):
        if self.returncode is not None:
            return self.returncode
        try:
            wpid, status = os.waitpid(self.pid, os.WNOHANG)
        except ChildProcessError:
            return self.returncode
        if wpid == 0:
            return None
        self.returncode = os.waitstatus_to_exitcode(status)
        return self.returncode
proc = Proc(pid)
child.close()
log("launch", {"pid": proc.pid, "ts": time.time()})

buf = b""
def read_frame(timeout=120):
    global buf
    deadline = time.time() + timeout
    while time.time() < deadline:
        if b"\n" in buf:
            line, buf = buf.split(b"\n", 1)
            if line.strip():
                return json.loads(line)
        ready, _, _ = select.select([parent], [], [], 1.0)
        if ready:
            chunk = parent.recv(65536)
            if not chunk:
                raise RuntimeError("control channel closed; host stderr: " + open("/tmp/dsh57-terminal-basic-lifecycle-host/host-stderr.log").read()[-2000:])
            buf += chunk
        if proc.poll() is not None:
            raise RuntimeError(f"host exited {proc.returncode}; stderr: " + open("/tmp/dsh57-terminal-basic-lifecycle-host/host-stderr.log").read()[-2000:])
    raise TimeoutError("control frame timeout")

ready_url = None
deadline = time.time() + 150
authed = False
while time.time() < deadline and ready_url is None:
    frame = read_frame(timeout=150 - (deadline - time.time()) + 60)
    log("control-frame", frame)
    ftype = frame.get("type")
    if ftype == "starting" and not authed:
        parent.sendall((json.dumps({"type": "desktop-auth", "secret": secret}) + "\n").encode())
        authed = True
        log("auth-sent", {})
    elif ftype == "ready":
        ready_url = frame["url"]
    elif ftype == "fatal":
        log("fatal", frame)
        sys.exit(2)

log("ready", {"url": ready_url})
print("READY", ready_url, flush=True)
with open("/tmp/dsh57-terminal-basic-lifecycle-host/ready.json", "w") as f:
    json.dump({"url": ready_url, "cookie": f"dsh-desktop-session={secret}", "pid": proc.pid}, f)

# Keep the control channel open: closing it shuts the Host down.
log("supervisor-holding", {})
try:
    while proc.poll() is None:
        time.sleep(2)
except KeyboardInterrupt:
    pass
log("host-exited", {"code": proc.poll()})
