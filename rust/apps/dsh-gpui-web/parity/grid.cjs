// node grid.cjs out cols cellW crop(x,y,w,h|full) files...
const { chromium } = require(process.env.PLAYWRIGHT||'playwright');
const fs=require('fs');const S=(process.env.PARITY_DIR||require('os').tmpdir()+'/dsh-parity')+'/cmp';(async()=>{const [o,cols,cw,crop,...f]=process.argv.slice(2);const b=await chromium.launch(process.env.CHANNEL==='none'?{}:{channel:process.env.CHANNEL||'chrome'});
const [x,y,w,h]=crop==='full'?[0,0,1280,820]:crop.split(',').map(Number),k=cw/w;
const p=await b.newPage({viewport:{width:cols*(+cw+4),height:100}});
await p.setContent(`<body style="margin:0;display:flex;flex-wrap:wrap;gap:4px;background:red">`+f.map(n=>`<div style="position:relative;overflow:hidden;width:${cw}px;height:${h*k}px"><img style="position:absolute;left:${-x*k}px;top:${-y*k}px;width:${1280*k}px" src="data:image/png;base64,${fs.readFileSync(S+'/'+n+'.png').toString('base64')}"><b style="position:absolute;right:2px;bottom:2px;background:#ff0;font:11px sans-serif">${n}</b></div>`).join(''));
await p.waitForTimeout(200);await p.screenshot({path:S+'/'+o+'.png',fullPage:true});await b.close()})()
