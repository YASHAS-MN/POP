// Only fixed IPC commands. No shell, no subprocess, no global listeners.
use serde_json::{Value,json};
use std::{io,path::{Path,PathBuf},os::unix::fs::{FileTypeExt,MetadataExt},time::Duration};
use tokio::{io::{AsyncReadExt,AsyncWriteExt},net::UnixStream,time::timeout};
const MAX:u64=512*1024;
fn owned_socket(p:&Path)->bool{
    std::fs::symlink_metadata(p).is_ok_and(|m|m.file_type().is_socket()&&m.uid()==unsafe{libc::geteuid()})
}
fn valid_sig(s:&str)->bool{!s.is_empty()&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-')}
fn socket()->Option<PathBuf>{
    let dir=PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("hypr");
    if let Ok(sig)=std::env::var("HYPRLAND_INSTANCE_SIGNATURE"){
        if valid_sig(&sig){let p=dir.join(sig).join(".socket.sock");if owned_socket(&p){return Some(p)}}
    }
    // The systemd user manager can start before the compositor exports its environment.
    // Never choose arbitrarily between multiple sessions.
    let mut found=None;
    for entry in std::fs::read_dir(dir).ok()?.take(64).flatten(){
        if !entry.file_type().ok()?.is_dir()||!entry.file_name().to_str().is_some_and(valid_sig){continue}
        let p=entry.path().join(".socket.sock");
        if owned_socket(&p){if found.is_some(){return None}found=Some(p);}
    }
    found
}
async fn ipc(command:&str)->io::Result<Vec<u8>>{
    let path=socket().ok_or_else(||io::Error::new(io::ErrorKind::NotFound,"Hyprland session unavailable"))?;
    timeout(Duration::from_millis(500),async{
        let mut s=UnixStream::connect(path).await?;
        s.write_all(command.as_bytes()).await?;
        let mut v=Vec::new();s.take(MAX+1).read_to_end(&mut v).await?;
        if v.len() as u64>MAX{return Err(io::Error::new(io::ErrorKind::InvalidData,"IPC response exceeded limit"))}
        Ok(v)
    }).await.map_err(|_|io::Error::new(io::ErrorKind::TimedOut,"IPC timeout"))?
}
async fn query(command:&str)->io::Result<Value>{
    serde_json::from_slice(&ipc(command).await?).map_err(io::Error::other)
}
pub async fn snapshot(enabled:bool,desktop:bool,power:bool)->io::Result<Value>{
    let (workspaces,active,clients)=tokio::try_join!(query("j/workspaces"),query("j/activeworkspace"),query("j/clients"))?;
    let ws=workspaces.as_array().ok_or_else(||io::Error::other("invalid workspaces response"))?;
    let clients=clients.as_array().ok_or_else(||io::Error::other("invalid clients response"))?;
    let list:Vec<_>=ws.iter().filter_map(|v|{
        let id=v["id"].as_i64()?;
        if !(1..=10).contains(&id){return None}
        Some(json!({"id":id,"windows":v["windows"].as_u64().unwrap_or(0)}))
    }).collect();
    let windows:Vec<_>=if desktop{clients.iter().filter_map(window).take(100).collect()}else{Vec::new()};
    Ok(json!({"active":active["id"].as_i64(),"active_name":active["name"].as_str().unwrap_or(""),"workspaces":list,"client_count":clients.iter().filter(|c|c["mapped"].as_bool().unwrap_or(false)).count(),"can_switch":enabled,"can_control":desktop,"can_power":power,"windows":windows}))
}
pub async fn switch(id:u8)->io::Result<()>{
    if !(1..=10).contains(&id){return Err(io::Error::new(io::ErrorKind::InvalidInput,"workspace outside 1–10"))}
    let r=ipc(&format!("/dispatch workspace {id}")).await?;
    if String::from_utf8_lossy(&r).trim()!="ok"{return Err(io::Error::other("Hyprland rejected workspace switch"))}
    Ok(())
}

fn valid_address(a:&str)->bool{
    a.strip_prefix("0x").is_some_and(|s|!s.is_empty()&&s.len()<=16&&s.bytes().all(|b|b.is_ascii_hexdigit()))
}
fn window(v:&Value)->Option<Value>{
    if v["mapped"].as_bool()!=Some(true)||v["hidden"].as_bool()==Some(true){return None}
    let address=v["address"].as_str().filter(|a|valid_address(a))?;
    let label=v["class"].as_str().unwrap_or("Application").chars().take(80).collect::<String>();
    Some(json!({"id":address,"class":label,"name":crate::names::friendly(&label),"workspace":v["workspace"]["id"].as_i64(),"focused":v["focusHistoryID"].as_i64()==Some(0)}))
}
async fn dispatch(cmd:&str)->io::Result<()>{
    let r=ipc(cmd).await?;
    if String::from_utf8_lossy(&r).trim()!="ok"{return Err(io::Error::other("Hyprland rejected action"))}
    Ok(())
}
async fn window_action(address:&str, close:bool)->io::Result<()>{
    if !valid_address(address){return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid window address"))}
    let clients=query("j/clients").await?;
    if !clients.as_array().is_some_and(|v|v.iter().filter_map(window).any(|w|w["id"].as_str()==Some(address))){
        return Err(io::Error::new(io::ErrorKind::NotFound,"window no longer available"))
    }
    dispatch(&format!("/dispatch {} address:{address}",if close{"closewindow"}else{"focuswindow"})).await
}
pub async fn focus(address:&str)->io::Result<()>{window_action(address,false).await}
pub async fn close(address:&str)->io::Result<()>{window_action(address,true).await}
// These are fixed local command strings, never supplied by the phone. Hyprland
// launches them with its own graphical environment (not systemd's stale env).
pub fn command(id:&str)->Option<&'static str>{Some(match id{
    "terminal"=>"/dispatch exec gnome-terminal",
    "chrome"=>"/dispatch exec google-chrome",
    "obsidian"=>"/dispatch exec gtk-launch md.obsidian.Obsidian",
    "zed"=>"/dispatch exec zed",
    "files"=>"/dispatch exec nemo",
    "atlas"=>"/dispatch exec ~/.config/magellan-atlas/magellan-atlas",
    "nightlight"=>"/dispatch exec noctalia msg nightlight-force-toggle",
    "lock"=>"/dispatch exec noctalia msg session lock",
    _=>return None
})}
pub async fn action(id:&str)->io::Result<()>{
    if id=="desktop"{
        let a=query("j/activeworkspace").await?;
        return dispatch(if a["name"].as_str()==Some("desktop"){"/dispatch workspace previous"}else{"/dispatch workspace name:desktop"}).await
    }
    dispatch(command(id).ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"unknown action"))?).await
}
pub async fn shortcuts()->io::Result<Value>{
    let binds=query("j/binds").await?;
    let rows=binds.as_array().ok_or_else(||io::Error::other("invalid binds"))?;
    let out:Vec<_>=rows.iter().take(300).filter_map(|b|{
        let key=b["key"].as_str().filter(|s|!s.is_empty()).map(str::to_owned)
            .or_else(||b["keycode"].as_u64().filter(|n|*n>0).map(|n|format!("code:{n}")))?;
        let mods=b["modmask"].as_u64().unwrap_or(0);
        let dispatcher=b["dispatcher"].as_str()?.chars().take(60).collect::<String>();
        // No arbitrary command lines, paths, or descriptions leave the PC.
        let label=if dispatcher=="exec"{
            match b["arg"].as_str().unwrap_or(""){
                "gnome-terminal"=>"Terminal","google-chrome"=>"Chrome","nemo"=>"Files",
                "noctalia msg session lock"=>"Lock desktop","~/.config/magellan-atlas/magellan-atlas"=>"Shortcut Atlas",
                _=>"Launch application"
            }.to_owned()
        }else if dispatcher=="workspace"{
            b["arg"].as_str().filter(|s|s.bytes().all(|c|c.is_ascii_digit())&&s.len()<=3).map(|s|format!("Workspace {s}")).unwrap_or(dispatcher)
        }else{dispatcher};
        Some(json!({"key":key.chars().take(48).collect::<String>(),"mods":mods,"action":label}))
    }).collect();
    Ok(json!({"bindings":out}))
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn rejects_injection(){
        assert!(valid_address("0x123ABC"));assert!(!valid_address("0x123;exec x"));
        assert_eq!(command("obsidian"),Some("/dispatch exec gtk-launch md.obsidian.Obsidian"));
        assert_eq!(command("nightlight"),Some("/dispatch exec noctalia msg nightlight-force-toggle"));
        assert!(command("terminal").is_some());assert!(command("terminal; x").is_none());
    }
}
