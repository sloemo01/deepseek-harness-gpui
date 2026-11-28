import json,collections,sys
oracle=json.load(open('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-7e08ea26f5/lane-results/ts2rust-component-state-loss/probes/oracle-ast-census.json'))
ir=json.load(open(sys.argv[1] if len(sys.argv)>1 else '/tmp/ts2rust-all-tsx-ir.json'))
hooks=collections.Counter(); totals=collections.Counter()
def add_behavior(b):
 if not b: return
 for h in b.get('hooks',[]): hooks[h['name']]+=1
 totals['timers']+=len(b.get('timers',[])); totals['subscriptions']+=len(b.get('subscriptions',[])); totals['focusScroll']+=len(b.get('focusScroll',[]))
for f in ir['files']:
 add_behavior(f.get('topLevelBehavior'))
 for d in f['declarations']:
  add_behavior(d.get('behavior'))
  if d.get('kind')=='VariableStatement':
   for v in d.get('variables',[]):
    add_behavior((v.get('callable') or {}).get('behavior'))
    for m in v.get('objectLiteral') or []: add_behavior((m.get('callable') or {}).get('behavior'))
  if d.get('kind')=='ClassDeclaration':
   for m in d.get('members',[]): add_behavior(m.get('behavior'))
 def walk_jsx(n):
  if n.get('type')=='element':
   totals['jsxEventProps']+=len(n.get('behavior',{}).get('eventHandlers',[]))
   totals['jsxNestedEventHandlers']+=len(n.get('behavior',{}).get('nestedEventHandlers',[]))
   totals['jsxRefProps']+=len(n.get('behavior',{}).get('refs',[]))
   totals['controlledProps']+=len(n.get('behavior',{}).get('controlledAttributes',[]))
   for prop in n.get('orderedProps',[]):
    for j in (prop.get('expression') or {}).get('jsx',[]): walk_jsx(j)
  for ch in n.get('children',[]): walk_jsx(ch)
  for nested in n.get('jsx',[]): walk_jsx(nested)
 for r in f.get('jsxRoots',[]): walk_jsx(r)
comparison={}
for key in ['timers','subscriptions','focusScroll','jsxEventProps','jsxRefProps','controlledProps']:
 o=oracle['totals'][key]; e=totals[key]
 comparison[key]={'oracleAst':o,'extracted':e,'ratio':e/o if o else 1.0,'delta':e-o}
comparison['jsxNestedEventHandlers']={'oracleAstAllObjectLiteralHandlers':oracle['totals']['jsxNestedEventHandlers'],'extractedWithinJsx':totals['jsxNestedEventHandlers'],'note':'different scopes; extraction intentionally scopes nested object callbacks found in JSX attribute expressions'}
hookcomparison={}
for name in sorted(set(oracle['hooks'])|set(hooks)):
 o=oracle['hooks'].get(name,0); e=hooks.get(name,0)
 hookcomparison[name]={'oracleAst':o,'extracted':e,'ratio':e/o if o else None,'delta':e-o}
print(json.dumps({'schema':'ts2rust-ast-coverage-comparison-v1','files':ir['fileCount'],'totals':comparison,'coreHooks':{k:hookcomparison.get(k) for k in ['useState','useEffect','useLayoutEffect','useMemo','useCallback','useRef','useSyncExternalStore','useImperativeHandle','use']},'allHooksExact':all(x['delta']==0 for x in hookcomparison.values()),'extractedHookTotals':dict(hooks),'oracleHookTotals':oracle['hooks']},indent=2))
