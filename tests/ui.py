#!/usr/bin/env python3
"""Drives all five pages in headless Chrome against a private, mocked POP.
Needs Node 22+ and google-chrome. Never enables power control: restart replies
are faked inside the page. Screenshots: python3 tests/ui.py [OUTPUT_DIR]"""
import pathlib,subprocess,sys,tempfile
import v05
from v02 import Trial,Fixture
CAVA="""#!/usr/bin/env python3
import time
while True:
    print('62;85;100;78;90;66;50;71;58;40;47;30;36;22;16;10;',flush=True);time.sleep(.1)
"""
def run():
    with tempfile.TemporaryDirectory(prefix="pop-ui-") as tmp:
        base=pathlib.Path(tmp);fixture=Fixture(base);trial=Trial(base,fixture);v05.setup(base,trial)
        cava=base/"bin/cava";cava.write_text(CAVA);cava.chmod(0o700)
        out=pathlib.Path(sys.argv[1]).resolve() if len(sys.argv)>1 else base
        try:
            ticket=trial.start("--enable-desktop-controls")
            script=pathlib.Path(__file__).parent/"ui/check.js"
            return subprocess.run(["node",str(script),trial.origin,ticket,str(out)],timeout=110).returncode
        finally:trial.stop();fixture.close()
if __name__=="__main__":sys.exit(run())
