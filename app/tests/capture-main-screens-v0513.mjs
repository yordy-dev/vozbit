import { mkdir, writeFile } from "node:fs/promises";

const port = process.argv[2] ?? "9473";
const outputDirectory = process.argv[3];
if (!outputDirectory) throw Error("Indica la carpeta de salida");
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
let pages;
for (let attempt = 0; attempt < 80; attempt += 1) {
  try { pages = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json(); break; }
  catch { await wait(250); }
}
const main = pages?.find(page => ["http://tauri.localhost/", "http://localhost:5173/", "http://127.0.0.1:5173/"].includes(page.url));
if (!main) throw Error("No se encontró la ventana principal de Vozbit");

const socket = new WebSocket(main.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  socket.addEventListener("open", resolve, { once: true });
  socket.addEventListener("error", reject, { once: true });
});
let nextId = 0;
const pending = new Map();
socket.addEventListener("message", ({ data }) => {
  const message = JSON.parse(data);
  const task = pending.get(message.id);
  if (!task) return;
  pending.delete(message.id);
  message.error ? task.reject(Error(message.error.message)) : task.resolve(message.result);
});
function send(method, params = {}) {
  const id = ++nextId;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    socket.send(JSON.stringify({ id, method, params }));
  });
}
async function evaluate(expression) {
  const response = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (response.exceptionDetails) throw Error(response.exceptionDetails.exception?.description ?? response.exceptionDetails.text);
  return response.result.value;
}
async function clickTab(label) {
  let clicked = false;
  for (let attempt = 0; attempt < 30 && !clicked; attempt += 1) {
    clicked = await evaluate(`(() => { const button = [...document.querySelectorAll('.vt-bottom-nav button')].find(node => node.textContent.trim() === ${JSON.stringify(label)}); if (!button) return false; button.click(); return true; })()`);
    if (!clicked) await wait(100);
  }
  if (!clicked) throw Error(`No se encontró la pestaña ${label}: ${await evaluate("document.body.innerText.slice(0,500)")}`);
  await wait(250);
}
async function capture(name) {
  const image = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
  await writeFile(`${outputDirectory}/${name}.png`, Buffer.from(image.data, "base64"));
}

await mkdir(outputDirectory, { recursive: true });
await send("Page.enable");
if (!(await evaluate("document.body.innerText.trim().length"))) {
  await send("Page.reload", { ignoreCache: true });
  await wait(1200);
}
await evaluate("window.__TAURI_INTERNALS__.invoke('settings_patch', { patch: { theme: 'light' } })");
await send("Page.reload", { ignoreCache: true });
await wait(700);
if (await evaluate("!!document.querySelector('.tour-layer')")) {
  await evaluate("document.querySelector('.tour-close').click()");
  await wait(180);
}
for (let attempt = 0; attempt < 3; attempt += 1) {
  const returned = await evaluate("(() => { const button = document.querySelector('button[aria-label=\"Volver\"]'); if (!button) return false; button.click(); return true; })()");
  if (!returned) break;
  await wait(180);
}
await evaluate(`window.__TAURI_INTERNALS__.invoke('history_clear', { includeFavorites: true }).then(() => Promise.all([
  window.__TAURI_INTERNALS__.invoke('history_save', { text: 'Revisar el informe técnico antes de la reunión del lunes.', language: 'es', audioSeconds: 4.8 }),
  window.__TAURI_INTERNALS__.invoke('history_save', { text: 'La ecuación es 3x + 4 = 0.', language: 'es', audioSeconds: 2.9 }),
  window.__TAURI_INTERNALS__.invoke('dictionary_upsert', { term: 'postgre', replacement: 'PostgreSQL' }),
  window.__TAURI_INTERNALS__.invoke('dictionary_upsert', { term: 'ruc', replacement: 'RUC' })
]))`);
await clickTab("Inicio");
for (let attempt = 0; attempt < 80; attempt += 1) {
  if (!(await evaluate("document.body.innerText.includes('Comprobando modelos locales')"))) break;
  await wait(100);
}
await capture("inicio-v0513");
await clickTab("Historial");
await capture("historial-v0513");
await clickTab("Diccionario");
await capture("diccionario-v0513");
console.log(JSON.stringify({ screenshots: 3, profile: "isolated", version: "0.5.13" }));
socket.close();
