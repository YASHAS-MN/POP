#!/usr/bin/env python3
"""Hermetic tests for app usage, lyrics, song position and GitHub history.
Uses fake playerctl and curl; nothing leaves this machine."""
import datetime,json,os,pathlib,sys,tempfile,time
from v02 import Trial,Fixture
PLAYER=r"""#!/usr/bin/env python3
import sys,os,pathlib
t=pathlib.Path(os.environ['MOCK_SONG']).read_text()
if sys.argv[1]=='metadata': print('Playing\x1fmock\x1fMock Artist\x1f'+t+'\x1f61500000\x1f180000000')
else: pathlib.Path(os.environ['MOCK_ACTION']).write_text(sys.argv[1])
"""
CURL=r"""#!/usr/bin/env python3
import sys,os,json,pathlib
with open(os.environ['MOCK_CURL'],'a') as f: f.write(json.dumps(sys.argv[1:])+'\n')
if 'Broken' in sys.argv[-1]: sys.exit(6)
if 'Unknown' in sys.argv[-1]: print('[]'); sys.exit()
words=['This is where the words go','Each line waits for its moment','The line being sung glows here','The next one waits below it','And it scrolls with the song']
print(json.dumps([{'duration':240.0,'syncedLyrics':'[00:01.00]wrong cut\n[00:02.00]wrong'},
 {'duration':181.0,'syncedLyrics':'\n'.join('[%02d:%02d.00] %s'%((40+i*10)//60,(40+i*10)%60,w) for i,w in enumerate(words))}]))
"""
def setup(base,trial):
    home=base/"home";bin=base/"bin";bin.mkdir();today=datetime.date.today()
    for d in (".config/magellan-dial",".cache/magellan-dial",".local/state/noctalia"):(home/d).mkdir(parents=True)
    (home/".config/magellan-dial/dial.conf").write_text("github = test-user\n")
    (home/".cache/magellan-dial/contributions-test-user.txt").write_text("".join(f"{today-datetime.timedelta(days=n)} {[2,1,4,0,3,1,0][n%7]}\n" for n in range(200)))
    (home/".local/state/noctalia/screen_time.json").write_text(json.dumps({str(today):{"hourly":[1500]*24,"apps":{"google-chrome":9000,"chrome":600,"com.anthropic.Claude":7000,"org.gnome.Terminal":3000,"nemo":300,"md.obsidian.Obsidian":1200}}}))
    for n,c in (("playerctl",PLAYER),("curl",CURL)):(bin/n).write_text(c);(bin/n).chmod(0o700)
    (base/"song").write_text("Mock Song (Official Video)")
    trial.env.update(HOME=str(home),XDG_CONFIG_HOME=str(home/".config"),XDG_CACHE_HOME=str(home/".cache"),XDG_STATE_HOME=str(home/".local/state"),
        PATH=str(bin)+":"+os.environ["PATH"],MOCK_SONG=str(base/"song"),MOCK_ACTION=str(base/"action"),MOCK_CURL=str(base/"curl-log"))
def run():
    with tempfile.TemporaryDirectory(prefix="pop-v05-") as tmp:
        base=pathlib.Path(tmp);fixture=Fixture(base);trial=Trial(base,fixture);setup(base,trial)
        calls=lambda:[json.loads(l) for l in (base/"curl-log").read_text().splitlines()] if (base/"curl-log").exists() else []
        try:
            ticket=trial.start();paths=("/api/usage/cpu","/api/usage/ram","/api/lyrics")
            for p in paths:assert trial.request("GET",p)[0]==401,p
            assert trial.request("GET","/api/android/update")[0]==401
            code=f"{int(ticket[:8],16)%100_000_000:08d}"
            status,h,_=trial.request("POST","/api/pair",body={"ticket":code})
            assert status==200
            assert trial.request("POST","/api/pair",body={"ticket":ticket})[0]==401
            cookie=next(v for k,v in h.items() if k.lower()=="set-cookie").split(";",1)[0]
            assert trial.request("GET","/api/android/update",cookie)[0]==404
            apk=trial.state/"android-update.apk";apk.write_bytes(b"test APK payload")
            status,headers,data=trial.request("GET","/api/android/update",cookie)
            assert status==200 and data==b"test APK payload" and headers["content-type"]=="application/vnd.android.package-archive"
            assert trial.request("GET","/api/android/update")[0]==401
            apk.write_bytes(b"x"*(2*1024*1024+1))
            assert trial.request("GET","/api/android/update",cookie)[0]==404
            apk.unlink()
            for p in paths:assert trial.request("GET",p,cookie)[0]==403,p
            assert calls()==[]
            s=json.loads(trial.request("GET","/api/session",cookie)[2]);assert not s["can_control"] and not s["can_power"]
            for p,m in (("/logo.svg","image/svg+xml"),("/halo.png","image/png")):
                c,h,d=trial.request("GET",p);assert c==200 and h["content-type"]==m and d
            trial.stop();trial.start("--enable-desktop-controls")
            def get(p,want=200):
                c,_,d=trial.request("GET",p,cookie);assert c==want,(p,c);return json.loads(d) if c==200 else None
            for kind,limit in (("cpu",100),("ram",1e7)):
                v=get("/api/usage/"+kind);assert 0<=v["total"]<=limit and len(v["apps"])<=5
                assert all(set(a)=={"name","value"} for a in v["apps"])
                assert [a["value"] for a in v["apps"]]==sorted((a["value"] for a in v["apps"]),reverse=True)
                get("/api/usage/"+kind,429);time.sleep(1.05)
            a=get("/api/activity");assert a["screen"]["apps"][0]=={"name":"Chrome","seconds":9600}
            r=a["github"]["recent"];assert len(r)==97 and r[:4]==[2,1,4,0] and a["github"]["days"]==3
            year=a["github"]["year"];assert len(year)==365 and year[:97]==r and year[199] is not None and year[200] is None
            n=get("/api/media")["now"];assert n["position"]==61.5 and n["length"]==180
            l=get("/api/lyrics");assert l["lines"][0]==[40.0,"This is where the words go"] and len(l["lines"])==5
            assert len(calls())==1
            args=calls()[0];assert args[-2]=="--" and args[-1]=="https://lrclib.net/api/search?track_name=Mock%20Song&artist_name=Mock%20Artist" and "=https" in args
            time.sleep(2.1);assert get("/api/lyrics")==l and len(calls())==1,"a song is looked up once"
            (base/"song").write_text("Unknown");time.sleep(2.1);assert get("/api/lyrics")["lines"]==[]
            (base/"song").write_text("Broken\"; rm -rf $HOME `x`");time.sleep(2.1);get("/api/lyrics",503)
            assert all(c.isalnum() or c in "-_.~%=&?:/" for c in calls()[-1][-1]),"song text must be encoded"
            print("PASS: app usage, merged app names, GitHub history, song position, timed lyrics for the right recording, one lookup per song, and no lookups without local opt-in")
        finally:trial.stop();fixture.close()
if __name__=="__main__":run()
