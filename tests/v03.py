#!/usr/bin/env python3
"""Mock compositor only; never issue a real valid power confirmation."""
import json,pathlib,tempfile,time
from v02 import Trial,Fixture
def run():
    with tempfile.TemporaryDirectory(prefix="pop-v03-") as tmp:
        base=pathlib.Path(tmp);fixture=Fixture(base);trial=Trial(base,fixture)
        try:
            ticket=trial.start()
            status,heads,_=trial.request("POST","/api/pair",body={"ticket":ticket})
            assert status==200
            cookie=heads["set-cookie"].split(";",1)[0] if "set-cookie" in heads else next(v for k,v in heads.items() if k.lower()=="set-cookie").split(";",1)[0]
            def get(path):return trial.request("GET",path,cookie)
            def post(path,body,origin=None):return trial.request("POST",path,cookie,body,origin=origin)
            assert post("/api/action",{"id":"terminal"})[0]==403
            assert post("/api/window/close",{"id":"0x123"})[0]==403
            assert get("/api/atlas")[0]==403
            assert post("/api/power/prepare",{"action":"shutdown"})[0]==403
            trial.stop()
            # Simulate user manager started before Hyprland imported its signature.
            trial.env.pop("HYPRLAND_INSTANCE_SIGNATURE",None)
            trial.start("--enable-desktop-controls")
            status,_,data=get("/api/desktop");assert status==200
            state=json.loads(data);assert state["can_control"] and state["can_switch"] and not state["can_power"]
            assert len(state["windows"])==2 and b"PRIVATE TITLE" not in data and b"Hidden" not in data
            assert trial.request("POST","/api/action",body={"id":"terminal"})[0]==401
            assert post("/api/action",{"id":"terminal"},origin="https://evil.example")[0]==403
            assert post("/api/action",{"id":"terminal; arbitrary"})[0]==400
            assert post("/api/focus",{"id":"0x123; arbitrary"})[0]!=200
            time.sleep(.8)
            assert post("/api/focus",{"id":"0x123"})[0]==200
            assert fixture.commands[-1]=="/dispatch focuswindow address:0x123"
            time.sleep(.8)
            assert post("/api/focus",{"id":"0x999"})[0]!=200
            assert "/dispatch focuswindow address:0x999" not in fixture.commands
            assert trial.request("POST","/api/window/close",body={"id":"0x123"})[0]==401
            assert post("/api/window/close",{"id":"0x123"},origin="https://evil.example")[0]==403
            for bad in ("0x123; arbitrary","0x999","0x789"):
                time.sleep(.8);assert post("/api/window/close",{"id":bad})[0]!=200
                assert "/dispatch closewindow address:"+bad not in fixture.commands
            time.sleep(.8);assert post("/api/window/close",{"id":"0x123"})[0]==200
            assert fixture.commands[-1]=="/dispatch closewindow address:0x123"
            for action in ("terminal","chrome","obsidian","zed","files","atlas","nightlight","lock","desktop","desktop"):
                time.sleep(.8);assert post("/api/action",{"id":action})[0]==200,action
            assert "/dispatch exec gtk-launch md.obsidian.Obsidian" in fixture.commands
            assert "/dispatch exec noctalia msg nightlight-force-toggle" in fixture.commands
            assert fixture.commands[-1]=="/dispatch workspace previous"
            status,_,data=get("/api/atlas");assert status==200
            assert b"PRIVATE ARG" not in data and len(json.loads(data)["bindings"])==3
            assert post("/api/power/prepare",{"action":"suspend"})[0]==403
            trial.stop();trial.start("--enable-desktop-controls","--enable-power-controls")
            assert post("/api/power/confirm",{"action":"shutdown","challenge":"bogus"})[0]==403
            status,_,data=post("/api/power/prepare",{"action":"shutdown"})
            assert status==200
            challenge=json.loads(data)["challenge"]
            assert post("/api/power/confirm",{"action":"restart","challenge":challenge})[0]==403
            assert post("/api/power/confirm",{"action":"shutdown","challenge":challenge})[0]==403
            print("PASS: socket discovery, opt-in controls, app list privacy, address validation, fixed launch/atlas/nightlight/lock/show-desktop IPC, origin and session checks, invalid/replayed power confirmation rejection")
        finally:trial.stop();fixture.close()
if __name__=="__main__":run()
