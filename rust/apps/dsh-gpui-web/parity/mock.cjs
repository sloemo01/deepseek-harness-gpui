const http=require('http');
const para=i=>i===1?`- Package \`minidb/\` folder with \`minidb/\` python package inside? "new folder called minidb" — work only inside that folder. So create \`/minidb\` containing package modules, tests, docs. I'll make:\n  - minidb/minidb/**init**.py ... hmm nested. Simpler: folder minidb/ with modules directly: \`minidb/storage.py\`, \`minidb/records.py\`, \`minidb/btree.py\`, \`minidb/sql.py\`, \`minidb/executor.py\`, \`minidb/db.py\`, \`minidb/shell.py\`, plus \`minidb/tests/\`.\n\nActually to import as package, see [the docs](https://example.com) for it. Then \`python -m unittest discover -s minidb/tests\` from the workspace root works but "work only inside that folder" means files only inside. Running \`python -m unittest discover -s minidb/tests\` is fine.\n\n`:`**Step ${i}: plan the lexer**\nI need to tokenise \`SELECT\` statements, then handle identifiers, numbers and quoted strings. This paragraph is long enough to wrap over more than one line in the transcript column.\n\n- first item ${i} with \`code\`\n- second item with **bold** text\n\n${i%3===2?'```rust\nfn next(&mut self) -> Token {\n    self.pos += 1;\n}\n```\n\n':''}`;
const N=+(process.env.N||30), MS=+(process.env.MS||40);
const fs=require('fs');const wait=ms=>new Promise(f=>setTimeout(f,ms));
const PARENT=[
 {think:'**Plan the work**\nI will set up the files first and then check them.\n\nThen a subagent can verify.',text:'I will build this step by step.',tool:['todo_write',{todos:[{content:'Write the module',status:'in_progress'},{content:'Check it',status:'pending'}]}]},
 {tool:['write',{file_path:'demo_dir/calc.py',content:'def add(a, b):\n    return a + b\n\n\ndef sub(a, b):\n    return a - b\n'}]},
 {tool:['write',{file_path:'demo_dir/notes.md',content:'# Notes\n\n- add and sub\n- a deliberately long line so that the comparison has to scroll sideways when the hover card shows it in full width\n'}]},
 {think:'Now I need a small edit to the add function.',tool:['edit',{file_path:'demo_dir/calc.py',old_string:'    return a + b',new_string:'    total = a + b\n    return total'}]},
 {tool:['bash',{command:'python3 -c "import sys; print(sys.version_info[:2])"; sleep 2; ls demo_dir',description:'Check Python and list files'}]},
 {tool:['bash',{command:'exit 3',description:'Run a failing command'}]},
 {tool:['read',{file_path:'demo_dir/calc.py'}]},
 {text:'The module is written. Now I will ask a subagent to verify it.',tool:['grep',{pattern:'def ',path:'demo_dir'}]},
 {think:'Delegate the check.',tool:['subagent',{name:'checker',description:'Verify calc module',prompt:'CHILD-TASK: verify demo_dir/calc.py and report.'}]},
 {text:'The subagent is **running**. I will wait for it.',tool:['wait_agent',{timeout_ms:60000}]},
 {text:'All done. The subagent confirmed the **module works**.'}];
const CHILD=[{think:'**Verify**\nRun the module.',text:'Checking the module now.',tool:['bash',{command:'sleep 3; python3 -c "import sys; sys.path.insert(0,\'demo_dir\'); import calc; print(calc.add(2,3))"',description:'Run the add function'}]},
 {tool:['read',{file_path:'demo_dir/calc.py'}]},{tool:['send_message',{agent:'lead',message:'The module runs and add(2, 3) is 5.'}]},{text:'Verified: `add(2, 3)` returns **5** and both functions are present.'}];
const thick='This choice keeps every page on disk and replays the write-ahead log at start, which costs one more fsync for each commit but survives a power loss without any repair step, and it is also the layout that most small engines use today.';
const ASKQ={questions:[{id:'store',header:'Storage',question:'Which storage layout should the engine use for its tables, given that the files must survive a crash and that the tests run on slow disks?',options:[{label:'Write-ahead log (Recommended)',description:thick},{label:'Append only file',description:thick+' '+thick},{label:'Rollback journal',description:'Short text.'},{label:'Shadow paging',description:thick},{label:'In memory with snapshots',description:thick},{label:'Plain JSON files',description:thick}]},{id:'feat',header:'Features',question:'Which features do you want?',multi_select:true,options:[{label:'Joins',description:thick},{label:'Indexes'},{label:'Transactions',description:'Begin, commit and rollback.'}]},{id:'name',question:'What should the project be called?'}]};
http.createServer((q,r)=>{let b='';q.on('data',d=>b+=d);q.on('end',async()=>{
 if(!/chat\/completions/.test(q.url)){r.setHeader('content-type','application/json');return r.end('{"data":[]}')}
 const body=JSON.parse(b); const um=(body.messages||[]).filter(m=>m.role==='user').map(m=>typeof m.content==='string'?m.content:JSON.stringify(m.content)).filter(t=>/"(think long|run demo)"/i.test(t)).pop()||''; const us=JSON.stringify((body.messages||[]).filter(m=>m.role==='user')); const long=us.lastIndexOf('"think long"')>us.lastIndexOf('"run demo"')&&us.includes('"think long"')||/"fail (once|hard)"/.test(us);
 const title=!body.tools||!body.tools.length;
 if(!title){const f=/"(fail hard|fail once)"/.exec(us);if(f&&(f[1]==='fail hard'||(globalThis.FC=(globalThis.FC||0)+1)%2===1)){r.writeHead(429,{'content-type':'application/json'});return r.end(JSON.stringify({error:{message:'Rate limit exceeded for this model, try again later',type:'rate_limit',code:'429'}}))}}
 r.writeHead(200,{'content-type':'text/event-stream'});
 const send=(delta,fin=null)=>r.write('data: '+JSON.stringify({id:'x',object:'chat.completion.chunk',created:1,model:body.model,choices:[{index:0,delta,finish_reason:fin}]})+'\n\n');
 const usage=()=>r.write('data: '+JSON.stringify({id:'x',object:'chat.completion.chunk',created:1,model:body.model,choices:[],usage:{prompt_tokens:9000+Math.round(b.length/40),completion_tokens:220,total_tokens:9220+Math.round(b.length/40)}})+'\n\n'); let dead=false; r.on('close',()=>dead=true);
 send({role:'assistant',content:''});
 const msgs=body.messages||[], flat=JSON.stringify(msgs); fs.appendFileSync((process.env.PARITY_DIR||require('os').tmpdir()+'/dsh-parity')+'/mock-req.jsonl',JSON.stringify({t:Date.now(),tools:(body.tools||[]).map(t=>t.function.name),msgs})+'\n'); if(body.tools&&body.tools.length)fs.writeFileSync((process.env.PARITY_DIR||require('os').tmpdir()+'/dsh-parity')+'/mock-tools.json',JSON.stringify(body.tools));
  if(!title){const lm=msgs.filter(m=>m.role==='user').map(m=>JSON.stringify(m.content)).filter(t=>/"(ask demo|approve demo|think long|run demo|write slow|bash slow)"/.test(t)).pop()||'';const sm=/(write|bash) slow/.exec(lm);if(sm){
  const a=sm[1]==='write'?JSON.stringify({file_path:'minidb/very_slow.py',content:'def f():\n    return 1\n'.repeat(4000)}):JSON.stringify({command:'python3 -m unittest discover -s minidb/tests',description:'Run the whole unit test suite of the minidb package'});
  send({tool_calls:[{index:0,id:'call_s'+Date.now(),type:'function',function:{name:sm[1],arguments:''}}]});const st=sm[1]==='write'?60:3;
  for(let i=0;i<a.length-2&&!dead;i+=st){send({tool_calls:[{index:0,function:{arguments:a.slice(i,Math.min(i+st,a.length-2))}}]});await new Promise(f=>setTimeout(f,40))}
  while(!dead)await new Promise(f=>setTimeout(f,200));return}}
 if(!title){const i=msgs.map(m=>m.role==='user'&&/"side (q|ok)"/.test(JSON.stringify(m.content))).lastIndexOf(true);if(i>=0){
  const k=/"side (q|ok)"/.exec(JSON.stringify(msgs[i].content))[1],n=msgs.slice(i+1).filter(m=>m.role==='tool').length;
  const c=n===0?['subagent',{name:'helper',description:k==='q'?'Ask about storage':'Write outside the workspace',prompt:k==='q'?'ask demo':'approve demo'}]:n===1?['wait_agent',{timeout_ms:600000}]:null;
  if(c){send({content:n?'Waiting for the helper.':'I will ask a helper.'});send({tool_calls:[{index:0,id:'call_h'+n+'_'+Date.now(),type:'function',function:{name:c[0],arguments:JSON.stringify(c[1])}}]});send({},'tool_calls')}else{send({content:'The helper is done.'});send({},'stop')}
  usage();return r.end('data: [DONE]\n\n')}}
 if(!title){const lu=msgs.filter(m=>m.role==='user').map(m=>JSON.stringify(m.content)).filter(t=>/"(ask demo|approve demo|think long|run demo|write slow|bash slow)"/.test(t)).pop()||'';const um2=lu;const m=/ask demo|approve demo/.exec(um2);if(m){let li=-1;msgs.forEach((x,i)=>{if(x.role==='user'&&/ask demo|approve demo/.test(JSON.stringify(x.content)))li=i});const done=msgs.slice(li+1).some(x=>x.role==='tool');
  if(done){send({content:'Thanks, I will go on with that.'});send({},'stop');usage();return r.end('data: [DONE]\n\n')}
  const c=m[0]==='ask demo'?['ask_user_question',ASKQ]:['bash',{command:'mkdir -p /tmp/outside-demo && echo "a fairly long command that has to wrap in the approval card so that its layout shows" > /tmp/outside-demo/a.txt && ls -la /tmp/outside-demo',description:'Write a file outside the workspace',sandbox_permissions:'danger-full-access',justification:'Do you want to let me write a short example file outside the workspace folder?'}];
  send({content:'One moment.'});send({tool_calls:[{index:0,id:'call_q'+Date.now(),type:'function',function:{name:c[0],arguments:JSON.stringify(c[1])}}]});send({},'tool_calls');usage();return r.end('data: [DONE]\n\n')}}
 if(!title){const i=msgs.map(m=>m.role==='user'&&/call [a-z_0-9]+ \{/.test(JSON.stringify(m.content))).lastIndexOf(true);if(i>=0){
  // "call TOOL {json}": call one tool with those arguments, then quote its result.
  const text=JSON.stringify(msgs[i].content).replace(/\\"/g,'"');const m=(()=>{const h=/call ([a-z_0-9]+) \{/.exec(text);if(!h)return null;const st=h.index+h[0].length-1;let d=0,q=false;for(let k=st;k<text.length;k++){const c=text[k];if(q){if(c==='\\')k++;else if(c==='"')q=false;continue}if(c==='"')q=true;else if(c==='{'||c==='[')d++;else if(c==='}'||c===']'){if(--d===0)return [null,h[1],text.slice(st,k+1)]}}return null})();const after=msgs.slice(i+1);const res=after.filter(x=>x.role==='tool').pop();
  if(m&&!res){send({tool_calls:[{index:0,id:'call_x'+Date.now(),type:'function',function:{name:m[1],arguments:m[2]}}]});send({},'tool_calls')}
  else{send({content:'Tool result: '+String(typeof res?.content==='string'?res.content:JSON.stringify(res?.content)).slice(0,600)});send({},'stop')}
  usage();return r.end('data: [DONE]\n\n')}}
 if(!title){const i=msgs.map(m=>m.role==='user'&&/"tools demo"/.test(JSON.stringify(m.content))).lastIndexOf(true);if(i>=0){
  const rounds=msgs.slice(i+1).filter(m=>m.role==='assistant'&&m.tool_calls).length;
  const calls=rounds===0?[['bash',{command:'echo one; echo two',description:'Print two lines'}],['read',{file_path:'no-such-file.txt'}]]:rounds===1?[['bash',{command:'ls /nonexistent-dir; exit 3',description:'List a missing folder'}]]:[];
  if(calls.length){send({reasoning_content:'I will look around first.'});send({content:rounds?'One more check.':'Looking at the folder.'});calls.forEach((c,j)=>send({tool_calls:[{index:j,id:'call_d'+rounds+'_'+j+'_'+Date.now(),type:'function',function:{name:c[0],arguments:JSON.stringify(c[1])}}]}));send({},'tool_calls')}else{send({content:'Both checks are done.'});send({},'stop')}
  usage();return r.end('data: [DONE]\n\n')}}
 if(!title){const i=msgs.map(m=>m.role==='user'&&/"edit demo"/.test(JSON.stringify(m.content))).lastIndexOf(true);if(i>=0){
  const done=msgs.slice(i+1).some(m=>m.role==='tool');
  if(!done){send({content:'Editing the notes.'});send({tool_calls:[{index:0,id:'call_e'+Date.now(),type:'function',function:{name:'edit',arguments:JSON.stringify({file_path:'demo_dir/notes.md',old_string:'- add and sub',new_string:'- add, sub and a much longer description line that keeps going so that both split columns must scroll sideways to show all of it\n- mul and div'})}}]});send({},'tool_calls')}else{send({content:'The notes are updated.'});send({},'stop')}
  usage();return r.end('data: [DONE]\n\n')}}
 if(!title&&/"image demo"/.test(msgs.filter(m=>m.role==='user').slice(-7).map(m=>JSON.stringify(m.content)).join())){send({content:'Here is the chart:\n\n![Sales chart](demo_dir/chart.png)\n\nAnd the same file by its full path:\n\n![Chart](/root/work/demo_dir/chart.png)\n'});send({},'stop');usage();return r.end('data: [DONE]\n\n')}
 if(!title&&/"heads demo"/.test(msgs.filter(m=>m.role==='user').slice(-7).map(m=>JSON.stringify(m.content)).join())){send({content:'# Query planner notes\n\nText with **strong words** and `code`.\n\n## What changed\n\n### Join **order** and `cost`\n\nShort.\n\n#### Small heading\n\n```python\nclass Planner:\n    def cost(self, rows):\n        return rows * 2\n```\n\n```diff\n- old\n+ new\n```\n\n| Step | Cost |\n|---|---|\n| Scan | 12 |\n'});send({},'stop');usage();return r.end('data: [DONE]\n\n')}
 if(!title){const i=msgs.map(m=>m.role==='user'&&/"team demo"/.test(JSON.stringify(m.content))).lastIndexOf(true);const later=i<0?[]:msgs.slice(i+1);
  if(i>=0&&!later.some(m=>m.role==='user'&&/"(run demo|hello|think long)"/.test(JSON.stringify(m.content)))){
  const res=later.filter(m=>m.role==='tool').map(m=>{try{return JSON.parse(typeof m.content==='string'?m.content:m.content.map(c=>c.text).join(''))}catch{return {}}});
  const names=['Read the current parser','Write the tokenizer','Add the query planner','Cover the planner with tests','Write the storage layer','Check crash recovery with the slow disk test suite and record every result in the notes','Document the file layout','Review the whole change'];
  const rounds=later.filter(m=>m.role==='assistant'&&m.tool_calls).length; let calls=[];
  if(rounds===0)calls=names.slice(0,7).map((n,j)=>['team_task_create',{subject:n,description:n+' and report what changed. Keep the public functions as they are.',write_scopes:j?['minidb/part'+j]:[]}]);
  else if(rounds===1)calls=[['team_task_create',{subject:names[7],description:'Read every changed file once the other tasks are done.',blocked_by:[res[0]?.id,res[1]?.id].filter(Boolean)}],...[0,1,2].map(j=>['team_task_update',{task_id:res[j]?.id,expected_revision:1,action:'claim'}])];
  else if(rounds===2)calls=[0].map(j=>['team_task_update',{task_id:res[j]?.id,expected_revision:2,action:'complete'}]);
  if(calls.length){send({content:rounds?'':'I will put the work on the shared board.'});calls.forEach((c,j)=>send({tool_calls:[{index:j,id:'call_t'+rounds+'_'+j+'_'+Date.now(),type:'function',function:{name:c[0],arguments:JSON.stringify(c[1])}}]}));send({},'tool_calls')}else{send({content:'The board is ready.'});send({},'stop')}
  usage();return r.end('data: [DONE]\n\n')}}
 if(!title){const last=msgs[msgs.length-1];if(last&&last.role==='user'&&/\[Suggestion mode\]/.test(JSON.stringify(last.content))){send({content:'Run the tests next'});send({},'stop');usage();return r.end('data: [DONE]\n\n')}}
 const child=/CHILD-TASK/.test(JSON.stringify(msgs.filter(m=>m.role==='user')));
 if(!title&&!long&&(child||/run demo/i.test(flat))){
  const n=msgs.filter(m=>m.role==='tool').length, script=child?CHILD:PARENT, st=script[n]||{text:n>=script.length||/finished/.test(flat)?'All done. The subagent confirmed the module works.':'ok'};
  const after=false;  const step=after?{text:'All done. The subagent confirmed the **module works**.'}:st;
  if(step.think)for(let i=0;i<step.think.length&&!dead;i+=6){send({reasoning_content:step.think.slice(i,i+6)});await wait(90)}
  if(step.text)for(let i=0;i<step.text.length&&!dead;i+=6){send({content:step.text.slice(i,i+6)});await wait(60)}
  if(step.tool){const a=JSON.stringify(step.tool[1]);send({tool_calls:[{index:0,id:'call_'+n+'_'+Date.now(),type:'function',function:{name:step.tool[0],arguments:''}}]});for(let i=0;i<a.length;i+=24){send({tool_calls:[{index:0,function:{arguments:a.slice(i,i+24)}}]});await wait(40)}
   send({},'tool_calls')}else send({},'stop');
  usage(); return r.end('data: [DONE]\n\n');}
 if(long&&!title){const t=Array.from({length:N},(_,i)=>para(i+1)).join(''); for(let i=0;i<t.length&&!dead;i+=12){send({reasoning_content:t.slice(i,i+12)});await new Promise(f=>setTimeout(f,MS))}}
 send({content:title?(/long title/.test(flat)?'A much longer mock session title that has to be cut at the header edge':'Mock title'):'Done thinking. Here is the **answer**.\n\n'+para(1)+''});send({},'stop');usage();r.end('data: [DONE]\n\n');
})}).listen(3099,'127.0.0.1',()=>console.log('mock up'));
