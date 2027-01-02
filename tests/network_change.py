#!/usr/bin/env python3
"""CI-only test: real kernel address events, leaf regeneration, stable CA and session.
Uses temporary dummy interface, never modifies an existing interface or live POP."""
import hashlib
import http.client
import json
import os
import pathlib
import signal
import socket
import ssl
import subprocess
import tempfile
import time
from v02 import Trial, Fixture, ROOT

HOST = "pop-network-test.local"
IFACE = "pop-ci4"
A, B = "192.168.250.101", "192.168.250.102"

def ip(*args):
    subprocess.run(["sudo", "-n", "ip", *args], check=True)

def main():
    ip("link", "add", IFACE, "type", "dummy")
    try:
        ip("link", "set", IFACE, "up")
        with tempfile.TemporaryDirectory(prefix="pop-net-") as tmp:
            base = pathlib.Path(tmp)
            fixture = Fixture(base)
            t = Trial(base, fixture)
            ca = t.state / "tls/ca.crt"
            fingerprint = hashlib.sha256(ca.read_bytes()).digest()
            def start(address):
                subprocess.run(["bash", str(ROOT/"scripts/tls.sh"), address, HOST], env=t.env,
                               check=True, stdout=subprocess.DEVNULL)
                assert hashlib.sha256(ca.read_bytes()).digest() == fingerprint
                t.p = subprocess.Popen([str(ROOT/"backend/target/release/pop"), "--bind",
                    address if address != "-" else "0.0.0.0", "--port", str(t.port),
                    "--hostname", HOST, "--lan-interface", IFACE, "--managed",
                    "--watch-address", "--web", str(ROOT/"web"), "--state-dir", str(t.state)],
                    env=t.env, stdout=subprocess.DEVNULL)
            def request(address, path, cookie=None, by_ip=False, body=None):
                host = address if by_ip else HOST
                c = http.client.HTTPSConnection(host, t.port, context=t.ctx, timeout=2)
                c._create_connection = lambda addr,timeout,source_address: socket.create_connection(
                    (address,t.port),timeout,source_address=(address,0))
                headers = {"Cookie": cookie} if cookie else {}
                if body is not None:
                    headers.update({"Content-Type":"application/json","Origin":f"https://{host}:{t.port}"})
                try:
                    c.request("POST" if body is not None else "GET",path,headers=headers,
                              body=json.dumps(body) if body is not None else None)
                    r=c.getresponse()
                    return r.status,dict(r.getheaders()),r.read()
                finally:c.close()
            def ready(address):
                end=time.monotonic()+8
                while time.monotonic()<end:
                    assert t.p.poll() is None, "watched server unexpectedly exited"
                    try:
                        if request(address,"/health")[0]==200:return
                    except OSError:pass
                    time.sleep(.05)
                raise AssertionError("server did not become ready")
            def exited():
                before=time.monotonic()
                assert t.p.wait(timeout=5)!=0,"address change must request managed restart"
                print(f"Address event to exit <= {(time.monotonic()-before)*1000:.1f} ms")
                t.p=None
            try:
                # No network -> address assigned triggers the same managed restart.
                start("-")
                deadline=time.monotonic()+5
                while not (t.state/"managed-ready").exists():
                    assert t.p.poll() is None and time.monotonic()<deadline
                    time.sleep(.05)
                ip("addr","add",A+"/24","dev",IFACE)
                exited()
                start(A);ready(A)
                assert request(A,"/health",by_ip=True)[0]==200
                p=t.state/"pair-url"
                p.unlink(missing_ok=True)
                t.p.send_signal(signal.SIGUSR1)
                deadline=time.monotonic()+5
                while not p.exists():
                    assert time.monotonic()<deadline
                    time.sleep(.05)
                ticket=p.read_text().strip().split("#",1)[1]
                status,h,_=request(A,"/api/pair",body={"ticket":ticket})
                assert status==200
                cookie=next(v for k,v in h.items() if k.lower()=="set-cookie").split(";",1)[0]
                assert request(A,"/api/session",cookie)[0]==200
                assert request(A,"/api/session")[0]==401
                old_leaf=(t.state/"tls/server.pem").read_bytes()
                ip("addr","del",A+"/24","dev",IFACE);exited()
                ip("addr","add",B+"/24","dev",IFACE)
                start(B);ready(B)
                assert (t.state/"tls/server.pem").read_bytes()!=old_leaf
                assert request(B,"/health",by_ip=True)[0]==200
                assert request(B,"/api/session",cookie)[0]==200
                assert request(B,"/api/session")[0]==401
                assert request(B,"/api/metrics")[0]==401
                # Old literal address must not validate as a name on new TLS leaf.
                with socket.create_connection((B,t.port),timeout=2,source_address=(B,0)) as raw:
                    try:
                        with t.ctx.wrap_socket(raw,server_hostname=A):pass
                    except ssl.SSLCertVerificationError:pass
                    else:raise AssertionError("old IP still valid on replacement leaf")
                print("PASS: kernel address changes, DNS-only startup, new IP TLS, same CA, session persistence and old IP rejection")
            finally:t.stop();fixture.close()
    finally:ip("link","del",IFACE)

if __name__=="__main__":main()
