// Per-application CPU and memory, read from /proc only while the phone has a side open.
// No timer, no subprocess, no command lines: only program names and totals leave the PC.
use crate::names::friendly;
use serde_json::{json,Value};
use std::{collections::HashMap,fs,io::Read,os::unix::fs::MetadataExt,time::{Duration,Instant}};

const TOP:usize=5;
// Smaller processes use resident minus shared pages; walking their maps is not worth the time.
const EXACT_KIB:u64=16*1024;
struct Proc{pid:u32,start:u64,ticks:u64,rss_kib:u64,name:Option<String>}
pub struct Snapshot{taken:Instant,total:u64,idle:u64,ticks:HashMap<(u32,u64),u64>}
impl Snapshot{pub fn fresh(&self)->bool{self.taken.elapsed()<Duration::from_secs(10)}
    pub fn old_enough(&self)->bool{self.taken.elapsed()>=Duration::from_millis(400)}}

fn small(path:&str,buf:&mut String)->Option<()>{
    buf.clear();fs::File::open(path).ok()?.take(65536).read_to_string(buf).ok().map(|_|())
}
fn stat(s:&str)->Option<(u64,u64,u64)>{
    // The name may contain spaces and brackets, so split after the last ')'.
    let f:Vec<&str>=s[s.rfind(')')?+1..].split_whitespace().collect();
    let n=|i:usize|f.get(i).and_then(|v|v.parse::<u64>().ok());
    Some((n(11)?+n(12)?,n(19)?,n(21)?))
}
fn processes()->Vec<Proc>{
    let page=(unsafe{libc::sysconf(libc::_SC_PAGESIZE)}.max(4096) as u64)/1024;
    let mut out=Vec::new();let mut buf=String::new();
    for e in fs::read_dir("/proc").into_iter().flatten().flatten(){
        let Some(pid)=e.file_name().to_str().and_then(|s|s.parse::<u32>().ok())else{continue};
        if small(&format!("/proc/{pid}/stat"),&mut buf).is_none(){continue}
        let Some((ticks,start,pages))=stat(&buf)else{continue};
        let name=fs::read_link(format!("/proc/{pid}/exe")).ok()
            .and_then(|p|p.file_name().map(|n|friendly(n.to_string_lossy().trim_end_matches(" (deleted)"))));
        out.push(Proc{pid,start,ticks,rss_kib:pages*page,name});
    }
    out
}
fn cpu_total()->(u64,u64){
    let mut b=String::new();
    if small("/proc/stat",&mut b).is_none(){return (0,0)}
    let t:Vec<u64>=b.lines().next().unwrap_or("").split_whitespace().skip(1).take(8).filter_map(|v|v.parse().ok()).collect();
    (t.iter().sum(),t.get(3).unwrap_or(&0)+t.get(4).unwrap_or(&0))
}
fn rank(by:HashMap<String,f64>,total:f64)->Value{
    let mut v:Vec<_>=by.into_iter().filter(|(_,n)|*n>0.0).collect();
    v.sort_unstable_by(|a,b|b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(TOP);
    let rest=(total-v.iter().map(|x|x.1).sum::<f64>()).max(0.0);
    let round=|n:f64|(n*10.0).round()/10.0;
    json!({"total":round(total),"apps":v.iter().map(|(n,x)|json!({"name":n,"value":round(*x)})).collect::<Vec<_>>(),"others":round(rest)})
}
pub fn snapshot()->Snapshot{measure(None).0}
/// CPU share of the whole machine since `before`, grouped by application.
pub fn cpu(before:&Snapshot)->(Snapshot,Value){let (s,v)=measure(Some(before));(s,v.unwrap_or(Value::Null))}
fn measure(before:Option<&Snapshot>)->(Snapshot,Option<Value>){
    let ps=processes();let (total,idle)=cpu_total();
    let value=before.map(|b|{
        let span=total.saturating_sub(b.total) as f64;
        let mut by=HashMap::new();
        if span<=0.0{return rank(by,0.0)}
        for p in &ps{
            // A process started since the last look counts from zero.
            let old=b.ticks.get(&(p.pid,p.start)).copied().unwrap_or(0);
            let used=p.ticks.saturating_sub(old) as f64*100.0/span;
            if used>0.0{*by.entry(p.name.clone().unwrap_or_else(||"System".into())).or_insert(0.0)+=used}
        }
        rank(by,(100.0-idle.saturating_sub(b.idle) as f64*100.0/span).clamp(0.0,100.0))
    });
    (Snapshot{taken:Instant::now(),total,idle,ticks:ps.iter().map(|p|((p.pid,p.start),p.ticks)).collect()},value)
}
/// Memory in MiB by application. Shared pages are divided fairly (PSS) for larger processes.
pub fn memory()->Value{
    let me=unsafe{libc::geteuid()};let mut by=HashMap::new();let mut buf=String::new();
    for p in processes(){
        let dir=format!("/proc/{}",p.pid);
        let mine=fs::metadata(&dir).is_ok_and(|m|m.uid()==me);
        let pss=(mine&&p.rss_kib>=EXACT_KIB).then(||small(&format!("{dir}/smaps_rollup"),&mut buf)
            .and_then(|_|buf.lines().find_map(|l|l.strip_prefix("Pss:")?.split_whitespace().next()?.parse::<u64>().ok()))).flatten();
        let kib=pss.unwrap_or_else(||{
            let shared=small(&format!("{dir}/statm"),&mut buf).and_then(|_|buf.split_whitespace().nth(2)?.parse::<u64>().ok()).unwrap_or(0);
            p.rss_kib.saturating_sub(shared*4)
        });
        if kib>0{*by.entry(p.name.unwrap_or_else(||"System".into())).or_insert(0.0)+=kib as f64/1024.0}
    }
    let _=small("/proc/meminfo",&mut buf);
    let get=|k:&str|buf.lines().find_map(|l|l.strip_prefix(k)?.split_whitespace().next()?.parse::<f64>().ok()).unwrap_or(0.0);
    rank(by,(get("MemTotal:")-get("MemAvailable:")).max(0.0)/1024.0)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn parses_names_with_brackets(){
        let s="12 (a) b) c) S 1 2 3 4 5 6 7 8 9 10 30 12 0 0 20 0 1 0 777 1000 55 0";
        assert_eq!(stat(s),Some((42,777,55)));assert_eq!(stat("broken"),None);
    }
    #[test]fn ranks_and_keeps_the_rest(){
        let by=(1..=7).map(|n|(format!("a{n}"),n as f64)).collect();
        let v=rank(by,40.0);
        assert_eq!(v["apps"].as_array().unwrap().len(),5);assert_eq!(v["apps"][0]["name"],"a7");
        assert_eq!(v["others"],15.0);
    }
    #[test]fn reads_this_machine(){
        let a=snapshot();std::thread::sleep(Duration::from_millis(50));
        let (_,v)=cpu(&a);assert!((0.0..=100.0).contains(&v["total"].as_f64().unwrap()));
        assert!(memory()["total"].as_f64().unwrap()>0.0);
    }
}
