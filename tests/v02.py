#!/usr/bin/env python3
"""End-to-end TLS, pairing, WS, persistence, and mock Hyprland tests.
Run as a normal user after building backend/target/release/pop."""
import base64, contextlib, hashlib, http.client, json, os, pathlib, re, secrets, socket, ssl, struct, subprocess, tempfile, threading, time
ROOT=pathlib.Path(__file__).resolve().parents[1]
BIN=ROOT/"backend/target/release/pop"
TOKEN_RE=re.compile(r"https://127\.0\.0\.1:\d+/#([0-9a-f]{64})")

def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1",0));return s.getsockname()[1]

class Fixture:
    def __init__(self,base):
        self.path=base/"hypr"/"fixture_1"/".socket.sock";self.path.parent.mkdir(parents=True)
        self.sock=socket.socket(socket.AF_UNIX);self.sock.bind(str(self.path));self.sock.listen()
        self.sock.settimeout(.1);self.stop=False;self.commands=[];self.active=1;self.name="1"
        self.thread=threading.Thread(target=self.serve,daemon=True);self.thread.start()
    def serve(self):
        while not self.stop:
            try:c,_=self.sock.accept()
            except socket.timeout:continue
            except OSError:break
            with c:
                c.settimeout(1)
                try:
                    q=c.recv(1024).decode();self.commands.append(q)
                    if q=="j/workspaces":r=[{"id":1,"windows":2},{"id":2,"windows":1}]
                    elif q=="j/activeworkspace":r={"id":self.active,"name":self.name}
                    elif q=="j/clients":r=[{"mapped":True,"address":"0x123","class":"Terminal","title":"PRIVATE TITLE","workspace":{"id":1},"focusHistoryID":0},{"mapped":True,"address":"0x456","class":"Chrome","workspace":{"id":2},"focusHistoryID":1},{"mapped":False,"address":"0x789","class":"Hidden"}]
                    elif q=="j/binds":r=[{"key":"T","modmask":64,"dispatcher":"exec","arg":"gnome-terminal"},{"key":"X","modmask":64,"dispatcher":"exec","arg":"PRIVATE ARG"},{"key":"2","modmask":64,"dispatcher":"workspace","arg":"2"}]
                    elif q=="/dispatch workspace 2":self.active=2;self.name="2";c.sendall(b"ok");continue
                    elif q=="/dispatch workspace name:desktop":self.name="desktop";c.sendall(b"ok");continue
                    elif q=="/dispatch workspace previous":self.name="2";c.sendall(b"ok");continue
                    elif q in ("/dispatch closewindow address:0x123","/dispatch focuswindow address:0x123","/dispatch exec gnome-terminal","/dispatch exec google-chrome","/dispatch exec gtk-launch md.obsidian.Obsidian","/dispatch exec zed","/dispatch exec nemo","/dispatch exec ~/.config/magellan-atlas/magellan-atlas","/dispatch exec noctalia msg nightlight-force-toggle","/dispatch exec noctalia msg session lock"):c.sendall(b"ok");continue
                    else:c.sendall(b"invalid");continue
                    c.sendall(json.dumps(r).encode())
                except (OSError,UnicodeError):pass
    def close(self):
        self.stop=True;self.thread.join(timeout=2);self.sock.close()

class Trial:
    def __init__(self,base,fixture):
        self.base=base;self.state=base/"state";self.port=free_port();self.origin=f"https://127.0.0.1:{self.port}"
        self.env={**os.environ,"POP_STATE_DIR":str(self.state),"XDG_RUNTIME_DIR":str(base),"HYPRLAND_INSTANCE_SIGNATURE":"fixture_1"}
        subprocess.run(["bash",str(ROOT/"scripts/tls.sh"),"127.0.0.1"],env=self.env,check=True,stdout=subprocess.DEVNULL)
        self.ctx=ssl.create_default_context(cafile=str(self.state/"tls/ca.crt"))
        self.fixture=fixture;self.p=None
    def start(self,*args):
        self.log=self.base/"server.log"
        with self.log.open("wb") as out:
            self.p=subprocess.Popen([str(BIN),"--bind","127.0.0.1","--port",str(self.port),"--web",str(ROOT/"web"),"--state-dir",str(self.state),*args],env=self.env,stdout=out,stderr=subprocess.STDOUT)
        deadline=time.monotonic()+8
        try:
            while time.monotonic()<deadline:
                if self.p.poll() is not None:break
                try:
                    if self.request("GET","/health")[0]==200:
                        m=TOKEN_RE.search(self.log.read_text());return m.group(1) if m else None
                except OSError:pass
                time.sleep(.05)
            raise RuntimeError("POP failed to start; inspect TLS config or build output (pairing secrets omitted)")
        except BaseException:self.stop();raise
    def stop(self):
        if self.p is not None:
            if self.p.poll() is None:
                self.p.terminate()
                try:self.p.wait(3)
                except subprocess.TimeoutExpired:self.p.kill();self.p.wait()
            self.p=None
    def request(self,method,path,cookie=None,body=None,origin=None,host=None,ctx=None):
        h={}
        if cookie:h["Cookie"]=cookie
        if host:h["Host"]=host
        if method=="POST":h["Origin"]=origin if origin is not None else self.origin
        if body is not None:h["Content-Type"]="application/json";body=json.dumps(body)
        c=http.client.HTTPSConnection("127.0.0.1",self.port,context=ctx or self.ctx,timeout=4)
        try:
            c.request(method,path,body=body,headers=h);r=c.getresponse();return r.status,dict(r.getheaders()),r.read()
        finally:c.close()
    def websocket(self,cookie=None,origin=None,hostname="127.0.0.1",path="/api/ws"):
        raw=socket.create_connection(("127.0.0.1",self.port),timeout=3)
        s=self.ctx.wrap_socket(raw,server_hostname=hostname)
        f=s.makefile("rb")
        key=base64.b64encode(os.urandom(16)).decode()
        ws_origin=origin or f"https://{hostname}:{self.port}"
        req=f"GET {path} HTTP/1.1\r\nHost: {hostname}:{self.port}\r\nOrigin: {ws_origin}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n"
        if cookie:req+=f"Cookie: {cookie}\r\n"
        s.sendall((req+"\r\n").encode())
        status=int(f.readline().split()[1]);heads={}
        while True:
            line=f.readline()
            if line==b"\r\n":break
            if not line:raise EOFError("short WS handshake")
            k,v=line.decode().split(":",1);heads[k.lower()]=v.strip()
        if status!=101:f.close();s.close();return status,None,None
        assert heads["sec-websocket-accept"]==base64.b64encode(hashlib.sha1((key+"258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
        return status,s,f

def ws_metrics(s,f):
    msg=b"metrics";mask=os.urandom(4)
    s.sendall(bytes([129,128|len(msg)])+mask+bytes(v^mask[i%4] for i,v in enumerate(msg)))
    a,b=f.read(2);assert a==129 and b<128
    n=b
    if n==126:n=struct.unpack("!H",f.read(2))[0]
    elif n==127:n=struct.unpack("!Q",f.read(8))[0]
    return json.loads(f.read(n))

def run():
    assert BIN.exists(),"Run bash build.sh first"
    with tempfile.TemporaryDirectory(prefix="pop-v02-test-") as tmp:
        base=pathlib.Path(tmp);fixture=Fixture(base)
        try:
            trial=Trial(base,fixture)
            try:
                ticket=trial.start();assert ticket
                assert trial.request("GET","/api/metrics")[0]==401
                assert trial.request("GET","/api/desktop")[0]==401
                assert trial.request("GET","/health",host="evil.example")[0]==403
                assert trial.request("POST","/api/pair",body={"ticket":ticket},origin="https://evil.example")[0]==403
                assert trial.request("POST","/api/pair",body={"ticket":"0"*64})[0]==401
                try:trial.request("GET","/health",ctx=ssl.create_default_context())
                except ssl.SSLCertVerificationError:pass
                else:raise AssertionError("untrusted certificate accepted")
                with socket.create_connection(("127.0.0.1",trial.port),timeout=2) as c:
                    c.sendall(b"GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n")
                    try:raw=c.recv(128)
                    except (ConnectionResetError,socket.timeout):raw=b""
                    assert b"200 OK" not in raw
                status,headers,_=trial.request("POST","/api/pair",body={"ticket":ticket});assert status==200
                set_cookie=next(v for k,v in headers.items() if k.lower()=="set-cookie")
                assert all(x in set_cookie for x in ("Secure","HttpOnly","SameSite=Strict","Path=/"))
                cookie=set_cookie.split(";",1)[0];assert cookie.startswith("__Host-pop=")
                assert cookie.split("=",1)[1] not in (trial.state/"session").read_text()
                assert (trial.state/"session").stat().st_mode&0o077==0
                assert trial.request("POST","/api/pair",body={"ticket":ticket})[0]==401
                assert trial.request("GET","/api/session",cookie)[0]==200
                assert trial.websocket()[0]==401
                assert trial.websocket(cookie,"https://evil.example")[0]==403
                status,s,f=trial.websocket(cookie);assert status==101
                with s,f:
                    data=ws_metrics(s,f);assert data["ram_total_mib"]>0 and 0<=data["cpu"]<=100
                status,s,f=trial.websocket(cookie);assert status==101
                with s,f:assert ws_metrics(s,f)["uptime_sec"]>=0
                status,_,data=trial.request("GET","/api/desktop",cookie);assert status==200
                data=json.loads(data);assert data["active"]==1 and data["client_count"]==2 and not data["can_switch"]
                assert trial.request("POST","/api/workspace",cookie,{"id":2})[0]==403
                trial.stop();assert trial.start("--enable-workspace-switch") is None
                assert trial.request("GET","/api/session",cookie)[0]==200
                assert trial.request("POST","/api/workspace",cookie,{"id":"2; exec anything"})[0]==400
                assert trial.request("POST","/api/workspace",cookie,{"id":2},origin="https://evil.example")[0]==403
                assert trial.request("POST","/api/workspace",cookie,{"id":2})[0]==200
                assert fixture.active==2 and fixture.commands.count("/dispatch workspace 2")==1
                assert trial.request("POST","/api/logout",cookie)[0]==200
                assert trial.request("GET","/api/session",cookie)[0]==401
                assert trial.websocket(cookie)[0]==401
                trial.stop();assert trial.start() is not None
                assert trial.request("GET","/api/session",cookie)[0]==401
                print("PASS: trusted TLS, plaintext rejection, host/origin checks, one-time pairing, cookie persistence, authenticated WSS/reconnection, revocation and restricted Hyprland IPC")
            finally:trial.stop()
        finally:fixture.close()
if __name__=="__main__":run()
