// Small Chrome driver over the DevTools protocol; needs only Node 22+ and google-chrome.
const {spawn}=require('child_process'),fs=require('fs');
module.exports=async(init)=>{
 const dir=fs.mkdtempSync(require('os').tmpdir()+'/pop-chrome-');
 const ch=spawn('google-chrome',['--headless=new','--disable-gpu','--hide-scrollbars','--no-first-run','--ignore-certificate-errors','--remote-debugging-port=0','--user-data-dir='+dir,'about:blank'],{stdio:['ignore','ignore','pipe']});
 const url=await new Promise((r,j)=>{let s='';ch.stderr.on('data',d=>{s+=d;const m=s.match(/ws:\/\/\S+/);if(m)r(m[0])});setTimeout(()=>j(Error('chrome')),15000)});
 const port=new URL(url).port,t=(await(await fetch(`http://127.0.0.1:${port}/json`)).json()).find(x=>x.type==='page');
 const ws=new WebSocket(t.webSocketDebuggerUrl);await new Promise(r=>ws.onopen=r);
 let n=0;const wait={},bad=[];
 ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.id){wait[m.id](m);delete wait[m.id]}
  else if(m.method==='Runtime.exceptionThrown')bad.push('PAGE '+(m.params.exceptionDetails.exception?.description||m.params.exceptionDetails.text));
  else if(m.method==='Log.entryAdded'&&['error','warning'].includes(m.params.entry.level))bad.push(m.params.entry.text+' '+(m.params.entry.url||''))};
 const cmd=(method,params={})=>new Promise((r,j)=>{const id=++n;wait[id]=m=>m.error?j(Error(method+' '+m.error.message)):r(m.result);ws.send(JSON.stringify({id,method,params}))});
 for(const d of['Page','Runtime','Log'])await cmd(d+'.enable');
 const size=(width,height)=>cmd('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:1.5,mobile:true,screenOrientation:width>height?{type:'landscapePrimary',angle:90}:{type:'portraitPrimary',angle:0}});
 await size(892,412);await cmd('Emulation.setTouchEmulationEnabled',{enabled:true});await cmd('Page.addScriptToEvaluateOnNewDocument',{source:init});
 const evaluate=async x=>{const r=await cmd('Runtime.evaluate',{expression:x,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw Error(x+' '+r.exceptionDetails.exception?.description);return r.result.value};
 const Q=s=>`document.querySelector(${JSON.stringify(s)})`;
 const p={bad,evaluate,cmd,setViewportSize:s=>size(s.width,s.height),goto:u=>cmd('Page.navigate',{url:u}),waitForTimeout:ms=>new Promise(r=>setTimeout(r,ms)),
  textContent:s=>evaluate(Q(s)+'.textContent'),getAttribute:(s,a)=>evaluate(Q(s)+`.getAttribute('${a}')`),isHidden:s=>evaluate(`!${Q(s)}.getClientRects().length`),
  locator:s=>({count:()=>evaluate(`document.querySelectorAll(${JSON.stringify(s)}).length`),textContent:()=>p.textContent(s)}),
  tap:async s=>{const r=await evaluate(`(()=>{const r=${Q(s)}.getBoundingClientRect();return[r.x+r.width/2,r.y+r.height/2]})()`);await cmd('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:r[0],y:r[1]}]});await cmd('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]})},
  screenshot:async o=>fs.writeFileSync(o.path,Buffer.from((await cmd('Page.captureScreenshot')).data,'base64')),
  close:async()=>{ws.close();ch.kill();await new Promise(r=>ch.on('exit',r));await new Promise(r=>setTimeout(r,500));try{fs.rmSync(dir,{recursive:true,force:true,maxRetries:5,retryDelay:200})}catch{}}};
 return p};
