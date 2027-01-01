#!/usr/bin/env python3
"""Isolated mock-desktop workload; no real actions. Real LAN uses benchmark_service.py."""
import argparse,json,pathlib,statistics,tempfile,time
from v02 import Trial,Fixture
from benchmark_v02 import snapshot
def main():
    p=argparse.ArgumentParser();p.add_argument("--seconds",type=int,default=30);a=p.parse_args()
    if a.seconds<5:p.error("minimum 5 seconds")
    with tempfile.TemporaryDirectory(prefix="pop-v03-bench-") as tmp:
        base=pathlib.Path(tmp);f=Fixture(base);t=Trial(base,f)
        try:
            ticket=t.start("--enable-desktop-controls")
            code,h,_=t.request("POST","/api/pair",body={"ticket":ticket});assert code==200
            cookie=next(v for k,v in h.items() if k.lower()=="set-cookie").split(";",1)[0]
            assert t.request("GET","/api/desktop",cookie)[0]==200
            time.sleep(1)
            start=time.monotonic();first=snapshot(t.p.pid);samples=[first];n=0;lat=[]
            while time.monotonic()-start<a.seconds:
                now=time.monotonic();r=t.request("GET","/api/desktop",cookie);assert r[0]==200
                lat.append((time.monotonic()-now)*1000);samples.append(snapshot(t.p.pid));n+=1
                time.sleep(max(0,min(start+a.seconds, start+n*2.5)-time.monotonic()))
            end=snapshot(t.p.pid);elapsed=time.monotonic()-start;samples.append(end)
            report={"seconds":elapsed,"requests":n,"pss_mean_mib":statistics.mean(x["pss"] for x in samples),"rss_mean_mib":statistics.mean(x["rss"] for x in samples),"threads_peak":max(x["threads"] for x in samples),"cpu_one_core_pct":100*(end["cpu"]-first["cpu"])/elapsed,"context_switches_per_sec":(end["switches"]-first["switches"])/elapsed,"median_latency_ms":statistics.median(lat)}
            out=pathlib.Path("benchmark-results");out.mkdir(exist_ok=True);dest=out/time.strftime("desktop-%Y%m%d-%H%M%S.json");dest.write_text(json.dumps(report,indent=2)+"\n");print(report);print("Saved",dest)
        finally:t.stop();f.close()
if __name__=="__main__":main()
