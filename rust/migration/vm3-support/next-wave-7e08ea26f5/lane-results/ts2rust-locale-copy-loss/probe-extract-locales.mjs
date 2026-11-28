import fs from 'node:fs'
import path from 'node:path'
import vm from 'node:vm'
import { pathToFileURL } from 'node:url'
const root = process.argv[2]
const extractor = fs.readFileSync('/Users/devin/dsh-main-7e08/rust/crates/ui-prelude/tools/extract-locales.mjs','utf8')
const m = extractor.match(/const SOURCES = (\[[\s\S]*?\n\])\n\nfunction fail/)
if (!m) throw new Error('sources not found')
const SOURCES = vm.runInNewContext(m[1])
const LANGS = ['en','zh','ja','es','fr','de','ru','pt']
function sourceModule(mod) {
  let rel = mod.replace('/lib/types/', '/src/').replace(/\.js$/, '.ts')
  return rel
}
function exportName(prefix, lang) { return prefix + lang[0].toUpperCase() + lang.slice(1) }
function balanced(text,start,open,close){let depth=0,quote=null,escaped=false;for(let i=start;i<text.length;i++){const ch=text[i];if(quote!==null){if(escaped)escaped=false;else if(ch==='\\')escaped=true;else if(ch===quote)quote=null;continue}if(ch==="'"||ch==='"'||ch==='`')quote=ch;else if(ch===open)depth++;else if(ch===close){depth--;if(depth===0)return text.slice(start,i+1)}}throw new Error('unterminated')}
function inlineApplyDictionaries(file){const text=fs.readFileSync(file,'utf8');const marker='const dictionaries:';const at=text.indexOf(marker);if(at<0)throw new Error('marker missing');const eq=text.indexOf(' = [',at+marker.length);const arrayStart=eq+3;const literal=balanced(text,arrayStart,'[',']');const value=vm.runInNewContext(literal,Object.freeze({}),{filename:file});return Object.fromEntries(value)}
async function dictionariesFor(source){
 const file=path.join(root,'packages/client',sourceModule(source.module))
 if(source.mode==='inlineApply')return inlineApplyDictionaries(file)
 const module=await import(pathToFileURL(file).href)
 if(source.mode==='wrapper')return module.dictionaries
 const result={}
 for(const lang of LANGS){const name=source.mode==='prefix'?exportName(source.prefix,lang):lang;if(typeof module[name]!=='object'||module[name]===null)throw new Error(`${source.ns}: missing export ${name} in ${file}`);result[lang]=module[name]}
 return result
}
const rows=[];const namespaces={};const failures=[]
for(const source of SOURCES){
 try{const dicts=await dictionariesFor(source);let count=0;for(const lang of LANGS){const dict=dicts[lang];if(typeof dict!=='object'||dict===null)throw new Error(`${source.ns}: missing ${lang}`);for(const [key,message] of Object.entries(dict)){if(typeof message!=='string')throw new Error(`${source.ns}/${lang}/${key}: not string`);rows.push([source.ns,lang,key,message]);count++}}namespaces[source.ns]=count}
 catch(e){failures.push(`${source.ns}: ${e.message}`)}
}
process.stdout.write(JSON.stringify({rows,namespaces,failures})+'\n')
