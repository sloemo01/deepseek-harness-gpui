// Mechanical comparison for exact candidate 71192adb: oracle fuzzysort-backed
// scoring vs the Rust u078a dynamic-programming approximation. ASCII-only
// corpus, so Unicode normalization/casing shared by both implementations is identity+lowercase.
import fuzzysort from '/Users/devin/repos/deepseek-harness/node_modules/.pnpm/fuzzysort@4.0.2/node_modules/fuzzysort/fuzzysort.js'
import fs from 'node:fs'

const names = ['goal','plan','feedback','compact','permission','model','export','deploy','apply-patch','plugin-manager','context','project-plan','plain-text','approval','prompt-library','portfolio','xylophone','deepseek-flash','refactor-build','big-model','model-list','mxoxdxexl']
const queries = ['pl','cmpct','cpt','mdl','gol','fdbk','expt','pmssn','pml','apl','prt','model','paste composer','rbp','sflsh']
const FUZZY_PREFIX = 4.0, FUZZY_SUBSTRING = 3.0, FUZZY_SUBSEQUENCE = 2.0
const isWordChar = c => /[A-Za-z0-9]/.test(c)
function wordStart(text, index) {
  if (index === 0) return true
  return !isWordChar(text[index - 1]) || (text[index] >= 'A' && text[index] <= 'Z' && text[index - 1] >= 'a' && text[index - 1] <= 'z')
}
function inOrder(term, text) {
  let at = 0
  for (const c of term) {
    at = text.indexOf(c, at)
    if (at === -1) return false
    at += 1
  }
  return true
}
function oracleFuzzyScore(term, name) {
  const foldedTerm = term.toLowerCase(), foldedName = name.toLowerCase()
  if (!inOrder(foldedTerm, foldedName)) return undefined
  let best
  for (let start = 0; start < name.length; start++) {
    if (!wordStart(name, start)) continue
    if (name[start].toLowerCase() !== foldedTerm[0]) continue
    const result = fuzzysort.single(term, fuzzysort.prepare(name.slice(start)))
    if (result !== null && wordStart(name, start + result.indexes[0])) best = best === undefined ? result.score : Math.max(best, result.score)
  }
  return best
}
function oracleSearch(query) {
  const terms = query.trim().split(/\s+/u).map(s => ({ stripped: s, folded: s.toLowerCase() })).filter(t => t.folded)
  if (!terms.length) return names.slice()
  const ranked = []
  names.forEach((name, index) => {
    let score = 0
    for (const term of terms) {
      const folded = name.toLowerCase()
      const at = folded.indexOf(term.folded)
      let hit
      if (at === 0) hit = FUZZY_PREFIX
      else if (at > 0) hit = FUZZY_SUBSTRING
      else {
        const fuzzy = oracleFuzzyScore(term.stripped, name)
        if (fuzzy !== undefined) hit = FUZZY_SUBSEQUENCE + Math.min(fuzzy, 0.99)
      }
      if (hit === undefined) return
      score += hit
    }
    ranked.push({ index, score })
  })
  ranked.sort((a,b) => b.score-a.score || a.index-b.index)
  return ranked.map(x => names[x.index])
}
function rustAlignmentScore(term, target, strippedTarget) {
  const NEG = -1e100
  const t = [...target], q = [...term]
  let previous = Array(t.length + 1).fill(NEG)
  for (let ti = 0; ti < t.length; ti++) {
    if (t[ti] === q[0]) {
      let score = 1.0
      if (wordStart(strippedTarget, ti)) score += 2.0
      previous[ti + 1] = score
    }
  }
  for (let termIndex = 1; termIndex < q.length; termIndex++) {
    const current = Array(t.length + 1).fill(NEG)
    let bestBefore = NEG
    for (let ti = 0; ti < t.length; ti++) {
      bestBefore = Math.max(bestBefore, previous[ti])
      if (t[ti] !== q[termIndex] || bestBefore <= NEG / 2) continue
      let score = bestBefore + 1.0
      if (previous[ti] > NEG / 2) score += 2.0
      if (wordStart(strippedTarget, ti)) score += 1.5
      const gap = Math.max(0, ti - termIndex)
      score -= gap * 0.025
      current[ti + 1] = score
    }
    previous = current
  }
  const best = previous.reduce((a,b) => Math.max(a,b), NEG)
  return best <= NEG / 2 ? undefined : Math.min(best / (best + 20.0), 0.99)
}
function rustFuzzyScore(term, name) {
  const termFolded = term.toLowerCase(), nameFolded = name.toLowerCase()
  if (!inOrder(termFolded, nameFolded)) return undefined
  let best
  for (let start = 0; start < name.length; start++) {
    if (!wordStart(name, start)) continue
    if (nameFolded[start] !== termFolded[0]) continue
    const score = rustAlignmentScore(termFolded, nameFolded.slice(start), name.slice(start))
    if (score !== undefined) best = best === undefined ? score : Math.max(best, score)
  }
  return best
}
function rustSearch(query) {
  const terms = query.split(/\s+/u).filter(Boolean).map(s => ({ stripped: s, folded: s.toLowerCase() })).filter(t => t.folded)
  if (!terms.length) return names.slice()
  const ranked = []
  names.forEach((name, index) => {
    let score = 0
    for (const term of terms) {
      const folded = name.toLowerCase()
      let hit
      if (folded.startsWith(term.folded)) hit = FUZZY_PREFIX
      else if (folded.includes(term.folded)) hit = FUZZY_SUBSTRING
      else {
        const fuzzy = rustFuzzyScore(term.stripped, name)
        if (fuzzy !== undefined) hit = FUZZY_SUBSEQUENCE + Math.min(fuzzy, 0.99)
      }
      if (hit === undefined) return
      score += hit
    }
    ranked.push({ index, score })
  })
  ranked.sort((a,b) => b.score-a.score || a.index-b.index)
  return ranked.map(x => names[x.index])
}
const mismatches = []
for (const query of queries) {
  const oracle = oracleSearch(query), rust = rustSearch(query)
  if (JSON.stringify(oracle) !== JSON.stringify(rust)) mismatches.push({ query, oracle, rust })
}
const out = { candidateCommit: '4265dcaee0524760e053106a80a1dab890e3831f', oracleRepoHead: '4b399c39a6d1479cd84ca591b4d7c88e24d38a96', corpus: names, queries, mismatchCount: mismatches.length, mismatches }
fs.writeFileSync(new URL('./textsearch-comparison.json', import.meta.url), JSON.stringify(out, null, 2) + '\n')
console.log(JSON.stringify({ mismatchCount: mismatches.length, first: mismatches[0] ?? null }, null, 2))
