import json,collections
scan=json.load(open('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-7e08ea26f5/lane-results/ts2rust-component-state-loss/probes/oracle-behavior-scan.json'))
ir=json.load(open('/tmp/ts2rust-all-tsx-ir.json'))
summary={'schema':ir['schema'],'fileCount':ir['fileCount'],'parseDiagnostics':sum(len(f.get('parseDiagnostics',[])) for f in ir['files']),'components':0,'classComponents':0,'functionComponents':0,'filesWithComponents':0,'filesWithJsxNoComponent':[],'behaviorTotals':collections.Counter(),'hookCounts':collections.Counter(),'jsxSummaryTotals':collections.Counter(),'topExamples':[],'wrappedComponents':0}
for f in ir['files']:
 if f.get('components'): summary['filesWithComponents']+=1
 summary['components']+=len(f.get('components',[]))
 if f.get('jsxRoots') and not f.get('components'):
  summary['filesWithJsxNoComponent'].append(f['path'])
 for c in f.get('components',[]):
  if c.get('componentType')=='class': summary['classComponents']+=1
  if c.get('componentType')=='function': summary['functionComponents']+=1
  if c.get('componentType')=='factory-produced-function': summary['factoryProducedComponents']=summary.get('factoryProducedComponents',0)+1
  if c.get('wrappers'): summary['wrappedComponents']+=1
  b=c['behavior']
  for key in ('refs','timers','subscriptions','focusScroll','nestedComponents'):
   summary['behaviorTotals'][key]+=len(b.get(key,[]))
  for h in b.get('hooks',[]): summary['hookCounts'][h['name']]+=1
  for k,v in c['jsxSummary'].items():
   if isinstance(v,int): summary['jsxSummaryTotals'][k]+=v
  if len(summary['topExamples'])<12 and (b.get('hooks') or b.get('timers') or b.get('subscriptions') or b.get('focusScroll')):
   summary['topExamples'].append({'file':f['path'],'component':c['name'],'componentType':c.get('componentType'),'hooks':len(b['hooks']),'refs':len(b['refs']),'timers':len(b['timers']),'subscriptions':len(b['subscriptions']),'focusScroll':len(b['focusScroll']),'jsxSummary':c['jsxSummary']})
regex=scan['summary']
extracted_core={
 'useState':summary['hookCounts']['useState'],'useEffect':summary['hookCounts']['useEffect'],'useLayoutEffect':summary['hookCounts']['useLayoutEffect'],'useMemo':summary['hookCounts']['useMemo'],'useCallback':summary['hookCounts']['useCallback'],'useRef':summary['hookCounts']['useRef'],
 'timers':summary['behaviorTotals']['timers'],'listeners_or_subscriptions':summary['behaviorTotals']['subscriptions'],'focus_scroll':summary['behaviorTotals']['focusScroll'],'jsx_event_props_or_nested_handlers':summary['jsxSummaryTotals']['eventHandlers'],'jsx_ref_props':summary['jsxSummaryTotals']['refs'],'controlled_props':summary['jsxSummaryTotals']['controlledAttributes'],
}
regex_core={'useState':regex['useState'],'useEffect':regex['useEffect'],'useLayoutEffect':regex['useLayoutEffect'],'useMemo':regex['useMemo'],'useCallback':regex['useCallback'],'useRef':regex['useRef'],'timers':regex['timers'],'listeners_or_subscriptions':regex['listeners']+regex['subscribe'],'focus_scroll':regex['focus_scroll'],'jsx_event_props_or_nested_handlers':regex['jsx_event_props'],'jsx_ref_props':regex['jsx_ref_props'],'controlled_props':regex['controlled_props']}
summary['oracleRegexTotals']=regex_core
summary['extractedStructuredTotals']=extracted_core
summary['coverageVsConservativeRegex']={k:{'oracle':regex_core[k],'extracted':extracted_core[k],'ratio':(extracted_core[k]/regex_core[k] if regex_core[k] else 1.0)} for k in regex_core}
summary['behaviorTotals']=dict(summary['behaviorTotals']); summary['hookCounts']=dict(summary['hookCounts']); summary['jsxSummaryTotals']=dict(summary['jsxSummaryTotals'])
print(json.dumps(summary,indent=2))
