import subprocess,sys,numpy as np
f=sys.argv[1]; pkf=sys.argv[2]
def run(*a): return subprocess.run(a,capture_output=True)
pts=[float(x) for x in run('ffprobe','-v','error','-select_streams','v','-show_entries','frame=pts_time','-of','csv=p=0',f).stdout.decode().replace(',','').split()]
r=run('ffmpeg','-v','warning','-i',f,'-map','0:v','-fps_mode','passthrough','-pix_fmt','gray','-f','rawvideo','-')
err=r.stderr.decode().strip(); fr=np.frombuffer(r.stdout,np.uint8).reshape(-1,360,640)
n=min(len(fr),len(pts)); print('frames',len(fr),'pts',len(pts),'decoder warnings:',err[:400] or 'none')
rows=[];
for i in range(n):
    b=fr[i,200:340,8:640:32].mean(0); 
    if ((b>70)&(b<185)).any(): rows.append((pts[i],None)); continue
    rows.append((pts[i],sum(1<<k for k in range(20) if b[k]>128)/1000))
d=np.diff(pts[:n]); print('biggest step in time %.3f smallest %.3f'%(d.max(),d.min()))
# segments
seg=[];
for p,c in rows:
    k='card' if c is None else 'live'
    o=None if c is None else p-c
    if seg and seg[-1]['k']==k and (c is None or (abs(seg[-1]['o']-o)<.1)): s=seg[-1]; s['e']=p; s['ce']=c; s['n']+=1
    else: seg.append(dict(k=k,s=p,e=p,cs=c,ce=c,o=o,n=1))
base=min((s['o'] for s in seg if s['k']=='live'),default=0)
for s in seg:
    print('  %-4s stream %.2f-%.2f'%(s['k'],s['s'],s['e']), '' if s['k']=='card' else ' shows clock %.2f-%.2f'%(s['cs'],s['ce']),' frames',s['n'])
# audio: beeps vs flashes
a=np.frombuffer(run('ffmpeg','-v','error','-i',f,'-map','0:a','-af','aresample=async=1:min_hard_comp=0.01:first_pts=0','-ac','1','-ar','8000','-f','f32le','-').stdout,np.float32)
e=np.abs(a[:len(a)//80*80]).reshape(-1,80).max(1)>.1
beeps=[i*.01 for i in range(1,len(e)) if e[i] and not e[max(0,i-20):i].any()]
fl=[rows[i][0] for i in range(1,n) if fr[i,40:140,100:500].mean()>200 and fr[i-1,40:140,100:500].mean()<100 and rows[i][1] is not None]
off=[min((b-x for b in beeps),key=abs,default=9) for x in fl]
print('flashes',len(fl),'beeps',len(beeps),'sound minus picture (s):',' '.join('%.2f'%o for o in off))
# pacing
w=[l.split() for l in open(pkf)]; 
for t in 'va':
    q=[(float(x[1]),float(x[2])) for x in w if x[0]==t]
    if not q: continue
    dd=np.array([a-b for a,b in q]); dt=np.diff([b for _,b in q]); print(t,'sent vs clock spread %.3f s'%(dd[30:].max()-dd[30:].min()),'dts step %.4f..%.4f'%(dt.min(),dt.max()),'max wait between sends %.3f'%np.diff([a for a,_ in q]).max())
