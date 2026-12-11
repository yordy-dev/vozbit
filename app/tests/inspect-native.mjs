// Developer-only helper for the explicitly enabled local WebView2 test port.
const port=process.argv[2], expression=process.argv[3];
const pages=await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const target=pages.find(page=>!page.url.includes('overlay'));
if(!target)throw Error('No main page');
const socket=new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve,reject)=>{socket.onopen=resolve;socket.onerror=reject;});
const timeout=setTimeout(()=>{socket.close();process.exitCode=1;},20000);
socket.onmessage=({data})=>{const message=JSON.parse(data);if(message.id!==1)return;console.log(JSON.stringify(message.result));clearTimeout(timeout);socket.close();};
socket.send(JSON.stringify({id:1,method:'Runtime.evaluate',params:{expression,awaitPromise:true,returnByValue:true}}));
