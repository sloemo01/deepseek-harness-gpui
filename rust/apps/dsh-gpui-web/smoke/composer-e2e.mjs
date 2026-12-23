// Keyless GPUI composer integration through dsh-web and the shared mock model.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";

const { chromium } = createRequire(import.meta.url)("playwright");
const args = Object.fromEntries(process.argv.slice(2).reduce((pairs, token, index, all) => {
  if (token.startsWith("--")) pairs.push([token.slice(2), all[index + 1]]);
  return pairs;
}, []));
const lineMark = args["line-mark"] === "true";
const successText = lineMark ? "[Open the marked line](docs/fixture.txt#L130)"
  : args.floating === "true" || args["edited-file"] === "true" ? "All done" : ("GPUI streamed answer from the keyless model.\n\n"
  + "The scrollable transcript keeps the assistant response available. ".repeat(110)).trimEnd();
const turns = Number(args.turns ?? 10);
// Click targets in the 1280x800 oracle layout: 280px sidebar, centred hero seat.
const CHIP = { x: 510, y: 370 };
const COMPOSER = { x: 700, y: 420 };
const NEW_SESSION = { x: 140, y: 85 };
// Below the hero's selected draft row. The sidebar lists workspaces newest
// first, so with both fixture workspaces present the session's workspace
// (created first) sits one 36px workspace row lower.
const FIRST_SESSION = { x: 140, y: 354 };
const WORKSPACE_ROW_SHIFT = 36;
const SETTINGS = { x: 60, y: 774 };
// Sidebar: a hovered session row's pin button, and the Workspaces search button.
const ROW_PIN = { x: 251 };
// Conversation header view tabs.
const CHAT_TAB = { x: 322, y: 61 };
const TRAJECTORY_TAB = { x: 400, y: 61 };
const REOPENED_ROW_Y = 320;
const SEARCH_SESSIONS = { x: 194, y: 252 };
// Right sidebar: header expand control, Start card, first tree row, Collapse.
const RIGHT_COLLAPSE = { x: 1260, y: 24 };
// Sidebar navigation rows (32px, starting at y 122): Plugins, then Automation tasks.
const PLUGINS_ROW = { x: 140, y: 138 };
const AUTOMATION_ROW = { x: 140, y: 170 };
const MORE_LAUNCHER = { x: 140, y: 204 };
const FOOTER_MORE = { x: 60, y: 774 };
const SIGN_IN_ITEM = { x: 100, y: 732 };
// Footer account menu: Settings, Contact us, Sign in.
const SETTINGS_ITEM = { x: 100, y: 652 };
assert.ok(Number.isInteger(turns) && turns >= 1 && turns <= 50, "--turns must be an integer from 1 to 50");
const colorScheme = args["color-scheme"] ?? "light";
assert.ok(["light", "dark"].includes(colorScheme), "--color-scheme must be light or dark");
const reducedMotion = args["reduced-motion"] === "true";
const fixtureText = "GPUI preview fixture\nwith a second line.";
const expectedPrompt = "Browser café pasted text";
const key = "gpui-e2e-keyless";
const profile = await mkdtemp(join(tmpdir(), "dsh-gpui-composer-"));
const processes = [];
let browser;

function launch(executable, argv, env = process.env) {
  const child = spawn(executable, argv, { env, stdio: ["ignore", "pipe", "pipe"] });
  processes.push(child);
  // Keep a bounded diagnostic tail for failures before startup completes.
  let errors = "";
  child.stderr.on("data", (chunk) => { errors = (errors + chunk).slice(-4096); });
  return { child, errors: () => errors };
}

function waitForOutput(process, decode, timeoutMs) {
  return new Promise((resolve, reject) => {
    const { child } = process;
    const lines = createInterface({ input: child.stdout });
    const timer = setTimeout(() => finish(new Error("child startup timed out")), timeoutMs);
    const fail = (error) => finish(error);
    const exit = (code) => finish(new Error(`child exited (${code}): ${process.errors()}`));
    function finish(error, value) {
      clearTimeout(timer);
      lines.close();
      child.stdout.resume();
      child.off("error", fail);
      child.off("exit", exit);
      if (error) reject(error);
      else resolve(value);
    }
    child.once("error", fail);
    child.once("exit", exit);
    lines.on("line", (line) => {
      const value = decode(line);
      if (value) finish(null, value);
    });
  });
}

async function stop(child) {
  if (child.exitCode !== null || child.signalCode !== null || !child.pid) return;
  await new Promise((resolve) => {
    const deadline = setTimeout(() => child.kill("SIGKILL"), 3_000);
    child.once("exit", () => {
      clearTimeout(deadline);
      resolve();
    });
    child.kill("SIGTERM");
  });
}

function toastPixels(page, screenshot, tone = "success") {
  return page.evaluate(async ({ png, tone }) => {
    const bytes = Uint8Array.from(atob(png), (byte) => byte.charCodeAt(0));
    const image = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
    try {
      const context = new OffscreenCanvas(image.width, image.height).getContext("2d");
      context.drawImage(image, 0, 0);
      const { data } = context.getImageData(0, 0, image.width / 2, image.height);
      let count = 0;
      for (let i = 0; i < data.length; i += 4) {
        const red = data[i], green = data[i + 1], blue = data[i + 2];
        if (tone === "warning"
          ? red > green + 35 && green > blue + 30
          : green > red + 40 && green > blue + 40) count++;
      }
      const fill = Array.from(context.getImageData(image.width / 2, 6, 1, 1).data.slice(0, 3));
      return { iconPixels: count, fill };
    } finally {
      image.close();
    }
  }, { png: screenshot.toString("base64"), tone });
}

smoke: try {
  const planReview = args["plan-review"] === "true";
  const planAction = args["native-plan"] === "true" ? "approve" : args["native-plan"];
  assert.ok(planAction === undefined || ["approve", "request-changes", "cancel"].includes(planAction));
  const nativePlan = planAction !== undefined;
  const nativeGoal = args["native-goal"] === "true";
  const defaultWorkspace = args["default-workspace"] === "true";
  const voiceDetail = args["voice-detail"] === "true";
  const question = args.question === "true" || planReview;
  const approval = args.approval === "true";
  const floating = args.floating === "true";
  const editedFile = args["edited-file"] === "true";
  const tallEditedFile = args["tall-edited-file"] === "true";
  const todos = args.todos === "true" ? [
    { content: "Read the code", status: "in_progress" },
    { content: "Check the tests", status: "pending" },
    { content: "Write the report", status: "completed" },
  ] : null;
  assert.ok([question, nativePlan, nativeGoal, approval, floating, editedFile, Boolean(todos)].filter(Boolean).length <= 1,
    "choose one model fixture");
  assert.ok(!floating || args.shortcuts === "true", "--floating requires --shortcuts");
  const mock = launch(args.mock ?? "target/debug/dsh-gpui-web-llm-mock", [
    "--port", "0", "--sequence", question || nativePlan || approval || floating || editedFile || todos ? "tool_call_success,slow_success" : "slow_success", "--repeat-last",
    ...(nativePlan ? ["--tool-name", "exit_plan_mode", "--tool-arguments",
      JSON.stringify({ plan: "# Improve the workspace\n\nRead the documentation and add a test." })] : []),
    ...(question ? [
      "--tool-name", "ask_user_question",
      "--tool-arguments", JSON.stringify({ questions: [{
        ...(planReview ? {
          id: "plan-review", question: "Approve this plan and leave plan mode?",
          options: [{ label: "Approve" }, { label: "Keep planning" }],
        } : {
          id: "color", question: "Which color do you prefer?",
          options: [{ label: "Blue" }, { label: "Green" }],
        }),
      }] }),
    ] : []),
    ...(todos ? ["--tool-name", "todo_write", "--tool-arguments", JSON.stringify({ todos })] : []),
    ...(editedFile ? ["--tool-name", "write", "--tool-arguments", JSON.stringify({
      file_path: "math.py", content: "def add(a, b):\n    return a + b\n"
        + (tallEditedFile ? Array.from({ length: 35 }, (_, index) => `# preview line ${index + 3}\n`).join("") : ""),
    })] : []),
    ...(floating ? ["--tool-name", "present", "--tool-arguments", JSON.stringify({
      files: [{ path: "gpui-floating.txt" }],
    })] : []),
    ...(approval ? ["--tool-name", "bash", "--tool-arguments", JSON.stringify({
      command: "printf 'approval fixture\\n'",
      description: "Print fixture text",
      sandbox_permissions: "danger-full-access",
      justification: "Test the approval card.",
    })] : []),
    "--api-key", key, "--chunk-size", "96", "--chunk-delay-ms", "35",
    "--success-text", successText,
  ]);
  const baseURL = await waitForOutput(mock, (line) => {
    const value = JSON.parse(line);
    return value.type === "ready" ? value.baseURL : null;
  }, 15_000);
  const host = launch(args.host ?? "target/debug/dsh-web", [
    "--port", "0", "--dist", args.dist ?? "apps/web/dist",
  ], {
    ...process.env,
    DSH_HOME: profile,
    DSH_WEB_STATE_DIR: join(profile, "web-backend"),
    DSH_TELEMETRY_DISABLED: "1",
    DEEPSEEK_BASE_URL: baseURL,
    DEEPSEEK_API_KEY: key,
  });
  const entry = await waitForOutput(host, (line) => /^dsh web: (https?:\/\/\S+\?\S+)$/.exec(line)?.[1], 120_000);
  const url = new URL("/gpui/", entry);
  browser = await chromium.launch({
    executablePath: args.chromium,
    ...(voiceDetail && !args.chromium ? { channel: "chromium" } : {}),
    args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist",
      ...(voiceDetail ? ["--use-fake-device-for-media-stream"] : [])],
  });
  const context = await browser.newContext({
    viewport: { width: 1280, height: voiceDetail ? 960 : 800 },
    permissions: ["clipboard-read", "clipboard-write", ...(voiceDetail ? ["microphone"] : [])],
    colorScheme,
    reducedMotion: reducedMotion ? "reduce" : "no-preference",
    ...(args.video ? { recordVideo: { dir: args.video, size: { width: 1280, height: 800 } } } : {}),
  });
  const page = await context.newPage();
  const compactUsage = args["compact-usage"] === "true";
  if (compactUsage) {
    await page.route("**/api/settings/describe", async route => {
      const response = await route.fetch();
      const json = await response.json();
      const chat = json.result.value.namespaces.find(namespace => namespace.ns === "ui-chat");
      chat.value.performanceUsage = "compact";
      await route.fulfill({ response, json });
    });
  }
  if (planReview) {
    // Exercise the review presentation independently of the host's plan-mode command.
    await page.routeWebSocket("**/api/remote.mux", client => {
      const server = client.connectToServer();
      server.onMessage(message => {
        const frame = JSON.parse(message.toString());
        const question = frame.value?.event === "user-questions/request" && frame.value.request.questions?.[0];
        if (!question || question.id !== "plan-review") {
          client.send(message);
          return;
        }
        question.detail = "# Improve the workspace\n\nRead the documentation and add a test.";
        question.intent = { kind: "plan-review", approve: "Approve", callId: "fixture-plan" };
        client.send(JSON.stringify(frame));
      });
    });
  }
  const primary = await page.evaluate(() => navigator.platform.includes("Mac") ? "Meta" : "Control");
  if (args.shortcuts === "true") {
    await page.addInitScript(({ mac }) => {
      Object.defineProperty(navigator, "platform", { value: mac ? "MacIntel" : "Win32" });
      localStorage.setItem("dsh.keybindings.v1", JSON.stringify({
        schemaVersion: 2,
        profiles: { [mac ? "web:macos" : "web:windows"]: {
          "settings.open": { code: "KeyJ", modifiers: ["primary", "alt"] },
          "page.refresh": { code: "KeyR", modifiers: ["primary", "alt"] },
        } },
      }));
    }, { mac: primary === "Meta" });
  }
  const login = await context.request.get(entry);
  assert.ok(login.ok(), `Host login returned HTTP ${login.status()}`);
  await login.dispose();
  const workspaceIds = [];
  if (!defaultWorkspace) {
    for (const name of ["gpui-workspace-a", "gpui-workspace-b"]) {
      const path = join(profile, name);
      await mkdir(path);
      if (floating) await writeFile(join(path, "gpui-floating.txt"), fixtureText);
      if (args.panels === "true" || lineMark) {
        await mkdir(join(path, "docs"));
        await writeFile(join(path, "docs", "fixture.txt"), lineMark
          ? Array.from({ length: 220 }, (_, index) => `Source line ${index + 1}`).join("\n")
          : fixtureText);
      }
      const method = "workspace/create";
      const response = await context.request.post(new URL(`/api/${method}`, url).href, {
        data: { type: "client-request", rpcId: randomUUID(), method, payload: { args: { request: { path } } } },
      });
      const { result } = await response.json();
      await response.dispose();
      assert.ok(result.ok, JSON.stringify(result.error));
      workspaceIds.push(result.value.workspace.workspaceId);
    }
  }
  const errors = [];
  page.on("pageerror", (error) => {
    errors.push(error.message);
    console.error(error.message);
  });
  page.on("console", (message) => {
    if (message.type() === "error") {
      errors.push(message.text());
      console.error(message.text());
    }
    if (message.type() === "warning" && message.text().startsWith("[dsh_gpui_web")) {
      console.warn(message.text());
    }
  });
  const report = () => page.evaluate(() => JSON.parse(window.dshGpui.report()));
  const exportLog = (sessionId) => page.evaluate(async (id) => {
    const response = await fetch("/api/session/exportLog", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ type: "client-request", rpcId: "export", method: "session/exportLog",
        payload: { args: { sessionId: id } } }),
    });
    return response.json();
  }, sessionId);
  const settle = () => page.evaluate(() => new Promise((resolve) => {
    window.dshGpui.repaint();
    requestAnimationFrame(() => requestAnimationFrame(resolve));
  }));
  const waitFor = (condition, value, timeout = 20_000) => page.waitForFunction(condition, value, { timeout });
  const initialized = defaultWorkspace ? page.waitForResponse(response =>
    new URL(response.url()).pathname === "/api/workspace/initializeDefault") : null;
  const document = await page.goto(url.href);
  assert.ok(document?.ok(), "GPUI page did not load");
  await waitFor(() => {
    if (!window.dshGpui) return false;
    const { backendReady, presetsLoaded, workspacesLoaded, frames } = JSON.parse(window.dshGpui.report());
    return backendReady && presetsLoaded && workspacesLoaded && frames > 0;
  });

  const before = await report();
  const transcriptClip = { x: 250, y: 100, width: 760, height: 175 };
  const blankTranscript = await page.screenshot({ clip: transcriptClip });
  const shot = async (name) => {
    if (args["debug-shots"]) await page.screenshot({ path: join(args["debug-shots"], `${name}.png`) });
  };
  await shot("hero");
  if (voiceDetail) {
    assert.match(document.headers()["permissions-policy"], /(?:^|, )microphone=\(self\)(?:,|$)/);
    const audioTracks = await page.evaluate(async () => {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const tracks = stream.getAudioTracks();
      for (const track of tracks) track.stop();
      return tracks.length;
    });
    assert.equal(audioTracks, 1, "the app document can open the browser's fixture microphone");
    if (args["voice-missing-device"] === "true") {
      await page.evaluate(() => {
        navigator.mediaDevices.enumerateDevices = async () => [];
        navigator.mediaDevices.getUserMedia = async () => {
          throw new DOMException("Fixture microphone unavailable", "NotFoundError");
        };
      });
    }
    await page.mouse.click(...(await report()).pluginsLauncherCenter);
    await waitFor(() => JSON.parse(window.dshGpui.report()).voiceSwitchCenter !== null);
    const applied = page.waitForResponse(response =>
      new URL(response.url()).pathname === "/api/pluginManager/setBundleEnabled");
    await page.mouse.click(...(await report()).voiceSwitchCenter);
    const { result: change } = await (await applied).json();
    assert.ok(change.ok, JSON.stringify(change.error));
    await waitFor(() => JSON.parse(window.dshGpui.report()).voiceSetupDetailsCenter !== null);
    await shot("voice-setup");
    const detailTarget = (await report()).voiceSetupDetailsCenter;
    const openedAt = Date.now();
    const detailRequests = [];
    const markDetail = request => {
      const path = new URL(request.url()).pathname;
      if (path === "/api/pluginManager/readBundleDetail" || path === "/api/plugin-manager/detail-file") {
        detailRequests.push([path, Date.now() - openedAt]);
      }
    };
    page.on("request", markDetail);
    let assetResponse;
    const preview = page.waitForResponse(response =>
      new URL(response.url()).pathname === "/api/plugin-manager/detail-file", { timeout: 18_000 })
      .then(response => {
        assetResponse = [response.status(), Date.now() - openedAt];
        return response;
      });
    const raster = page.waitForEvent("console", {
      predicate: message => /plugin preview raster: [1-9]\d* bytes/.test(message.text()),
      timeout: 18_000,
    }).then(message => ({
      rasterMs: Date.now() - openedAt,
      rasterBytes: Number(message.text().match(/plugin preview raster: (\d+) bytes/)[1]),
    }));
    const documentPath = "**/api/pluginManager/readBundleDetail";
    let releaseDocument;
    const heldDocument = new Promise(resolve => { releaseDocument = resolve; });
    const documentRequested = page.waitForRequest(documentPath);
    let forwardedDocument;
    await page.route(documentPath, async route => {
      forwardedDocument = heldDocument.then(() => route.continue());
      await forwardedDocument;
    }, { times: 1 });
    const verifyLoading = async () => {
      try {
        await page.mouse.click(...detailTarget);
        await documentRequested;
        await settle();
        const clip = { x: 360, y: 155, width: 560, height: 160 };
        const first = await page.screenshot({ clip });
        const samples = [];
        for (let i = 0; i < 4; i++) {
          await page.waitForTimeout(180);
          samples.push(await page.screenshot({ clip }));
        }
        assert.equal(samples.some(sample => !sample.equals(first)), !reducedMotion,
          "Plugin detail skeleton pulses only when motion is enabled");
        await shot("voice-detail-loading");
        console.log(`Plugin detail skeleton: ${reducedMotion ? "static" : "pulsing"}`);
      } finally {
        releaseDocument();
        await forwardedDocument;
      }
    };
    const [response, rasterTiming] = await Promise.all([preview, raster, verifyLoading()])
      .catch(async error => {
        console.error(JSON.stringify({ detailRequests, assetResponse, pages: await page.evaluate(() => JSON.parse(window.dshGpui.pages())) }));
        await shot("voice-preview-timeout");
        throw error;
      })
      .finally(() => page.off("request", markDetail));
    assert.ok(response.ok());
    assert.match(response.headers()["content-type"], /^image\/svg\+xml/);
    const bytes = (await response.body()).length;
    assert.ok(bytes > 0);
    await waitFor(() => JSON.parse(window.dshGpui.pages()).activePanel === "plugins");
    await waitFor(() => JSON.parse(window.dshGpui.report()).voiceSettingsCenters.every(Boolean));
    if (args["voice-missing-device"] === "true") {
      await waitFor(() => JSON.parse(window.dshGpui.report()).voiceSettingsValues[0].includes(" — "));
    }
    await settle();
    const [microphoneLabel, providerLabel] = (await report()).voiceSettingsValues;
    assert.equal(providerLabel, "SenseVoiceSmall (INT8)");
    if (args["voice-missing-device"] === "true") {
      assert.equal(microphoneLabel, "System default — Unavailable");
    }
    await shot("voice-detail");
    const [mic, provider, language] = (await report()).voiceSettingsCenters;
    assert.ok(mic[1] < provider[1] && provider[1] < language[1], "microphone, provider, language order");
    await page.mouse.click(...language);
    await page.keyboard.press("ArrowDown");
    await settle();
    await shot("voice-language-open");
    const configure = page.waitForResponse(response => new URL(response.url()).pathname === "/api/speech/configure");
    await page.keyboard.press("Enter");
    const configured = await configure;
    assert.ok(configured.ok());
    assert.ok((await configured.request().postDataJSON()).payload.args.patch.language);
    assert.ok((await configured.json()).result.ok, "the host accepted the selected recognition language");
    assert.deepEqual(errors, []);
    const { linearMemoryBytes, gpuPathTargetBytes } = await report();
    const { startTime, responseEnd, requestStart } = response.request().timing();
    console.log(JSON.stringify({ voiceDetail, colorScheme, bytes,
      requestDelayMs: Math.round(startTime - openedAt), routeMs: Math.round(responseEnd - requestStart),
      ...rasterTiming, linearMemoryBytes, gpuPathTargetBytes }));
  } else if (defaultWorkspace) {
    const response = await initialized;
    const { result } = await response.json();
    assert.ok(result.ok, JSON.stringify(result.error));
    assert.equal(result.value.workspace.title, "default-workspace");
    await settle();
    await shot("default-workspace");
    assert.deepEqual(errors, []);
    console.log(JSON.stringify({ defaultWorkspace: true, ...await report() }));
  } else if (args["file-picker"] === "true" || args["image-picker"] === "true") {
    const imagePicker = args["image-picker"] === "true";
    await page.mouse.click(COMPOSER.x, COMPOSER.y);
    await page.keyboard.type("/file");
    await waitFor(() => JSON.parse(window.dshGpui.report()).triggerRows === 1);
    const chooser = page.waitForEvent("filechooser");
    await page.keyboard.press("Enter");
    const picker = await chooser;
    assert.equal(picker.isMultiple(), true);
    const files = imagePicker ? ["image.png"] : ["first.txt", "second & notes.txt"];
    const uploads = files.map((name) => page.waitForResponse((response) => {
      const url = new URL(response.url());
      return url.pathname === "/api/session/uploadFileBinary" && url.searchParams.get("name") === name
        && (!imagePicker || url.searchParams.get("mediaType") === "image/png");
    }));
    await picker.setFiles(files.map((name) => ({
      name,
      mimeType: imagePicker ? "image/png" : "text/plain",
      buffer: imagePicker
        ? Buffer.from("89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000c49444154789c63f8cfc0000003010100c9fe92ef0000000049454e44ae426082", "hex")
        : Buffer.from(`Attachment: ${name}`),
    })));
    const receipts = await Promise.all(uploads.map(async (pending) => {
      const body = await (await pending).json();
      assert.equal(body.ok, true, JSON.stringify(body.error));
      return body.value.receiptId;
    }));
    await settle();
    const prompt = page.waitForRequest((request) => new URL(request.url()).pathname === "/api/session/prompt");
    await page.keyboard.press("Enter");
    assert.deepEqual((await prompt).postDataJSON().payload.args.request.content,
      receipts.map((receiptId) => ({ type: "file", receiptId })));
    assert.deepEqual(errors, []);
    await shot("file-picked");
    if (imagePicker) console.log("PASS browser chooser uploads and submits the image attachment receipt");
    else console.log("PASS browser multi-file chooser uploads and submits both attachment receipts");
  } else if (args["permission-picker"] === "true") {
    const catalog = page.waitForResponse(r => new URL(r.url()).pathname === "/api/permissionPresets/catalog");
    await page.mouse.click(504, 484);
    const { result } = await (await catalog).json();
    assert.ok(result.ok, JSON.stringify(result.error));
    assert.ok(result.value.options.some(option => option.value === "read-only"));
    await settle();
    const command = page.waitForResponse(r => new URL(r.url()).pathname === "/api/commands/execute");
    await page.mouse.click(510, 376);
    const response = await command;
    assert.equal(response.request().postDataJSON().payload.args.line, "/permission read-only");
    assert.equal((await response.json()).result.value.result.kind, "success");
    await settle();
    assert.equal((await report()).cards.commandRows, 0);
    assert.deepEqual(errors, []);
    await shot("permission-selected");
    console.log("PASS workspace access picker dispatches /permission read-only without a chat card");
  } else if (nativeGoal) {
    await page.mouse.click(COMPOSER.x, COMPOSER.y);
    await waitFor(() => document.activeElement instanceof HTMLTextAreaElement);
    await page.keyboard.type("/goal Improve the workspace");
    const executed = page.waitForResponse(r => new URL(r.url()).pathname === "/api/commands/execute");
    await page.keyboard.press("Enter");
    const command = await executed;
    const { agentId, line } = command.request().postDataJSON().payload.args;
    assert.equal(line, "/goal Improve the workspace");
    assert.equal((await command.json()).result.value.result.kind, "success");
    const goalRpc = async (verb, fields = {}) => {
      const method = `goals/${verb}`;
      const response = await context.request.post(new URL(`/api/${method}`, url).href, {
        data: { type: "client-request", rpcId: randomUUID(), method,
          payload: { args: { agentId, ...fields } } },
      });
      const { result } = await response.json();
      assert.ok(result.ok, JSON.stringify(result.error));
      return result.value;
    };
    const target = view => ({ id: view.id, revision: view.revision });
    const created = await goalRpc("get");
    assert.equal(created.objective, "Improve the workspace");
    assert.equal(created.phase, "active");
    assert.equal(created.activation, "armed");
    await waitFor(() => {
      const { cards } = JSON.parse(window.dshGpui.report());
      return cards.goalBar === 1 && cards.goalCommandInputs === 1 && cards.commandRows === 1;
    });
    await waitFor(() => JSON.parse(window.dshGpui.report()).commandDisclosureCenter);
    await page.mouse.click(...(await report()).commandDisclosureCenter);
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.expandedCommands === 1);
    await shot("native-goal-command-expanded");
    await page.mouse.click(...(await report()).commandDisclosureCenter);
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.expandedCommands === 0);
    await shot("native-goal-active");
    await expectGoalEvent(event => event.type === "user/message" &&
      event.data.source?.kind === "goal" && event.data.source.goalId === created.id &&
      event.data.source.round === 1, "first automatic goal round");
    await waitFor(() => {
      const { cards } = JSON.parse(window.dshGpui.report());
      return cards.contextInjectionRows === 3 && cards.injectedContextGroups === 0;
    });
    await shot("native-goal-context-running");
    await page.mouse.click(NEW_SESSION.x, NEW_SESSION.y);
    await waitFor(() => {
      const { assistantBytes, completedTurns, runningStatusLabel, sessionRows, goalToggle } =
        JSON.parse(window.dshGpui.report());
      return assistantBytes === 0 && completedTurns === 0 && runningStatusLabel === "" &&
        sessionRows === 1 && goalToggle === null;
    });
    const background = await goalRpc("get");
    assert.equal(background.phase, "active");
    assert.equal(background.activation, "armed");
    await page.mouse.click(FIRST_SESSION.x, FIRST_SESSION.y);
    await waitFor(() => JSON.parse(window.dshGpui.report()).goalToggle?.[1] === false);
    const edited = await goalRpc("edit", { ref: target(created), request: { objective: "Add a regression test" } });
    assert.equal(edited.objective, "Add a regression test");
    await waitFor(revision => {
      const toggle = JSON.parse(window.dshGpui.report()).goalToggle;
      return toggle?.[1] === false && toggle[3] === revision;
    }, edited.revision);
    const [{ result: pauseResult }] = await Promise.all([
      page.waitForResponse(r => new URL(r.url()).pathname === "/api/goals/pause").then(r => r.json()),
      page.mouse.click(...(await report()).goalToggle[2]),
    ]);
    assert.ok(pauseResult.ok, JSON.stringify(pauseResult.error));
    const paused = pauseResult.value;
    assert.equal(paused.revision, edited.revision + 1);
    assert.equal(paused.phase, "paused");
    assert.equal(paused.activation, "disarmed");
    await waitFor(() => {
      const toggle = JSON.parse(window.dshGpui.report()).goalToggle;
      return toggle?.[0] === "Paused Goal" && toggle[1];
    });
    await expectGoalEvent(event => event.type === "turn/end" && event.data.reason?.kind === "aborted",
      "aborted goal turn");
    await waitFor(() => {
      const { cards } = JSON.parse(window.dshGpui.report());
      return cards.stoppedTurnRows === 1 && cards.stoppedReplyBadges === 1 &&
        cards.injectedContextGroups === 1 && cards.contextInjectionRows === 0 && cards.composerStats > 0;
    }).catch(async error => {
      const { cards, assistantBytes } = await report();
      const { result } = await exportLog(agentId);
      console.error(JSON.stringify({ cards, assistantBytes, events: result.value.events.map(event => event.type) }));
      throw error;
    });
    await shot("native-goal-paused");
    await waitFor(() => JSON.parse(window.dshGpui.report()).injectedContextCenter);
    await page.mouse.click(...(await report()).injectedContextCenter);
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.expandedInjectedContextGroups === 1);
    await shot("native-goal-context-expanded");
    await page.mouse.click(...(await report()).injectedContextCenter);
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.expandedInjectedContextGroups === 0);
    console.log("Goal pause click renders Paused Goal with Resume enabled and labels the interrupted turn Stopped");
    const resumed = await goalRpc("resume", { ref: target(paused) });
    assert.equal(resumed.phase, "active");
    assert.equal(resumed.activation, "armed");
    const completed = await goalRpc("complete", { ref: target(resumed) });
    assert.equal(completed.phase, "complete");
    assert.equal(completed.activation, "disarmed");
    await goalRpc("clear", { ref: target(completed) });
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.goalBar === 0);
    const limited = await goalRpc("create", { request: { objective: "Try one round", maxGoalRounds: 1 } });
    await expectGoalEvent(event => event.type === "goal/change" &&
      event.data.operation === "block" && event.data.goal.id === limited.ref.id, "goal round limit");
    const blocked = await goalRpc("get");
    assert.equal(blocked.phase, "blocked");
    assert.equal(blocked.activation, "disarmed");
    assert.equal(blocked.blockedReason.code, "round-limit");
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.goalBar === 1);
    await shot("native-goal-blocked");
    const exported = await exportLog(agentId);
    assert.ok(exported.result.ok, JSON.stringify(exported.result.error));
    assert.deepEqual(exported.result.value.events.filter(event => event.type === "goal/change")
      .map(event => event.data.operation), ["create", "edit", "pause", "resume", "complete", "clear", "create", "block"]);
    assert.deepEqual(errors, []);
    console.log(JSON.stringify({ nativeGoal: true, ...await report() }));

    async function expectGoalEvent(predicate, label) {
      for (let attempt = 0; attempt < 40; attempt += 1) {
        const { result } = await exportLog(agentId);
        assert.ok(result.ok, JSON.stringify(result.error));
        if (result.value.events.some(predicate)) return;
        await new Promise(resolve => setTimeout(resolve, 250));
      }
      assert.fail(`missing ${label}: ${host.errors()}`);
    }
  } else if (nativePlan) {
    await page.mouse.click(COMPOSER.x, COMPOSER.y);
    await waitFor(() => document.activeElement instanceof HTMLTextAreaElement);
    await page.keyboard.type("/plan Improve the workspace");
    const executed = page.waitForResponse(r => new URL(r.url()).pathname === "/api/commands/execute");
    await page.keyboard.press("Enter");
    const command = await executed;
    const { agentId, line } = command.request().postDataJSON().payload.args;
    assert.equal(line, "/plan Improve the workspace");
    assert.equal((await command.json()).result.value.result.kind, "success");
    const actionIndex = Number(planAction === "approve");
    await waitFor(index => {
      const view = JSON.parse(window.dshGpui.report());
      return view.cards.planPreview === 1 && !view.dockSliding && view.planReviewCenters[index]
        && view.dockTabWidths[0][0];
    }, actionIndex);
    const planTabWidth = (await report()).dockTabWidths[0][0];
    assert.ok(planTabWidth > 100 && planTabWidth <= 170, `unexpected plan tab width: ${planTabWidth}`);
    await shot(`native-plan-${planAction}-review`);
    const isMethod = (url, method) => new URL(url).pathname === `/api/${method}`;
    if (planAction === "cancel") {
      const response = await context.request.post(new URL("/api/session/cancel", url).href, {
        data: { type: "client-request", rpcId: randomUUID(), method: "session/cancel",
          payload: { args: { request: { sessionId: agentId } } } },
      });
      assert.ok(response.ok(), await response.text());
    } else {
      const [x, y] = (await report()).planReviewCenters[actionIndex];
      const [request, response] = await Promise.all([
        page.waitForRequest(r => isMethod(r.url(), "$events/result")),
        page.waitForResponse(r => isMethod(r.url(), "$events/result")),
        page.mouse.click(x, y),
      ]);
      const outcome = request.postDataJSON().payload.args;
      assert.match(JSON.stringify(outcome), planAction === "approve" ? /"selected":\["Approve"\]/ : /ASK_CANCELLED/);
      assert.ok(response.ok(), await response.text());
    }
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.pendingQuestions === 0);
    await waitFor(() => JSON.parse(window.dshGpui.report()).completedTurns === 1);
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.submittedPlans === 1);
    const exported = await exportLog(agentId);
    assert.ok(exported.result.ok, JSON.stringify(exported.result.error));
    const events = exported.result.value.events;
    assert.deepEqual(events.filter(event => event.type === "plan/mode").map(event => event.data),
      planAction === "approve" ? [{ active: true }, { active: false }] : [{ active: true }]);
    assert.ok(events.some(event => event.type === "user/message" &&
      event.data.content?.some(block => block.text === "Improve the workspace")));
    await shot(`native-plan-${planAction}-completed`);
    assert.deepEqual(errors, []);
    console.log(JSON.stringify({ nativePlan: planAction, ...await report() }));
    process.exitCode = 0;
  } else {
  if (args.workspaces === "true") {
    await page.mouse.click(CHIP.x, CHIP.y);
    await settle();
    await shot("workspace-menu");
    await page.mouse.click(CHIP.x, CHIP.y + 108);
    await settle();
  }
  await page.mouse.click(COMPOSER.x, COMPOSER.y);
  await waitFor(() => document.activeElement instanceof HTMLTextAreaElement);
  await page.keyboard.type("Browser caf");
  await waitFor((bytes) => JSON.parse(window.dshGpui.report()).draftBytes === bytes, 11);

  const cdp = await context.newCDPSession(page);
  await cdp.send("Input.imeSetComposition", { text: "e\u0301", selectionStart: 2, selectionEnd: 2 });
  await cdp.send("Input.insertText", { text: "é" });
  await waitFor((bytes) => JSON.parse(window.dshGpui.report()).draftBytes === bytes, 13);

  await page.evaluate(() => navigator.clipboard.writeText(" pasted text"));
  await page.keyboard.press(process.platform === "darwin" ? "Meta+V" : "Control+V");
  await waitFor((bytes) => JSON.parse(window.dshGpui.report()).draftBytes === bytes, Buffer.byteLength(expectedPrompt));

  await page.locator("textarea").evaluate((textarea) => textarea.blur());
  await waitFor(() => !(document.activeElement instanceof HTMLTextAreaElement));
  await page.mouse.click(COMPOSER.x, COMPOSER.y);
  await waitFor(() => document.activeElement instanceof HTMLTextAreaElement);

  const create = workspaceIds.length
    ? page.waitForRequest((r) => new URL(r.url()).pathname === "/api/session/create")
    : null;
  const prompt = page.waitForRequest((request) => new URL(request.url()).pathname === "/api/session/prompt");
  // Keep a failed assertion below from surfacing as this request's rejection instead.
  prompt.catch(() => {});
  await page.keyboard.press("Enter");
  if (create) {
    const { workspaceId } = (await create).postDataJSON().payload.args.request;
    if (args.workspaces === "true") assert.equal(workspaceId, workspaceIds[0]);
    else assert.ok(workspaceIds.includes(workspaceId), `unexpected workspace ${workspaceId}`);
  }
  assert.equal((await prompt).postDataJSON().payload.args.request.content[0].text, expectedPrompt);
  if (approval) {
    await waitFor(() => JSON.parse(window.dshGpui.report()).pendingApprovals === 1);
    assert.ok((await report()).sessionRows > 0, "the new session is listed before its turn completes");
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.sidebarPending === 1);
    await waitFor(() => /^Deep diving for [1-9]\d*s ···$/.test(JSON.parse(window.dshGpui.report()).runningStatusLabel));
    if (reducedMotion) {
      assert.equal((await report()).runningWhaleFrame, null);
    } else {
      await waitFor(() => JSON.parse(window.dshGpui.report()).runningWhaleFrame !== null);
      const firstFrame = (await report()).runningWhaleFrame;
      await waitFor((first) => {
        const frame = JSON.parse(window.dshGpui.report()).runningWhaleFrame;
        return Number.isInteger(frame) && frame !== first;
      }, firstFrame);
    }
    console.log(`Running whale: ${reducedMotion ? "static fallback" : "animated frames painted"}`);
    await shot("approval");
    const answer = page.waitForResponse((response) => new URL(response.url()).pathname === "/api/$events/result");
    await page.keyboard.press("Escape");
    assert.ok((await answer).ok());
    await waitFor(() => JSON.parse(window.dshGpui.report()).pendingApprovals === 0);
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.sidebarPending === 0);
  }
  if (question) {
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.pendingQuestions === 1);
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.sidebarPending === 1);
    await waitFor(() => /^Deep diving for [1-9]\d*s ···$/.test(JSON.parse(window.dshGpui.report()).runningStatusLabel));
    if (planReview) {
      await waitFor(() => JSON.parse(window.dshGpui.report()).cards.planPreview === 1);
      await shot("plan-review-open");
      await page.mouse.click(RIGHT_COLLAPSE.x, RIGHT_COLLAPSE.y);
      await waitFor(() => JSON.parse(window.dshGpui.report()).cards.planPreview === 0);
      await settle();
      assert.equal((await report()).cards.planPreview, 0, "review must not reopen a closed preview");
      await shot("plan-review-closed");
    } else {
      await shot("question");
    }
    const answer = page.waitForResponse((response) => new URL(response.url()).pathname === "/api/$events/result");
    if (planReview) await page.mouse.click(1060, 760);
    else await page.mouse.click(978, 760);
    assert.ok((await answer).ok(), "question response was rejected");
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.pendingQuestions === 0);
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.sidebarPending === 0);
  }
  if (!editedFile && !lineMark) await waitFor(() => {
    const { assistantBytes, completedTurns } = JSON.parse(window.dshGpui.report());
    return assistantBytes > 0 && completedTurns === 0;
  });
  const streaming = await report();
  await waitFor((expected) => {
    const { assistantBytes, completedTurns, draftBytes } = JSON.parse(window.dshGpui.report());
    return assistantBytes === expected && completedTurns === 1 && draftBytes === 0;
  }, Buffer.byteLength(successText));
  if (lineMark) {
    await settle();
    const read = page.waitForResponse(response =>
      new URL(response.url()).pathname === "/api/workspaceFiles/read");
    await page.mouse.click(515, 241, { delay: 150 });
    const response = await read;
    assert.equal(response.request().postDataJSON().payload.args.path, "docs/fixture.txt");
    assert.equal(response.request().postDataJSON().payload.args.range.offset, 121);
    const { result } = await response.json();
    assert.ok(result.ok, JSON.stringify(result.error));
    assert.equal(result.value.text.split("\n")[9], "Source line 130");
    await waitFor(() => {
      const { previewBytes, dockSliding } = JSON.parse(window.dshGpui.report());
      return previewBytes > 0 && !dockSliding;
    });
    await shot("line-mark");
    assert.deepEqual(errors, [], "browser errors");
    console.log("Markdown line link opens the page containing source line 130");
    break smoke;
  }
  if (editedFile) {
    const diffPath = "/api/workspaceChanges/diff";
    const requests = [];
    page.on("request", request => {
      if (new URL(request.url()).pathname === diffPath) requests.push(request);
    });
    const { sessionId } = (await prompt).postDataJSON().payload.args.request;
    const exported = await exportLog(sessionId);
    assert.ok(exported.result.ok);
    const events = exported.result.value.events;
    assert.ok(events.some(event => event.type === "workspace/changes"),
      `missing workspace changes event: ${JSON.stringify(events.filter(event => event.type.startsWith("tool/")))}`);
    await settle();
    await shot("edited-file-card");
    const card = await waitFor(() => JSON.parse(window.dshGpui.report()).changesCardCenter);
    const center = await card.jsonValue();
    await card.dispose();
    const diff = page.waitForResponse(response => new URL(response.url()).pathname === diffPath);
    await page.mouse.move(...center);
    await page.waitForTimeout(250);
    assert.equal(requests.length, 0, "passing over the card must not fetch a diff");
    const response = await diff;
    const { result } = await response.json();
    assert.ok(result.ok);
    assert.ok(result.value.hunks.some(hunk => hunk.lines.some(line => line.includes("return a + b"))));
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.changesPreviewColorSpans > 0);
    await settle();
    await shot("edited-file-inline-diff");
    if (tallEditedFile) {
      const { changesPreviewHeight } = await report();
      assert.ok(changesPreviewHeight >= 418 && changesPreviewHeight <= 420,
        `expected a 420 px preview including its border, got ${changesPreviewHeight} px inside`);
      console.log(`Edited-file preview caps at 420 px (${changesPreviewHeight} px inside)`);
    }
    const preview = (await report()).changesPreviewCenter;
    assert.ok(preview, "the fetched diff must paint a preview");
    assert.ok(Math.abs(preview[0] - center[0]) <= 1, "the preview is centered on the card, not on the pointer's offset");
    if (args["pane-flash"] === "true") {
      const clip = { x: 1274, y: 100, width: 6, height: 24 };
      const reveal = async () => {
        await page.mouse.click(...(await report()).changesCardCenter);
        await page.mouse.move(1100, 750);
      };
      await reveal();
      await waitFor(() => {
        const view = JSON.parse(window.dshGpui.report());
        return view.cards.dockPanes === 1 && !view.dockSliding;
      });
      await settle();
      const before = await page.screenshot({ clip });
      const epoch = Date.now();
      await page.clock.install({ time: epoch });
      await page.clock.pauseAt(epoch + 1000);
      try {
        await reveal();
        await page.clock.runFor(120);
        const first = await page.screenshot({ clip });
        assert.ok(!first.equals(before), "showing an already-visible tab must paint an inset glow");
        await page.clock.runFor(280);
        const later = await page.screenshot({ clip });
        if (reducedMotion) assert.ok(later.equals(first), "reduced motion holds the full glow");
        else assert.ok(!later.equals(first) && !later.equals(before), "the glow fades over time");
        await reveal();
        await page.clock.runFor(120);
        assert.ok((await page.screenshot({ clip })).equals(first), "revealing again restarts the glow");
        await page.clock.runFor(500);
        assert.ok((await page.screenshot({ clip })).equals(before), "the glow clears after 600 ms");
      } finally {
        await page.clock.resume();
      }
      console.log(`Dock pane reveal glow restarts and clears (${reducedMotion ? "reduced motion" : "animated"})`);
    }
    if (args["reopen-edited-file"] === "true") {
      await page.keyboard.press(`${primary}+Alt+n`);
      await waitFor(() => JSON.parse(window.dshGpui.report()).assistantBytes === 0);
      await page.keyboard.press(`${primary}+Alt+k`);
      await page.keyboard.insertText(expectedPrompt);
      await waitFor(id => JSON.parse(window.dshGpui.report()).firstSearchHit?.[0] === id, sessionId);
      const summary = page.waitForResponse(response => new URL(response.url()).pathname === "/api/workspaceChanges/summary"
        && response.request().postDataJSON().payload.args.sessionId === sessionId);
      await page.mouse.click(...(await report()).firstSearchHit[1]);
      const reopened = (await (await summary).json()).result;
      assert.ok(reopened.ok && reopened.value?.files.length > 0, JSON.stringify(reopened.error));
      await waitFor(expected => {
        const { assistantBytes, changesCardCenter } = JSON.parse(window.dshGpui.report());
        return assistantBytes === expected && changesCardCenter !== null;
      }, Buffer.byteLength(successText));
      await shot("edited-file-reopened");
      console.log("Edited-file session and change card reopen from the host snapshot");
    }
    console.log(JSON.stringify({ editedFile: true, colorScheme, ...(await report()) }));
    assert.deepEqual(errors, [], "browser errors");
    break smoke;
  }
  if (floating) {
    const { sessionId } = (await prompt).postDataJSON().payload.args.request;
    const exported = await exportLog(sessionId);
    assert.ok(exported.result.ok, JSON.stringify(exported.result.error));
    assert.ok(exported.result.value.events.some(event => event.type === "deliverables/presented"));
    const read = () => page.waitForResponse(response => new URL(response.url()).pathname === "/api/workspaceFiles/read");
    await settle();
    await shot("floating-target");
    const center = async key => {
      const handle = await waitFor(key => JSON.parse(window.dshGpui.report())[key], key);
      const point = await handle.jsonValue();
      await handle.dispose();
      return point;
    };
    const [cardX, cardY] = await center("presentedCardCenter");
    await page.mouse.click(cardX, cardY, { button: "right" });
    const [floatX, floatY] = await center("floatMenuRowCenter");
    await shot("floating-context-menu");
    const opened = read();
    await page.mouse.click(floatX, floatY);
    const initial = await opened;
    assert.ok((await initial.json()).result.ok);
    await waitFor(bytes => JSON.parse(window.dshGpui.report()).previewBytes === bytes, Buffer.byteLength(fixtureText));
    await shot("floating-page-shortcuts");
    const refreshed = read();
    await page.keyboard.press(`${primary}+Alt+r`);
    assert.equal((await refreshed).request().postDataJSON().payload.args.path, initial.request().postDataJSON().payload.args.path);
    await page.keyboard.press(`${primary}+Alt+w`);
    await waitFor(() => JSON.parse(window.dshGpui.report()).previewBytes === 0);
    console.log("Floating preview refreshed and closed using configured shortcuts");
  }
  if (todos) {
    await waitFor((count) => JSON.parse(window.dshGpui.report()).cards.todoRows === count, todos.length);
    const { sessionId } = (await prompt).postDataJSON().payload.args.request;
    const exported = await exportLog(sessionId);
    assert.ok(exported.result.ok, JSON.stringify(exported.result.error));
    const write = exported.result.value.events.find((event) => event.type === "todo/write");
    assert.deepEqual(write?.data.todos, todos);
    await shot("todos");
  }
  if (question) {
    const { sessionId } = (await prompt).postDataJSON().payload.args.request;
    const exported = await exportLog(sessionId);
    assert.ok(exported.result.ok, JSON.stringify(exported.result.error));
    const responseUsage = exported.result.value.events
      .filter((event) => event.type === "assistant/message" && event.data.turn === 1)
      .map((event) => event.data.usage?.totalTokens);
    assert.equal(responseUsage.length, 2, "the fixture must produce a tool call and a final answer");
    assert.ok(responseUsage.every((total) => Number.isSafeInteger(total) && total > 0));
    assert.equal((await report()).turnUsageTokens, compactUsage ? 0 : responseUsage.reduce((a, b) => a + b, 0),
      compactUsage ? "compact mode omits the footer usage pill" : "the footer includes the usage logged for both fixture responses");
    if (compactUsage && args["debug-shots"]) {
      const canvas = await page.locator("#dsh-gpui").boundingBox();
      assert.ok(canvas);
      await page.mouse.move(canvas.x + canvas.width / 2, canvas.y + canvas.height / 2);
      await page.mouse.wheel(0, 100000);
      await settle();
      await shot("compact-usage-footer");
    }
  }
  if (args["composer-stats"] === "true") {
    await waitFor(() => {
      const { composerStatCenters } = JSON.parse(window.dshGpui.report());
      return composerStatCenters.every(Boolean);
    });
    const [activity, usage] = (await report()).composerStatCenters;
    const dialog = (open) => waitFor((open) =>
      JSON.parse(window.dshGpui.report()).cards.composerStatOpen === open, open);
    await page.mouse.click(...activity);
    await dialog(1);
    await shot("composer-activity");
    await page.keyboard.press("Escape");
    await dialog(0);
    await page.mouse.click(...usage);
    await dialog(1);
    await shot("composer-usage");
    await page.mouse.click(...usage);
    await dialog(0);
    console.log("Composer activity and usage dialogs opened and dismissed");
  }
  const paintedTranscript = await page.screenshot({ clip: transcriptClip });
  assert.ok(!paintedTranscript.equals(blankTranscript), "the transcript did not paint");
  if (args["session-panel"] === "true") {
    assert.equal((await report()).cards.dockedEnvironment, 0, "the narrower conversation must not reserve panel space");
    await page.setViewportSize({ width: 1440, height: 800 });
    const docked = (count) => waitFor((expected) =>
      JSON.parse(window.dshGpui.report()).cards.dockedEnvironment === expected, count);
    await docked(1);
    const [reserve] = (await report()).sessionPanelFrame;
    assert.ok(reserve > 0, "fixture must exercise the transcript reserve");
    const clickPanelToggle = async () => page.mouse.click(...(await report()).sessionPanelToggleCenter);
    const togglePanel = async (target) => {
      await page.evaluate(() => {
        window.sessionPanelSamples = [];
        const record = () => {
          window.sessionPanelSamples.push(JSON.parse(window.dshGpui.report()).sessionPanelFrame);
          window.sessionPanelFrameId = requestAnimationFrame(record);
        };
        record();
      });
      await clickPanelToggle();
      await waitFor((opacity) => JSON.parse(window.dshGpui.report()).sessionPanelFrame[1] === opacity, target);
      const frames = await page.evaluate(() => {
        cancelAnimationFrame(window.sessionPanelFrameId);
        return window.sessionPanelSamples;
      });
      const moving = frames.filter(([, opacity]) => opacity > 0 && opacity < 1);
      assert.equal(moving.length > 0, !reducedMotion);
      assert.ok(moving.every(([inset, opacity]) => Math.abs(inset - reserve * opacity) < 0.001));
    };
    await shot("session-panel-docked");
    await togglePanel(0);
    await docked(0);
    await shot("session-panel-hidden");
    await togglePanel(1);
    await docked(1);
    await page.setViewportSize({ width: 1280, height: 800 });
    await docked(0);
    const overlay = (opacity) => waitFor(value =>
      JSON.parse(window.dshGpui.report()).environmentOverlayOpacity === value, opacity);
    await settle();
    await clickPanelToggle();
    await overlay(1);
    await shot("session-panel-overlay");
    await page.evaluate(() => {
      window.environmentOverlaySamples = [];
      const record = () => {
        const { environmentOverlayOpacity, sessionPanelFrame } = JSON.parse(window.dshGpui.report());
        window.environmentOverlaySamples.push([environmentOverlayOpacity, sessionPanelFrame[0]]);
        window.environmentOverlayFrame = requestAnimationFrame(record);
      };
      record();
    });
    await page.keyboard.press("Escape");
    await overlay(0);
    const samples = await page.evaluate(() => {
      cancelAnimationFrame(window.environmentOverlayFrame);
      return window.environmentOverlaySamples;
    });
    assert.equal(samples.some(([opacity]) => opacity > 0 && opacity < 1), !reducedMotion);
    assert.ok(samples.every(([, inset]) => inset === 0), "the overlay must not move the transcript");
    await shot("session-panel-overlay-hidden");
    console.log("Environment panel docks and toggles at wide widths without reserving space at narrow widths");
  }
  await page.mouse.move(780, 370);
  await page.mouse.wheel(0, 640);
  if (!floating) await waitFor(() => JSON.parse(window.dshGpui.report()).transcriptScrollY < 0);
  const after = await report();
  if (args["header-menu-motion"] === "true") {
    const select = async index => {
      const center = (await report()).headerMenuTriggers[index];
      assert.ok(center);
      await page.mouse.click(...center);
    };
    await select(0);
    await waitFor(() => JSON.parse(window.dshGpui.report()).headerMenuFrame[0] === "open");
    await shot("conversation-menu-open");
    await select(1);
    await waitFor(() => JSON.parse(window.dshGpui.report()).headerMenuFrame[0] === "views");
    const views = await page.screenshot();
    await shot("conversation-menu-replaced");
    await page.evaluate(() => {
      window.headerMenuSamples = new Promise((resolve, reject) => {
        const samples = [];
        const deadline = performance.now() + 2000;
        function sample() {
          const frame = JSON.parse(window.dshGpui.report()).headerMenuFrame;
          samples.push(frame);
          if (frame[0] === "closed") resolve(samples);
          else if (performance.now() >= deadline) reject(new Error(JSON.stringify(samples)));
          else requestAnimationFrame(sample);
        }
        requestAnimationFrame(sample);
      });
    });
    const simulatedTime = await page.evaluateHandle(() => {
      const now = Date.now;
      const start = now();
      let elapsed = 0;
      Date.now = () => start + elapsed;
      return { advance: ms => { elapsed = ms; }, restore: () => { Date.now = now; } };
    });
    try {
      await page.keyboard.press("Escape");
      if (!reducedMotion) {
        await waitFor(() => JSON.parse(window.dshGpui.report()).headerMenuFrame[0] === "exit");
        await simulatedTime.evaluate(clock => clock.advance(40));
        await waitFor(() => {
          const [phase, opacity] = JSON.parse(window.dshGpui.report()).headerMenuFrame;
          return phase === "exit" && opacity > 0.68 && opacity < 0.69;
        });
        await settle();
      }
      await simulatedTime.evaluate(clock => clock.advance(80));
      await waitFor(() => JSON.parse(window.dshGpui.report()).headerMenuFrame[0] === "closed");
    } finally {
      await simulatedTime.evaluate(clock => clock.restore());
      await simulatedTime.dispose();
    }
    const samples = await page.evaluate(() => window.headerMenuSamples);
    const exit = samples.filter(([phase]) => phase === "exit");
    if (reducedMotion) assert.equal(exit.length, 0);
    else assert.ok(exit.some(([, opacity]) => opacity > 0 && opacity < 1), JSON.stringify(samples));
    assert.deepEqual(samples.at(-1), ["closed", 0]);
    assert.ok(!(await page.screenshot()).equals(views), "dismissed menu must repaint");
    await shot("conversation-menu-dismiss");
    console.log(`Header menu replaced and dismissed (${reducedMotion ? "reduced motion" : "animated"})`);
    const toastClip = { x: 490, y: 35, width: 300, height: 55 };
    const withoutToast = await page.screenshot({ clip: toastClip });
    await page.evaluate(() => navigator.clipboard.writeText(""));
    await select(0);
    await waitFor(() => JSON.parse(window.dshGpui.report()).headerMenuFrame[0] === "open");
    await page.mouse.click(1090, 62);
    await waitFor(async () => (await navigator.clipboard.readText()).length > 0);
    const toastStart = Date.now();
    await page.waitForTimeout(400);
    const heldToast = await page.screenshot({ clip: toastClip });
    assert.ok(!heldToast.equals(withoutToast), "copy displays a toast");
    const { iconPixels } = await toastPixels(page, heldToast);
    assert.ok(iconPixels >= 20, "Copy Session as Markdown paints a success check");
    console.log(`Copy Session as Markdown paints its success check (${iconPixels} pixels)`);
    await page.waitForTimeout(Math.max(0, 2600 - (Date.now() - toastStart)));
    assert.ok((await page.screenshot({ clip: toastClip })).equals(heldToast), "the toast has not begun fading during its hold");
    await page.waitForTimeout(Math.max(0, 3350 - (Date.now() - toastStart)));
    const fadingToast = await page.screenshot({ clip: toastClip });
    assert.ok(!fadingToast.equals(heldToast) && !fadingToast.equals(withoutToast), "the toast fades after the hold");
    await page.waitForTimeout(Math.max(0, 4200 - (Date.now() - toastStart)));
    assert.ok((await page.screenshot({ clip: toastClip })).equals(withoutToast), "the toast clears after the fade");
    console.log("Copy toast holds, fades, and clears");
  }
  if (!question && !approval && !todos && !floating) {
    assert.equal(after.cards.hoverFooters, 0, "the latest plain reply keeps its footer visible");
  }
  // The mock turn asks nothing, edits no files and sets no goal: every card counter that exists must be idle.
  assert.equal(typeof after.cards, "object", "report() must expose the cards map");
  for (const name of ["pendingQuestions", "feedbackOpen", "goalBar"]) {
    assert.ok((after.cards[name] ?? 0) === 0, `card counter ${name} must be 0 after a plain turn`);
  }
  const samples = [after];
  for (let turn = 2; turn <= turns; turn++) {
    const text = `Browser repetition ${turn}`;
    await page.mouse.click(780, 680);
    await page.keyboard.type(text);
    await waitFor((bytes) => JSON.parse(window.dshGpui.report()).draftBytes === bytes, Buffer.byteLength(text));
    const request = page.waitForRequest((r) => new URL(r.url()).pathname === "/api/session/prompt");
    await page.keyboard.press("Enter");
    const sent = (await request).postDataJSON().payload.args.request;
    assert.equal(sent.content[0].text, text);
    assert.equal(sent.sessionId, (await prompt).postDataJSON().payload.args.request.sessionId);
    await waitFor(({turn, bytes}) => {
      const { assistantBytes, completedTurns, draftBytes } = JSON.parse(window.dshGpui.report());
      return assistantBytes === bytes && completedTurns === turn && draftBytes === 0;
    }, { turn, bytes: turn * Buffer.byteLength(successText) });
    await settle();
    const sample = await report();
    if (!question && !approval && !todos && !floating) {
      assert.equal(sample.cards.hoverFooters, turn - 1, "only earlier turn footers require hover");
    }
    samples.push(sample);
    console.error(JSON.stringify({ turn, ...sample }));
  }
  if (args["debug-shots"] && turns === 2 && !question && !approval && !todos && !floating) {
    const canvas = await page.locator("#dsh-gpui").boundingBox();
    assert.ok(canvas);
    await page.mouse.move(canvas.x + canvas.width / 2, canvas.y + canvas.height / 2);
    for (let step = 0; step < 4; step++) {
      await page.mouse.wheel(0, 100000);
      await settle();
    }
    await shot("footer-two-turns");
  }
  // Allow the first three turns to reach the allocator's high-water mark.
  for (const sample of samples.slice(3)) {
    assert.equal(sample.linearMemoryBytes, samples[2].linearMemoryBytes, "WASM linear memory grew after turn 3");
  }
  // Composer trigger menu: `/` lists the Host commands plus the client File
  // and Model rows, a query filters it, Escape dismisses it, Enter on a command
  // with input claims it, and a claimed argument-free command runs through
  // commands/execute instead of session/prompt.
  await page.mouse.click(780, 680);
  await page.keyboard.type("/");
  await waitFor(() => JSON.parse(window.dshGpui.report()).triggerRows >= 8);
  const menuSample = await report();
  assert.equal(menuSample.triggerMenuBounds[2], 712, "menu surface matches the composer width");
  assert.ok(menuSample.triggerMenuBounds[3] <= 400, "menu surface respects its height cap");
  await waitFor(() => JSON.parse(window.dshGpui.report()).gpuBackdropTargetBytes > 0);
  assert.ok((await report()).gpuBackdropTargetBytes <= 8 * 1024 * 1024,
    "menu backdrop intermediate textures stay within their GPU memory budget");
  await page.keyboard.type("comp");
  await waitFor(() => JSON.parse(window.dshGpui.report()).triggerRows === 1);
  await page.keyboard.press("Escape");
  await waitFor(() => JSON.parse(window.dshGpui.report()).triggerRows === 0);
  await page.keyboard.press("Backspace");
  await waitFor(() => JSON.parse(window.dshGpui.report()).triggerRows === 1);
  const execute = page.waitForRequest((r) => new URL(r.url()).pathname === "/api/commands/execute");
  await page.keyboard.press("Enter");
  const executed = (await execute).postDataJSON().payload.args;
  assert.equal(executed.line, "/compact");
  assert.equal(executed.agentId, (await prompt).postDataJSON().payload.args.request.sessionId);
  await waitFor(() => {
    const { triggerRows, draftBytes } = JSON.parse(window.dshGpui.report());
    return triggerRows === 0 && draftBytes === 0;
  });
  await page.keyboard.type("/export");
  await waitFor(() => JSON.parse(window.dshGpui.report()).triggerRows === 1);
  const exportDownload = page.waitForEvent("download");
  await page.keyboard.press("Enter");
  assert.match((await exportDownload).suggestedFilename(), /^dsh-session-.*\.zip$/);
  console.log("Composer Export downloads a session ZIP");
  await page.keyboard.type("/feedback");
  await waitFor(() => JSON.parse(window.dshGpui.report()).triggerRows === 1);
  const feedbackClock = await page.evaluateHandle(() => {
    const start = performance.now();
    let elapsed = 0;
    Object.defineProperty(performance, "now", { configurable: true, value: () => start + elapsed });
    return { advance: ms => { elapsed = ms; }, restore: () => { delete performance.now; } };
  });
  try {
    await page.keyboard.press("Enter");
    await waitFor(() => JSON.parse(window.dshGpui.report()).cards.feedbackOpen === 1);
    const capture = async ms => {
      await feedbackClock.evaluate((clock, elapsed) => clock.advance(elapsed), ms);
      await settle();
      return Promise.all([
        page.screenshot({ clip: { x: 10, y: 10, width: 60, height: 32 } }),
        page.screenshot({ clip: { x: 530, y: 240, width: 140, height: 38 } }),
      ]);
    };
    const start = await capture(0);
    const midpoint = await capture(100);
    const end = await capture(200);
    for (let region = 0; region < start.length; region++) {
      assert.equal(start[region].equals(midpoint[region]), reducedMotion, "Feedback mask and card fade in");
      assert.equal(midpoint[region].equals(end[region]), reducedMotion, "Feedback mask and card settle");
    }
  } finally {
    await feedbackClock.evaluate(clock => clock.restore());
    await feedbackClock.dispose();
  }
  await page.keyboard.press("Escape");
  await waitFor(() => JSON.parse(window.dshGpui.report()).cards.feedbackOpen === 0);
  console.log("Composer Feedback opens and dismisses the session dialog");
  // The Trajectory tab follows the session for its ledger and releases the
  // records when the Chat tab returns.
  await page.mouse.click(TRAJECTORY_TAB.x, TRAJECTORY_TAB.y);
  await waitFor(() => JSON.parse(window.dshGpui.report()).trajectoryRecords > 0);
  const trajectorySample = await report();
  await page.mouse.click(CHAT_TAB.x, CHAT_TAB.y);
  await waitFor(() => JSON.parse(window.dshGpui.report()).trajectoryRecords === 0);
  let reopenedSession;
  if (args.sessions === "true") {
    // The sidebar refreshes the Host session list after each completed turn.
    await waitFor(() => JSON.parse(window.dshGpui.report()).sessionRows > 0);
    await page.mouse.click(NEW_SESSION.x, NEW_SESSION.y);
    await waitFor(() => JSON.parse(window.dshGpui.report()).assistantBytes === 0);
    await settle();
    await shot("sidebar-sessions");
    // The first shared navigation row is the most recently updated session.
    const shift = args.workspaces === "true" ? WORKSPACE_ROW_SHIFT : 0;
    await page.mouse.click(FIRST_SESSION.x, FIRST_SESSION.y + shift);
    await waitFor(() => JSON.parse(window.dshGpui.report()).assistantBytes > 0);
    reopenedSession = await report();
    if (args["context-rows"] === "true") {
      await page.mouse.click(...(await report()).headerMenuTriggers[0]);
      await waitFor(() => JSON.parse(window.dshGpui.report()).headerMenuFrame[0] === "open");
      await page.mouse.click(FIRST_SESSION.x, REOPENED_ROW_Y + shift, { button: "right" });
      await waitFor(() => JSON.parse(window.dshGpui.report()).headerMenuFrame[0] === "session");
      await page.keyboard.press("Escape");
      await waitFor(() => JSON.parse(window.dshGpui.report()).headerMenuFrame[0] === "closed");
      console.log("Right-clicking a sidebar session replaces the header context menu");
    }
    // The hovered row's pin button pins the session through the workspace RPC.
    // Reopening removes the hero's draft row, so the session sits one row up.
    await page.mouse.move(FIRST_SESSION.x, REOPENED_ROW_Y + shift);
    await settle();
    const pin = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/workspace/pinSession");
    await page.mouse.click(ROW_PIN.x, REOPENED_ROW_Y + shift);
    const pinned = await pin;
    assert.equal(pinned.request().postDataJSON().payload.args.request.sessionId,
      (await prompt).postDataJSON().payload.args.request.sessionId);
    assert.ok((await pinned.json()).result.ok);
    // The header Download and Copy actions read the stored log for the ZIP and Markdown.
    const sessionId = (await prompt).postDataJSON().payload.args.request.sessionId;
    const exported = await exportLog(sessionId);
    assert.ok(exported.result.ok, JSON.stringify(exported.result.error));
    assert.equal(exported.result.value.header.id, sessionId);
    assert.ok(exported.result.value.events.length > 0);
    // Sidebar search queries the Host and Escape restores the tree.
    await page.mouse.click(SEARCH_SESSIONS.x, SEARCH_SESSIONS.y);
    await settle();
    const search = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/session/search");
    await page.keyboard.type("Browser");
    const searched = await search;
    assert.ok((await searched.json()).result.ok);
    await page.keyboard.press("Escape");
    await settle();
    if (args["session-toast"] === "true") {
      const rowY = REOPENED_ROW_Y + shift;
      const copyId = async () => {
        await page.mouse.move(FIRST_SESSION.x, rowY);
        await settle();
        await page.mouse.click(ROW_PIN.x - 56, rowY);
        await page.waitForTimeout(80);
        await page.mouse.click(ROW_PIN.x - 25, rowY + 178);
      };
      const assertToast = async (label, tone) => {
        const deadline = Date.now() + 2000;
        let iconPixels;
        do {
          const screenshot = await page.screenshot({ clip: { x: 350, y: 40, width: 580, height: 46 } });
          ({ iconPixels } = await toastPixels(page, screenshot, tone));
        } while (iconPixels < 20 && Date.now() < deadline);
        await shot(label);
        assert.ok(iconPixels >= 20, `${label} paints its leading ${tone} icon (${iconPixels} pixels)`);
        console.log(`${label} paints its leading ${tone} icon (${iconPixels} pixels)`);
      };
      await page.evaluate(() => navigator.clipboard.writeText(""));
      await copyId();
      await waitFor(async id => (await navigator.clipboard.readText()) === id, sessionId);
      await assertToast("session-id-copied", "success");

      const denied = await page.evaluateHandle(() => {
        const { writeText } = navigator.clipboard;
        const { execCommand } = document;
        const state = {
          attempts: 0,
          restore() {
            navigator.clipboard.writeText = writeText;
            document.execCommand = execCommand;
          },
        };
        navigator.clipboard.writeText = () => Promise.reject(new DOMException("Denied", "NotAllowedError"));
        document.execCommand = command => {
          if (command !== "copy") return execCommand.call(document, command);
          state.attempts++;
          return false;
        };
        return state;
      });
      try {
        await copyId();
        await waitFor(state => state.attempts === 1, denied, 3_000);
        await assertToast("session-id-copy-denied", "warning");
      } finally {
        await denied.evaluate(state => state.restore());
        await denied.dispose();
      }
      await page.mouse.move(FIRST_SESSION.x, rowY);
      await settle();
      const archive = page.waitForResponse(r => new URL(r.url()).pathname === "/api/workspace/archiveSession");
      await page.mouse.click(ROW_PIN.x - 28, rowY);
      assert.ok((await (await archive).json()).result.ok);
      await assertToast("session-archived", "success");
    }
  }
  let filesSample;
  let previewSample;
  let splitSample;
  if (args.panels === "true") {
    // Open the docked right sidebar on its Start tab, then choose Workspace files.
    if (args["debug-shots"]) {
      await page.mouse.move(640, 300);
      await page.mouse.wheel(0, -100000);
      await settle();
      await shot(`chat-top-${colorScheme}`);
    }
    const sampleSlide = () => page.evaluate(() => {
      window.dockSlide = [];
      const record = () => {
        window.dockSlide.push(JSON.parse(window.dshGpui.report()).dockVisibleWidth);
        window.dockSlideFrame = requestAnimationFrame(record);
      };
      record();
    });
    const assertSlide = async (width) => {
      const samples = await page.evaluate(() => {
        cancelAnimationFrame(window.dockSlideFrame);
        return window.dockSlide;
      });
      assert.equal(samples.some(sample => sample > 0 && sample < width), !reducedMotion);
    };
    await sampleSlide();
    await page.keyboard.press(`${primary}+Shift+b`);
    await waitFor(() => {
      const {dockVisibleWidth, dockSliding} = JSON.parse(window.dshGpui.report());
      return dockVisibleWidth > 0 && !dockSliding;
    });
    await settle();
    const openWidth = (await report()).dockVisibleWidth;
    await assertSlide(openWidth);
    await shot(`start-${colorScheme}`);
    if (args["debug-shots"]) {
      // The user bubble at the narrowed transcript width.
      await page.mouse.move(480, 300);
      await page.mouse.wheel(0, -100000);
      await settle();
      await shot(`start-top-${colorScheme}`);
      await page.mouse.wheel(0, 100000);
      await settle();
    }
    const list = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/workspaceFiles/list");
    await waitFor(() => JSON.parse(window.dshGpui.report()).fileGuideCenter);
    await page.mouse.click(...(await report()).fileGuideCenter);
    const root = await list;
    assert.equal(root.request().postDataJSON().payload.args.workspaceFileScopeId,
      (await prompt).postDataJSON().payload.args.request.sessionId);
    assert.ok((await root.json()).result.ok);
    await waitFor(() => JSON.parse(window.dshGpui.report()).fileRows === 1);
    await settle();
    filesSample = await report();
    await shot(`files-${colorScheme}`);
    const directoryList = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/workspaceFiles/list");
    await waitFor(() => JSON.parse(window.dshGpui.report()).fileRowCenters.docs);
    await page.mouse.click(...(await report()).fileRowCenters.docs);
    const directory = await directoryList;
    assert.equal(directory.request().postDataJSON().payload.args.path, "docs");
    assert.ok((await directory.json()).result.ok);
    await settle();
    const read = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/workspaceFiles/read");
    await waitFor(() => JSON.parse(window.dshGpui.report()).fileRowCenters["docs/fixture.txt"]);
    await page.mouse.click(...(await report()).fileRowCenters["docs/fixture.txt"]);
    const preview = await read;
    assert.equal(preview.request().postDataJSON().payload.args.path, "docs/fixture.txt");
    const { result } = await preview.json();
    assert.ok(result.ok, JSON.stringify(result.error));
    assert.equal(result.value.text, fixtureText);
    await waitFor((bytes) => JSON.parse(window.dshGpui.report()).previewBytes === bytes, Buffer.byteLength(fixtureText));
    await settle();
    previewSample = await report();
    await shot(`preview-${colorScheme}`);
    if (args["dock-drag"] === "true") {
      const dragTab = async (from, to) => {
        await page.mouse.move(...from);
        await page.mouse.down();
        await page.mouse.move(...to, { steps: 12 });
        await page.mouse.up();
      };
      const [[files, file]] = previewSample.dockTabCenters;
      await dragTab(file, [files[0] - (file[0] - files[0]) / 4, files[1]]);
      assert.equal((await report()).previewBytes, Buffer.byteLength(fixtureText));
      await page.keyboard.press(`${primary}+Backslash`);
      await waitFor(() => JSON.parse(window.dshGpui.report()).dockTabCenters[1][0]);
      const { dockTabCenters: [[reorderedFile], [start]], dockDividerCenter } = await report();
      await page.mouse.move(...reorderedFile);
      await page.mouse.down();
      await page.mouse.move(start[0], dockDividerCenter[1], { steps: 12 });
      await waitFor(() => JSON.parse(window.dshGpui.report()).cards.dockDropHint === 2);
      await settle();
      await shot(`dock-drop-hint-${colorScheme}`);
      await page.mouse.up();
      await waitFor(() => JSON.parse(window.dshGpui.report()).cards.dockDropHint === 0);
      await waitFor(() => JSON.parse(window.dshGpui.report()).cards.dockTabsRight === 2);
      assert.equal((await report()).cards.dockTabsLeft, 1);
      const retained = await report();
      assert.equal(retained.previewBytes, Buffer.byteLength(fixtureText));
      await shot(`dock-moved-${colorScheme}`);
      await page.keyboard.press(`${primary}+Shift+b`);
      await waitFor(() => JSON.parse(window.dshGpui.report()).dockVisibleWidth === 0);
      assert.equal((await report()).cards.dockPanes, 0);
      await page.keyboard.press(`${primary}+Shift+b`);
      await waitFor(() => {
        const { cards, dockSliding } = JSON.parse(window.dshGpui.report());
        return cards.dockPanes === 2 && !dockSliding;
      });
      const reopened = await report();
      assert.equal(reopened.cards.dockTabsLeft, 1);
      assert.equal(reopened.cards.dockTabsRight, 2);
      assert.deepEqual(reopened.dockDividerCenter, dockDividerCenter);
      assert.equal(reopened.previewBytes, Buffer.byteLength(fixtureText));
      await shot(`dock-reopened-${colorScheme}`);
    }
    if (args.split === "true") {
      await page.mouse.click(880, 24);
      await page.keyboard.press(`${primary}+Backslash`);
      await waitFor(() => JSON.parse(window.dshGpui.report()).cards.dockPanes === 2);
      await settle();
      splitSample = await report();
      assert.equal(splitSample.previewBytes, Buffer.byteLength(fixtureText));
      await shot(`split-${colorScheme}`);
      const [x, y] = splitSample.dockDividerCenter;
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x - 40, y, { steps: 4 });
      await page.mouse.up();
      await waitFor(previous => JSON.parse(window.dshGpui.report()).dockDividerCenter[0] < previous - 30, x);
      await shot(`split-resized-${colorScheme}`);
      await page.keyboard.press(`${primary}+Backslash`);
      assert.equal((await report()).cards.dockPanes, 2);
      await page.keyboard.press(`${primary}+Alt+w`);
      await waitFor(() => JSON.parse(window.dshGpui.report()).cards.dockPanes === 1);
      assert.equal((await report()).previewBytes, Buffer.byteLength(fixtureText));
    }
    if (args.shortcuts === "true") {
      await page.mouse.click(880, 24);
      const docked = await page.screenshot();
      await page.keyboard.press(`${primary}+Alt+Enter`);
      await settle();
      const fullscreen = await page.screenshot();
      assert.ok(!fullscreen.equals(docked), "fullscreen shortcut did not repaint the focused pane");
      await shot("panel-fullscreen-shortcut");
      await page.keyboard.press(`${primary}+Alt+Enter`);
      await settle();
      const refresh = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/workspaceFiles/read");
      await page.keyboard.press(`${primary}+Alt+r`);
      assert.equal((await refresh).request().postDataJSON().payload.args.path, "docs/fixture.txt");
      await page.keyboard.press(`${primary}+Alt+w`);
      await waitFor(() => JSON.parse(window.dshGpui.report()).previewBytes === 0);
    }
    const beforeCollapse = await report();
    await sampleSlide();
    await page.mouse.click(RIGHT_COLLAPSE.x, RIGHT_COLLAPSE.y);
    await waitFor(() => {
      const {cards, dockVisibleWidth, dockSliding} = JSON.parse(window.dshGpui.report());
      return cards.dockPanes === 0 && dockVisibleWidth === 0 && !dockSliding;
    });
    const collapsed = await report();
    assert.equal(collapsed.fileRows, beforeCollapse.fileRows);
    assert.equal(collapsed.previewBytes, beforeCollapse.previewBytes);
    await assertSlide(openWidth);
  }
  let settingsSample;
  if (args.settings === "true") {
    const describe = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/settings/describe");
    await page.mouse.click(SETTINGS.x, SETTINGS.y);
    await settle();
    await page.mouse.click(SETTINGS_ITEM.x, SETTINGS_ITEM.y);
    assert.ok((await describe).ok());
    await waitFor(() => {
      const { settingsOpen, settingsEditable } = JSON.parse(window.dshGpui.report());
      return settingsOpen && settingsEditable;
    });
    await settle();
    const mutate = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/settings/mutate");
    // The Dark appearance card in the General section.
    await page.mouse.click(739, 333);
    const mutation = await mutate;
    assert.equal(mutation.request().postDataJSON().payload.args.ops[0].value, "dark");
    assert.ok((await mutation.json()).result.ok);
    await waitFor(() => JSON.parse(window.dshGpui.report()).themePreference === "dark");
    await settle();
    await shot("settings-nav-dark");
    settingsSample = await report();
    await page.keyboard.press("Escape");
    await waitFor(() => !JSON.parse(window.dshGpui.report()).settingsOpen);
    await page.reload();
    await waitFor(() => window.dshGpui && JSON.parse(window.dshGpui.report()).themePreference === "dark");
  }
  if (args.shortcuts === "true") {
    await page.keyboard.press(`${primary}+Alt+j`);
    await waitFor(() => JSON.parse(window.dshGpui.report()).settingsOpen);
    await settle();
    await shot("settings-shortcut");
    await page.keyboard.press(`${primary}+/`);
    await settle();
    const settingsWithShortcuts = await page.screenshot();
    await shot("shortcuts-over-settings");
    await page.keyboard.press(`${primary}+Alt+w`);
    await settle();
    assert.equal((await report()).settingsOpen, true, "close page must dismiss only the top modal");
    assert.ok(!(await page.screenshot()).equals(settingsWithShortcuts), "shortcut reference did not close");
    await page.keyboard.press(`${primary}+Alt+w`);
    await waitFor(() => !JSON.parse(window.dshGpui.report()).settingsOpen);
  }
  if (args["workspace-motion"] === "true") {
    await page.keyboard.press(`${primary}+Alt+k`);
    await page.evaluate(() => {
      window.workspaceSamples = new Promise((resolve, reject) => {
        const samples = [];
        const deadline = performance.now() + 5000;
        function sample() {
          const [id, opacity] = JSON.parse(window.dshGpui.report()).workspaceListFrame;
          if (id === "workspace-search-motion") {
            samples.push(opacity);
            if (opacity === 1) return resolve(samples);
          }
          if (performance.now() >= deadline) reject(new Error(JSON.stringify({ id, opacity, samples })));
          else requestAnimationFrame(sample);
        }
        requestAnimationFrame(sample);
      });
    });
    await page.keyboard.type("Mock session title");
    const samples = await page.evaluate(() => window.workspaceSamples);
    assert.equal(samples.some(opacity => opacity > 0 && opacity < 1), !reducedMotion);
    await shot("workspace-search-settled");
    await page.keyboard.press("Escape");
    console.log(`Workspace search list enters (${reducedMotion ? "reduced motion" : "animated"})`);
  }
  if (args["search-skeleton"] === "true") {
    await page.keyboard.press(`${primary}+Alt+k`);
    const clip = { x: 16, y: 275, width: 245, height: 78 };
    const before = await page.screenshot({ clip });
    let release;
    const held = new Promise(resolve => { release = resolve; });
    const pattern = "**/api/session/search";
    const handler = async route => {
      await held;
      await route.continue();
    };
    await page.route(pattern, handler, { times: 1 });
    try {
      const request = page.waitForRequest(pattern);
      await page.keyboard.insertText("zzqvkinexistent");
      await request;
      const pending = await page.screenshot({ clip });
      assert.ok(!pending.equals(before), "pending search must paint skeleton rows");
      await page.waitForTimeout(500);
      const later = await page.screenshot({ clip });
      assert.equal(later.equals(pending), reducedMotion, "only reduced motion holds the skeleton static");
      const response = page.waitForResponse(pattern);
      release();
      assert.ok((await (await response).json()).result.ok);
      await settle();
      assert.ok(!(await page.screenshot({ clip })).equals(later), "settled search must remove skeleton rows");
      console.log(`Workspace search skeleton paints and clears (${reducedMotion ? "reduced motion" : "animated"})`);
    } finally {
      release();
      await page.unroute(pattern, handler);
    }
    await page.keyboard.press("Escape");
  }
  if (args["sidebar-motion"] === "true") {
    const start = Date.now();
    await page.clock.install({ time: start });
    await page.clock.pauseAt(start + 1000);
    const sampleAt = async ms => {
      await page.clock.runFor(ms);
      return report();
    };
    const toggle = () => page.keyboard.press(`${primary}+Alt+b`);
    const expandedWidth = (await report()).sidebarWidth;
    await toggle();
    const closingWide = await sampleAt(80);
    const openingRail = await sampleAt(150);
    const collapsed = await sampleAt(120);
    const fades = (frame, wide) => frame.sidebarWide === wide
      && frame.sidebarOpacity > 0 && frame.sidebarOpacity < 1;
    const slides = frame => frame.sidebarWidth > collapsed.sidebarWidth
      && frame.sidebarWidth < expandedWidth;
    assert.equal(collapsed.sidebarWide, false);
    assert.equal(collapsed.sidebarOpacity, 1);
    assert.equal(slides(closingWide), !reducedMotion);
    assert.equal(fades(closingWide, true), !reducedMotion, "wide content fades out while still mounted");
    assert.equal(fades(openingRail, false), !reducedMotion, "rail fades in as the sidebar finishes collapsing");
    await shot(`sidebar-rail-${colorScheme}`);
    await toggle();
    const expanding = await sampleAt(80);
    const expanded = await sampleAt(270);
    assert.equal(expanded.sidebarWide, true);
    assert.equal(expanded.sidebarWidth, expandedWidth);
    assert.equal(slides(expanding), !reducedMotion);
    assert.equal(fades(expanding, true), !reducedMotion, "wide content fades back in");
    await page.clock.resume();
    await shot(`sidebar-wide-${colorScheme}`);
    await toggle();
    await waitFor(() => JSON.parse(window.dshGpui.report()).sidebarOpacity === 1
      && !JSON.parse(window.dshGpui.report()).sidebarWide);
    const rail = (y) => page.mouse.click(28, y);
    await rail(132);
    await waitFor(() => JSON.parse(window.dshGpui.pages()).activePanel === "plugins");
    await rail(180);
    await waitFor(() => JSON.parse(window.dshGpui.pages()).activePanel === "schedules");
    await rail(228);
    await waitFor(() => JSON.parse(window.dshGpui.pages()).navMenuRows > 0);
    await shot(`sidebar-rail-menu-${colorScheme}`);
    await page.mouse.click(360, 212);
    await waitFor(() => JSON.parse(window.dshGpui.pages()).navMenuRows === 0);
    await page.route("**/api/directoryPicker/pick", async route => {
      const { rpcId } = route.request().postDataJSON();
      await route.fulfill({ json: { rpcId, result: { ok: true, value: null } } });
    }, { times: 1 });
    const pick = page.waitForResponse(r => new URL(r.url()).pathname === "/api/directoryPicker/pick");
    await rail(276);
    await pick;
    await rail(324);
    await waitFor(width => JSON.parse(window.dshGpui.report()).sidebarWidth === width, expandedWidth);
    const search = page.waitForResponse(r => new URL(r.url()).pathname === "/api/session/search");
    await page.keyboard.type("Browser");
    assert.ok((await (await search).json()).result.ok);
    await page.keyboard.press("Escape");
  }
  let pairingSample;
  if (args.pairing === "true") {
    const pending = () => page.waitForResponse(r => new URL(r.url()).pathname === "/api/remoteConnection/pairingRequests");
    await page.mouse.click(SETTINGS.x, SETTINGS.y);
    await settle();
    await page.mouse.click(SETTINGS_ITEM.x, SETTINGS_ITEM.y);
    await waitFor(() => JSON.parse(window.dshGpui.report()).settingsOpen);
    await settle();
    const initial = pending();
    await page.mouse.click(310, 283);
    const initialValue = (await (await initial).json()).result.value;
    assert.deepEqual(initialValue.requests, []);

    const applicant = await browser.newContext({
      viewport: { width: 390, height: 844 },
      colorScheme,
    });
    try {
      const applicantPage = await applicant.newPage();
      applicantPage.on("pageerror", (error) => errors.push(String(error)));
      const root = await applicantPage.goto(new URL("/", url).href);
      assert.equal(root.status(), 401);
      const requestButton = applicantPage.getByRole("button", { name: "Request to pair", exact: true });
      if (args["debug-shots"]) {
        await requestButton.waitFor();
        await applicantPage.screenshot({ path: join(args["debug-shots"], "pairing-applicant-initial.png") });
      }
      const requested = applicantPage.waitForResponse(r => new URL(r.url()).pathname === "/pairing/request");
      const updated = pending();
      await requestButton.click();
      const request = await requested;
      assert.ok(request.ok(), `Pairing request: HTTP ${request.status()}`);
      const ticket = await request.json();
      const applicantCode = applicantPage.locator("#auth-pair-code");
      await applicantCode.waitFor({ state: "visible" });
      assert.equal((await applicantCode.textContent()).replace(" ", ""), ticket.code);
      if (args["debug-shots"]) {
        await applicantPage.screenshot({ path: join(args["debug-shots"], "pairing-applicant-pending.png") });
      }
      const updatedValue = (await (await updated).json()).result.value;
      assert.deepEqual(updatedValue.requests.map(row => row.id), [ticket.id]);
      await waitFor(() => JSON.parse(window.dshGpui.report()).pairingDenyCenter !== null);
      await settle();
      if (args["debug-shots"]) {
        await page.screenshot({
          path: join(args["debug-shots"], "pairing-owner-pending.png"),
          clip: { x: 461, y: 303, width: 570, height: 310 },
        });
      }
      pairingSample = await report();
      const decided = page.waitForResponse(r => new URL(r.url()).pathname === "/api/remoteConnection/decidePairing");
      const reconciled = pending();
      await page.mouse.click(...pairingSample.pairingDenyCenter);
      const decision = await decided;
      assert.deepEqual(decision.request().postDataJSON().payload.args, { id: ticket.id, decision: "deny" });
      assert.equal((await decision.json()).result.value, "denied");
      await settle();
      const toast = await page.screenshot({ clip: { x: 480, y: 40, width: 320, height: 46 } });
      const { iconPixels, fill } = await toastPixels(page, toast);
      assert.ok(iconPixels >= 20, "the pairing toast paints its leading green success check");
      console.log(`Pairing toast paints its leading success check (${iconPixels} pixels)`);
      const expectedFill = colorScheme === "dark" ? [67, 69, 74] : [53, 54, 56];
      assert.deepEqual(fill, expectedFill, "the toast uses the toast surface color, not the tooltip color");
      console.log(`Pairing toast surface paints RGB (${fill.join(", ")})`);
      assert.deepEqual((await (await reconciled).json()).result.value.requests, []);
      await applicantPage.getByText("The request was denied. You can request again.").waitFor();
      if (args["debug-shots"]) {
        await applicantPage.screenshot({ path: join(args["debug-shots"], "pairing-applicant-denied.png") });
      }
      const token = applicantPage.locator("#token");
      const submit = applicantPage.getByRole("button", { name: "Continue", exact: true });
      await token.fill("0".repeat(43));
      const [rejected] = await Promise.all([
        applicantPage.waitForResponse(response => new URL(response.url()).searchParams.has("token")),
        submit.click(),
      ]);
      assert.equal(rejected.status(), 401);
      await applicantPage.getByRole("alert").filter({ hasText: "invalid or expired" }).waitFor();
      assert.equal(await token.getAttribute("aria-invalid"), "true");
      await token.fill(entry);
      assert.equal(await token.getAttribute("aria-invalid"), null);
      await Promise.all([
        applicantPage.waitForResponse(response =>
          response.request().isNavigationRequest() && new URL(response.url()).pathname === "/" &&
          response.status() === 200),
        submit.click(),
      ]);
      assert.equal(new URL(applicantPage.url()).search, "");
    } finally {
      await applicant.close();
    }
    await page.keyboard.press("Escape");
    await waitFor(() => !JSON.parse(window.dshGpui.report()).settingsOpen);
  }
  let pagesSample;
  if (args.pages === "true") {
    // Plugins lists the installed inventory and Automation tasks reads the
    // schedule catalog; both must answer ok through the Host.
    const rpcOk = async (response) => {
      assert.ok(response.ok(), `HTTP ${response.status()} for ${response.url()}`);
      const { result } = await response.json();
      assert.ok(result.ok, JSON.stringify(result.error));
    };
    const inventory = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/pluginInventory/list");
    const bundles = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/pluginManager/listBundles");
    const plugins = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/pluginManager/listPlugins");
    const pluginLoading = args["plugin-loading"] === "true";
    let releaseLoading;
    if (pluginLoading) {
      const held = new Promise((resolve) => { releaseLoading = resolve; });
      await page.route(/\/api\/pluginManager\/list(Bundles|Plugins)$/, async (route) => {
        await held;
        await route.continue();
      });
    }
    await page.mouse.click(PLUGINS_ROW.x, PLUGINS_ROW.y);
    if (pluginLoading) {
      try {
        await waitFor(() => JSON.parse(window.dshGpui.pages()).activePanel === "plugins");
        await settle();
        const clip = { x: 370, y: 160, width: 550, height: 272 };
        const first = await page.screenshot({ clip });
        const samples = [];
        for (let i = 0; i < 4; i++) {
          await page.waitForTimeout(180);
          samples.push(await page.screenshot({ clip }));
        }
        assert.equal(samples.some((sample) => !sample.equals(first)), !reducedMotion,
          "Plugins skeleton pulses only when motion is enabled");
        await shot(`plugin-loading-${colorScheme}`);
        console.log(`Plugins loading skeleton: ${reducedMotion ? "static" : "pulsing"}`);
      } finally {
        releaseLoading();
      }
    }
    const responses = await Promise.all([inventory, bundles, plugins]);
    await Promise.all(responses.map(rpcOk));
    const bundleTiming = responses[1].request().timing();
    const pluginTiming = responses[2].request().timing();
    assert.ok(pluginTiming.startTime < bundleTiming.startTime + bundleTiming.responseEnd,
      "Plugins should request both package lists in parallel");
    await waitFor(() => JSON.parse(window.dshGpui.pages()).pluginPackages > 0);
    await settle();
    await shot(`plugins-${colorScheme}`);
    const catalog = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/schedule/catalog");
    await page.mouse.click(AUTOMATION_ROW.x, AUTOMATION_ROW.y);
    await rpcOk(await catalog);
    await settle();
    await shot(`automation-${colorScheme}`);
    // Manual creation: split-button menu, then the editor's live inputs and
    // popovers. Every step must repaint the canvas region it affects.
    const clip = async (box) => page.screenshot({ clip: box });
    const changed = async (box, before, what) => {
      await settle();
      assert.ok(!(await clip(box)).equals(before), `${what} did not repaint`);
    };
    const menuBox = { x: 1040, y: 60, width: 220, height: 90 };
    const menuBefore = await clip(menuBox);
    await page.mouse.click(1216, 44);
    await changed(menuBox, menuBefore, "the create menu");
    if (colorScheme === "light") {
      const pixel = await clip({ x: 1100, y: 74, width: 1, height: 1 });
      const fill = await page.evaluate(async (png) => {
        const bytes = Uint8Array.from(atob(png), (byte) => byte.charCodeAt(0));
        const image = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
        try {
          const context = new OffscreenCanvas(1, 1).getContext("2d");
          context.drawImage(image, 0, 0);
          return Array.from(context.getImageData(0, 0, 1, 1).data.slice(0, 3));
        } finally {
          image.close();
        }
      }, pixel.toString("base64"));
      assert.ok(fill.every((value) => value >= 252),
        `The translucent create menu should not show its shadow inside; sampled RGB ${fill}`);
      console.log(`Translucent create menu paints RGB (${fill.join(", ")})`);
    }
    await shot(`create-menu-${colorScheme}`);
    await page.mouse.click(1148, 118);
    await settle();
    await shot(`editor-${colorScheme}`);
    const createBox = { x: 1180, y: 745, width: 80, height: 40 };
    const createBefore = await clip(createBox);
    const titleBox = { x: 835, y: 100, width: 420, height: 30 };
    const titleBefore = await clip(titleBox);
    await page.mouse.click(1045, 115);
    await page.keyboard.type("Nightly digest");
    await changed(titleBox, titleBefore, "the title input");
    await page.mouse.click(1045, 237);
    await page.keyboard.type("Summarize the day");
    await changed(createBox, createBefore, "the Create button enabling");
    await shot(`editor-typed-${colorScheme}`);
    const rowsBox = { x: 960, y: 490, width: 300, height: 300 };
    for (const [name, y] of [["repeat", 481], ["date", 517], ["time", 554], ["zone", 591]]) {
      const before = await clip(rowsBox);
      await page.mouse.click(1190, y);
      await changed(rowsBox, before, `the ${name} popover`);
      await shot(`editor-${name}-${colorScheme}`);
      await page.mouse.click(900, 700);
      await settle();
    }
    // Choosing Every day removes the Date row.
    const dateRowBox = { x: 835, y: 500, width: 420, height: 36 };
    const dateRowBefore = await clip(dateRowBox);
    await page.mouse.click(1190, 481);
    await settle();
    await page.mouse.click(1072, 587);
    await changed(dateRowBox, dateRowBefore, "the Every day choice");
    await shot(`editor-daily-${colorScheme}`);
    // Sidebar More menu, then the footer account menu and its Sign in dialog.
    await page.mouse.click(MORE_LAUNCHER.x, MORE_LAUNCHER.y);
    await settle();
    await shot(`more-menu-${colorScheme}`);
    await page.keyboard.press("Escape");
    await page.mouse.click(900, 600);
    await settle();
    await page.mouse.click(FOOTER_MORE.x, FOOTER_MORE.y);
    await settle();
    await shot(`account-menu-${colorScheme}`);
    await page.mouse.click(SIGN_IN_ITEM.x, SIGN_IN_ITEM.y);
    await settle();
    await shot(`sign-in-${colorScheme}`);
    // The dialog's Sign in button asks the Host to start an attempt.
    const signIn = page.waitForRequest((r) => new URL(r.url()).pathname === "/api/account/startSignIn");
    await page.mouse.click(766, 463);
    await signIn;
    await settle();
    await shot(`sign-in-started-${colorScheme}`);
    await page.keyboard.press("Escape");
    await settle();
    pagesSample = await report();
  }
  if (args["fresh-command"] === "true") {
    await page.mouse.click(NEW_SESSION.x, NEW_SESSION.y);
    await settle();
    await page.mouse.click(COMPOSER.x, COMPOSER.y);
    const commandRequests = [];
    const track = request => {
      const path = new URL(request.url()).pathname;
      if (path === "/api/commands/execute" || path === "/api/session/prompt") {
        commandRequests.push(path);
      }
    };
    page.on("request", track);
    try {
      const created = page.waitForResponse(r => new URL(r.url()).pathname === "/api/session/create");
      await page.keyboard.type("/compact");
      const executed = page.waitForResponse(r => new URL(r.url()).pathname === "/api/commands/execute");
      await page.keyboard.press("Enter");
      const [session, command] = await Promise.all([created, executed]);
      const { agentId, line } = command.request().postDataJSON().payload.args;
      assert.equal(agentId, (await session.json()).result.value.sessionId);
      assert.equal(line, "/compact");
      assert.deepEqual(commandRequests, ["/api/commands/execute"]);
    } finally {
      page.off("request", track);
    }
  }
  assert.deepEqual(errors, []);
  if (args.screenshot) await page.screenshot({ path: args.screenshot });
  if (args["footer-branch"] === "true") {
    const { sessionId } = (await prompt).postDataJSON().payload.args.request;
    const exported = await exportLog(sessionId);
    assert.ok(exported.result.ok, JSON.stringify(exported.result.error));
    const end = exported.result.value.events.findLast(event => event.type === "turn/end");
    assert.ok(end);
    const canvas = await page.locator("#dsh-gpui").boundingBox();
    assert.ok(canvas);
    await page.mouse.move(canvas.x + canvas.width / 2, canvas.y + canvas.height / 2);
    for (let step = 0; step < 4; step++) {
      await page.mouse.wheel(0, 100000);
      await settle();
    }
    const { branchButton: [seq, center], footerCopyCenter } = await report();
    assert.ok(footerCopyCenter);
    await page.mouse.click(...footerCopyCenter);
    await waitFor(async expected => (await navigator.clipboard.readText()) === expected, successText);
    console.log("Footer copy writes the closing reply");
    assert.equal(seq, end.seq);
    const fork = page.waitForRequest(r => new URL(r.url()).pathname === "/api/session/fork");
    await page.mouse.click(...center);
    assert.deepEqual((await fork).postDataJSON().payload.args.request, { sessionId, atSeq: end.seq });
    console.log("Footer branch dispatches at the completed turn boundary");
  }
  console.log(JSON.stringify({
    before,
    streaming,
    after,
    reopenedSession,
    menuSample,
    trajectorySample,
    filesSample,
    previewSample,
    splitSample,
    settingsSample,
    pairingSample,
    pagesSample,
    repeatedTurns: samples.map((sample, index) => ({
      turn: index + 1,
      ...sample,
      linearGrowthBytes: sample.linearMemoryBytes - (samples[index - 1] ?? before).linearMemoryBytes,
    })),
    turnLinearMemoryGrowthBytes: after.linearMemoryBytes - before.linearMemoryBytes,
  }, null, 2));
  }
} finally {
  try {
    await browser?.close();
  } finally {
    await Promise.allSettled(processes.reverse().map(stop));
    await rm(profile, { recursive: true, force: true });
  }
}
