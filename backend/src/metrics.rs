// Linux telemetry port of POP v0.1. No sampling timers or subprocesses.
use std::{fs, io::{BufRead, BufReader}, path::{Path, PathBuf}, time::Instant};

fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p).unwrap_or_default()
}
fn num(p: impl AsRef<Path>) -> Option<i64> {
    read(p).split_whitespace().next()?.parse().ok()
}
fn entries(p: &str) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(p).into_iter().flatten().filter_map(Result::ok).map(|e| e.path())
}
fn name(p: &Path) -> &str {
    p.file_name().and_then(|s| s.to_str()).unwrap_or("")
}
fn numbers(s: &str) -> impl Iterator<Item = u64> + '_ {
    s.split_whitespace().map_while(|v| v.parse().ok())
}
fn cpu_times() -> (u64,u64) {
    let mut line = String::new();
    if let Ok(f) = fs::File::open("/proc/stat") {
        let _ = BufReader::new(f).read_line(&mut line);
    }
    let mut t = [0u64;8];
    for (slot,v) in t.iter_mut().zip(numbers(line.trim_start_matches("cpu"))) {*slot=v;}
    (t.iter().sum(),t[3]+t[4])
}
fn iface() -> String {
    read("/proc/net/route").lines().skip(1).find_map(|l| {
        let mut f=l.split_whitespace();
        let id=f.next()?;
        (f.next()?=="00000000").then(||id.to_owned())
    }).unwrap_or_default()
}
fn net_times(iface: &str) -> (u64,u64) {
    for l in read("/proc/net/dev").lines() {
        if let Some((n,v))=l.split_once(':') {
            if n.trim()==iface {
                let mut a=numbers(v);
                return (a.next().unwrap_or(0),a.nth(7).unwrap_or(0))
            }
        }
    }
    (0,0)
}
fn disk() -> String {
    let mut sd=String::new();
    for p in entries("/sys/block") {
        let n=name(&p);
        if n.starts_with("nvme") {return n.to_owned()}
        if sd.is_empty() && n.starts_with("sd") {sd=n.to_owned();}
    }
    sd
}
fn disk_times(d: &str) -> (u64,u64) {
    if d.is_empty() {return (0,0)}
    let s=read(Path::new("/sys/block").join(d).join("stat"));
    let mut a=numbers(&s);
    let r=a.nth(2).unwrap_or(0);
    let w=a.nth(3).unwrap_or(0);
    (r.saturating_mul(512),w.saturating_mul(512))
}
fn mem() -> [u64;4] {
    let mut m=[0;4];
    for l in read("/proc/meminfo").lines() {
        if let Some((k,v))=l.split_once(':') {
            let i=match k {"MemTotal"=>0,"MemAvailable"=>1,"SwapTotal"=>2,"SwapFree"=>3,_=>continue};
            m[i]=numbers(v).next().unwrap_or(0);
        }
    }
    m
}
fn temp() -> Option<f64> {
    for driver in ["k10temp","coretemp"] {
        for p in entries("/sys/class/hwmon") {
            if name(&p).starts_with("hwmon") && read(p.join("name")).trim()==driver {
                if let Some(v)=num(p.join("temp1_input")) {return Some(v as f64/1000.0)}
            }
        }
    }
    None
}
fn gpu() -> (i64,i64) {
    let mut sleeping=-1;
    // Select the NVIDIA display function, not its HDMI audio function.
    // Do not query NVIDIA's device node or run nvidia-smi.
    for p in entries("/sys/bus/pci/devices") {
        if read(p.join("vendor")).trim()=="0x10de" && read(p.join("class")).trim().starts_with("0x03") {
            let status=read(p.join("power/runtime_status"));
            sleeping=match status.trim() {"suspended"=>1,"active"=>0,_=>-1};
            break;
        }
    }
    let mut load=-1;
    for p in entries("/sys/class/drm") {
        let n=name(&p);
        if n.starts_with("card") && !n.contains('-') &&
            read(p.join("device/vendor")).trim()=="0x1002" {
            load=num(p.join("device/gpu_busy_percent")).filter(|v|(0..=100).contains(v)).unwrap_or(-1);
            break;
        }
    }
    (load,sleeping)
}
fn power()->(i64,i64) {
    let (mut battery,mut ac)=(-1,-1);
    for p in entries("/sys/class/power_supply") {
        let kind=read(p.join("type"));
        if kind.trim().is_empty() || read(p.join("scope")).trim()=="Device" {continue}
        if kind.trim()=="Battery" {
            if battery<0 {battery=num(p.join("capacity")).filter(|v|(0..=100).contains(v)).unwrap_or(-1);}
        } else if let Some(v)=num(p.join("online")).filter(|v|*v==0||*v==1) {
            ac=ac.max(v);
        }
    }
    (battery,ac)
}
fn storage()->(f64,f64) {
    // SAFETY: statvfs initializes the output on success; path is NUL terminated.
    let mut st=std::mem::MaybeUninit::<libc::statvfs>::uninit();
    unsafe {
        if libc::statvfs(b"/\0".as_ptr().cast(),st.as_mut_ptr())!=0 {return (-1.0,-1.0)}
        let st=st.assume_init();
        if st.f_blocks==0 {return (-1.0,-1.0)}
        let scale=st.f_frsize as f64/1073741824.0;
        ((st.f_blocks-st.f_bfree) as f64*scale,st.f_blocks as f64*scale)
    }
}
pub struct Metrics {
    iface:String,disk:String, cpu:(u64,u64), net:(u64,u64), io:(u64,u64),
    sampled:Instant, pct:f64, rates:[f64;3],
}
impl Metrics {
    pub fn new()->Self {
        let iface=iface(); let disk=disk();
        Self {net:net_times(&iface),io:disk_times(&disk),cpu:cpu_times(),
              iface,disk,sampled:Instant::now(),pct:0.0,rates:[0.0;3]}
    }
    pub fn json(&mut self)->String {
        let now=Instant::now(); let dt=now.duration_since(self.sampled).as_secs_f64();
        if dt>=1.0 {
            let c=cpu_times();
            if c.0>self.cpu.0 && c.1>=self.cpu.1 {
                self.pct=(100.0*(1.0-(c.1-self.cpu.1) as f64/(c.0-self.cpu.0) as f64)).clamp(0.0,100.0);
            }
            let n=iface();
            if n!=self.iface {self.iface=n; self.net=net_times(&self.iface);}
            let net=net_times(&self.iface); let io=disk_times(&self.disk);
            self.rates=[net.0.saturating_sub(self.net.0) as f64/dt,
                        net.1.saturating_sub(self.net.1) as f64/dt,
                        if io.0>=self.io.0 && io.1>=self.io.1 {
                            ((io.0-self.io.0) as f64+(io.1-self.io.1) as f64)/dt
                        } else {0.0}];
            self.cpu=c; self.net=net; self.io=io; self.sampled=now;
        }
        let m=mem(); let t=temp(); let (used,total)=storage(); let (battery,ac)=power();
        let (amd,nvidia)=gpu();
        let uptime=read("/proc/uptime").split_whitespace().next()
            .and_then(|n|n.parse::<f64>().ok()).filter(|n|n.is_finite()).unwrap_or(0.0);
        // Numeric-only payload, same names, precision and units as C.
        format!(concat!("{{\"cpu\":{:.1},\"cpu_temp\":{:.1},\"cpu_temp_available\":{},",
          "\"ram_used_mib\":{:.1},\"ram_total_mib\":{:.1},\"swap_used_mib\":{:.1},",
          "\"battery\":{},\"ac\":{},\"amd_gpu\":{},\"nvidia_sleeping\":{},",
          "\"net_down_bps\":{:.0},\"net_up_bps\":{:.0},\"disk_bps\":{:.0},",
          "\"storage_used_gib\":{:.1},\"storage_total_gib\":{:.1},\"uptime_sec\":{:.0}}}"),
          self.pct,t.unwrap_or(-1.0),t.is_some(),m[0].saturating_sub(m[1]) as f64/1024.0,
          m[0] as f64/1024.0,m[2].saturating_sub(m[3]) as f64/1024.0,
          battery,ac,amd,nvidia,self.rates[0],self.rates[1],self.rates[2],used,total,uptime)
    }
}
