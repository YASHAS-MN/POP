// Lyrics from LRCLIB (free, no account). One lookup per song, only when the phone's
// music page asks. The song comes from the local player, never from the phone.
// curl is started on demand so POP itself carries no HTTPS client or root store.
use serde_json::{json,Value};
use std::{process::Stdio,time::Duration};
use tokio::{io::AsyncReadExt,process::Command,time::timeout};
const LIMIT:u64=768*1024;
pub struct Track{pub title:String,pub artist:String,pub seconds:f64}
impl Track{pub fn key(&self)->String{format!("{}\x1f{}\x1f{:.0}",self.title,self.artist,self.seconds)}}

fn encode(s:&str)->String{
    s.bytes().map(|b|if b.is_ascii_alphanumeric()||b"-_.~".contains(&b){(b as char).to_string()}else{format!("%{b:02X}")}).collect()
}
// "Song (Official Video) [HD] | Label" finds nothing; "Song" does.
fn tidy(s:&str)->String{
    let (mut out,mut depth)=(String::new(),0u32);
    for c in s.chars(){match c{'('|'['=>depth+=1,')'|']'=>depth=depth.saturating_sub(1),'|' if depth==0=>break,_ if depth==0=>out.push(c),_=>{}}}
    let out=out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty(){s.trim().to_owned()}else{out}
}
fn queries(t:&Track)->Vec<String>{
    let title=tidy(&t.title);let artist=tidy(t.artist.trim_end_matches(" - Topic"));
    let mut q=Vec::new();
    if !artist.is_empty(){q.push(format!("track_name={}&artist_name={}",encode(&title),encode(&artist)))}
    // Browser players often put "Artist - Song" in the title, or a channel name as artist.
    q.push(format!("q={}",encode(&if artist.is_empty()||title.contains(" - "){title}else{format!("{title} {artist}")})));
    q
}
fn stamp(s:&str)->Option<f64>{
    let (m,sec)=s.split_once(':')?;let v=m.parse::<u32>().ok()? as f64*60.0+sec.parse::<f64>().ok()?;
    (v.is_finite()&&v>=0.0).then_some(v)
}
fn parse(lrc:&str)->Vec<(f64,String)>{
    let mut out=Vec::new();
    for l in lrc.lines().take(1000){
        let (mut rest,mut times)=(l.trim(),Vec::new());
        while let Some((t,r))=rest.strip_prefix('[').and_then(|r|r.split_once(']')){
            let Some(t)=stamp(t)else{break};times.push(t);rest=r.trim_start();
        }
        let text:String=rest.chars().filter(|c|!c.is_control()).take(200).collect();
        out.extend(times.into_iter().take(8).map(|t|(t,text.clone())));
    }
    out.sort_by(|a,b|a.0.total_cmp(&b.0));out.truncate(1000);out
}
// Timed lines from a different cut of the song would drift, so the length must match.
fn choose(found:&Value,seconds:f64)->Option<Vec<(f64,String)>>{
    let gap=|v:&Value|if seconds>0.0{v["duration"].as_f64().map_or(f64::MAX,|d|(d-seconds).abs())}else{0.0};
    let mut v:Vec<_>=found.as_array()?.iter().filter(|v|v["syncedLyrics"].as_str().is_some_and(|s|!s.is_empty())&&gap(v)<=4.0).collect();
    v.sort_by(|a,b|gap(a).total_cmp(&gap(b)));
    v.into_iter().map(|v|parse(v["syncedLyrics"].as_str().unwrap_or(""))).find(|l|l.len()>1)
}
async fn fetch(query:&str)->Option<Value>{
    let url=format!("https://lrclib.net/api/search?{query}");
    let mut child=Command::new("curl").args(["-q","-sS","--fail","--proto","=https","--max-time","6","--max-filesize","786432","-A","POP","--",&url])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn().ok()?;
    let out=child.stdout.take()?;
    timeout(Duration::from_secs(7),async{
        let mut b=Vec::new();out.take(LIMIT+1).read_to_end(&mut b).await.ok()?;
        if b.len() as u64>LIMIT||!child.wait().await.ok()?.success(){return None}
        serde_json::from_slice(&b).ok()
    }).await.ok().flatten()
}
/// None means the service could not be reached, so the answer must not be remembered.
pub async fn find(t:&Track)->Option<Value>{
    let mut reached=false;
    for q in queries(t){
        if let Some(v)=fetch(&q).await{
            reached=true;
            if let Some(l)=choose(&v,t.seconds){return Some(json!({"lines":l}))}
        }
    }
    reached.then(||json!({"lines":[]}))
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn cleans_and_encodes(){
        assert_eq!(tidy("Song (Official Video) [HD] | Label"),"Song");assert_eq!(tidy("(x)"),"(x)");
        assert_eq!(encode("a b&c=\"'$"),"a%20b%26c%3D%22%27%24");
    }
    #[test]fn reads_timing(){
        let l=parse("[ar:x]\n[00:02.50] two\n[00:01.00][01:00.00]one\n[bad]no");
        assert_eq!(l,vec![(1.0,"one".into()),(2.5,"two".into()),(60.0,"one".into())]);
    }
    #[test]fn wants_the_same_recording(){
        let v=json!([{"duration":200.0,"syncedLyrics":"[00:01.00]a\n[00:02.00]b"},{"duration":181.0,"syncedLyrics":"[00:01.00]c\n[00:02.00]d"}]);
        assert_eq!(choose(&v,180.0).unwrap()[0].1,"c");assert!(choose(&v,300.0).is_none());
    }
}
