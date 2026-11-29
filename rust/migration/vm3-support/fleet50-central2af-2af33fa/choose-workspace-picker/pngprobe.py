#!/usr/bin/env python3
import struct,zlib,sys

def read_png(path):
 d=open(path,'rb').read(); assert d[:8]==b'\x89PNG\r\n\x1a\n'
 pos=8; ids=b''; meta={}
 while pos<len(d):
  ln=struct.unpack('>I',d[pos:pos+4])[0]; typ=d[pos+4:pos+8]; data=d[pos+8:pos+8+ln]; pos+=12+ln
  if typ==b'IHDR': w,h,bd,ct,comp,flt,inter=struct.unpack('>IIBBBBB',data); meta=dict(w=w,h=h,bd=bd,ct=ct)
  elif typ==b'IDAT': ids+=data
  elif typ==b'IEND': break
 assert meta['bd']==8 and meta['ct'] in (2,6),meta
 w,h=meta['w'],meta['h']; bpp=4 if meta['ct']==6 else 3; stride=w*bpp
 raw=zlib.decompress(ids); rows=[]; prev=bytearray(stride); p=0
 for y in range(h):
  f=raw[p]; p+=1; cur=bytearray(raw[p:p+stride]); p+=stride
  for x in range(stride):
   a=cur[x-bpp] if x>=bpp else 0; b=prev[x]; c=prev[x-bpp] if x>=bpp else 0
   if f==1: cur[x]=(cur[x]+a)&255
   elif f==2: cur[x]=(cur[x]+b)&255
   elif f==3: cur[x]=(cur[x]+((a+b)//2))&255
   elif f==4:
    q=a+b-c; pa=abs(q-a); pb=abs(q-b); pc=abs(q-c); pr=a if pa<=pb and pa<=pc else b if pb<=pc else c
    cur[x]=(cur[x]+pr)&255
   elif f!=0: raise ValueError(('filter',f))
  rows.append(bytes(cur)); prev=cur
 return w,h,bpp,rows

def pix(rows,bpp,x,y):
 i=x*bpp; return tuple(rows[y][i:i+3])
if __name__=='__main__':
 w,h,bpp,rows=read_png(sys.argv[1]); print('size',w,h,'bpp',bpp)
 for spec in sys.argv[2:]:
  x,y=map(int,spec.split(',')); print(spec,pix(rows,bpp,x,y))
