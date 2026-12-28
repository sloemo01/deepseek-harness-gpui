const { chromium } = require(process.env.PLAYWRIGHT||'playwright');
const fs=require('fs'); const R=process.env.PARITY_DIR||require('os').tmpdir()+'/dsh-parity'; const S=R+'/cmp'; fs.mkdirSync(S,{recursive:true});
const url=f=>[...fs.readFileSync(R+'/'+f,'utf8').matchAll(/dsh web: (http:\S+)/g)].pop()[1];
exports.S=S; exports.open=async(which,scheme='light')=>{
 const b=await chromium.launch({...(process.env.CHANNEL==='none'?{}:{channel:process.env.CHANNEL||'chrome'}),headless:true,...(process.env.SCROLLBARS?{ignoreDefaultArgs:['--hide-scrollbars']}:{}),args:[...(process.platform==='darwin'?['--use-angle=metal']:['--use-angle=swiftshader','--enable-unsafe-swiftshader']),...(process.env.FAKEMIC?['--use-fake-ui-for-media-stream','--use-fake-device-for-media-stream']:[])]});
 const c=await b.newContext({viewport:{width:+(process.env.VW||1280),height:+(process.env.VH||820)},deviceScaleFactor:+(process.env.DPR||1),colorScheme:scheme,locale:'en-US',permissions:['clipboard-read','clipboard-write',...(process.env.FAKEMIC?['microphone']:[])]}); const p=await c.newPage(); p.setDefaultTimeout(+(process.env.PTIMEOUT||6000));
 p.on('console',m=>{if(m.type()==='error'&&!/404|Failed to load/.test(m.text()))console.log('CONSOLE',m.text().slice(0,600))}); p.on('pageerror',e=>console.log('pageerror',String(e).slice(0,300)));
 const u=url(({wasm:'web.log',lab:'lab.log',ref:'ref.log'})[which]||'el-run.log'); await p.goto(u);
 if(which!=='electron'&&which!=='ref'){await p.waitForTimeout(1500); await p.goto(new URL('/gpui/',u).href);} await p.waitForTimeout(5500);
 if(which==='electron'||which==='ref'){const k=p.getByRole('button',{name:'Continue'}); if(await k.count()) await k.click(); await p.waitForTimeout(500);}
 const shot=n=>p.screenshot({path:`${S}/${which}-${n}.png`});
 return {b,c,p,u,shot};};
exports.geo=(p,sel)=>p.evaluate(sel=>[...document.querySelectorAll(sel)].map(e=>{const r=e.getBoundingClientRect(),s=getComputedStyle(e);return [e.tagName,(e.textContent||'').trim().slice(0,28),r.x.toFixed(1),r.y.toFixed(1),r.width.toFixed(1)+'x'+r.height.toFixed(1),s.fontSize+'/'+s.lineHeight,s.fontWeight,s.color,'bg '+s.backgroundColor,'pad '+s.padding,'mar '+s.margin,'bb '+s.borderBottom,'rad '+s.borderRadius].join(' | ')}).join('\n'),sel);
