#!/usr/bin/env python3
"""Controlled TLS/WSS benchmark using a temporary local CA and isolated state."""
import argparse, json, os, pathlib, statistics, tempfile, time
from v02 import Trial,Fixture,ws_metrics

def snapshot(pid):
    base=pathlib.Path("/proc")/str(pid)
    s=(base/"stat").read_text().rsplit(")",1)[1].split()
    status=dict(line.split(":",1) for line in (base/"status").read_text().splitlines())
    mem={}
    for line in (base/"smaps_rollup").read_text().splitlines():
        k,_,v=line.partition(":")
        if k in ("Pss","Rss"):mem[k]=int(v.split()[0])/1024
    return {"cpu":(int(s[11])+int(s[12]))/os.sysconf("SC_CLK_TCK"),
            "pss":mem["Pss"],"rss":mem["Rss"],"threads":int(status["Threads"]),
            "switches":int(status["voluntary_ctxt_switches"])+int(status["nonvoluntary_ctxt_switches"])}

def measure(trial,mode,seconds):
    ticket=trial.start();socket=file=None
    try:
        if mode!="idle":
            status,h,_=trial.request("POST","/api/pair",body={"ticket":ticket});assert status==200
            cookie=next(v for k,v in h.items() if k.lower()=="set-cookie").split(";",1)[0]
            status,socket,file=trial.websocket(cookie);assert status==101
            if mode=="wss":ws_metrics(socket,file)
        time.sleep(3)
        p=trial.p.pid;t0=time.monotonic();start=snapshot(p);samples=[start];lat=[];nxt=t0;next_mem=t0
        while time.monotonic()-t0<seconds:
            now=time.monotonic()
            if mode=="wss" and now>=nxt:
                t=time.perf_counter();ws_metrics(socket,file);lat.append((time.perf_counter()-t)*1000);nxt+=2.5
            if now>=next_mem:
                samples.append(snapshot(p));next_mem+=1
            deadline=min(t0+seconds,next_mem,nxt if mode=="wss" else t0+seconds)
            time.sleep(max(0,deadline-time.monotonic()))
        end=snapshot(p);dt=time.monotonic()-t0;samples.append(end)
        return {"mode":mode,"seconds":dt,"pss_mean_mib":statistics.mean(x["pss"] for x in samples),
                "pss_peak_mib":max(x["pss"] for x in samples),"rss_mean_mib":statistics.mean(x["rss"] for x in samples),
                "cpu_one_core_pct":(end["cpu"]-start["cpu"])/dt*100,
                "context_switches_per_sec":(end["switches"]-start["switches"])/dt,
                "threads_peak":max(x["threads"] for x in samples),
                "responses":len(lat),"latency_p50_ms":statistics.median(lat) if lat else None}
    finally:
        if file:file.close()
        if socket:socket.close()
        trial.stop()
        # Only the benchmark's private temporary state is reset.
        (trial.state/"session").unlink(missing_ok=True)

def main():
    p=argparse.ArgumentParser();p.add_argument("--seconds",type=int,default=60);p.add_argument("--rounds",type=int,default=2)
    a=p.parse_args();assert a.seconds>=5 and a.rounds>=1
    # WS idle is deliberately bounded below the server's idle timeout.
    if a.seconds>75:p.error("use <=75 seconds per round (idle WebSocket timeout is 90s)")
    rows=[]
    with tempfile.TemporaryDirectory(prefix="pop-v02-bench-") as d:
        base=pathlib.Path(d);fixture=Fixture(base)
        try:
            trial=Trial(base,fixture)
            for i in range(a.rounds):
                modes=["idle","ws_idle","wss"]
                for mode in (modes if i%2==0 else modes[::-1]):
                    print(f"Round {i+1}: {mode}",flush=True)
                    r=measure(trial,mode,a.seconds);r["round"]=i+1;rows.append(r);print(r,flush=True)
        finally:fixture.close()
    path=pathlib.Path("benchmark-results");path.mkdir(exist_ok=True)
    dest=path/time.strftime("v02-%Y%m%d-%H%M%S.json")
    dest.write_text(json.dumps({"interval_target_sec":2.5,"samples":rows},indent=2)+"\n");print("Saved",dest)
if __name__=="__main__":main()
