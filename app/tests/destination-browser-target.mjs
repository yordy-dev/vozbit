// Test-only browser fixture: isolated profile, extensions disabled, native Windows insertion.
import {createServer} from 'node:http';
import {spawn} from 'node:child_process';
import {openSync,closeSync} from 'node:fs';
import {readFile,writeFile,mkdir,access} from 'node:fs/promises';
import {join,resolve} from 'node:path';
const directory=resolve(process.argv[2]), root=resolve(import.meta.dirname,'..');
const pause=ms=>new Promise(r=>setTimeout(r,ms));
await mkdir(directory,{recursive:true});
let chrome, socket, server, chromeLog;
const sessions=new Map(), targets=new Map();
let rpc;
async function evaluate(page,expression){const result=await rpc('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true},sessions.get(page));if(result.exceptionDetails)throw Error(JSON.stringify(result.exceptionDetails));return result.result?.value;}
async function loaded(page){for(let i=0;i<400;i++){try{if(await evaluate(page,'document.readyState === "complete" && !!document.querySelector("#target,#auto")'))return;}catch{}await pause(50);}const state=await evaluate(page,'({url:location.href,state:document.readyState,html:document.body?.innerHTML.slice(0,100)})').catch(()=>null);throw Error('Page did not load: '+page+' '+JSON.stringify(state));}
async function newPage(page,url){const {targetId}=await rpc('Target.createTarget',{url});targets.set(page,targetId);const {sessionId}=await rpc('Target.attachToTarget',{targetId,flatten:true});sessions.set(page,sessionId);await loaded(page);}

try {
  server=createServer((request,response)=>{
    const page=request.url==='/b'?'b':request.url==='/a'?'a':'notes';
    response.setHeader('Content-Type','text/html; charset=utf-8');
    response.end(`<!doctype html><meta charset="utf-8"><title>Vozbit test ${page}</title><style>body{font:16px system-ui;margin:25px}textarea,[contenteditable]{display:block;width:90%;height:160px;margin:20px 0;border:1px solid #999;white-space:pre-wrap;overflow:auto}input{display:block}</style><h1>${page==='notes'?'Lectura sin elegir otro destino':'Chat '+page.toUpperCase()}</h1><form onsubmit="window.submits++;return false">${page==='notes'?'<p>Un artículo para consultar mientras se dicta.</p><input id="auto" autofocus value="Buscador automático">':page==='a'?'<textarea id="target" aria-label="Mensaje"></textarea><input id="second" aria-label="Segundo campo">':'<input id="auto" autofocus value="Buscador automático"><div id="target" contenteditable="true" role="textbox" aria-label="Mensaje"></div>'}</form><script>window.inputs=0;window.submits=0;document.addEventListener('input',()=>window.inputs++);window.enters=0;window.submitted=null;window.submitOnEnter=false;document.addEventListener('keydown',event=>{if(event.key!=='Enter'||event.ctrlKey||event.shiftKey||event.altKey||event.metaKey||!['target','second'].includes(event.target.id))return;window.enters++;if(!window.submitOnEnter)return;event.preventDefault();window.submits++;const t=event.target;window.submitted='value'in t?t.value:t.innerText;if('value'in t)t.value='';else t.innerText='';});</script>`);
  });
  await new Promise(r=>server.listen(0,'127.0.0.1',r));
  const base=`http://127.0.0.1:${server.address().port}`;
  const profile=join(directory,'profile');
  // This is a brand-new disposable profile, never a personal browser profile.
  const executable=process.env.VOZBIT_TEST_BROWSER || join(process.env.LOCALAPPDATA,'ms-playwright/chromium-1234/chrome-win64/chrome.exe');
  chromeLog=openSync(join(directory,'browser.log'),'w');
  chrome=spawn(executable,[`--user-data-dir=${profile}`,'--remote-debugging-port=0','--enable-logging=stderr','--disable-extensions','--no-first-run','--no-default-browser-check','--disable-background-networking','--window-size=720,650','--new-window',base+'/a'],{stdio:['ignore','ignore',chromeLog],windowsHide:false});
  let port;
  for(let i=0;i<200;i++){try{port=Number((await readFile(join(profile,'DevToolsActivePort'),'utf8')).split('\n')[0]);break;}catch{}await pause(50);}
  if(!port)throw Error('Isolated Chromium did not start');
  const version=await(await fetch(`http://127.0.0.1:${port}/json/version`)).json();
  socket=new WebSocket(version.webSocketDebuggerUrl);
  await new Promise((r,j)=>{socket.onopen=r;socket.onerror=j;});
  const pending=new Map();let id=1;
  socket.onmessage=({data})=>{const message=JSON.parse(data),item=pending.get(message.id);if(!item)return;pending.delete(message.id);clearTimeout(item.timer);message.error?item.reject(Error(JSON.stringify(message.error))):item.resolve(message.result);};
  rpc=(method,params={},sessionId)=>new Promise((resolve,reject)=>{const requestId=id++;const timer=setTimeout(()=>{pending.delete(requestId);reject(Error('CDP timeout '+method));},15000);pending.set(requestId,{resolve,reject,timer});socket.send(JSON.stringify({id:requestId,method,params,...(sessionId?{sessionId}:{})}));});
  const {targetInfos}=await rpc('Target.getTargets');const first=targetInfos.find(target=>target.type==='page'&&target.url===base+'/a');
  if(!first)throw Error('The initial local test page was not created');targets.set('a',first.targetId);const attached=await rpc('Target.attachToTarget',{targetId:first.targetId,flatten:true});sessions.set('a',attached.sessionId);await loaded('a');
  await newPage('b',base+'/b');await newPage('notes',base+'/notes');
  await writeFile(join(directory,'ready.json'),JSON.stringify({pid:chrome.pid,browser:version.Browser,native:true}));
  async function command(message){
    const page=message.page??'a';
    if(message.operation==='focus'){
      if(!targets.has(page))await newPage(page,base+'/'+page);
      await evaluate(page,`(()=>{const t=document.querySelector('#target');if('value' in t)t.value=${JSON.stringify(message.value??'')};else t.innerText=${JSON.stringify(message.value??'')};window.inputs=0;window.submits=0;window.enters=0;window.submitted=null;window.submitOnEnter=${Boolean(message.submit_on_enter)};document.querySelector('#second')?.setAttribute('value','');})()`);
      await rpc('Page.bringToFront',{},sessions.get(page));
      const activation=spawn('pwsh',['-NoProfile','-File',join(root,'tests/activate-test-window.ps1'),'-TargetProcessId',String(chrome.pid)],{stdio:'ignore',windowsHide:true});
      if(await new Promise(r=>activation.on('exit',r))!==0)throw Error('Native browser activation failed');
      const bounds=await evaluate(page,`(()=>{const r=document.querySelector('#target').getBoundingClientRect();return{x:r.x+30,y:r.y+25};})()`);
      await rpc('Input.dispatchMouseEvent',{type:'mousePressed',...bounds,button:'left',clickCount:1},sessions.get(page));
      await rpc('Input.dispatchMouseEvent',{type:'mouseReleased',...bounds,button:'left',clickCount:1},sessions.get(page));
      const focus=await evaluate(page,`(()=>{const t=document.querySelector('#target');if('value' in t){const start=${JSON.stringify(message.start??null)}??t.value.length;const end=${JSON.stringify(message.end??null)}??start;t.setSelectionRange(start,end);}else{const r=document.createRange();r.selectNodeContents(t);r.collapse(false);const s=window.getSelection();s.removeAllRanges();s.addRange(r);}document.dispatchEvent(new Event('selectionchange'));return{focused:document.hasFocus(),active:document.activeElement.id};})()`);
      if(!focus.focused||focus.active!=='target')throw Error('Fixture lacks real editor focus: '+JSON.stringify(focus));
      await pause(120);
      return focus;
    }
    if(message.operation==='navigate'){
      await rpc('Page.bringToFront',{},sessions.get(page));
      if(message.activate){const activation=spawn('pwsh',['-NoProfile','-File',join(root,'tests/activate-test-window.ps1'),'-TargetProcessId',String(chrome.pid)],{stdio:'ignore',windowsHide:true});if(await new Promise(r=>activation.on('exit',r))!==0)throw Error('Browser activation failed');}
      if(page==='notes'||page==='b')await evaluate(page,'document.querySelector("#auto").focus()');
      await pause(120);return {navigated:page};
    }
    if(message.operation==='tab'){
      const keyboard=spawn('pwsh',['-NoProfile','-File',join(root,'tests/activate-test-window.ps1'),'-TargetProcessId',String(chrome.pid),'-PressTab'],{stdio:'ignore',windowsHide:true});
      if(await new Promise(r=>keyboard.on('exit',r))!==0)throw Error('Native keyboard navigation failed');
      await pause(120);return {active:await evaluate(page,'document.activeElement.id')};
    }
    if(message.operation==='close'){await rpc('Target.closeTarget',{targetId:targets.get(page)});sessions.delete(page);targets.delete(page);await pause(120);return {closed:true};}
    if(message.operation==='reload'){await rpc('Page.reload',{},sessions.get(page));await pause(200);await loaded(page);return {reloaded:true};}
    if(message.operation==='freeze'||message.operation==='resume'){await rpc('Page.setWebLifecycleState',{state:message.operation==='freeze'?'frozen':'active'},sessions.get(page));return {state:message.operation};}
    if(message.operation==='read'){
      const values={};for(const name of ['a','b','notes']){if(!targets.has(name))continue;values[name]=await evaluate(name,`(()=>{const t=document.querySelector('#target');return{value:t?('value' in t?t.value:t.innerText):null,second:document.querySelector('#second')?.value,auto:document.querySelector('#auto')?.value,inputs:window.inputs,submits:window.submits,enters:window.enters,submitted:window.submitted,visible:document.visibilityState};})()`);}return values;
    }
    throw Error('Unknown fixture command');
  }
  for(let sequence=1;;sequence++){
    const path=join(directory,`command-${sequence}.json`);let message;
    for(let i=0;i<12000;i++){try{message=JSON.parse(await readFile(path,'utf8'));break;}catch{}try{await access(join(directory,'quit'));break;}catch{}await pause(10);}
    if(!message)break;
    try{const result=await command(message);await writeFile(join(directory,`response-${sequence}.json`),JSON.stringify({ok:true,result}));}
    catch(error){await writeFile(join(directory,`response-${sequence}.json`),JSON.stringify({ok:false,error:String(error)}));}
  }
} catch(error){await writeFile(join(directory,'error.txt'),String(error.stack??error));process.exitCode=1;}
finally{
  if(rpc){const final={};for(const page of ['a','b','notes']){if(sessions.has(page))try{final[page]=await evaluate(page,`(()=>{const t=document.querySelector('#target');return{value:t?('value' in t?t.value:t.innerText):null,active:document.activeElement?.id,focused:document.hasFocus(),inputs:window.inputs};})()`);}catch{}}await writeFile(join(directory,'final-state.json'),JSON.stringify(final));}
  if(rpc){try{await rpc('Browser.close');}catch{}}
  socket?.close();chrome?.kill();server?.close();
  if(chromeLog!==undefined)closeSync(chromeLog);
}
