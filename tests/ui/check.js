const open=require('./cdp.js');const [,,origin,ticket,out]=process.argv;
// Power replies are faked inside the page and the server runs WITHOUT power control: a restart can never happen.
const init=`(()=>{window.__power=[];window.__hits=[];const f=window.fetch;window.fetch=async(u,o)=>{u=String(u);__hits.push(u);
 if(u.startsWith('/api/power/')){__power.push(u.split('/').pop()+' '+o.body);return new Response(JSON.stringify({ok:true,challenge:'x'.repeat(64)}),{status:200})}
 const r=await f(u,o);if(u==='/api/session'&&r.ok){const j=await r.json();j.can_power=true;return new Response(JSON.stringify(j),{status:200})}return r}})()`;
(async()=>{
 const p=await open(init),bad=p.bad,b=p;
 let failed=0;const ok=(n,v)=>{if(!v)failed++;console.log((v?'ok   ':'FAIL ')+n)};
 const go=async i=>{await p.evaluate(`(()=>{const d=document.getElementById('deck');d.scrollTo({left:${i}*d.clientWidth,behavior:'instant'})})()`);await p.waitForTimeout(3600)};
 const shot=n=>p.screenshot({path:`${out}/ui-${n}.png`});
 await p.goto(origin+'/#'+ticket);await p.waitForTimeout(3500);
 ok('paired, no pairing screen',await p.isHidden('#auth'));ok('ticket removed from address',!(await p.evaluate('location.hash')));
 ok('live numbers',/%/.test(await p.textContent('#cpu')));ok('screen time',/10h 0m/.test(await p.textContent('#screen')));
 await shot('home');
 await p.tap('#restart');await p.waitForTimeout(150);await p.tap('#restart');await p.waitForTimeout(200);ok('fast double tap does not restart',(await p.evaluate('__power')).length===1);
 await shot('ask');await p.waitForTimeout(500);await p.tap('#restart');await p.waitForTimeout(300);ok('second tap confirms',(await p.evaluate('__power.length===2&&__power[1].startsWith("confirm")')));
 await p.tap('#restart');await p.waitForTimeout(5400);ok('restart question times out',!(await p.getAttribute('#restart','class')||'').includes('sure'));
 await p.tap('#lock');await p.waitForTimeout(400);ok('lock',(await p.textContent('#ask'))==='Locked');
 await go(1);await shot('desktop');ok('two windows',await p.locator('#windows button').count()===2);ok('workspace 1 is here',await p.locator('#spaces .here').textContent()==='1');
 await p.tap('#spaces button:nth-child(2)');await p.waitForTimeout(1600);ok('switch to 2',await p.locator('#spaces .here').textContent()==='2');
 await go(2);await shot('today');ok('five apps',await p.locator('#today-apps .row').count()===5);ok('streak 3 days',(await p.textContent('#today-streak'))==='3days');ok('one today cell',await p.locator('#year .today').count()===1);
 await go(3);await shot('perf');const before=(await p.evaluate('__hits.filter(h=>h.includes("usage")).length'));ok('no app scan while closed',before===0);
 await p.tap('#side-cpu');await p.waitForTimeout(3000);await shot('cpu');ok('cpu rows',await p.locator('#p-cpu-apps .row').count()>=2);
 await p.tap('#side-ram');await p.waitForTimeout(1800);await shot('ram');ok('ram rows',await p.locator('#p-ram-apps .row').count()===6);
 await p.tap('#side-ram');await p.waitForTimeout(600);const n=(await p.evaluate('__hits.filter(h=>h.includes("usage")).length'));await p.waitForTimeout(5200);ok('closing stops the scan',(await p.evaluate('__hits.filter(h=>h.includes("usage")).length'))===n&&await p.getAttribute('#perf','data-open')===null);
 await go(4);await shot('music');ok('lyrics shown',await p.locator('#music.words').count()===1);ok('right line',(await p.textContent('#lines .cur'))==='The line being sung glows here');
 await p.tap('#sound');await p.waitForTimeout(700);const lit=await p.locator('#sound i.on').count();await p.tap('#sound');await p.waitForTimeout(200);ok('sound bars start and stop',lit>10&&await p.locator('#sound i.on').count()===0);
 await p.tap('#play');await p.waitForTimeout(300);ok('play button',!(await p.getAttribute('#play','class')).includes('playing'));
 await p.setViewportSize({width:740,height:360});await p.waitForTimeout(400);ok('keeps page after resize',await p.evaluate('Math.round(deck.scrollLeft/deck.clientWidth)')===4);await shot('small');
 await p.setViewportSize({width:412,height:892});await p.waitForTimeout(300);await shot('portrait');
 ok('no browser errors',bad.length===0);if(bad.length)console.log([...new Set(bad)].join('\n'));
 await b.close();process.exit(failed?1:0);
})().catch(e=>{console.log('FAIL',e.message);process.exit(1)});
