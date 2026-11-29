#!/usr/bin/env python3
"""Small exact-color raster measurements for composer button/icon evidence.

Uses ffmpeg only to decode PNG to RGBA; no dependency installation or product-source access.
"""
import datetime, json, pathlib, subprocess
ART=pathlib.Path(__file__).resolve().parent

def load(path):
    q=subprocess.run(['ffprobe','-v','error','-select_streams','v:0','-show_entries','stream=width,height','-of','csv=p=0',str(path)],capture_output=True,text=True,check=True)
    w,h=map(int,q.stdout.strip().split(','))
    data=subprocess.run(['ffmpeg','-hide_banner','-loglevel','error','-i',str(path),'-f','rawvideo','-pix_fmt','rgba','-'],capture_output=True,check=True).stdout
    return w,h,data

def measure(path,color,region):
    w,h,d=load(path)
    x0,y0,x1,y1=region
    pts=[]
    for y in range(y0,y1):
        for x in range(x0,x1):
            i=(y*w+x)*4
            if tuple(d[i:i+4])==tuple(color):
                pts.append((x,y))
    if not pts:
        return {'count':0,'bbox':None,'row_spans':[]}
    bbox=(min(x for x,y in pts),min(y for x,y in pts),max(x for x,y in pts)+1,max(y for x,y in pts)+1)
    rows=[]
    for y in range(bbox[1],bbox[3]):
        xs=[x for x,yy in pts if yy==y]
        rows.append({'y':y,'min_x':min(xs),'max_x_inclusive':max(xs),'count':len(xs)})
    return {'count':len(pts),'bbox':bbox,'width':bbox[2]-bbox[0],'height':bbox[3]-bbox[1],'row_spans':rows}

shots=ART/'screenshots'
out={
 'generated_at':datetime.datetime.now(datetime.UTC).isoformat(),
 'method':'exact RGBA color measurement in window-coordinate pixels; ffmpeg decode only',
 'measurements':{
  'candidate_active_primary_fill':measure(shots/'candidate-active-final-from-stop-click-cancel.png',(65,118,230,255),(1060,730,1135,800)),
  'candidate_active_stop_glyph_core':measure(shots/'candidate-active-final-from-stop-click-cancel.png',(97,102,107,255),(1060,730,1135,800)),
  'candidate_hero_disabled_primary_fill':measure(shots/'candidate-hero-initial-from-stop-click-cancel.png',(179,200,245,255),(1050,430,1150,530)),
  'oracle_hero_disabled_primary_fill':measure(ART/'oracle-hero-composer-4b399c39.png',(179,200,245,255),(1170,490,1270,590)),
 },
 'interpretation':{
  'outer_primary':'30x30 exact-fill core plus antialiased edge corresponds to the oracle 32px circular control in both hero screenshots.',
  'stop_glyph':'candidate active stop core is a full 10x10 rectangle: every row has min_x=1095,max_x=1104,count=10, with no rounded-corner taper; this corroborates use of generic stop-fill rather than oracle rx=3 rounded rectangle.'
 }
}
(ART/'visual-measurements.json').write_text(json.dumps(out,indent=2)+'\n')
print(json.dumps({k:{'count':v['count'],'bbox':v['bbox']} for k,v in out['measurements'].items()},indent=2))
