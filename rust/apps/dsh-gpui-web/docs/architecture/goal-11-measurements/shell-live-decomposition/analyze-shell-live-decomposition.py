#!/usr/bin/env python3
"""Derive interval fractions and process CPU estimates from shell-live decomposition evidence."""
import argparse,json,statistics
from pathlib import Path

STAGES=(
    ('input_to_activation_demand','input.ready','activation_demanded'),
    ('demand_to_activation_started','activation_demanded','activation_started'),
    ('activation_duration','activation_started','activation_settled'),
    ('settled_to_shell_live','activation_settled','shell.live'),
)

def interpolated_cpu(samples,instant,kind):
    rows=[]
    for sample in samples:
        if kind=='client':
            cpu=(sample.get('client') or {}).get('cpu_seconds')
        else:
            cpu=sum((node.get('cpu_seconds') or 0) for node in sample.get('nodes',[]))
        if cpu is not None: rows.append((sample['time'],cpu))
    if not rows: return None
    before=[row for row in rows if row[0]<=instant]
    after=[row for row in rows if row[0]>=instant]
    if before and after:
        low,high=before[-1],after[0]
        if high[0]==low[0]: return low[1]
        return low[1]+(high[1]-low[1])*(instant-low[0])/(high[0]-low[0])
    return (before[-1] if before else after[0])[1]

def median(values): return statistics.median(sorted(values)) if values else None

def analyze(directory):
    rows=[]
    for path in sorted(directory.glob('run-*.json')):
        row=json.loads(path.read_text())
        marks=row['marks']; events=row['log_events']
        gap=marks['shell.live']-marks['input.ready']
        intervals={}
        fractions={}
        for name,start,end in STAGES:
            start_value=marks.get(start,events.get(start))
            end_value=marks.get(end,events.get(end))
            intervals[name]=end_value-start_value
            fractions[name]=100*intervals[name]/gap
        started=events['activation_started']; settled=events['activation_settled']
        cpu={}
        for kind in ('client','node'):
            before=interpolated_cpu(row['process_samples'],started,kind)
            after=interpolated_cpu(row['process_samples'],settled,kind)
            cpu[kind]=round((after-before)*1000)
        rows.append({
            'run':row['run'],'input_ready':marks['input.ready'],'shell_live':marks['shell.live'],
            'input_to_shell_live':gap,'intervals':intervals,'fractions_percent':fractions,
            'activation_cpu_ms':cpu,
            'node_spawn_minus_activation_started':row['first_node']['elapsed_ms']-started,
            'node_wall_until_settled':settled-row['first_node']['elapsed_ms'],
        })
    def med(path):
        values=[]
        for row in rows:
            value=row
            for part in path: value=value[part]
            values.append(value)
        return median(values)
    return {
        'runs':rows,
        'medians':{
            'input_ready':med(('input_ready',)),'shell_live':med(('shell_live',)),'input_to_shell_live':med(('input_to_shell_live',)),
            'intervals':{name:med(('intervals',name)) for name,_,_ in STAGES},
            'fractions_percent':{name:med(('fractions_percent',name)) for name,_,_ in STAGES},
            'activation_cpu_ms':{kind:med(('activation_cpu_ms',kind)) for kind in ('client','node')},
            'node_spawn_minus_activation_started':med(('node_spawn_minus_activation_started',)),
            'node_wall_until_settled':med(('node_wall_until_settled',)),
        },
    }

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('directories',type=Path,nargs='+')
    args=parser.parse_args()
    result={directory.name:analyze(directory) for directory in args.directories}
    print(json.dumps(result,indent=2))
if __name__=='__main__': main()
