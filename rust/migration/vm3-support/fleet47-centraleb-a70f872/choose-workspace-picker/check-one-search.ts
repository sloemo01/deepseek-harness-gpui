import { TextSearchIndex } from '/Users/devin/repos/deepseek-harness/packages/util/text-search/src/index.ts'
for (const [q,items] of [
 ['br',['fooBar']],
 ['wsp',['Workspace']],
 ['cpr',['compactRelease','compactBar']],
 ['csp',['compactWorkspace']],
 ['ars',['alphaWorkspace','alphaRelease']]
] as const) {
 const idx=new TextSearchIndex(items,(x:string)=>({fuzzy:[x],substring:[]}))
 console.log(q,JSON.stringify(items),JSON.stringify(idx.search(q)))
}
