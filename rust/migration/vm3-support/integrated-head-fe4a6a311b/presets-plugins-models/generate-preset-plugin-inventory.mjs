import YAML from '/Users/devin/repos/deepseek-harness/vendor/include/node_modules/yaml/dist/index.js'
import fs from 'node:fs'
import path from 'node:path'

const O='/Users/devin/repos/deepseek-harness'
const R='/Users/devin/dsh-integrated-audit-fe4a6a311b'
const OUT='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/integrated-head-fe4a6a311b/presets-plugins-models'
const rel=(p,root=O)=>path.relative(root,p)
const exists=p=>fs.existsSync(p)
const read=p=>fs.readFileSync(p,'utf8')
const lines=p=>read(p).split('\n')
const warn=()=>{}
function walk(dir, pred, out=[]) {
  if (!exists(dir)) return out
  for (const ent of fs.readdirSync(dir,{withFileTypes:true})) {
    if (['node_modules','.git','lib','target','dist'].includes(ent.name)) continue
    const p=path.join(dir,ent.name)
    if (ent.isDirectory()) walk(p,pred,out)
    else if (pred(p)) out.push(p)
  }
  return out
}
function lineOf(file, needle, start=0) {
  const ls=lines(file)
  for (let i=start;i<ls.length;i++) if (ls[i].includes(needle)) return i+1
  return undefined
}
function csvq(v) { const s=v==null?'':String(v); return /[",\n]/.test(s)?'"'+s.replaceAll('"','""')+'"':s }

// Package inventory from oracle package manifests.
const pkgByName=new Map()
for (const base of ['packages','vendor']) for (const pj of walk(path.join(O,base),p=>p.endsWith('package.json'))) {
  try { const j=JSON.parse(read(pj)); if (j.name && !pkgByName.has(j.name)) pkgByName.set(j.name,{name:j.name,path:path.dirname(pj),version:j.version,private:!!j.private}) } catch {}
}
function packageFor(spec) {
  if (!spec || spec==='cordis:group' || spec.startsWith('cordis:')) return {packageName:null,subpath:null}
  const parts=spec.split('/')
  const packageName=spec.startsWith('@')?parts.slice(0,2).join('/'):parts[0]
  return {packageName,subpath:spec.slice(packageName.length)}
}

// Ownership: lanes carry implementation lane; manifest carries file->fine target unit.
const lanes=JSON.parse(read(path.join(R,'rust/migration/lanes.json')))
const laneBySource=new Map(), laneMeta=new Map()
for (const l of lanes.lanes) for (const p of l.packages) { laneBySource.set(p.source,l.lane); laneMeta.set(p.source,{lane:l.lane,crate:p.crate,target:p.target,declared_target_scope:p.target_scope}) }
const shared=JSON.parse(read(path.join(R,'rust/migration/shared-support-assignments.json')))
const supportBySource=new Map()
for (const [support,g] of Object.entries(shared)) for (const p of g.packages||[]) supportBySource.set(p.source,{support_lane:support,original_lane:p.original_lane})
const manifest=JSON.parse(read(path.join(R,'rust/migration/manifest.json')))
const ownershipBySource=new Map()
for (const u of manifest.units) for (const p of u.packages||[]) {
  const source=p.source
  if (!ownershipBySource.has(source)) ownershipBySource.set(source,{source,lane:laneBySource.get(source)||'unmapped',crate:p.crate,target:p.target,units:new Map(),support: supportBySource.get(source)||null})
  const rec=ownershipBySource.get(source)
  if (!rec.units.has(p.target_scope)) rec.units.set(p.target_scope,[])
  for (const f of p.files||[]) rec.units.get(p.target_scope).push(f.path)
}

// Parse bundle compositions.
const bundleFiles=[]
for (const b of fs.readdirSync(path.join(O,'packages/bundle'))) {
  const p=path.join(O,'packages/bundle',b,'cordis.patch.yml')
  if (exists(p)) bundleFiles.push({bundle:b,file:p,kind:'bundle'})
}
for (const f of fs.readdirSync(path.join(O,'packages/bundle/web-app/presets')).sort()) bundleFiles.push({bundle:'web-app',file:path.join(O,'packages/bundle/web-app/presets',f),kind:'preset-declaration',presetFile:f})
const bundleRows=[], presetRows=[], presetPluginRows=[]
function scalar(v) { if (v==null) return ''; if (typeof v==='object') return JSON.stringify(v); return String(v) }
function summarizeConfig(v) {
  if (v==null) return ''
  if (Array.isArray(v)) return `array(${v.length})`
  if (typeof v!=='object') return scalar(v).slice(0,160)
  return Object.entries(v).map(([k,val])=>`${k}=${Array.isArray(val)?`array(${val.length})`:val&&typeof val==='object'?'object':scalar(val).slice(0,80)}`).join(';').slice(0,500)
}
function collectComposition(rows, cb, parent='') {
  if (!Array.isArray(rows)) return
  for (const r of rows||[]) {
    if (!r || typeof r!=='object') continue
    cb(r,parent)
    if (r.group===true) collectComposition(r.config,cb,`${parent}${r.id}/`)
  }
}
for (const bf of bundleFiles) {
  const text=read(bf.file), doc=YAML.parse(text)
  const relfile=rel(bf.file)
  for (const op of doc||[]) {
    if (!op || typeof op!=='object' || !Array.isArray(op.insert)) continue
    for (const row of op.insert) {
      if (!row?.name) continue
      const ln=lineOf(bf.file,`- id: ${row.id}`) || lineOf(bf.file,`id: ${row.id}`)
      const common={surface_type:bf.kind==='preset-declaration'?'agent_preset_declaration':'bundle_plugin_row',bundle:bf.bundle,oracle_path:relfile,oracle_line:ln,id:row.id,name:row.name,disabled:scalar(row.disabled),conditional_disabled:typeof row.disabled==='string',isolate:row.isolate?JSON.stringify(row.isolate):'',group:!!row.group,config_summary:summarizeConfig(row.config)}
      if (bf.kind==='preset-declaration') {
        const c=row.config||{}
        const flat=[]
        collectComposition(c.plugins,(r,p)=>flat.push({row:r,path:p}))
        presetRows.push({...common,preset:c.id,order:c.order??'',plugin_rows:flat.length,top_level_plugin_rows:Array.isArray(c.plugins)?c.plugins.length:0,persona_prefix:scalar(c.plugins?.find(x=>x.id==='persona')?.config?.prefix||'')})
        collectComposition(c.plugins,(r,p)=>{
          presetPluginRows.push({surface_type:'preset_plugin_row',preset:c.id,preset_order:c.order??'',bundle:bf.bundle,oracle_path:relfile,oracle_line:lineOf(bf.file,`- id: ${r.id}`),composition_path:p+r.id,id:r.id,name:r.name,disabled:scalar(r.disabled),conditional_disabled:typeof r.disabled==='string',group:!!r.group,isolate:r.isolate?JSON.stringify(r.isolate):'',config_summary:summarizeConfig(r.config),config_keys:r.config&&!Array.isArray(r.config)&&typeof r.config==='object'?Object.keys(r.config).sort().join(';'):''})
        })
      } else bundleRows.push(common)
    }
  }
}

// Unique plugin implementation surfaces. Include subpath exports distinctly because registration metadata may differ.
const surfaces=new Map()
function addSurface(row, context) {
  if (!row.name || row.name==='cordis:group') return
  const key=row.name
  if (!surfaces.has(key)) {
    const pf=packageFor(row.name)
    const pkg=pf.packageName?pkgByName.get(pf.packageName):null
    surfaces.set(key,{surface_type:'plugin_implementation',spec:row.name,package_name:pf.packageName||'',subpath:pf.subpath||'',source_package:pkg?rel(pkg.path):'',occurrences:[],contexts:new Set(),ids:new Set()})
  }
  const s=surfaces.get(key); s.occurrences.push({...row,context}); s.contexts.add(context); s.ids.add(row.id)
}
for (const r of bundleRows) addSurface(r,`bundle:${r.bundle}`)
for (const r of presetPluginRows) addSurface(r,`preset:${r.preset}`)
// Include the infrastructure even where a bundle row somehow missed it.
for (const extra of ['@deepseek-ai/dsh-agent-preset','@deepseek-ai/dsh-agent-preset-registry','@deepseek-ai/dsh-persona','@deepseek-ai/dsh-client-ui-agent-preset']) {
  if (!surfaces.has(extra)) addSurface({id:extra.split('/').pop(),name:extra,oracle_path:'packages/bundle/web-app/cordis.patch.yml',oracle_line:''},'infrastructure')
}

// Oracle implementation metadata.
function analyzePackage(pkgPath) {
  if (!pkgPath) return {oracle_src_files:0,oracle_loc:0,export_form:'unresolved',config_schema:false,inject:'',services:'',tools:'',tool_registration_count:0,lifecycle:'',settings_ui:false,tsx:false}
  const files=walk(pkgPath,p=>p.includes('/src/')&&/\.(ts|tsx)$/.test(p))
  let all='', tsx=false
  for (const f of files) { try { all+='\n'+read(f); if(f.endsWith('.tsx')) tsx=true } catch{} }
  const loc=files.reduce((n,f)=>n+read(f).split('\n').length,0)
  const inj=[...all.matchAll(/(?:static\s+inject|export\s+const\s+inject)\s*=\s*\[([^\]]*)\]/g)].map(m=>m[1].replace(/['"\s]/g,'')).filter(Boolean).join('|')
  const services=[...new Set([...all.matchAll(/(?:ctx\.provide\(|super\(ctx,\s*)['"]([A-Za-z0-9_-]+)['"]/g)].map(m=>m[1]))].sort().join(';')
  const literalToolNames=[...all.matchAll(/defineTool\(\{[\s\S]{0,1600}?name:\s*['"]([A-Za-z0-9_-]+)['"]/g)].map(m=>m[1])
  const constantToolNames=[...all.matchAll(/defineTool\(\{[\s\S]{0,1600}?name:\s*([A-Z][A-Z0-9_]+)/g)].map(m=>{
    const hit=all.match(new RegExp(`${m[1]}\\s*=\\s*['"]([A-Za-z0-9_-]+)['"]`))
    return hit?hit[1]:`dynamic:${m[1]}`
  })
  const configuredToolNames=[...all.matchAll(/defineTool\(\{[\s\S]{0,1600}?name:\s*toolName/g)].map(()=>{
    const hit=all.match(/toolName:\s*z\.string\(\)\.default\(['"]([A-Za-z0-9_-]+)['"]\)/)||all.match(/toolName\s*=\s*config\.toolName\s*\?\?\s*['"]([A-Za-z0-9_-]+)['"]/)
    return hit?`dynamic-default:${hit[1]}`:'dynamic:toolName'
  })
  const toolNames=[...new Set([...literalToolNames,...constantToolNames,...configuredToolNames])].sort()
  const lifecycle=[all.includes('[Service.init]')?'init':'',all.includes('[Service.dispose]')?'dispose':'',all.includes('ctx.effect')?'effect':'',all.includes('ctx.on(')?'events':''].filter(Boolean).join(';')
  const exportForm=all.includes('export default class')?'service-class':all.includes('export function apply')?'function-plugin':all.includes('async function apply')?'function-plugin':all.includes('export default')?'default-export':'unknown'
  return {oracle_src_files:files.length,oracle_loc:loc,export_form:exportForm,config_schema:/(?:static\s+Config|export\s+const\s+Config)\s*=/.test(all),inject:inj,services,tools:toolNames.join(';'),tool_registration_count:(all.match(/ctx\.tools\.register/g)||[]).length,lifecycle,settings_ui:/ui-settings|configForms|settings\.|settings\)/.test(all)||pkgPath.includes('/client/ui-'),tsx}
}

// Rust target implementation metrics.
function inspectRust(rec) {
  if (!rec) return {ownership_status:'unmapped',rust_coverage_status:'unmapped',rust_scopes_total:0,rust_scopes_present:0,rust_scopes_placeholder:0,rust_scopes_missing:0,rust_loc:0,rust_rs_files:0,rust_evidence:'no lanes/manifest ownership row'}
  let present=0, missing=0, placeholder=0, partial=0, loc=0, filesN=0; const bits=[]
  for (const [scope,srcFiles] of rec.units) {
    const abs=path.join(R,scope)
    const rs=walk(abs,p=>p.endsWith('.rs'))
    const rsLoc=rs.reduce((n,f)=>n+read(f).split('\n').length,0)
    const ph=rs.filter(f=>read(f).includes('Replace this placeholder')).length
    filesN+=rs.length; loc+=rsLoc
    if (!exists(abs)) { missing++; bits.push(`${scope}:missing`); continue }
    present++
    if (rs.length===0 || rsLoc<15 || (ph>0 && ph===rs.length)) { placeholder++; bits.push(`${scope}:placeholder(${rs.length}rs/${rsLoc}loc)`) }
    else if (ph>0) { partial++; bits.push(`${scope}:partial-placeholder(${ph}/${rs.length}rs)`) }
    else bits.push(`${scope}:present(${rsLoc}loc)`)
  }
  const total=rec.units.size
  let status='present-static'
  if (total===0) status='unmapped'
  else if (missing===total) status='missing'
  else if (placeholder+missing===total) status='placeholder'
  else if (missing||placeholder||partial) status='partial'
  return {ownership_status:'mapped',rust_coverage_status:status,rust_scopes_total:total,rust_scopes_present:present,rust_scopes_placeholder:placeholder,rust_scopes_missing:missing,rust_loc:loc,rust_rs_files:filesN,rust_evidence:bits.join(' | ')}
}
// Exact runtime native registration evidence: production registration call sites, not unit tests.
const rustAll=walk(path.join(R,'rust'),p=>p.endsWith('.rs')).filter(p=>!p.includes('/tests/'))
const rustText=rustAll.map(p=>({p,text:read(p)}))

const pluginMatrix=[]
for (const s of surfaces.values()) {
  const pkg=s.package_name?pkgByName.get(s.package_name):null
  const source=pkg?rel(pkg.path):''
  const meta=analyzePackage(pkg?.path)
  const own=ownershipBySource.get(source)
  const rust=inspectRust(own)
  const lm=laneMeta.get(source)||{}
  const registrationHits=rustText.filter(({p,text})=>(p.includes('/crates/boot/')||p.includes('/crates/bundle/')||p.includes('/rust/apps/')) && text.includes(`\"${s.spec}\"`) && /register(?:_default)?\(/.test(text)).map(({p})=>rel(p,R))
  const registrationWired=s.spec==='@deepseek-ai/dsh-web-app/startup'
  const presets=[...new Set(s.occurrences.filter(o=>o.preset).map(o=>o.preset))].sort()
  const bundles=[...new Set(s.occurrences.filter(o=>o.bundle&&!o.preset).map(o=>o.bundle))].sort()
  const first=s.occurrences[0]
  const ts2rust=meta.tsx||source.startsWith('packages/client/')?'high-ui-jsx':meta.oracle_src_files>0?'high-behavior-ts':'low-config-only'
  pluginMatrix.push({
    surface_type:'plugin_implementation',surface:s.spec,package_name:s.package_name,subpath:s.subpath,source_package:source,lane:own?.lane||lm.lane||'unmapped',support_lane:own?.support?.support_lane||'',crate:own?.crate||lm.crate||'',target:own?.target||lm.target||'',target_scopes:own?[...own.units.keys()].join(';'):lm.declared_target_scope||'',owner_lane:own?.lane||lm.lane||'unmapped',
    oracle_path:first.oracle_path||'',oracle_line:first.oracle_line||'',oracle_evidence:`${first.oracle_path}${first.oracle_line?':'+first.oracle_line:''} row id=${first.id} name=${s.spec}`,
    bundles:bundles.join(';'),presets:presets.join(';'),occurrence_count:s.occurrences.length,row_ids:[...s.ids].sort().join(';'),
    plugin_export_form:meta.export_form,config_schema:meta.config_schema,inject:meta.inject,services_provided:meta.services,tools_contributed:meta.tools,tool_registration_count:meta.tool_registration_count,lifecycle_markers:meta.lifecycle,settings_ui_exposure:meta.settings_ui,oracle_src_files:meta.oracle_src_files,oracle_loc:meta.oracle_loc,tsx:meta.tsx,ts2rust_relevance:ts2rust,
    ...rust,runtime_native_registration:registrationHits.length>0,runtime_registration_wired:registrationWired,runtime_registration_evidence:registrationHits.join(';'),parity_status:rust.rust_coverage_status==='present-static'?'implemented-static-unverified':'defect-'+rust.rust_coverage_status
  })
}
pluginMatrix.sort((a,b)=>a.surface.localeCompare(b.surface))

// Preset matrix rows inherit implementation coverage of their direct infrastructure and composition.
for (const pr of presetRows) {
  const comp=presetPluginRows.filter(x=>x.preset===pr.preset)
  const names=[...new Set(comp.map(x=>x.name).filter(x=>x&&x!=='cordis:group'))]
  const cover=names.map(n=>pluginMatrix.find(p=>p.surface===n)).filter(Boolean)
  const bad=cover.filter(x=>x.rust_coverage_status!=='present-static')
  pluginMatrix.unshift({surface_type:'agent_preset',surface:pr.preset,package_name:'@deepseek-ai/dsh-agent-preset',subpath:'',source_package:'packages/preset/agent-preset',lane:ownershipBySource.get('packages/preset/agent-preset')?.lane||'unmapped',support_lane:ownershipBySource.get('packages/preset/agent-preset')?.support?.support_lane||'',crate:ownershipBySource.get('packages/preset/agent-preset')?.crate||'',target:ownershipBySource.get('packages/preset/agent-preset')?.target||'',target_scopes:ownershipBySource.get('packages/preset/agent-preset')?[...ownershipBySource.get('packages/preset/agent-preset').units.keys()].join(';'):'',owner_lane:ownershipBySource.get('packages/preset/agent-preset')?.lane||'unmapped',oracle_path:pr.oracle_path,oracle_line:pr.oracle_line,oracle_evidence:`${pr.oracle_path}:${pr.oracle_line} preset ${pr.preset}; ${pr.plugin_rows} flattened rows; order ${pr.order}`,bundles:pr.bundle,presets:pr.preset,occurrence_count:1,row_ids:pr.id,plugin_export_form:'declarative-row',config_schema:true,inject:'agentPresets',services_provided:'',tools_contributed:[...new Set(cover.flatMap(x=>x.tools_contributed?x.tools_contributed.split(';'):[]))].join(';'),tool_registration_count:0,lifecycle_markers:'register;retained-revision;select;compose',settings_ui_exposure:true,oracle_src_files:0,oracle_loc:0,tsx:false,ts2rust_relevance:'high-behavior-ts',ownership_status:'mapped',rust_coverage_status:bad.length?'partial':'present-static',rust_scopes_total:0,rust_scopes_present:0,rust_scopes_placeholder:0,rust_scopes_missing:0,rust_loc:0,rust_rs_files:0,rust_evidence:bad.length?`${bad.length}/${cover.length} referenced plugin packages not fully present`:'all referenced plugin packages statically present',runtime_native_registration:false,runtime_registration_wired:false,runtime_registration_evidence:'',parity_status:bad.length?'defect-partial':'implemented-static-unverified',composition_plugin_count:comp.length,composition_unique_plugins:names.length,composition_rows:comp.map(x=>x.id).join(';')})
}

// Ownership map: file-level for relevant packages.
const ownershipRows=[]
for (const s of pluginMatrix) {
  const source=s.source_package
  if (!source || ownershipRows.some(x=>x.source_package===source)) continue
  const rec=ownershipBySource.get(source)
  if (!rec) { ownershipRows.push({source_package:source,lane:'unmapped',crate:'',target:'',target_scope:'',source_files:[],support_lane:''}); continue }
  for (const [scope,files] of rec.units) ownershipRows.push({source_package:source,lane:rec.lane,crate:rec.crate,target:rec.target,target_scope:scope,source_files:files,support_lane:rec.support?.support_lane||''})
}

// Manual integration defects also inspect infrastructure that is not itself a built-in row.
for (const source of ['packages/boot/app-boot','packages/core/system-prompt']) {
  if (ownershipRows.some(x=>x.source_package===source)) continue
  const rec=ownershipBySource.get(source)
  if (!rec) continue
  for (const [scope,files] of rec.units) ownershipRows.push({source_package:source,lane:rec.lane,crate:rec.crate,target:rec.target,target_scope:scope,source_files:files,support_lane:rec.support?.support_lane||''})
}

// Defects for missing/placeholder units in every inventoried plugin package.
const defects=[]
let n=0
function defect(d){ defects.push({id:`PARITY-AP-${String(++n).padStart(3,'0')}`,...d}) }
for (const row of pluginMatrix.filter(x=>x.surface_type==='plugin_implementation')) {
  if (!row.ownership_status || row.ownership_status==='unmapped') {
    defect({severity:'high',surface:row.surface,category:'missing',oracle_path:row.oracle_path,oracle_evidence:row.oracle_evidence,rust_path:'',rust_evidence:'no ownership mapping in rust/migration/manifest.json or lanes.json',crate:'',target_scope:'',unit:'',owner_lane:'unmapped',expected_behavior:'Every shipped built-in plugin has migration ownership and a Rust implementation or an explicitly maintained vendored exemption.',validation_oracle:'Resolve row package through ownership manifest; compare oracle plugin activation/config/tools with native behavior.',placeholder:false,missing:true,divergent:false})
    continue
  }
  for (const bit of row.rust_evidence.split(' | ').filter(Boolean)) {
    if (!bit.includes(':missing')&&!bit.includes(':placeholder')) continue
    const [scope,status]=bit.split(':')
    defect({severity:row.surface.includes('agent-preset')?'critical':'high',surface:row.surface,category:status.startsWith('missing')?'missing':'placeholder',oracle_path:row.oracle_path,oracle_evidence:row.oracle_evidence+`; oracle implementation ${row.oracle_loc} LOC/${row.oracle_src_files} files`,rust_path:scope,rust_evidence:bit,crate:row.crate,target_scope:scope,unit:path.basename(scope),owner_lane:row.owner_lane,expected_behavior:`Native implementation of ${row.package_name}${row.subpath} must preserve oracle plugin registration, injection (${row.inject||'none'}), config schema=${row.config_schema}, lifecycle (${row.lifecycle||'plain apply'}), services (${row.services_provided||'none'}), and tools (${row.tools_contributed||'none discovered'}).`,validation_oracle:`Boot composed profile/preset containing row ids ${row.row_ids}; assert activation, disable conditions, service/tool registration and model/user-visible behavior against packages oracle tests.`,placeholder:status.startsWith('placeholder'),missing:status.startsWith('missing'),divergent:false})
  }
}
// Manual integration/divergence defects found by direct inspection.
const manual=[
{severity:'critical',surface:'preset runtime mounting',category:'missing',oracle_path:'packages/preset/agent-preset-registry/src/mount.ts',oracle_evidence:'packages/preset/agent-preset-registry/src/index.ts:118-137 eagerly mounts a preset into a scoped Loader tree; mount.ts owns child activation/audit',rust_path:'rust/crates/boot/app-boot/src/units/u093a/presets.rs',rust_evidence:'Both mounting seams are unimplemented in production: PresetMounter/MountedPreset implementations occur only in the presets.rs:70-98 unit test, and the newer PresetMountDriver in agent-preset-registry/registry.rs:95-101 likewise has only test StaticDriver implementations; register_presets itself is never called outside that test',crate:'dsh-boot-app-boot + dsh-preset-agent-preset-registry',target_scope:'rust/crates/boot/app-boot/src/units/u093a; rust/crates/preset/agent-preset-registry/src/units/u103b',unit:'u093a/u103b',owner_lane:'plugin-apps-shell',expected_behavior:'Production agent runtime mounts each declared preset composition in an isolated scope, audits rows, binds Agents to retained revisions, and collects revisions after the last user.',validation_oracle:'Boot web profile, list standard/ptc/minimal/cordis without broken state, create sessions in each preset, verify child rows activate and disposal retains/removes revisions exactly as oracle registry/session/mount tests.',placeholder:false,missing:true,divergent:false},
{severity:'critical',surface:'agent preset remote API and blank-session selection',category:'missing',oracle_path:'packages/preset/agent-preset-registry/src/index.ts',oracle_evidence:'oracle @Remote list/read/select at index.ts:209-245 and 363-382; select enforces blank sessions, recomposes, appends agent-preset/selected and serializes switches',rust_path:'rust/crates/preset/agent-preset-registry/src/units/u103b/registry.rs',rust_evidence:'The integrated u103b now has a substantial pure state machine (registry.rs remote_list/read_document/assert_selection_unlocked/composition_inventory), but rg finds no production construction or Remote endpoint wiring; select/recompose/composeFrom/acquireScope/serviceFor and the session-append operation are still absent',crate:'dsh-preset-agent-preset-registry',target_scope:'rust/crates/preset/agent-preset-registry/src/units/u103b',unit:'u103b',owner_lane:'plugin-apps-shell',expected_behavior:'The client seat, Settings section and remote consumers can list/read/select presets with exact RemoteError discriminants and durable selection semantics.',validation_oracle:'Run oracle agent-preset-registry registry/session/mount/tool-executor tests and client ui-agent-preset tests against native Host wire; verify agent-preset/locked and not-found payloads.',placeholder:false,missing:true,divergent:true},
{severity:'critical',surface:'agent preset session projection/settings integration',category:'missing',oracle_path:'packages/preset/agent-preset-registry/src/index.ts',oracle_evidence:'oracle init registers agentPresetProjectionDefinition, disables automatic Settings registration, forwards session event, and recompose emits tools/change (index.ts:71-77,349-353)',rust_path:'rust/crates/preset/agent-preset-registry/src/units/u103b/types.rs',rust_evidence:'Integrated types.rs now provides pure projection_init/projection_apply helpers, but rg finds no production use; there is still no sessionProjections registration, settings configure/volatile binding, event forwarding, recomposition, or tools/change integration',crate:'dsh-preset-agent-preset-registry',target_scope:'rust/crates/preset/agent-preset-registry/src/units/u103b',unit:'u103b',owner_lane:'plugin-apps-shell',expected_behavior:'Preset selection is durable per session, cold transcript reads use the projection, Settings default is deployment-owned, and tool catalogs refresh after recomposition.',validation_oracle:'Replay a session containing agent-preset/selected; verify presetForSession, restart projection state, settings behavior and tool catalog refresh.',placeholder:false,missing:true,divergent:true},
{severity:'critical',surface:'persona system-prompt integration',category:'missing',oracle_path:'packages/preset/persona/src/index.ts',oracle_evidence:'oracle persona registers prefix/suffix through the real ctx.systemPrompt service and can suppress runtime context',rust_path:'rust/crates/preset/persona/src/units/u103b/mod.rs',rust_evidence:'Rust persona expects a local PromptService wrapper trait at lines 43-46, but rg finds no production impl PromptRegistry or PromptService construction anywhere in rust/crates or rust/apps',crate:'dsh-preset-persona',target_scope:'rust/crates/preset/persona/src/units/u103b',unit:'u103b',owner_lane:'plugin-apps-shell',expected_behavior:'Every preset persona contributes exact prompt sections through the production systemPrompt service, including complete replacement and runtime-context suppression.',validation_oracle:'Activate minimal/standard presets and inspect the model-visible system prompt; compare oracle persona tests and prompt snapshots.',placeholder:false,missing:true,divergent:true},
{severity:'critical',surface:'profile plugin/bundle resolution',category:'placeholder',oracle_path:'packages/boot/app-boot/src/profile-resolution/resolver.ts',oracle_evidence:'oracle resolver.ts is 1072 LOC and profile-resolution/service.ts 148 LOC; profile.ts/profile-plugins.ts own bundle activation, dependencies and enablement',rust_path:'rust/crates/boot/app-boot/src/units/u093d/mod.rs',rust_evidence:'u093d/mod.rs line 3 literally says "Replace this placeholder with the Rust implementation owned by this unit." Integrated u093a now contains substantial profile/patch composition code, but the owned u093d resolver files remain unimplemented or unaccountably consolidated',crate:'dsh-boot-app-boot',target_scope:'rust/crates/boot/app-boot/src/units/u093d',unit:'u093d',owner_lane:'plugin-apps-shell',expected_behavior:'Profile package dependencies, official/user bundles, include files, patches and module specifiers resolve exactly as the oracle loader, making built-in rows loadable.',validation_oracle:'init/compose/boot web, desktop, headless, sdk and acp profiles; compare active row order, warnings, disabled behavior and required-entry failures with oracle startup tests.',placeholder:true,missing:false,divergent:false},
{severity:'critical',surface:'profile/plugin enablement and metadata inventory',category:'placeholder',oracle_path:'packages/boot/app-boot/src/profile-plugins.ts',oracle_evidence:'oracle profile-plugins.ts:65-133 inventories dependencies and reconciles bundle activation after package-manager operations',rust_path:'rust/crates/boot/app-boot/src/units/u093b/mod.rs',rust_evidence:'u093b/mod.rs line 3 literally says "Replace this placeholder with the Rust implementation owned by this unit." Integrated u093a/profile_plugins.rs implements part of the oracle surface, making this an ownership/consolidation mismatch as well as a placeholder defect',crate:'dsh-boot-app-boot',target_scope:'rust/crates/boot/app-boot/src/units/u093b',unit:'u093b',owner_lane:'plugin-apps-shell',expected_behavior:'Installed plugin packages appear with versions/bundle/enablement, newly added bundles activate subject to platform constraints, and removals disable cleanly.',validation_oracle:'Exercise dsh plugin add/remove/list flows and compare manifest writes, platform denial and ordinary dependency warnings with oracle tests.',placeholder:true,missing:false,divergent:false},
{severity:'high',surface:'configuration schema/metadata projection',category:'placeholder',oracle_path:'packages/boot/app-boot/src/config-schema/projector.ts',oracle_evidence:'oracle config-schema collect/document/projector/native files total 1094 LOC and drive plugin config metadata/forms',rust_path:'rust/crates/boot/app-boot/src/units/u093c/mod.rs',rust_evidence:'u093c/mod.rs line 3 literally says "Replace this placeholder with the Rust implementation owned by this unit."',crate:'dsh-boot-app-boot',target_scope:'rust/crates/boot/app-boot/src/units/u093c',unit:'u093c',owner_lane:'plugin-apps-shell',expected_behavior:'Config schemas and plugin metadata project into settings/config forms for built-in and preset child plugins.',validation_oracle:'Run --dump-config-schema and Settings config-form reads; compare schema JSON, volatile fields and error paths against oracle.',placeholder:true,missing:false,divergent:false},
{severity:'critical',surface:'agent preset GPUI/settings UI integration',category:'missing',oracle_path:'packages/client/ui-agent-preset/src/client/index.ts',oracle_evidence:'oracle client plugin wires the hero/seat control, session-header label, Create-plugin menu item, Preset guide, and Settings > Agent presets section; web bundle exposes it at packages/bundle/web-app/cordis.patch.yml:496-500',rust_path:'rust/apps/dsh-gpui/src/main.rs; rust/apps/dsh-gpui/Cargo.toml',rust_evidence:'dsh-gpui main.rs:41-52 keeps only sidebar/composer/message demo state; Cargo.toml:12-16 depends only on ui-prelude, gpui, host and tokio. rg finds no AgentPreset reference in rust/apps',crate:'dsh-client-ui-agent-preset / dsh-gpui',target_scope:'rust/crates/client/ui-agent-preset/src/units/u154a; rust/crates/client/ui-agent-preset/src/units/u154b',unit:'u154a/u154b',owner_lane:'ui-settings-workspace',expected_behavior:'Users can see current preset, switch blank sessions, open the guide/composition, create custom presets, and choose the default in Settings with oracle copy/analytics/error behavior.',validation_oracle:'Launch native GPUI shell and run oracle ui-agent-preset interaction matrix: roster load, broken/unavailable states, locked refusal, guide document rendering, settings write, analytics and locale switching.',placeholder:false,missing:true,divergent:false},
{severity:'high',surface:'built-in plugin native registration',category:'missing',oracle_path:'packages/bundle/base/cordis.patch.yml',oracle_evidence:'base patch alone declares 101 rows; web patch declares 110 rows; inventory found 230 unique row specifiers including subpath exports',rust_path:'rust/crates/boot/app-boot/src/units/u093a/presets.rs; rust/crates/bundle/web-app/src/units/u099c/startup.rs',rust_evidence:'factory registration code exists only for @deepseek-ai/dsh-agent-preset-registry, @deepseek-ai/dsh-agent-preset, @deepseek-ai/dsh-persona and web startup; no other exact built-in row names occur in registration code. Worse, register_presets has no production caller, so even the three preset factories are currently unwired',crate:'dsh-boot-app-boot',target_scope:'rust/crates/boot/app-boot/src/units/u093a',unit:'u093a',owner_lane:'plugin-apps-shell',expected_behavior:'Either every built-in row has a native factory or an explicitly admitted production legacy resolver; neither optional behavior may silently skip required rows.',validation_oracle:'Boot each shipped profile with no legacy TS fallback and diff Booted.active/warnings against oracle active compositions; every required built-in row must activate.',placeholder:false,missing:true,divergent:false},
{severity:'high',surface:'conditional composition expressions',category:'divergent-risk',oracle_path:'packages/bundle/base/cordis.patch.yml',oracle_evidence:'base/preset patches use !!js for disabled conditions, profileContext, platform switching, dshHomePath, env-driven model/sandbox configuration and skill paths',rust_path:'rust/crates/cordis/src/js_bridge/node_worker.rs; rust/apps',rust_evidence:'NodeJsBridge exists but rg finds no production instantiation outside tests; production launch integration absent, so these expressions cannot currently evaluate in a shipped native boot',crate:'dsh-cordis / dsh-boot-app-boot',target_scope:'rust/crates/cordis/src/js_bridge; rust/crates/boot/app-boot/src/units/u093a',unit:'js_bridge/u093a',owner_lane:'plugin-apps-shell',expected_behavior:'Entry-level disabled and config interpolation obey oracle JavaScript truthiness/scoping exactly, or every expression is deliberately converted with tested native semantics.',validation_oracle:'Matrix profileContext present/absent, win32/non-win32, env combinations; compare active rows and interpolated config against oracle.',placeholder:false,missing:true,divergent:true}
]
for (const d of manual) defect(d)

// Add row-level composition surfaces so conditional enable/disable, grouping, and exact row
// evidence are visible without losing the per-plugin rollups above.
const bySpec=new Map(pluginMatrix.filter(x=>x.surface_type==='plugin_implementation').map(x=>[x.surface,x]))
function rowSurface(r, type) {
  const impl=bySpec.get(r.name)
  const base=impl||{package_name:'',subpath:'',source_package:'',lane:'not-applicable',support_lane:'',crate:'',target:'',target_scopes:'',owner_lane:'not-applicable',plugin_export_form:'cordis-group',config_schema:false,inject:'',services_provided:'',tools_contributed:'',tool_registration_count:0,lifecycle_markers:'composition-group',settings_ui_exposure:false,oracle_src_files:0,oracle_loc:0,tsx:false,ts2rust_relevance:'low-config-only',ownership_status:'not-applicable',rust_coverage_status:r.name==='cordis:group'?'not-applicable-group':'unmapped',rust_scopes_total:0,rust_scopes_present:0,rust_scopes_placeholder:0,rust_scopes_missing:0,rust_loc:0,rust_rs_files:0,rust_evidence:r.name==='cordis:group'?'structural Cordis group; children carry implementation coverage':'no implementation row',runtime_native_registration:false,runtime_registration_wired:false,runtime_registration_evidence:'',parity_status:r.name==='cordis:group'?'structural':'defect-unmapped'}
  return {...base,surface_type:type,surface:`${r.preset||r.bundle}:${r.id}`,oracle_path:r.oracle_path,oracle_line:r.oracle_line,oracle_evidence:`${r.oracle_path}${r.oracle_line?':'+r.oracle_line:''} row id=${r.id} name=${r.name}${r.disabled?' disabled='+r.disabled:''}`,bundles:r.bundle||'',presets:r.preset||'',occurrence_count:1,row_ids:r.id,disabled:r.disabled||'',conditional_disabled:!!r.conditional_disabled,group:!!r.group,isolate:r.isolate||'',composition_path:r.composition_path||'',config_summary:r.config_summary||''}
}
pluginMatrix.push(...presetPluginRows.map(r=>rowSurface(r,'preset_plugin_row')))
pluginMatrix.push(...bundleRows.map(r=>rowSurface(r,'bundle_plugin_row')))

// Matrix CSV: include presets and plugin implementations. Use flat scalar projection.
const matrixCols=['surface_type','surface','disabled','conditional_disabled','group','isolate','composition_path','config_summary','package_name','subpath','source_package','lane','support_lane','crate','target','target_scopes','oracle_path','oracle_line','oracle_evidence','bundles','presets','occurrence_count','row_ids','plugin_export_form','config_schema','inject','services_provided','tools_contributed','tool_registration_count','lifecycle_markers','settings_ui_exposure','oracle_src_files','oracle_loc','tsx','ts2rust_relevance','ownership_status','rust_coverage_status','rust_scopes_total','rust_scopes_present','rust_scopes_placeholder','rust_scopes_missing','rust_loc','rust_rs_files','rust_evidence','runtime_native_registration','runtime_registration_wired','runtime_registration_evidence','parity_status','composition_plugin_count','composition_unique_plugins','composition_rows']
const csv=matrixCols.join(',')+'\n'+pluginMatrix.map(r=>matrixCols.map(c=>csvq(r[c])).join(',')).join('\n')+'\n'
fs.writeFileSync(path.join(OUT,'parity-matrix.csv'),csv)
fs.writeFileSync(path.join(OUT,'parity-matrix.json'),JSON.stringify(pluginMatrix,null,2))
fs.writeFileSync(path.join(OUT,'parity-defects.json'),JSON.stringify(defects,null,2))
fs.writeFileSync(path.join(OUT,'ownership-map.json'),JSON.stringify({generated_from:['rust/migration/lanes.json','rust/migration/manifest.json','rust/migration/shared-support-assignments.json'],rows:ownershipRows},null,2))
fs.writeFileSync(path.join(OUT,'oracle-preset-inventory.json'),JSON.stringify({presets:presetRows,preset_plugin_rows:presetPluginRows,bundle_rows:bundleRows},null,2))

const plugins=pluginMatrix.filter(x=>x.surface_type==='plugin_implementation')
const counts={
 presets:presetRows.length,
 preset_plugin_rows:presetPluginRows.length,
 bundle_rows:bundleRows.length,
 unique_plugin_surfaces:plugins.length,
 unique_plugin_packages:new Set(plugins.map(x=>x.package_name)).size,
 ownership_mapped:plugins.filter(x=>x.ownership_status==='mapped').length,
 ownership_unmapped:plugins.filter(x=>x.ownership_status!=='mapped').length,
 present_static:plugins.filter(x=>x.rust_coverage_status==='present-static').length,
 partial:plugins.filter(x=>x.rust_coverage_status==='partial').length,
 placeholder:plugins.filter(x=>x.rust_coverage_status==='placeholder').length,
 missing:plugins.filter(x=>x.rust_coverage_status==='missing').length,
 unmapped:plugins.filter(x=>x.rust_coverage_status==='unmapped').length,
 runtime_native_registered:plugins.filter(x=>x.runtime_native_registration).length,
 defect_rows:defects.length,
 placeholder_or_missing_unit_defects:defects.filter(x=>x.placeholder||x.missing).length
}
fs.writeFileSync(path.join(OUT,'counts.json'),JSON.stringify(counts,null,2))
console.log(JSON.stringify(counts,null,2))
