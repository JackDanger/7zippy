import subprocess,sys,time,os
# usage: samp.py CPULIST -- cmd...   prints wall + peak anon/file/hwm/threads/fds
cpus=sys.argv[1]; cmd=sys.argv[3:]
if cpus!='all': cmd=['taskset','-c',cpus]+cmd
t0=time.time()
p=subprocess.Popen(cmd,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
pa=pf=hwm=th=fd=0
def rd(pid):
    global pa,pf,hwm,th,fd
    try:
        d={}
        for l in open(f'/proc/{pid}/status'):
            k,_,v=l.partition(':'); d[k]=v.strip()
        pa=max(pa,int(d.get('RssAnon','0 kB').split()[0])); pf=max(pf,int(d.get('RssFile','0 kB').split()[0]))
        hwm=max(hwm,int(d.get('VmHWM','0 kB').split()[0])); th=max(th,int(d.get('Threads','0')))
        fd=max(fd,len(os.listdir(f'/proc/{pid}/fd')))
    except Exception: pass
while p.poll() is None:
    rd(p.pid); time.sleep(0.002)
err=p.stderr.read().decode()
print(f"wall={time.time()-t0:.2f}s rc={p.returncode} peakAnon={pa/1024:.1f}MB peakFile={pf/1024:.1f}MB VmHWM={hwm/1024:.1f}MB maxThreads={th} maxFD={fd}")
for l in err.splitlines():
    if '[mem]' in l: print('   ',l[:160])
