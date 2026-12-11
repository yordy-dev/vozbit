// Disposable Chromium editor. Uses an isolated profile and only loopback traffic.
import { createServer } from 'node:http';
import { spawn } from 'node:child_process';
import { writeFile, readFile, mkdir, access } from 'node:fs/promises';
import { join, resolve } from 'node:path';
const directory = resolve(process.argv[2]);
await mkdir(directory, { recursive: true });
const editor = process.env.VOZBIT_PASTE_CONTENTEDITABLE
  ? '<div id="target" contenteditable="true" role="textbox" aria-label="Mensaje" aria-multiline="true">Destino: </div>'
  : '<textarea id="target" aria-label="Mensaje" spellcheck="false">Destino: </textarea>';
const html = `<!doctype html><meta charset="utf-8"><title>Vozbit — prueba Chromium</title>
<style>body{font:16px system-ui;margin:24px}#target{width:95%;height:180px;overflow:auto;white-space:pre-wrap;border:1px solid #888}</style>
<h1>Chat de prueba local</h1>${editor}
<script>const t=document.getElementById('target');window.readTarget=()=>typeof t.value==='string'?t.value:t.innerText;
window.focusTarget=()=>{t.focus();if(typeof t.value==='string')t.setSelectionRange(t.value.length,t.value.length);
else{const r=document.createRange();r.selectNodeContents(t);r.collapse(false);const s=window.getSelection();s.removeAllRanges();s.addRange(r)}
return {active:document.activeElement.id,focused:document.hasFocus(),length:window.readTarget().length}};
window.focusTarget();t.addEventListener('input',()=>fetch('/changed',{method:'POST',body:window.readTarget()}));</script>`;
const server = createServer(async (req, res) => {
  if (req.url === '/changed' && req.method === 'POST') {
    const chunks = []; for await (const c of req) chunks.push(c);
    await writeFile(join(directory, 'texto.txt'), Buffer.concat(chunks));
    res.end('ok'); return;
  }
  res.setHeader('Content-Type', 'text/html; charset=utf-8'); res.end(html);
});
await new Promise(r => server.listen(0, '127.0.0.1', r));
const port = server.address().port;
const profile = join(directory, 'chrome-profile');
const chrome = spawn('C:/Program Files/Google/Chrome/Application/chrome.exe', [
  `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--no-first-run',
  '--no-default-browser-check', '--disable-background-networking', '--force-renderer-accessibility',
  '--new-window', `http://127.0.0.1:${port}`, '--window-size=640,500',
], { stdio: 'ignore', windowsHide: false });
let socket;
try {
  let debugPort;
  for (let i = 0; i < 150; i++) {
    try { debugPort = Number((await readFile(join(profile, 'DevToolsActivePort'), 'utf8')).split('\n')[0]); break; } catch {}
    await new Promise(r => setTimeout(r, 100));
  }
  if (!debugPort) throw Error('Chromium no inició');
  let target;
  for (let i = 0; i < 100; i++) {
    const pages = await (await fetch(`http://127.0.0.1:${debugPort}/json/list`)).json();
    target = pages.find(p => p.url === `http://127.0.0.1:${port}/`);
    if (target) break;
    await new Promise(r => setTimeout(r, 100));
  }
  socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((r, j) => { socket.onopen = r; socket.onerror = j; });
  let sequence = 10;
  const waiting = new Map();
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data), entry = waiting.get(message.id);
    if (!entry) return;
    waiting.delete(message.id); clearTimeout(entry.timer);
    if (message.error) entry.reject(Error(JSON.stringify(message.error))); else entry.resolve(message.result);
  };
  const rpc = (method, params = {}) => new Promise((resolve, reject) => {
    const id = sequence++;
    const timer = setTimeout(() => { waiting.delete(id); reject(Error(`Timeout: ${method}`)); }, 10000);
    waiting.set(id, { resolve, reject, timer });
    socket.send(JSON.stringify({ id, method, params }));
  });
  await rpc('Page.enable');
  let loaded = false;
  for (let i = 0; i < 100; i++) {
    try {
      const result = await rpc('Runtime.evaluate', { returnByValue: true, expression: 'document.readyState === "complete" && typeof window.focusTarget === "function"' });
      if (result.result?.value === true) { loaded = true; break; }
    } catch (error) {
      if (!String(error).includes('context')) throw error;
    }
    await new Promise(r => setTimeout(r, 100));
  }
  if (!loaded) throw Error('No cargó el editor local');
  const scale = (await rpc('Runtime.evaluate', { returnByValue: true, expression: 'window.devicePixelRatio' })).result.value || 1;
  await rpc('Page.bringToFront');
  const activate = spawn('pwsh', ['-NoProfile', '-File', resolve(import.meta.dirname, 'activate-test-window.ps1'), '-TargetProcessId', String(chrome.pid), '-ProbePath', join(directory, 'uia.json'), '-Scale', String(scale)], { stdio: 'ignore', windowsHide: true });
  const activated = await new Promise(r => activate.on('close', r));
  if (activated !== 0) throw Error('No se pudo activar la ventana de prueba');
  await rpc('Input.dispatchMouseEvent', { type: 'mousePressed', x: 160, y: 130, button: 'left', clickCount: 1 });
  await rpc('Input.dispatchMouseEvent', { type: 'mouseReleased', x: 160, y: 130, button: 'left', clickCount: 1 });
  const focus = await rpc('Runtime.evaluate', { returnByValue: true, expression: 'window.focusTarget()' });
  // Readiness is DOM readiness. The parent explicitly requests native focus
  // immediately before checking the real Windows text target.
  if (focus.exceptionDetails || focus.result.value.active !== 'target') throw Error('No se preparó el campo de texto');
  await writeFile(join(directory, 'foco.json'), JSON.stringify(focus.result.value));
  await new Promise(r => setTimeout(r, 500));
  await writeFile(join(directory, 'listo'), String(chrome.pid));
  for (let i = 0; i < 1200; i++) {
    try { await access(join(directory, 'cerrar')); break; } catch {}
    try {
      await access(join(directory, 'enfocar'));
      try { await access(join(directory, 'enfocado')); }
      catch {
        await rpc('Page.bringToFront');
        const activation = spawn('pwsh', ['-NoProfile', '-File', resolve(import.meta.dirname, 'activate-test-window.ps1'), '-TargetProcessId', String(chrome.pid), '-ProbePath', join(directory, 'uia.json'), '-Scale', String(scale)], { stdio: 'ignore', windowsHide: true });
        await new Promise(r => activation.on('close', r));
        await rpc('Input.dispatchMouseEvent', { type: 'mousePressed', x: 160, y: 130, button: 'left', clickCount: 1 });
        await rpc('Input.dispatchMouseEvent', { type: 'mouseReleased', x: 160, y: 130, button: 'left', clickCount: 1 });
        await rpc('Runtime.evaluate', { expression: 'window.focusTarget()' });
        await writeFile(join(directory, 'enfocado'), '');
      }
    } catch {}
    await new Promise(r => setTimeout(r, 100));
  }
  socket.send(JSON.stringify({ id: 3, method: 'Browser.close' }));
  await new Promise(r => setTimeout(r, 500));
} finally {
  socket?.close(); chrome.kill(); server.close();
}
