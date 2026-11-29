#!/usr/bin/env python3
# Small dependency-free PNG reader/measurer for runtime evidence (artifact-only).
import sys,struct,zlib,json,collections

def read_png(path):
    b=open(path,'rb').read(); assert b[:8]==b'\x89PNG\r\n\x1a\n'
    pos=8; idat=b''; w=h=ct=bd=None
    while pos<len(b):
        n=struct.unpack('>I',b[pos:pos+4])[0]; typ=b[pos+4:pos+8]; data=b[pos+8:pos+8+n]; pos+=12+n
        if typ==b'IHDR': w,h,bd,ct,comp,filt,inter=struct.unpack('>IIBBBBB',data); assert bd==8 and inter==0
        elif typ==b'IDAT': idat+=data
        elif typ==b'IEND': break
    chans={0:1,2:3,4:2,6:4}[ct]; raw=zlib.decompress(idat); stride=w*chans; rows=[]; i=0; prev=bytearray(stride)
    for y in range(h):
        f=raw[i]; i+=1; cur=bytearray(raw[i:i+stride]); i+=stride
        for x in range(stride):
            a=cur[x-chans] if x>=chans else 0; bb=prev[x]; c=prev[x-chans] if x>=chans else 0
            if f==1: cur[x]=(cur[x]+a)&255
            elif f==2: cur[x]=(cur[x]+bb)&255
            elif f==3: cur[x]=(cur[x]+((a+bb)//2))&255
            elif f==4:
                p=a+bb-c; pa=abs(p-a); pb=abs(p-bb); pc=abs(p-c); pr=a if pa<=pb and pa<=pc else (bb if pb<=pc else c)
                cur[x]=(cur[x]+pr)&255
        rows.append(cur); prev=cur
    def px(x,y):
        off=x*chans; r,g,b=rows[y][off],rows[y][off+1],rows[y][off+2]
        return (r,g,b)
    return w,h,px

def analyze(path,x0,y0,x1,y1):
    w,h,px=read_png(path); x0=max(0,x0);y0=max(0,y0);x1=min(w,x1);y1=min(h,y1)
    cnt=collections.Counter()
    for y in range(y0,y1,2):
      for x in range(x0,x1,2): cnt[px(x,y)]+=1
    # Per-row/color-change rough segmentation at the crop horizontal midpoint.
    mid=(x0+x1)//2; rows=[]
    last=None; start=y0
    for y in range(y0,y1):
      c=px(mid,y)
      if last is None: last=c; start=y
      elif sum(abs(c[i]-last[i]) for i in range(3))>12:
        rows.append({'start':start,'end':y-1,'rgb':last}); start=y;last=c
    rows.append({'start':start,'end':y1-1,'rgb':last})
    print(json.dumps({'path':path,'width':w,'height':h,'crop':[x0,y0,x1,y1],'top_colors':[{'rgb':c,'count':n} for c,n in cnt.most_common(12)],'midpoint_row_segments':rows[:80]},indent=2))
if __name__=='__main__':
    analyze(sys.argv[1],*(int(v) for v in sys.argv[2:6]))
