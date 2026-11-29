// Mechanical oracle-vs-Rust text-search comparison for the slash catalog lane.
// Oracle side follows packages/util/text-search/src/index.ts using the oracle's fuzzysort.
// Rust side follows rust/crates/util/text-search/src/units/u078a/mod.rs for ASCII inputs.
const fuzzysort = require('/Users/devin/repos/deepseek-harness/packages/util/text-search/node_modules/fuzzysort')

const WORD_CHAR = /[\p{L}\p{N}]/u
const UPPER = /\p{Lu}/u
const LOWER = /\p{Ll}/u
function codePointAt(text, index) { return String.fromCodePoint(text.codePointAt(index)) }
function wordStart(text, index) {
  if (index === 0) return true
  const char = codePointAt(text, index)
  const previous = codePointBefore(text, index)
  return !WORD_CHAR.test(previous) || (UPPER.test(char) && LOWER.test(previous))
}
function codePointBefore(text, index) {
  const low = text.charCodeAt(index - 1)
  const start = low >= 0xdc00 && low <= 0xdfff && index >= 2 ? index - 2 : index - 1
  return codePointAt(text, start)
}
function strip(s) { return s }
function fold(s) { return s.toLowerCase() }
function inOrderJs(term, text) { let at=0; for (const ch of term) { at=text.indexOf(ch,at); if(at===-1) return false; at+=ch.length } return true }
function oracleFuzzyNameScore(term, name) {
  if (!inOrderJs(term.folded, name.folded)) return undefined
  const starts=[]; let index=0; for (const ch of name.stripped) { if(wordStart(name.stripped,index)) starts.push(index); index+=ch.length }
  const first=codePointAt(term.stripped,0).toLowerCase()
  let best
  for (const start of starts) {
    if (codePointAt(name.stripped,start).toLowerCase()!==first) continue
    const result=fuzzysort.single(term.stripped, fuzzysort.prepare(name.stripped.slice(start)))
    if (result!==null && wordStart(name.stripped,start+result.indexes[0])) best=best===undefined?result.score:Math.max(best,result.score)
  }
  return best
}
function oracleTermScore(term,name) {
  const folded=fold(name)
  const at=folded.indexOf(term.folded)
  if (at===0) return 4
  if (at>0) return 3
  const score=oracleFuzzyNameScore(term,{stripped:name,folded})
  return score===undefined?undefined:2+Math.min(score,.99)
}
function oracleRank(names,query) {
  const terms=query.split(/\s+/).filter(Boolean).map(s=>({stripped:s,folded:fold(s)}))
  return names.map((name,index)=>{
    let score=0
    for(const term of terms){ const hit=oracleTermScore(term,name); if(hit===undefined)return null; score+=hit }
    return {name,index,score}
  }).filter(Boolean).sort((a,b)=>b.score-a.score||a.index-b.index).map(x=>x.name)
}

// Rust port, ASCII only.
function rustIsWordChar(c){return /[A-Za-z0-9]/.test(c)}
function rustWordStart(chars,index){
  if(index===0)return true
  const c=chars[index], previous=chars[index-1]
  return !rustIsWordChar(previous)||(c>= 'A'&&c<='Z'&&previous>='a'&&previous<='z')
}
function rustInOrder(term,text){let at=0;for(const c of term){let found=false;while(at<text.length){if(text[at]===c){found=true;at++;break}at++}if(!found)return false}return true}
function rustAlignmentScore(term,target,targetStripped){
  const NEG=-1e100
  let previous=Array(target.length+1).fill(NEG)
  for(let ti=0;ti<target.length;ti++) if(target[ti]===term[0]) {
    let score=1
    if(rustWordStart(targetStripped,ti))score+=2
    previous[ti+1]=score
  }
  for(let termIndex=1;termIndex<term.length;termIndex++){
    const qc=term[termIndex]
    const current=Array(target.length+1).fill(NEG)
    let bestBefore=NEG
    for(let ti=0;ti<target.length;ti++){
      bestBefore=Math.max(bestBefore,previous[ti])
      if(target[ti]!==qc||bestBefore<=NEG/2)continue
      let score=bestBefore+1
      if(previous[ti]>NEG/2)score+=2
      if(rustWordStart(targetStripped,ti))score+=1.5
      const gap=Math.max(0,ti-termIndex)
      score-=gap*.025
      current[ti+1]=score
    }
    previous=current
  }
  const best=previous.reduce((a,b)=>Math.max(a,b),NEG)
  return best<=NEG/2?undefined:Math.min(best/(best+20),.99)
}
function rustFuzzyNameScore(term,name){
  const termFolded=[...term.folded], nameFolded=[...name.toLowerCase()]
  if(!rustInOrder(termFolded,nameFolded))return undefined
  const strippedChars=[...name], foldedChars=[...name.toLowerCase()]
  const first=termFolded[0]
  let best
  const starts=[...strippedChars.keys()].filter(i=>rustWordStart(strippedChars,i))
  for(const start of starts){
    if(foldedChars[start]!==first)continue
    const score=rustAlignmentScore(termFolded,foldedChars.slice(start),strippedChars.slice(start))
    if(score!==undefined)best=best===undefined?score:Math.max(best,score)
  }
  return best
}
function rustTermScore(term,name){
  const folded=name.toLowerCase()
  if(folded.startsWith(term.folded))return 4
  if(folded.includes(term.folded))return 3
  const score=rustFuzzyNameScore(term,name)
  return score===undefined?undefined:2+Math.min(score,.99)
}
function rustRank(names,query){
  const terms=query.split(/\s+/).filter(Boolean).map(s=>({stripped:s,folded:fold(s)}))
  return names.map((name,index)=>{
    let score=0
    for(const term of terms){ const hit=rustTermScore(term,name); if(hit===undefined)return null; score+=hit }
    return {name,index,score}
  }).filter(Boolean).sort((a,b)=>b.score-a.score||a.index-b.index).map(x=>x.name)
}

const seedNames=['goal','plan','feedback','compact','permission','model','export','deploy','apply-patch','plugin-manager','context','project-plan','plain-text','approval','prompt-library','portfolio','xylophone','deepseek-flash','refactor-build','big-model','model-list','mxoxdxexl']
const queries=['pl','cmpct','cpt','mdl','gol','fdbk','expt','pmssn','pml','apl','prt','model','paste composer','rbp','sflsh']
const mismatches=[]
for(const query of queries){
  const a=oracleRank(seedNames,query), b=rustRank(seedNames,query)
  if(JSON.stringify(a)!==JSON.stringify(b)) mismatches.push({query,oracle:a,rust:b})
}
// Deterministic pseudo-random ASCII command names; find a minimal behavioral difference.
const alphabet='abcdefghijklmnopqrstuvwxyz'
let seed=42
function rnd(n){seed=(seed*1103515245+12345)%2147483648;return seed% n}
const randomNames=[]
for(let i=0;i<160;i++){
  const parts=[]
  const pc=1+rnd(3)
  for(let p=0;p<pc;p++){let s='';const len=2+rnd(7);for(let j=0;j<len;j++)s+=alphabet[rnd(26)];parts.push(s)}
  randomNames.push(parts.join('-'))
}
for(const nameSet of [randomNames]){
  for(const a of alphabet)for(const b of alphabet)for(const c of alphabet){
    const q=a+b+c
    const x=oracleRank(nameSet,q),y=rustRank(nameSet,q)
    if(JSON.stringify(x)!==JSON.stringify(y))mismatches.push({query:q,oracle:x,rust:y,random:true,names:nameSet.filter(n=>x.includes(n)||y.includes(n))})
    if(mismatches.length>=8)break
  }
}
console.log(JSON.stringify({seedNames,queries,mismatches:mismatches.slice(0,8),mismatchCount:mismatches.length},null,2))
