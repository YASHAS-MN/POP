// Only fixed IPC commands. No shell, no subprocess, no global listeners.
use serde_json::{Value,json};
use std::{io,path::PathBuf,time::Duration};
use tokio::{io::{AsyncReadExt,AsyncWriteExt},net::UnixStream,time::timeout};
const MAX:u64=512*1024;
fn socket()->Option<PathBuf>{
    let sig=std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    if sig.is_empty()||!sig.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'){return None}
    Some(PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("hypr").join(sig).join(".socket.sock"))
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
pub async fn snapshot(enabled:bool)->io::Result<Value>{
    let (workspaces,active,clients)=tokio::try_join!(query("j/workspaces"),query("j/activeworkspace"),query("j/clients"))?;
    let ws=workspaces.as_array().ok_or_else(||io::Error::other("invalid workspaces response"))?;
    let clients=clients.as_array().ok_or_else(||io::Error::other("invalid clients response"))?;
    let list:Vec<_>=ws.iter().filter_map(|v|{
        let id=v["id"].as_i64()?;
        if !(1..=10).contains(&id){return None}
        Some(json!({"id":id,"windows":v["windows"].as_u64().unwrap_or(0)}))
    }).collect();
    // Do not expose window titles/paths in this first integration.
    Ok(json!({"active":active["id"].as_i64(),"workspaces":list,"client_count":clients.iter().filter(|c|c["mapped"].as_bool().unwrap_or(false)).count(),"can_switch":enabled}))
}
pub async fn switch(id:u8)->io::Result<()>{
    if !(1..=10).contains(&id){return Err(io::Error::new(io::ErrorKind::InvalidInput,"workspace outside 1–10"))}
    let r=ipc(&format!("/dispatch workspace {id}")).await?;
    if String::from_utf8_lossy(&r).trim()!="ok"{return Err(io::Error::other("Hyprland rejected workspace switch"))}
    Ok(())
}
