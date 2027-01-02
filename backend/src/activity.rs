// On-demand read-only activity sources and a bounded, optional audio spectrum.
use crate::{lyrics::Track, names::friendly};
use axum::extract::ws::{Message, WebSocket};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt,
          path::{Path, PathBuf}, process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command, time::{timeout, Instant}};

fn directory(var: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)))
        .filter(|p| p.is_absolute())
}
fn read(path: &Path, limit: usize) -> Option<String> {
    let f = OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path).ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.len() > limit as u64 { return None; }
    let mut s = String::new();
    f.take(limit as u64 + 1).read_to_string(&mut s).ok()?;
    (s.len() <= limit).then_some(s)
}
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(120).collect()
}
fn dates() -> Vec<String> {
    // Use the desktop's calendar date, including DST, rather than phone/UTC date.
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    let stamp = unsafe { libc::time(std::ptr::null_mut()) };
    if unsafe { libc::localtime_r(&stamp, &mut t) }.is_null() { return vec![]; }
    t.tm_hour = 12; t.tm_min = 0; t.tm_sec = 0;
    let mut result = Vec::with_capacity(367);
    for _ in 0..367 {
        result.push(format!("{:04}-{:02}-{:02}", t.tm_year+1900,t.tm_mon+1,t.tm_mday));
        t.tm_mday -= 1; t.tm_isdst = -1;
        if unsafe { libc::mktime(&mut t) } == -1 { break; }
    }
    result
}
fn screen(today: &str) -> Option<Value> {
    let p = directory("XDG_STATE_HOME", ".local/state")?.join("noctalia/screen_time.json");
    let data: Value = serde_json::from_str(&read(&p, 4 * 1024 * 1024)?).ok()?;
    let day = data.get(today)?;
    let hourly = day.get("hourly")?.as_array()?;
    if hourly.len() != 24 { return None; }
    let total = hourly.iter().try_fold(0u64, |sum, n| sum.checked_add(n.as_u64()?.min(3600)))?;
    let mut by: BTreeMap<String, u64> = BTreeMap::new();
    for (app, n) in day.get("apps")?.as_object()? {
        if let Some(n) = n.as_u64().filter(|n| *n > 0) { *by.entry(friendly(app)).or_default() += n.min(86400); }
    }
    let mut apps: Vec<_> = by.into_iter().collect();
    apps.sort_unstable_by(|a,b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let apps: Vec<_> = apps.into_iter().take(5).map(|(name, seconds)| json!({"name":name,"seconds":seconds})).collect();
    Some(json!({"seconds":total,"apps":apps}))
}
fn valid_user(s: &str) -> bool {
    !s.is_empty() && s.len() <= 39 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
fn streak(days: &[String], entries: &BTreeMap<&str, u64>) -> Option<Value> {
    let today = days.first()?;
    let yesterday = days.get(1)?;
    let latest = entries.keys().rev().find(|d| **d <= today.as_str())?;
    // A stale cache is not evidence of a broken streak.
    if *latest < yesterday.as_str() { return Some(json!({"stale":true,"as_of":latest})); }
    let mut count = 0;
    // Before today's first contribution, yesterday's intact streak is still current.
    let start = usize::from(entries.get(today.as_str()).copied().unwrap_or(0) == 0);
    for day in days.iter().skip(start) {
        match entries.get(day.as_str()) {
            Some(n) if *n > 0 => count += 1,
            _ => break
        }
    }
    Some(json!({"days":count,"as_of":latest,"today_active":start==0,"stale":false,
                "at_least":count == days.len()-start}))
}
fn github(days: &[String]) -> Option<Value> {
    let cfg = directory("XDG_CONFIG_HOME",".config")?.join("magellan-dial/dial.conf");
    let cfg = read(&cfg,65536)?;
    let user = cfg.lines().filter_map(|l| l.split_once('=')).find(|(k,_)| k.trim()=="github")?.1.trim();
    if !valid_user(user) { return None; }
    let file = directory("XDG_CACHE_HOME",".cache")?.join("magellan-dial").join(format!("contributions-{user}.txt"));
    let raw = read(&file,65536)?;
    let mut entries = BTreeMap::new();
    for line in raw.lines() {
        let mut parts=line.split_whitespace();
        if let (Some(d),Some(n),None)=(parts.next(),parts.next(),parts.next()) {
            if d.len()==10 && d.bytes().enumerate().all(|(i,b)| if i==4 || i==7 {b==b'-'} else {b.is_ascii_digit()}) {
                if let Ok(n)=n.parse::<u64>() { entries.insert(d,n); }
            }
        }
    }
    let mut result=streak(days,&entries)?;
    // Newest first; 13 weeks plus the days of a partial week. null = not in the cache.
    result["recent"]=days.iter().take(97).map(|d|entries.get(d.as_str()).map(|n|(*n).min(1000))).collect::<Vec<_>>().into();
    // Same bounded read, no new network fetches or timer. Missing days stay null.
    result["year"]=days.iter().take(365).map(|d|entries.get(d.as_str()).map(|n|(*n).min(1000))).collect::<Vec<_>>().into();
    Some(result)
}
pub fn productivity() -> Value {
    let days=dates();
    json!({"date":days.first(),"screen":days.first().and_then(|d|screen(d)),"github":github(&days)})
}
async fn player(args: &[&str]) -> Option<String> {
    let mut child=Command::new("playerctl").args(args).stdin(Stdio::null())
        .stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn().ok()?;
    let out=child.stdout.take()?;
    let result=timeout(Duration::from_millis(1500),async {
        let mut buf=Vec::new();
        out.take(8193).read_to_end(&mut buf).await.ok()?;
        let status=child.wait().await.ok()?;
        if !status.success() || buf.len()>8192 { return None; }
        String::from_utf8(buf).ok()
    }).await.ok().flatten();
    result
}
const FORMAT:&str="{{status}}\x1f{{playerName}}\x1f{{artist}}\x1f{{title}}\x1f{{position}}\x1f{{mpris:length}}";
fn now(s:&str)->Option<Value> {
    let mut p=s.trim_end_matches(['\n','\r']).split('\x1f');
    let (status,name,artist,title)=(clean(p.next()?),clean(p.next()?),clean(p.next()?),clean(p.next()?));
    // Microseconds; some players leave either one out.
    let mut seconds=||p.next().and_then(|v|v.trim().parse::<f64>().ok()).filter(|v|v.is_finite()&&*v>=0.0).map(|v|v/1e6);
    Some(json!({"status":status,"player":name,"artist":artist,"title":title,"position":seconds(),"length":seconds()}))
}
pub async fn media(can_control: bool) -> Value {
    let now=player(&["metadata","--format",FORMAT]).await.as_deref().and_then(now);
    json!({"now":now,"can_control":can_control && now.is_some()})
}
pub async fn track() -> Option<Track> {
    let v=player(&["metadata","--format",FORMAT]).await.as_deref().and_then(now)?;
    let title=v["title"].as_str()?.to_owned();
    (!title.is_empty()).then(||Track{title,artist:v["artist"].as_str().unwrap_or("").to_owned(),seconds:v["length"].as_f64().unwrap_or(0.0)})
}
pub fn valid_action(s: &str) -> bool { matches!(s,"play-pause"|"next"|"previous") }
pub async fn action(s: &str) -> bool {
    valid_action(s) && player(&[s]).await.is_some()
}
fn frame(bytes: &[u8]) -> Option<Vec<u8>> {
    let s=std::str::from_utf8(bytes).ok()?.trim_end_matches('\r').trim_end_matches(';');
    let values: Vec<_>=s.split(';').map(|n|n.parse::<u8>().ok().filter(|n|*n<=100)).collect::<Option<_>>()?;
    (values.len()==16).then_some(values)
}
async fn send(s: &mut WebSocket, v: Value) -> bool {
    matches!(timeout(Duration::from_secs(1),s.send(Message::Text(v.to_string().into()))).await,Ok(Ok(())))
}
pub async fn spectrum(mut s: WebSocket, config: PathBuf, valid: impl Fn()->bool) {
    // An authenticated upgrade alone does not start the capture process.
    if !matches!(timeout(Duration::from_secs(3),s.recv()).await,Ok(Some(Ok(Message::Text(t)))) if t.as_str()=="spectrum") || !valid() { return; }
    let Ok(mut child)=Command::new("cava").arg("-p").arg(config).stdin(Stdio::null())
        .stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn()
    else { send(&mut s,json!({"error":"CAVA not installed or unavailable"})).await; return; };
    let Some(mut out)=child.stdout.take() else{return};
    let mut lease=Instant::now()+Duration::from_secs(7);
    let mut output_deadline=Instant::now()+Duration::from_secs(5);
    let mut last_sent: Option<Instant>=None;
    let mut chunk=[0u8;256]; let mut line=Vec::with_capacity(80);
    'capture: loop {
        if !valid(){break}
        tokio::select! {
            _=tokio::time::sleep_until(lease)=>break,
            _=tokio::time::sleep_until(output_deadline)=>{
                send(&mut s,json!({"error":"No audio spectrum output"})).await;break;
            }
            msg=s.recv()=>match msg {
                Some(Ok(Message::Text(t))) if t.as_str()=="spectrum"=>lease=Instant::now()+Duration::from_secs(7),
                Some(Ok(Message::Ping(_)|Message::Pong(_)))=>{},
                _=>break
            },
            n=out.read(&mut chunk)=>{
                let Ok(n)=n else{break};
                if n==0 {send(&mut s,json!({"error":"CAVA stopped; check audio output"})).await;break}
                for b in &chunk[..n] {
                    if *b==b'\n' {
                        let bars=frame(&line);line.clear();
                        if let Some(bars)=bars {
                            output_deadline=Instant::now()+Duration::from_secs(5);
                            if last_sent.is_some_and(|t|t.elapsed()<Duration::from_millis(90)){continue}
                            if !valid() || !send(&mut s,json!({"bars":bars})).await {break 'capture}
                            last_sent=Some(Instant::now());
                        }
                    } else if line.len()<128 {line.push(*b)} else {break 'capture}
                }
            }
        }
    }
    let _=timeout(Duration::from_secs(1),child.kill()).await;
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn frames() {
        assert_eq!(frame(b"0;1;2;3;4;5;6;7;8;9;10;11;12;13;14;100;").unwrap().len(),16);
        assert!(frame(b"101;").is_none());assert!(!valid_user("../file"));
    }
    #[test] fn song_position_is_optional() {
        let v=now("Playing\x1fvlc\x1fA\x1fT\x1f1500000\x1f200000000\n").unwrap();
        assert_eq!((v["position"].as_f64(),v["length"].as_f64()),(Some(1.5),Some(200.0)));
        let v=now("Playing\x1fvlc\x1fA\x1fT").unwrap();assert!(v["position"].is_null());
    }
    #[test] fn streak_keeps_yesterday() {
        let d=vec!["2027-01-01".into(),"2026-12-31".into(),"2026-12-30".into(),"2026-12-29".into()];
        let m=BTreeMap::from([("2026-12-31",1),("2026-12-30",1),("2026-12-29",0)]);
        assert_eq!(streak(&d,&m).unwrap()["days"],2);
        let m=BTreeMap::from([("2026-12-30",1)]);
        assert_eq!(streak(&d,&m).unwrap()["stale"],true);
    }
}
