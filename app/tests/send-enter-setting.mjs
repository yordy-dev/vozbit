// Own packaged app only; no screenshots or physical input. Restores the user's flag.
import assert from 'node:assert/strict';
import {writeFile} from 'node:fs/promises';
const port=Number(process.argv[2]), output=process.argv[3];
if(!port||!output)throw Error('Provide the temporary WebView2 port and report path');
const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let target;
for(let i=0;i<100;i++){
  try{const pages=await(await fetch(`http://127.0.0.1:${port}/json/list`)).json();target=pages.find(p=>p.type==='page'&&/^https?:\/\/tauri\.localhost\//.test(p.url)&&!p.url.includes('overlay=1'));if(target)break;}catch{}
  await pause(100);
}
if(!target)throw Error('The packaged Vozbit main window was not found');
const socket=new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve,reject)=>{socket.onopen=resolve;socket.onerror=reject;});
let serial=0;const pending=new Map();
socket.onmessage=({data})=>{const reply=JSON.parse(data),task=pending.get(reply.id);if(!task)return;pending.delete(reply.id);clearTimeout(task.timer);reply.error?task.reject(Error(reply.error.message)):task.resolve(reply.result);};
const send=(method,params={})=>new Promise((resolve,reject)=>{const id=++serial;const timer=setTimeout(()=>{pending.delete(id);reject(Error('App test timed out'));},10000);pending.set(id,{resolve,reject,timer});socket.send(JSON.stringify({id,method,params}));});
async function evaluate(expression){const result=await send('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});if(result.exceptionDetails)throw Error(result.exceptionDetails.text);return result.result.value;}
const invoke=(name,args={})=>evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(name)},${JSON.stringify(args)})`);
async function until(check){for(let i=0;i<100;i++){if(await check())return;await pause(50);}throw Error('The setting did not update');}
const toggle='button[role="switch"][aria-label="Enviar con Enter"]';
let original;
try{
  await until(()=>evaluate('!!window.__TAURI_INTERNALS__ && !!document.querySelector("button[aria-label=\"Abrir Configuración\"]")'));
  original=(await invoke('settings_get')).send_enter_after_paste;assert.equal(typeof original,'boolean');
  await evaluate('document.querySelector("button[aria-label=\"Abrir Configuración\"]").click()');
  await until(()=>evaluate('!!document.querySelector(".vt-settings-sidebar")'));
  await evaluate('[...document.querySelectorAll(".vt-settings-sidebar button")].find(button=>button.textContent.includes("Texto y diccionario")).click()');
  await until(()=>evaluate(`!!document.querySelector(${JSON.stringify(toggle)})`));
  for(const expected of [!original,original]){
    await until(()=>evaluate(`document.querySelector(${JSON.stringify(toggle)})?.disabled===false`));
    await evaluate(`document.querySelector(${JSON.stringify(toggle)}).click()`);
    await until(async()=> (await invoke('settings_get')).send_enter_after_paste===expected);
    await until(()=>evaluate(`document.querySelector(${JSON.stringify(toggle)}).getAttribute('aria-checked')===${JSON.stringify(String(expected))}`));
  }
  await evaluate('document.querySelector("button[aria-label=Volver]").click()');
  await until(()=>evaluate('!!document.querySelector("button[aria-label=\"Abrir Configuración\"]")'));
  await send('Page.reload');await until(()=>evaluate('!!window.__TAURI_INTERNALS__ && !!document.querySelector("button[aria-label=\"Abrir Configuración\"]")'));
  assert.equal((await invoke('settings_get')).send_enter_after_paste,original);
  await writeFile(output,JSON.stringify({visible:true,on:true,off:true,persisted:true,restored:true,original},null,2));
  process.stdout.write('Packaged setting: visible, on/off, persisted and restored\n');
}finally{
  try{if(typeof original==='boolean')await invoke('settings_patch',{patch:{send_enter_after_paste:original}});}finally{socket.close();}
}
