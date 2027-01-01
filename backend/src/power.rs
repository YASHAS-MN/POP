use std::{io,time::{Duration,Instant}};
use crate::auth;
use tokio::{process::Command,time::timeout};
pub struct Pending {action:String,session:String,nonce:String,expiry:Instant}
pub fn valid(action:&str)->bool{matches!(action,"suspend"|"restart"|"shutdown")}
impl Pending {
    pub fn new(action:&str,session:&str)->io::Result<Self>{
        if !valid(action){return Err(io::Error::new(io::ErrorKind::InvalidInput,"unknown power action"))}
        Ok(Self{action:action.into(),session:session.into(),nonce:auth::random_token()?,expiry:Instant::now()+Duration::from_secs(20)})
    }
    pub fn token(&self)->&str{&self.nonce}
    pub fn matches(&self,action:&str,session:&str,nonce:&str)->bool{
        self.expiry>Instant::now()&&self.action==action&&self.session==session&&self.nonce==nonce
    }
}
pub async fn execute(action:&str)->io::Result<()>{
    let arg=match action{"suspend"=>"suspend","restart"=>"reboot","shutdown"=>"poweroff",_=>return Err(io::Error::new(io::ErrorKind::InvalidInput,"unknown power action"))};
    let mut c=Command::new("/usr/bin/systemctl");
    c.args(["--no-ask-password","--no-block",arg]).kill_on_drop(true).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let status=timeout(Duration::from_secs(5),c.status()).await.map_err(|_|io::Error::new(io::ErrorKind::TimedOut,"power command timed out"))??;
    if status.success(){Ok(())}else{Err(io::Error::other("power action denied by systemd/logind"))}
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn binds_challenge(){
        let p=Pending::new("suspend","session-a").unwrap();
        assert!(p.matches("suspend","session-a",p.token()));
        assert!(!p.matches("restart","session-a",p.token()));
        assert!(!p.matches("suspend","session-b",p.token()));
        assert!(!p.matches("suspend","session-a","guess"));
        assert!(Pending::new("exec","session-a").is_err());
    }
}
