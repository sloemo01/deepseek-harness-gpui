#!/usr/bin/env python3
import datetime, importlib.util, json, pathlib

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/stop-click-cancel-residual')
spec=importlib.util.spec_from_file_location('rr',ART/'run-runtime.py')
rr=importlib.util.module_from_spec(spec); spec.loader.exec_module(rr)

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def load_actions():
    out=[]
    for line in (ART/'runtime-actions.jsonl').read_text().splitlines():
        try: out.append(json.loads(line))
        except Exception: pass
    return out

def components_for(path, predicate, xfrac=.65, yfrac=.70):
    w,h,rows=rr.png_rows(path)
    x0=int(w*xfrac); y0=int(h*yfrac); mask=set()
    for y in range(y0,h):
        row,ch=rows[y]
        for x in range(x0,w):
            rgb=tuple(row[x*ch:x*ch+3])
            if predicate(rgb): mask.add((x,y))
    comps=[]
    while mask:
        seed=mask.pop(); stack=[seed]; pts=[seed]
        while stack:
            x,y=stack.pop()
            for q in ((x+1,y),(x-1,y),(x,y+1),(x,y-1)):
                if q in mask:
                    mask.remove(q); stack.append(q); pts.append(q)
        xs=[p[0] for p in pts]; ys=[p[1] for p in pts]
        comps.append({'count':len(pts),'bbox':[min(xs),min(ys),max(xs),max(ys)],'center':[sum(xs)/len(xs),sum(ys)/len(ys)]})
    comps.sort(key=lambda c:c['count'],reverse=True)
    return w,h,rows,comps

def circular(comps):
    out=[]
    for c in comps:
        bw=c['bbox'][2]-c['bbox'][0]+1; bh=c['bbox'][3]-c['bbox'][1]+1
        if 15<=bw<=55 and 15<=bh<=55 and .65<=bw/bh<=1.45 and c['count']>=100: out.append(c)
    return out

actions=load_actions()
shot=next(a for a in actions if a.get('action')=='screenshot' and a.get('file')=='03-after-queue-submit-streaming.png')
click=next((a for a in actions if a.get('action')=='click' and 'stop' in a.get('label','')),{})
wx,wy,ww,wh=shot['window']
image=ART/'03-after-queue-submit-streaming.png'
# Active-stop predicate is exactly the run driver's saturated-blue detector.
active=rr.saturated_blue_components(image)
# Pale idle-send blue: dominant fill observed at the click point is RGB 179,200,245.
def pale_pred(rgb):
    r,g,b=rgb
    return b>=225 and g>=175 and r>=145 and r<=220 and b>g+25 and g>r+8
w,h,rows,pale_comps=components_for(image,pale_pred)
pale_circles=circular(pale_comps)
rel=[click.get('x',0)-wx,click.get('y',0)-wy] if click else None
click_rgb=None
if rel and 0<=rel[0]<w and 0<=rel[1]<h:
    row,ch=rows[rel[1]]; click_rgb=list(row[rel[0]*ch:rel[0]*ch+3])
inside=[]
if rel:
    for c in pale_circles:
        x0,y0,x1,y1=c['bbox']
        if x0<=rel[0]<=x1 and y0<=rel[1]<=y1: inside.append(c)
result={
 'analyzed_at':utc(), 'image':'03-after-queue-submit-streaming.png', 'width':w, 'height':h,
 'window_origin':[wx,wy], 'click_screen':[click.get('x'),click.get('y')], 'click_window_relative':rel, 'click_rgb':click_rgb,
 'pale_blue_control_components':pale_circles[:4] or pale_comps[:4],
 'click_inside_pale_control':bool(inside), 'click_matching_components':inside,
 'saturated_active_stop_detection':active,
 'visual_reading':'image shows live integer output streaming while the only circular composer control is a pale upward-arrow send circle, not the saturated square stop control; the following screenshot visibly advances the integer stream after the click',
}
(ART/'stop-control-pixel-analysis.json').write_text(json.dumps(result,indent=2,sort_keys=True))
print(json.dumps({'pale':pale_circles[:1],'active_count':len(active.get('circular',[])),'click_rgb':click_rgb,'inside':bool(inside)},sort_keys=True))
