// Runs at the end of the generated module: fetches the program, shows how far
// that is, and says so if DSH cannot start. `gpui_platform` tells the canvas
// about the first picture. {{file}} and {{size}} are filled in by the build.
const FAILED = {
  en: ["DSH couldn't load.", "Try again"],
  zh: ["DSH 加载失败", "重试"],
  ja: ["DSH を読み込めませんでした。", "もう一度試す"],
  es: ["No se pudo cargar DSH.", "Reintentar"],
  fr: ["Impossible de charger DSH.", "Réessayer"],
  de: ["DSH konnte nicht geladen werden.", "Erneut versuchen"],
  ru: ["Не удалось загрузить DSH.", "Повторить"],
  pt: ["Não foi possível carregar o DSH.", "Tentar de novo"],
};
const start = document.getElementById("dsh-start");
const bar = start.querySelector("[role=progressbar]");

function failed(error) {
  if (!start.isConnected || start.classList.contains("failed")) return;
  console.error(error);
  const [text, again] = FAILED[navigator.language.slice(0, 2)] ?? FAILED.en;
  start.classList.add("failed");
  start.querySelector("p").textContent = text;
  const button = start.querySelector("button");
  button.textContent = again;
  button.addEventListener("click", () => location.reload());
}

const canvas = document.getElementById("dsh-gpui");
canvas.addEventListener("gpui-drawn", () => start.remove(), { once: true });
canvas.addEventListener("gpui-failed", () => failed("no renderer"), { once: true });
addEventListener("error", (event) => failed(event.error ?? event.message));
addEventListener("unhandledrejection", (event) => failed(event.reason));

// This device has opened the encrypted address of the local network before
// (`app/safari_setup.rs`): if it still opens, go there first. An icon on the
// Home Screen stays, since another address opens outside of it.
const check = isSecureContext || matchMedia("(display-mode: standalone)").matches
  ? null
  : localStorage.getItem("dsh-encrypted-check");
if (check) {
  const opened = await new Promise((resolve) => {
    const socket = new WebSocket(check);
    socket.onopen = () => resolve(true);
    socket.onerror = socket.onclose = () => resolve(false);
    setTimeout(resolve, 2000, false);
  });
  const answer = opened && (await fetch("/gpui/phone/local", { method: "POST" }));
  if (answer && answer.ok) {
    // The setup was left for the settings: it goes on there.
    const left = localStorage.getItem("dsh-safari-left")?.startsWith("trust");
    localStorage.removeItem("dsh-safari-left");
    location.replace((await answer.json()).url + (left ? "&setup=1" : ""));
    await new Promise(() => {});
  }
}

// `size` counts what the browser has unpacked, whatever the Host sent.
let read = 0;
const counter = new TransformStream({
  transform(part, out) {
    read += part.byteLength;
    const share = Math.min(read / {{size}}, 1);
    bar.firstElementChild.style.transform = `scaleX(${share})`;
    bar.ariaValueNow = Math.round(share * 100);
    out.enqueue(part);
  },
});
const answer = await fetch(new URL("{{file}}", import.meta.url));
if (!answer.ok) throw new Error(`the program was not sent: ${answer.status}`);
const program = new Response(answer.body.pipeThrough(counter), {
  headers: { "content-type": "application/wasm" },
});
await __wbg_init({ module_or_path: program });
