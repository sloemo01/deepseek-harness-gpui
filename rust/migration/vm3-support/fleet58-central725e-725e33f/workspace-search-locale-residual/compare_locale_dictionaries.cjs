#!/usr/bin/env node
// Mechanical exact-candidate sidebarFiles dictionary comparison against the TS oracle.
const fs=require('fs');
const ts=require('/Users/devin/repos/deepseek-harness/node_modules/.pnpm/typescript@6.0.3/node_modules/typescript/lib/typescript.js');
const oraclePath='/Users/devin/repos/deepseek-harness/packages/client/ui-sidebar-files/src/client/locales.ts';
const rustPath='/tmp/dsh58-wsl-src/candidate/rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs';
const src=fs.readFileSync(oraclePath,'utf8');
const js=ts.transpileModule(src,{compilerOptions:{module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022}}).outputText;
const mod={exports:{}}; new Function('exports','module','require',js)(mod.exports,mod,require);
const oracle=mod.exports;
const rust=fs.readFileSync(rustPath,'utf8');
function decodeRustString(s){return s.replace(/\\"/g,'"').replace(/\\n/g,'\n').replace(/\\\\/g,'\\')}
function parseConst(name){
  const marker='pub const '+name.toUpperCase()+':';
  const start=rust.indexOf(marker); if(start<0) throw new Error('missing const '+name);
  const rest=rust.slice(start);
  const end=rest.indexOf('\n];'); if(end<0) throw new Error('unterminated '+name);
  const body=rest.slice(0,end);
  const out={};
  const re=/\(\s*"((?:\\"|[^"])*)"\s*,\s*"((?:\\"|[^"])*)"\s*,?\s*\)/gs;
  let m; while((m=re.exec(body))) out[decodeRustString(m[1])]=decodeRustString(m[2]);
  return out;
}
const locales=['zh','en','ja','es','fr','de','ru','pt'];
const report={oraclePath,rustPath,oracleKeysPerLocale:{},rustKeysPerLocale:{},differences:{},totals:{oracleEntries:0,rustEntries:0,missing:0,extra:0,mismatched:0},identical:true};
for(const loc of locales){
  const o=oracle[loc]; const r=parseConst(loc);
  report.oracleKeysPerLocale[loc]=Object.keys(o).length; report.rustKeysPerLocale[loc]=Object.keys(r).length;
  report.totals.oracleEntries+=Object.keys(o).length; report.totals.rustEntries+=Object.keys(r).length;
  const missing=Object.keys(o).filter(k=>!(k in r)); const extra=Object.keys(r).filter(k=>!(k in o));
  const mismatched=Object.keys(o).filter(k=>k in r&&o[k]!==r[k]).map(k=>({key:k,oracle:o[k],rust:r[k]}));
  report.totals.missing+=missing.length; report.totals.extra+=extra.length; report.totals.mismatched+=mismatched.length;
  if(missing.length||extra.length||mismatched.length){report.identical=false;report.differences[loc]={missing,extra,mismatched}}
}
console.log(JSON.stringify(report,null,2));
