#!/usr/bin/env python3
"""Read-only systemd/Avahi process sampling. Run each phase separately."""
import argparse,json,os,pathlib,statistics,subprocess,time
from benchmark_v02 import snapshot

def pidof(name):
    p=subprocess.run(["pgrep","-x",name],capture_output=True,text=True)
    return [int(x) for x in p.stdout.split() if x.isdigit()]
def poppid():
    p=subprocess.run(["systemctl","--user","show","pop.service","-p","MainPID","--value"],capture_output=True,text=True)
    return int(p.stdout.strip() or 0)
def capture_pids(pop):
    if not pop:return []
    try:
        children=(pathlib.Path("/proc")/str(pop)/"task"/str(pop)/"children").read_text().split()
        return [int(pid) for pid in children if (pathlib.Path("/proc")/pid/"comm").read_text().strip()=="cava"]
    except OSError:return []
def waited_cpu(pid):
    if not pid:return 0
    stat=(pathlib.Path("/proc")/str(pid)/"stat").read_text().rsplit(")",1)[1].split()
    return (int(stat[13])+int(stat[14]))/os.sysconf("SC_CLK_TCK")
def read(pid):
    try:return snapshot(pid)
    except (OSError,ValueError,KeyError):
        # Root-owned Avahi may deny smaps_rollup; still report available RSS/CPU.
        try:
            base=pathlib.Path("/proc")/str(pid)
            stat=(base/"stat").read_text().rsplit(")",1)[1].split()
            status=dict(x.split(":",1) for x in (base/"status").read_text().splitlines())
            return {"pss":None,"rss":int(status["VmRSS"].split()[0])/1024,
                    "cpu":(int(stat[11])+int(stat[12]))/os.sysconf("SC_CLK_TCK"),
                    "threads":int(status["Threads"]),
                    "switches":int(status["voluntary_ctxt_switches"])+int(status["nonvoluntary_ctxt_switches"])}
        except (OSError,ValueError,KeyError):return None
def main():
    p=argparse.ArgumentParser();p.add_argument("mode",choices=["baseline","idle","active"]);p.add_argument("--seconds",type=int,default=60);a=p.parse_args()
    if a.seconds<5:p.error("minimum 5 seconds")
    pop=poppid()
    if a.mode=="baseline" and pop:p.error("stop POP first")
    if a.mode!="baseline" and not pop:p.error("start POP first")
    groups={"pop":[pop] if pop else [],"avahi":pidof("avahi-daemon"),"resolved":pidof("systemd-resolve"),"pop_cava":capture_pids(pop)}
    child_cpu_start=waited_cpu(pop);start=time.monotonic();samples={pid:[] for group in groups.values() for pid in group}
    while True:
        now=time.monotonic()
        for pid,rows in samples.items():
            s=read(pid)
            if s:rows.append(s)
        if now-start>=a.seconds:break
        time.sleep(min(1,a.seconds-(now-start)))
    elapsed=time.monotonic()-start
    if poppid()!=pop:raise SystemExit("POP restarted during sample; rerun")
    if groups["pop_cava"]!=capture_pids(pop):raise SystemExit("POP spectrum changed during sample; rerun with capture stable")
    result={"mode":a.mode,"seconds":elapsed,"pop_waited_child_cpu_one_core_pct":100*(waited_cpu(pop)-child_cpu_start)/elapsed,"groups":{}}
    for name,pids in groups.items():
        rows=[];unreadable=0
        for pid in pids:
            s=samples[pid]
            if len(s)<2:unreadable+=1;continue
            rows.append({"pss_mean_mib":statistics.mean(x["pss"] for x in s) if all(x["pss"] is not None for x in s) else None,"rss_mean_mib":statistics.mean(x["rss"] for x in s),"cpu_one_core_pct":100*(s[-1]["cpu"]-s[0]["cpu"])/elapsed,"context_switches_per_sec":(s[-1]["switches"]-s[0]["switches"])/elapsed,"threads_peak":max(x["threads"] for x in s)})
        result["groups"][name]={"process_count":len(pids),"unreadable_count":unreadable,"measurements":rows}
    dest=pathlib.Path("benchmark-results");dest.mkdir(exist_ok=True)
    f=dest/time.strftime("service-"+a.mode+"-%Y%m%d-%H%M%S.json")
    f.write_text(json.dumps(result,indent=2)+"\n");print(json.dumps(result,indent=2));print("Saved",f)
if __name__=="__main__":main()
