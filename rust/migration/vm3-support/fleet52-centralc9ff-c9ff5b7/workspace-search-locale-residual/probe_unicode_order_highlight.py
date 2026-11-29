#!/usr/bin/env python3
"""Probe candidate natural_name_cmp/match_ranges semantics against oracle Intl.Collator/RegExp facts.
The candidate algorithm is transcribed mechanically; Node supplies the exact oracle collator.
"""
import json, subprocess, functools

def rust_lower_first(ch):
    return ch.lower()[0] if ch.lower() else ch

def natural_name_cmp(left,right):
    # Python transcription of candidate natural_name_cmp for probe evidence.
    li=ri=0
    while True:
        lnone=li>=len(left); rnone=ri>=len(right)
        if lnone and rnone: return 0
        if lnone: return -1
        if rnone: return 1
        l=left[li]; r=right[ri]
        if l.isascii() and l.isdigit() and r.isascii() and r.isdigit():
            ls=li
            while li<len(left) and left[li].isascii() and left[li].isdigit(): li+=1
            rs=ri
            while ri<len(right) and right[ri].isascii() and right[ri].isdigit(): ri+=1
            ld=left[ls:li]; rd=right[rs:ri]
            lt=ld.lstrip('0'); rt=rd.lstrip('0')
            if len(lt)!=len(rt): return -1 if len(lt)<len(rt) else 1
            if lt!=rt: return -1 if lt<rt else 1
            if len(ld)!=len(rd): return -1 if len(ld)<len(rd) else 1
            continue
        li+=1; ri+=1
        lc=rust_lower_first(l); rc=rust_lower_first(r)
        if lc!=rc: return -1 if lc<rc else 1

names=['z.txt','é.txt','e.txt','file10.txt','file2.txt','中.txt','ä.txt']
js='''const c=new Intl.Collator(undefined,{numeric:true,sensitivity:'base'}); const names=%s; console.log(JSON.stringify({sorted:names.slice().sort(c.compare),pairs:names.flatMap((a,i)=>names.slice(i+1).map(b=>[a,b,c.compare(a,b)]))}))''' % json.dumps(names)
oracle=json.loads(subprocess.check_output(['node','-e',js],text=True))
rust_sorted=sorted(names,key=functools.cmp_to_key(natural_name_cmp))
# Candidate UTF-8 lower-byte highlight probe for U+0130 filename and ASCII query i.
name='İx.txt'; query='i'
lower=name.lower(); q=query.lower(); lb=lower.encode('utf-8'); qb=q.encode('utf-8'); nb=name.encode('utf-8')
at=lb.find(qb)
if at>=0:
    start=at; end=at+len(qb)
    valid_boundary=start in range(0,len(nb)+1) and end in range(0,len(nb)+1) and all((start==0 or start==len(nb) or (nb[start]&0xc0)!=0x80) for _ in [0]) and all((end==0 or end==len(nb) or (nb[end]&0xc0)!=0x80) for _ in [0])
    highlight={'name':name,'query':query,'lower':lower,'byte_range':[start,end],'valid_utf8_boundary_in_original':valid_boundary,'panic_if_sliced':not valid_boundary}
else: highlight={'name':name,'query':query,'lower':lower,'byte_range':None}
print(json.dumps({'oracle_collator':oracle,'candidate_transcription_sorted':rust_sorted,'order_matches_oracle':rust_sorted==oracle['sorted'],'highlight_probe':highlight},ensure_ascii=False,indent=2))
