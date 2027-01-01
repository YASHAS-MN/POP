#!/usr/bin/env python3
"""Hermetic activity, media and spectrum tests; no real media or desktop changes."""
import datetime,json,os,pathlib,struct,tempfile,time
from v02 import Trial,Fixture

def send(s,msg):
    msg=msg.encode();mask=os.urandom(4)
    s.sendall(bytes([129,128|len(msg)])+mask+bytes(v^mask[i%4] for i,v in enumerate(msg)))

def receive(f):
    x=f.read(2)
    assert len(x)==2 and x[0]==129,x
    n=x[1]
    if n==126:n=struct.unpack("!H",f.read(2))[0]
    return json.loads(f.read(n))

def run():
    with tempfile.TemporaryDirectory(prefix="pop-v04-") as tmp:
        base=pathlib.Path(tmp); fixture=Fixture(base); trial=Trial(base,fixture)
        try:
            home=base/"home"; bin=base/"bin";bin.mkdir()
            today=datetime.date.today()
            config=home/".config/magellan-dial";config.mkdir(parents=True)
            cache=home/".cache/magellan-dial";cache.mkdir(parents=True)
            sd=home/".local/state/noctalia";sd.mkdir(parents=True)
            (config/"dial.conf").write_text("github = test-user\n")
            (cache/"contributions-test-user.txt").write_text("".join(f"{today-datetime.timedelta(days=n)} {int(n in (1,2))}\n" for n in (3,2,1,0)))
            (sd/"screen_time.json").write_text(json.dumps({str(today):{"hourly":[60]*24,"apps":{"fake-app":1200}}}))
            for name,code in {
                "playerctl":"""#!/usr/bin/env python3
import sys,os,pathlib
p=pathlib.Path(os.environ['MOCK_ACTION'])
if sys.argv[1]=='metadata':
    print('Playing\\x1fmockplayer\\x1fMock Artist\\x1fMock Song')
elif sys.argv[1:] in (['play-pause'],['previous'],['next']):
    p.write_text(sys.argv[1])
else: sys.exit(1)
""",
                "cava":"""#!/usr/bin/env python3
import os,pathlib,time
pathlib.Path(os.environ['MOCK_CAVA']).write_text(str(os.getpid()))
while True:
    print('1;2;3;4;5;6;7;8;9;10;11;12;13;14;15;16;',flush=True)
    time.sleep(.1)
"""
            }.items():
                p=bin/name;p.write_text(code);p.chmod(0o700)
            trial.env.update(HOME=str(home),XDG_CONFIG_HOME=str(home/".config"),
                             XDG_CACHE_HOME=str(home/".cache"),XDG_STATE_HOME=str(home/".local/state"),
                             PATH=str(bin)+":"+os.environ["PATH"],MOCK_ACTION=str(base/"action"),MOCK_CAVA=str(base/"cava-pid"))
            ticket=trial.start()
            assert trial.request("GET","/api/media")[0]==401
            assert trial.request("GET","/api/activity")[0]==401
            assert trial.websocket(path="/api/spectrum")[0]==401
            status,headers,_=trial.request("POST","/api/pair",body={"ticket":ticket});assert status==200
            cookie=next(v for k,v in headers.items() if k.lower()=="set-cookie").split(";",1)[0]
            assert trial.request("GET","/api/activity",cookie)[0]==403
            assert trial.websocket(cookie,path="/api/spectrum")[0]==403
            trial.stop();trial.start("--enable-desktop-controls")
            assert trial.request("GET","/api/session",cookie)[0]==200
            code,_,data=trial.request("GET","/api/activity",cookie);assert code==200
            d=json.loads(data);assert d["screen"]["seconds"]==1440 and d["screen"]["apps"][0]["name"]=="Fake-app"
            assert d["github"]["days"]==2 and not d["github"]["today_active"]
            code,_,data=trial.request("GET","/api/media",cookie);assert code==200
            d=json.loads(data);assert d["now"]["title"]=="Mock Song" and d["can_control"]
            assert trial.request("POST","/api/media/action",cookie,{"id":"next;evil"})[0]==400
            assert trial.request("POST","/api/media/action",cookie,{"id":"next"},origin="https://evil.example")[0]==403
            assert trial.request("POST","/api/media/action",cookie,{"id":"next"})[0]==200
            assert (base/"action").read_text()=="next"
            assert trial.websocket(cookie,"https://evil.example",path="/api/spectrum")[0]==403
            status,s,f=trial.websocket(cookie,path="/api/spectrum");assert status==101
            with s,f:
                time.sleep(.25);assert not (base/"cava-pid").exists()
                send(s,"spectrum");assert receive(f)["bars"]==list(range(1,17))
                assert trial.websocket(cookie,path="/api/spectrum")[0]==503
                pid=int((base/"cava-pid").read_text())
            deadline=time.monotonic()+8
            while pathlib.Path(f"/proc/{pid}").exists() and time.monotonic()<deadline:time.sleep(.1)
            assert not pathlib.Path(f"/proc/{pid}").exists(),"capture did not stop"
            print("PASS: authenticated opt-in activity, existing session, local screen time/streak, media allowlist, spectrum start/stop and single capture")
        finally:trial.stop();fixture.close()
if __name__=="__main__":run()
