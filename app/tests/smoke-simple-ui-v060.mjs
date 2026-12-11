import assert from 'node:assert/strict';
import { mkdir, writeFile } from 'node:fs/promises';
const port = process.argv[2] || '9486';
const isolated = process.argv[3];
const output = process.argv[4];
if (!isolated || !output) throw Error('Indica perfil aislado y carpeta de evidencias');
const pages = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const target = pages.find(page => page.url === 'http://127.0.0.1:5188/');
if (!target) throw Error('Falta la ventana nativa de prueba');
const socket = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve,reject) => {socket.onopen=resolve;socket.onerror=reject;});
let id=0; const pending=new Map();
socket.onmessage=({data})=>{const result=JSON.parse(data);const task=pending.get(result.id);if(!task)return;pending.delete(result.id);result.error?task.reject(Error(result.error.message)):task.resolve(result.result);};
function send(method,params={}){return new Promise((resolve,reject)=>{const n=++id;pending.set(n,{resolve,reject});socket.send(JSON.stringify({id:n,method,params}));});}
async function evaluate(expression){const r=await send('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);return r.result.value;}
const invoke=(command,args={})=>evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)},${JSON.stringify(args)})`);
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(expression){for(let i=0;i<100;i++){if(await evaluate(expression))return;await wait(100);}throw Error('No se cumplió: '+expression);}
async function click(selector){await until(`!!document.querySelector(${JSON.stringify(selector)})`);await evaluate(`(() => { const element=document.querySelector(${JSON.stringify(selector)});element.focus();element.click(); })()`);await wait(160);}
async function input(selector,value){await evaluate(`document.querySelector(${JSON.stringify(selector)}).focus()`);await send('Input.dispatchKeyEvent',{type:'keyDown',key:'a',code:'KeyA',modifiers:2,windowsVirtualKeyCode:65});await send('Input.dispatchKeyEvent',{type:'keyUp',key:'a',code:'KeyA',modifiers:2,windowsVirtualKeyCode:65});await send('Input.insertText',{text:value});}
async function capture(name){await wait(300);const image=await send('Page.captureScreenshot',{format:'png'});await writeFile(`${output}/${name}.png`,Buffer.from(image.data,'base64'));}
await mkdir(output,{recursive:true});
await send('Page.enable');
await until('!!window.__TAURI_INTERNALS__');
const backup=await invoke('data_backup_create');
assert(backup.path.toLowerCase().startsWith(isolated.toLowerCase()),'Se canceló: el perfil no es el aislado');
await invoke('settings_patch',{patch:{tutorial_version:1,theme:'light',appearance_style:'default',appearance_color:'#16843b',appearance_color_end:'#35bd58'}});
await invoke('dictionary_word_set_enabled',{word:'GirasolesPrueba',enabled:false});
for(const [action,shortcut] of [['transcription','Ctrl+Shift+F9'],['cancel','Ctrl+Shift+F10'],['reprocess','Ctrl+Shift+F11'],['learn_selected','Ctrl+Shift+F12']]) await invoke('shortcut_action_update',{action,shortcut});
await send('Page.reload',{ignoreCache:true});
await until('!!document.querySelector(".vt-dictionary-link")');
await until('!document.querySelector(".tour-layer")');
assert.equal(await evaluate('document.querySelectorAll(".vt-bottom-nav").length'),0);
assert(!(await evaluate('document.querySelector(".vt-compact-main").innerText')).includes('Motor local'));
const homeOverflow=await evaluate('document.querySelector(".vt-compact-main").scrollHeight > document.querySelector(".vt-compact-main").clientHeight + 1');
assert(!homeOverflow,'Inicio necesita desplazamiento en el tamaño compacto');
await capture('inicio');
await click('button[aria-label="Micrófono desde Inicio"]');
await until('!!document.querySelector(".vt-mic-menu [role=listbox]")');
const popupBounds=await evaluate('(() => { const r=document.querySelector(".vt-mic-menu").getBoundingClientRect();return {left:r.left,right:r.right,top:r.top,bottom:r.bottom,width:innerWidth,height:innerHeight};})()');
assert(popupBounds.left>=0 && popupBounds.right<=popupBounds.width && popupBounds.top>=0 && popupBounds.bottom<=popupBounds.height,'El menú de micrófono se recorta');
await capture('microfono-abierto');
await send('Input.dispatchKeyEvent',{type:'keyDown',key:'Escape',code:'Escape',windowsVirtualKeyCode:27});
await until('!document.querySelector(".vt-mic-menu")');
await click('button[aria-label="Micrófono desde Inicio"]');
const devices=await invoke('audio_list_input_devices');
if(devices.length){
 await send('Input.dispatchKeyEvent',{type:'keyDown',key:'ArrowDown',code:'ArrowDown',windowsVirtualKeyCode:40});
 await until('document.querySelector("[role=combobox]").getAttribute("aria-activedescendant").endsWith("-1")');
 await send('Input.dispatchKeyEvent',{type:'keyDown',key:'Enter',code:'Enter',windowsVirtualKeyCode:13});
 await until('!document.querySelector(".vt-mic-menu")');
 await until(`window.__TAURI_INTERNALS__.invoke('settings_get').then(s=>s.preferred_device_id===${JSON.stringify(devices[0].id)})`);
 await click('button[aria-label="Micrófono desde Inicio"]');
 await click('.vt-mic-menu [role=option]:first-child');
 await until('window.__TAURI_INTERNALS__.invoke("settings_get").then(s=>s.preferred_device_id==="default")');
 await click('button[aria-label="Micrófono desde Inicio"]');
 await click('.vt-mic-menu [role=option]:nth-child(2)');
 await until(`window.__TAURI_INTERNALS__.invoke('settings_get').then(s=>s.preferred_device_id===${JSON.stringify(devices[0].id)})`);
 await click('button[aria-label="Micrófono desde Inicio"]');
 await click('.vt-mic-menu [role=option]:first-child');
 await until('window.__TAURI_INTERNALS__.invoke("settings_get").then(s=>s.preferred_device_id==="default")');
}else{await click('.vt-mic-menu [role=option]:first-child');}
await click('.vt-dictionary-link');
await input('input[aria-label="Añade una palabra"]','GirasolesPrueba');
await click('.vt-word-form button');
await until('document.body.innerText.includes("Palabra guardada: GirasolesPrueba")');
await click('button[aria-label="Quitar GirasolesPrueba"]');
await until(`!document.querySelector(${JSON.stringify('button[aria-label="Quitar GirasolesPrueba"]')})`);
await click('.vt-word-feedback button');
await until(`!!document.querySelector(${JSON.stringify('button[aria-label="Quitar GirasolesPrueba"]')})`);
await capture('diccionario');
await click('button[aria-label="Abrir Configuración"]');
assert.equal(await evaluate('document.querySelectorAll(".vt-settings-sidebar nav button").length'),4);
await evaluate('[...document.querySelectorAll(".vt-settings-sidebar nav button")].find(b=>b.textContent.includes("Apariencia")).click()');
await click('.vt-theme-option.is-dark');
await until('document.querySelector(".vt-app").dataset.theme==="dark"');
assert.equal(await evaluate('document.querySelectorAll(".vt-theme-option.is-contrast").length'),0);
assert.equal(await evaluate('getComputedStyle(document.querySelector(".vt-app")).getPropertyValue("--vt-surface").trim()'),'#1b1b1b');
await click('.vt-segmented[aria-label="Estilo de color"] button:nth-child(3)');
await until(`!!document.querySelector(${JSON.stringify('input[aria-label="Color final"]')})`);
// React color inputs are driven through the same native input setter and event.
await evaluate(`(() => {for(const [label,value] of [['Color principal','#5865f2'],['Color final','#e8489d']]){const input=document.querySelector('input[aria-label="'+label+'"]');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,value);input.dispatchEvent(new Event('input',{bubbles:true}));input.dispatchEvent(new Event('change',{bubbles:true}));}})()`);
await until('![...document.querySelectorAll("button")].find(b=>b.textContent==="Guardar color").disabled');
await evaluate('[...document.querySelectorAll("button")].find(b=>b.textContent==="Guardar color").click()');
await until('window.__TAURI_INTERNALS__.invoke("settings_get").then(s=>s.appearance_color==="#5865f2" && s.appearance_color_end==="#e8489d")');
await capture('apariencia-oscura');
await send('Page.reload',{ignoreCache:true});
await until('document.querySelector(".vt-app")?.dataset.theme==="dark"');
assert.equal(await evaluate('document.querySelector(".vt-app").style.getPropertyValue("--vt-personal-fill")'),'linear-gradient(115deg, #5865f2, #e8489d)');
const settings=await invoke('settings_get');
await writeFile(`${output}/resultados.json`,JSON.stringify({version:'0.6.0',homeNoScroll:!homeOverflow,categories:4,addRemoveUndo:true,theme:settings.theme,appearance:settings.appearance_style,colors:[settings.appearance_color,settings.appearance_color_end],persistedAfterReload:true},null,2));
console.log('Interfaz nativa: Inicio compacto, Diccionario, Deshacer, cuatro apartados, oscuro neutro y degradado persistente aprobados.');
socket.close();
