#!/usr/bin/env python3
"""Read-only measurements of established POP TCP streams and trusted local HTTPS.
Run on laptop with the phone on Home and keep the connection stable."""
import argparse
import json
import pathlib
import re
import statistics
import subprocess
import time

def ss_bytes():
    out = subprocess.check_output(["ss", "-Htin", "state", "established", "sport", "=", ":8733"], text=True)
    rows = {}
    key = None
    for line in out.splitlines():
        if not line[:1].isspace():
            key = tuple(line.split()[-2:])
            rows[key] = [0, 0]
        elif key:
            for i, field in enumerate(("bytes_sent", "bytes_received")):
                m = re.search(r"\b"+field+r":(\d+)", line)
                if m: rows[key][i] = int(m.group(1))
    return rows

def main():
    p = argparse.ArgumentParser()
    p.add_argument("--seconds", type=int, default=60)
    a = p.parse_args()
    if a.seconds < 5:p.error("minimum 5 seconds")
    cfg = (pathlib.Path.home()/".local/share/pop-v021/config").read_text().splitlines()
    iface, host, state = cfg
    begin = time.monotonic()
    before = ss_bytes()
    time.sleep(a.seconds)
    after = ss_bytes()
    elapsed = time.monotonic()-begin
    stable = before.keys()==after.keys() and all(after[k][i]>=before[k][i] for k in before for i in (0,1))
    rates = [round(sum(after[k][i]-before[k][i] for k in before)/elapsed,1) for i in (0,1)] if stable and before else [None,None]
    # Health requests occur AFTER traffic sampling. Local TLS is not phone RTT.
    ip = subprocess.check_output(["ip","-4","-o","addr","show","dev",iface,"scope","global"],text=True).splitlines()[0].split()[3].split("/")[0]
    latencies = []
    for _ in range(10):
        value = subprocess.check_output(["curl","--noproxy","*","--cacert",str(pathlib.Path(state)/"tls/ca.crt"),
            "--resolve",f"{host}:8733:{ip}","--connect-timeout","3","--max-time","5","--fail","--silent",
            "--show-error","--output","/dev/null","--write-out","%{time_total}",f"https://{host}:8733/health"],text=True)
        latencies.append(float(value)*1000)
    print(json.dumps({"seconds":round(elapsed,2),"established_connections":len(before),"stable_socket_set":stable,
        "tcp_payload_sent_Bps":rates[0],"tcp_payload_received_Bps":rates[1],
        "local_verified_https_p50_ms":round(statistics.median(latencies),2),
        "local_verified_https_max_ms":round(max(latencies),2)},indent=2))
    if not stable or not before:print("No reliable active-connection byte rate; repeat while phone stays on Home.")

if __name__=="__main__":main()
