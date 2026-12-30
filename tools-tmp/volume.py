import sys,os,time,random
from concurrent.futures import ThreadPoolExecutor
fs=sorted(os.path.join(d,f) for d,_,n in os.walk(sys.argv[1]) for f in n if f.endswith('.json')); random.seed(5); random.shuffle(fs)
def op(f): open(f,'rb').close()
def ms(x): a=time.time(); [op(y) for y in x]; return 1000*(time.time()-a)/len(x)
probe=fs[:600]; rest=fs[600:]; done=0
with ThreadPoolExecutor(32) as ex:
    list(ex.map(op,probe))
    for i,n in enumerate((3000,8000,14000,20000,28000,38000)):
        a=time.time(); list(ex.map(op,rest[done:n])); d=time.time()-a; k=len(rest[done:n]); done=n
        print(f'after {n} others ({1000*d/k:.2f} ms each, {d:.0f} s): {ms(probe[i*100:i*100+100]):.2f} ms each',flush=True)
