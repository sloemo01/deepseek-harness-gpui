#!/usr/bin/env python3
import json,sys
from pathlib import Path

def load(root,prefix='count'):
 d={}
 for f in Path(root).glob(prefix+'*.jsonl'):
  if 'probe' in f.name:continue
  rows=[json.loads(x) for x in f.open()]
  s=[x for x in rows if x.get('kind')=='summary'][-1]
  count=int(f.name.split('-')[0][len(prefix):]) if prefix.startswith('count') else None
  mode='on' if f.name.endswith('-on.jsonl') else 'off'
  d[(count,mode)]=s
 return d

def mib(kib):return kib/1024

def row(s):
 return {
  'input':s['marks']['input.ready']['median_ms'],
  'inputp90':s['marks']['input.ready']['p90_ms'],
  'shell':s['marks']['shell.live']['median_ms'],
  'shellp90':s['marks']['shell.live']['p90_ms'],
  'client':mib(s['rss_kib']['client']['median_kib']),
  'worker':mib(s['rss_kib']['worker']['median_kib']),
  'total':mib(s['rss_kib']['total']['median_kib']),
  'settled':s['settled_samples'],
 }
before=load('/Users/devin/loader-results')
after=load(sys.argv[1] if len(sys.argv)>1 else '/Users/devin/loader-acceptance-results')
print('| count | mode | before shell ms | after shell ms | after-before ms | before input ms | after input ms | before total MiB | after total MiB | before worker MiB | after worker MiB | settled |')
print('|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|')
for count in (5,20):
 for mode in ('off','on'):
  b=row(before[(count,mode)]);a=row(after[(count,mode)])
  print(f"| {count} | {mode} | {b['shell']} | {a['shell']} | {a['shell']-b['shell']} | {b['input']} | {a['input']} | {b['total']:.1f} | {a['total']:.1f} | {b['worker']:.1f} | {a['worker']:.1f} | {a['settled']}/5 |")
print('\nwithin-mode after scaling and mode deltas:')
for mode in ('off','on'):
 a5=row(after[(5,mode)]);a20=row(after[(20,mode)])
 print(mode,'count20-count5 shell',a20['shell']-a5['shell'],'totalMiB',round(a20['total']-a5['total'],1),'workerMiB',round(a20['worker']-a5['worker'],1))
for count in (5,20):
 off=row(after[(count,'off')]);on=row(after[(count,'on')])
 print(count,'on-off shell',on['shell']-off['shell'],'input',on['input']-off['input'],'totalMiB',round(on['total']-off['total'],1),'workerMiB',round(on['worker']-off['worker'],1))
print('\nraw after values:')
for count in (5,20):
 for mode in ('off','on'):
  s=after[(count,mode)]
  print(count,mode,'shell values',s['marks']['shell.live']['values'],'input values',s['marks']['input.ready']['values'],'totalKiB values',s['rss_kib']['total']['values'])
