#!/usr/bin/env python3
"""Hostname TLS, CA reuse, managed pairing and PWA regression tests."""
import hashlib, http.client, json, os, pathlib, signal, socket, subprocess, tempfile, time
from v02 import Trial, Fixture, ROOT, ws_metrics

HOST="pop-test.local"

def wait_ticket(trial):
    p=trial.state/"pair-url"
    for _ in range(100):
        if p.exists() and p.stat().st_size:
            assert p.stat().st_mode & 0o077 == 0
            return p.read_text().strip().split("#",1)[1]
        time.sleep(.05)
    raise AssertionError("No private pairing ticket")

def run():
    with tempfile.TemporaryDirectory(prefix="pop-v021-") as tmp:
        base=pathlib.Path(tmp);fixture=Fixture(base)
        trial=Trial(base,fixture)
        ca=trial.state/"tls/ca.crt"
        fingerprint=hashlib.sha256(ca.read_bytes()).digest()
        def cert(ip):
            subprocess.run(["bash",str(ROOT/"scripts/tls.sh"),ip,HOST],env=trial.env,check=True,stdout=subprocess.DEVNULL)
            assert hashlib.sha256(ca.read_bytes()).digest()==fingerprint
        def request(method,path,cookie=None,body=None,origin=None):
            # Resolve test hostname to loopback without OS DNS alterations.
            c=http.client.HTTPSConnection(HOST,trial.port,context=trial.ctx,timeout=4)
            c._create_connection=lambda addr,timeout,source_address: socket.create_connection(("127.0.0.1",trial.port),timeout,source_address)
            h={}
            if cookie:h["Cookie"]=cookie
            if method=="POST":h["Origin"]=origin or f"https://{HOST}:{trial.port}"
            if body is not None:h["Content-Type"]="application/json";body=json.dumps(body)
            try:
                c.request(method,path,body=body,headers=h);r=c.getresponse();return r.status,dict(r.getheaders()),r.read()
            finally:c.close()
        try:
            # Pair on old IP, then switch to managed hostname without clearing state.
            ticket=trial.start()
            _,h,_=trial.request("POST","/api/pair",body={"ticket":ticket})
            old_cookie=next(v for k,v in h.items() if k.lower()=="set-cookie").split(";",1)[0]
            trial.stop();cert("127.0.0.1")
            args=("--hostname",HOST,"--lan-interface","lo","--managed")
            assert trial.start(*args) is None
            assert trial.request("GET","/api/session",old_cookie)[0]==200
            assert request("GET","/api/session")[0]==401
            assert request("GET","/health")[0]==200
            assert trial.request("GET","/health",host="evil.example")[0]==403
            for f in ("manifest.webmanifest","sw.js","icon-192.png","icon-512.png"):
                assert request("GET","/"+f)[0]==200
            assert request("GET","/api/metrics")[0]==401
            manifest=json.loads(request("GET","/manifest.webmanifest")[2])
            assert manifest["orientation"]=="landscape" and manifest["start_url"]=="/"
            # Fresh QR must be issued without restart or journal/log disclosure.
            trial.p.send_signal(signal.SIGUSR1);ticket=wait_ticket(trial)
            assert ticket not in trial.log.read_text()
            assert request("POST","/api/pair",body={"ticket":ticket},origin=trial.origin)[0]==403
            status,h,_=request("POST","/api/pair",body={"ticket":ticket});assert status==200
            cookie=next(v for k,v in h.items() if k.lower()=="set-cookie").split(";",1)[0]
            assert not (trial.state/"pair-url").exists()
            assert trial.request("GET","/api/session",old_cookie)[0]==401
            assert request("POST","/api/pair",body={"ticket":ticket})[0]==401
            assert request("GET","/api/session",cookie)[0]==200
            assert trial.websocket(cookie,trial.origin,hostname=HOST)[0]==403
            status,ws,reader=trial.websocket(cookie,hostname=HOST);assert status==101
            with ws,reader:assert ws_metrics(ws,reader)["ram_total_mib"]>0
            trial.stop();cert("127.0.0.1")
            assert trial.start(*args) is None
            assert request("GET","/api/session",cookie)[0]==200
            status,ws,reader=trial.websocket(cookie,hostname=HOST);assert status==101
            with ws,reader:assert ws_metrics(ws,reader)["uptime_sec"]>=0
            trial.stop()
            # No address at startup: DNS-only cert remains valid, old CA stays.
            # Simulate fresh DNS-only leaf by removing only temporary leaf files.
            (trial.state/"tls/server.pem").unlink()
            (trial.state/"tls/server.key").unlink()
            cert("-")
            trial.p=subprocess.Popen([str(ROOT/"backend/target/release/pop"),"--bind","0.0.0.0","--port",str(trial.port),"--hostname",HOST,"--lan-interface","lo","--managed","--web",str(ROOT/"web"),"--state-dir",str(trial.state)],env=trial.env,stdout=subprocess.DEVNULL)
            for _ in range(100):
                try:
                    if request("GET","/api/session",cookie)[0]==200:break
                except OSError:pass
                time.sleep(.05)
            else:raise AssertionError("DNS-only startup failed")
            print("PASS: CA reuse, hostname TLS, IP fallback, same-origin enforcement, private local pairing, persistent cookie, DNS-only startup and PWA routes")
        finally:trial.stop();fixture.close()
if __name__=="__main__":run()
