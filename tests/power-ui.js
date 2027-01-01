// Hermetic front-end logic test; no network or operating-system power calls.
// Runs the actual menu handlers in a small deterministic DOM/clock fixture.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const src = fs.readFileSync(require('node:path').join(__dirname, '../web/app.js'), 'utf8');
const start = src.indexOf('  // ---- Home: lock and confirmed power');
const end = src.indexOf('  // ---- Workspaces', start);
assert(start >= 0 && end > start);
const elements = new Map();
function element(id) {
  if (elements.has(id)) return elements.get(id);
  const classes = new Set(), handlers = {};
  const e = {
    id, dataset: {power:id}, open:false, disabled:false, textContent:'',
    classList:{add:x=>classes.add(x),remove:x=>classes.delete(x),contains:x=>classes.has(x)},
    addEventListener:(event,cb)=>{handlers[event]=cb},
    setAttribute:(name,value)=>{e[name]=value},
    showModal:()=>{e.open=true},
    close:()=>{e.open=false},
    fire:(event='click',extra={})=>handlers[event]?.({target:e,preventDefault(){},...extra})
  };
  elements.set(id,e);return e;
}
let now=0,seq=0,enabled=true,delay=null;
const timers=new Map(), calls=[];
function advance(ms) {
  now+=ms;
  for(const [id,t] of timers) if(t.at<=now) {timers.delete(id);t.cb();}
}
const context=vm.createContext({
  $:element,all:()=>[element('shutdown'),element('restart')],
  paired:true,can:{control:true,power:true},
  show:(id,text)=>{element(id).textContent=text},
  Date:{now:()=>now},
  setTimeout:(cb,ms)=>{timers.set(++seq,{cb,at:now+ms});return seq},
  clearTimeout:id=>timers.delete(id),
  send:async(path,body)=>{
    calls.push({path,body});
    if(delay) await delay;
    return {ok:enabled,json:async()=>({challenge:'a'.repeat(64)})};
  }
});
vm.runInContext(src.slice(start,end),context);
const click=id=>element(id).fire();
const open=()=>click('power');
const close=()=>click('power-cancel');
const n=()=>calls.length;
(async()=>{
  open();assert(element('power-menu').open);assert.equal(n(),0);
  await click('restart');assert.equal(n(),1);
  advance(150);await click('restart');assert.equal(n(),1,'fast double tap');
  advance(351);await click('restart');assert.equal(n(),2);
  assert.deepEqual(JSON.parse(JSON.stringify(calls.at(-1).body)),{action:'restart',challenge:'a'.repeat(64)});
  assert(!element('power-menu').open);
  open();await click('shutdown');advance(600);await click('restart');
  assert(calls.at(-1).path.endsWith('/prepare'));assert.equal(calls.at(-1).body.action,'restart');
  close();open();await click('shutdown');advance(600);await click('shutdown');
  assert(calls.at(-1).path.endsWith('/confirm'));assert.equal(calls.at(-1).body.action,'shutdown');
  open();await click('restart');advance(5001);await click('restart');
  assert(calls.at(-1).path.endsWith('/prepare'),'expired challenge cannot confirm');close();
  open();await click('restart');now+=5500; // timers suspended while the wall clock advances
  const beforeExpired=n();await click('restart');assert.equal(n(),beforeExpired,'stalled timer must not extend confirmation');
  assert(!element('restart').classList.contains('sure'));close();
  let resolve;delay=new Promise(r=>{resolve=r});open();
  const pending=click('shutdown');close();open();resolve();await pending;delay=null;
  assert(!element('shutdown').classList.contains('sure'),'late response cannot arm reopened modal');
  await click('shutdown');assert(calls.at(-1).path.endsWith('/prepare'));
  element('power-menu').fire('click');assert(!element('power-menu').open,'backdrop closes');
  context.can.power=false;open();assert(element('shutdown').disabled&&element('restart').disabled);
  const count=n();await click('shutdown');assert.equal(n(),count);close();
  context.can.power=true;enabled=false;open();await click('restart');assert(!element('restart').classList.contains('sure'));
  console.log('PASS: modal, both actions, double tap, switching, timeout, cancellation, stale reply, disabled controls, rejected request');
})().catch(e=>{console.error(e);process.exitCode=1});
