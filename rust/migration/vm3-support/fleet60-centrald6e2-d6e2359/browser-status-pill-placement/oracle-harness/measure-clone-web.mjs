import { chromium } from '/Users/devin/repos/deepseek-harness/apps/web/node_modules/playwright/index.mjs'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
const [url,outdir]=process.argv.slice(2)
if(!url||!outdir) throw new Error('usage: measure-clone-web.mjs <url> <outdir>')
await mkdir(outdir,{recursive:true})
const browser=await chromium.launch({headless:true,executablePath:'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'})
const page=await browser.newPage({viewport:{width:1120,height:650},deviceScaleFactor:1})
const consoleMessages=[]; page.on('console',m=>consoleMessages.push({type:m.type(),text:m.text()})); page.on('pageerror',e=>consoleMessages.push({type:'pageerror',text:String(e)}))
const started=Date.now(); let lastGotoError=null; for(let attempt=0;attempt<12;attempt++){try{await page.goto(url,{waitUntil:'domcontentloaded',timeout:8000});lastGotoError=null;break}catch(e){lastGotoError=String(e);await page.waitForTimeout(500)}} if(lastGotoError) throw new Error(lastGotoError)
await page.waitForTimeout(2500)
await page.screenshot({path:join(outdir,'clone-web-initial.png'),fullPage:true})
const initial=await page.evaluate(()=>({url:location.href,title:document.title,bodyText:document.body.innerText.slice(0,2000),buttons:[...document.querySelectorAll('button')].map(b=>({text:b.textContent,aria:b.getAttribute('aria-label'),className:b.className})).slice(0,80)}))
const add=page.locator('button[aria-label="Add workspace…"]').first()
let clicked=false, clickError=null
try { await add.waitFor({timeout:12000}); await add.click(); clicked=true } catch(e) { clickError=String(e) }
const clickAt=Date.now(); const samples=[]
for(const target of [80,250,500,900,1500,2500,4000,6000]){
  const wait=clickAt+target-Date.now(); if(wait>0) await page.waitForTimeout(wait)
  const sample=await page.evaluate(()=>({
    elapsed:performance.now(), dialogCount:document.querySelectorAll('.dp-dialog').length,
    statusCount:document.querySelectorAll('.dp-dialog [role="status"]').length,
    loadingTextCount:[...document.querySelectorAll('.dp-dialog [role="status"]')].filter(e=>e.textContent==='Loading…').length,
    truncatedCount:[...document.querySelectorAll('.dp-dialog [role="status"]')].filter(e=>e.textContent?.startsWith('Too many folders')).length,
    alertCount:document.querySelectorAll('.dp-dialog [role="alert"]').length,
    statusTexts:[...document.querySelectorAll('.dp-dialog [role="status"]')].map(e=>e.textContent),
  }))
  sample.sinceClickMs=Date.now()-clickAt; sample.targetMs=target; samples.push(sample)
  if(target===250) await page.screenshot({path:join(outdir,'clone-web-click-plus-250ms.png'),fullPage:true})
  if(target===900) await page.screenshot({path:join(outdir,'clone-web-click-plus-900ms.png'),fullPage:true})
  if(sample.dialogCount&&sample.truncatedCount) break
}
await page.screenshot({path:join(outdir,'clone-web-after-picker.png'),fullPage:true})
const finalProbe=await page.evaluate(()=>{
 const rect=n=>{if(!n)return null;const r=n.getBoundingClientRect();return {x:r.x,y:r.y,width:r.width,height:r.height,top:r.top,right:r.right,bottom:r.bottom,left:r.left}}
 const st=n=>{if(!n)return null;const cs=getComputedStyle(n);return Object.fromEntries(['display','position','right','bottom','left','top','padding','paddingRight','paddingLeft','paddingTop','paddingBottom','margin','backgroundColor','color','fontSize','fontWeight','lineHeight','borderRadius','borderWidth','overflow','flex','flexDirection','gap','width','height','zIndex'].map(k=>[k,cs[k]]))}
 const node=el=>el?{tag:el.tagName.toLowerCase(),text:el.textContent,className:String(el.className),role:el.getAttribute('role'),rect:rect(el),computed:st(el)}:null
 const dialog=document.querySelector('.dp-dialog'),content=document.querySelector('.dp-content'),miller=document.querySelector('.dp-millerRow')
 const statuses=[...document.querySelectorAll('.dp-content [role="status"]')].map(node)
 const errors=[...document.querySelectorAll('.dp-content [role="alert"]')].map(node)
 return {dialog:node(dialog),content:node(content),millerRow:node(miller),statuses,errors,bodyText:document.body.innerText.slice(0,2500)}
})
await browser.close()
await writeFile(join(outdir,'clone-web-dom-measurements.json'),JSON.stringify({measuredAt:new Date().toISOString(),url,initial,clicked,clickError,samples,finalProbe,consoleMessages},null,2))
console.log(JSON.stringify({clicked,clickError,samples:samples.length,finalDialog:!!finalProbe.dialog}))
