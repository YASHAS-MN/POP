// One paired device. Only a high-entropy session digest is persisted.
use sha2::{Digest,Sha256};
use subtle::ConstantTimeEq;
use std::{fs::{self,File,OpenOptions},io::{self,Read,Write},os::unix::{fs::{OpenOptionsExt,PermissionsExt,MetadataExt},io::AsRawFd},path::{Path,PathBuf},time::{Duration,Instant,SystemTime,UNIX_EPOCH}};

pub const COOKIE:&str="__Host-pop";
pub const SESSION_SECONDS:u64=400*24*60*60; // renewable browser cookie, not server expiry
const PAIR_SECONDS:u64=300;
pub fn now()->u64 {SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()}
pub fn random_token()->io::Result<String>{
    let mut bytes=[0u8;32];File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|v|format!("{v:02x}")).collect::<Vec<_>>().join(""))
}
fn valid(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())}
fn digest(s:&str)->String {format!("{:x}",Sha256::digest(s.as_bytes()))}
fn eq(a:&str,b:&str)->bool{a.len()==b.len()&&bool::from(a.as_bytes().ct_eq(b.as_bytes()))}
fn invalid(msg:&str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,msg)}

pub struct Auth {
    dir:PathBuf, session:Option<(String,u64)>, ticket:Option<(String,String,Instant,u8)>,
    _lock:File,
}
impl Auth {
    pub fn open(dir:&Path, force_pair:bool, revoke:bool)->io::Result<(Self,Option<String>)>{
        fs::create_dir_all(dir)?;
        let meta=fs::symlink_metadata(dir)?;
        if !meta.is_dir()||meta.uid()!=unsafe{libc::geteuid()} {return Err(invalid("state directory must be owned by this user"))}
        fs::set_permissions(dir,fs::Permissions::from_mode(0o700))?;
        let lock=OpenOptions::new().read(true).write(true).create(true).mode(0o600)
            .custom_flags(libc::O_NOFOLLOW).open(dir.join("lock"))?;
        // SAFETY: valid open fd held for entire daemon lifetime.
        if unsafe{libc::flock(lock.as_raw_fd(),libc::LOCK_EX|libc::LOCK_NB)}!=0 {
            return Err(io::Error::new(io::ErrorKind::WouldBlock,"another POP instance uses this state directory"))
        }
        let mut a=Self{dir:dir.to_owned(),session:None,ticket:None,_lock:lock};
        if revoke {a.revoke()?;}
        else {
            match OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(dir.join("session")){
                Ok(f)=>{
                    let m=f.metadata()?;
                    if !m.is_file()||m.mode()&0o077!=0||m.uid()!=unsafe{libc::geteuid()} {return Err(invalid("unsafe session file"))}
                    let mut s=String::new();f.take(256).read_to_string(&mut s)?;
                    let mut parts=s.split_whitespace();
                    let hash=parts.next().ok_or_else(||invalid("invalid session file"))?;
                    let expiry=parts.next().and_then(|x|x.parse::<u64>().ok()).ok_or_else(||invalid("invalid session expiry"))?;
                    if !valid(hash)||parts.next().is_some(){return Err(invalid("invalid session file"))}
                    if expiry==0 || expiry>now(){a.session=Some((hash.to_owned(),expiry));}
                }
                Err(e) if e.kind()==io::ErrorKind::NotFound=>{},
                Err(e)=>return Err(e),
            }
        }
        let ticket=if force_pair||a.session.is_none(){
            Some(a.issue_ticket()?)
        }else{None};
        Ok((a,ticket))
    }
    pub fn issue_ticket(&mut self)->io::Result<String>{
        let t=random_token()?;let code=format!("{:08}",u32::from_str_radix(&t[..8],16).expect("hex token")%100_000_000);
        self.ticket=Some((digest(&t),digest(&code),Instant::now()+Duration::from_secs(PAIR_SECONDS),5));Ok(t)
    }
    pub fn authorized(&self,token:&str)->bool {
        valid(token)&&self.session.as_ref().is_some_and(|(h,e)|(*e==0||*e>now())&&eq(h,&digest(token)))
    }
    pub fn pair(&mut self,ticket:&str)->io::Result<Option<String>>{
        let Some((full,code,deadline,attempts))=self.ticket.as_mut() else{return Ok(None)};
        if *deadline<=Instant::now(){return Ok(None)}
        let accepted=if valid(ticket){eq(full,&digest(ticket))}
            else if ticket.len()==8&&ticket.bytes().all(|b|b.is_ascii_digit())&&*attempts>0{
                *attempts-=1;eq(code,&digest(ticket))
            }else{false};
        if !accepted{return Ok(None)}
        let token=random_token()?;let h=digest(&token);let expiry=0;
        let tmp=self.dir.join(format!(".session-{}",random_token()?));
        let result=(|| {
            let mut f=OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
            writeln!(f,"{h} {expiry}")?;f.sync_all()?;
            fs::rename(&tmp,self.dir.join("session"))
        })();
        if result.is_err(){let _=fs::remove_file(&tmp);result?;}
        self.session=Some((h,expiry));self.ticket=None;
        // The rename is atomic; a power loss before directory sync can require pairing again.
        let _=File::open(&self.dir).and_then(|f|f.sync_all());
        Ok(Some(token))
    }
    pub fn renew(&mut self,token:&str)->io::Result<bool>{
        if !self.authorized(token){return Ok(false)}
        if self.session.as_ref().is_some_and(|(_,e)|*e==0){return Ok(true)}
        let h=digest(token);let tmp=self.dir.join(format!(".session-{}",random_token()?));
        let result=(||{
            let mut f=OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
            writeln!(f,"{h} 0")?;f.sync_all()?;fs::rename(&tmp,self.dir.join("session"))
        })();
        if result.is_err(){let _=fs::remove_file(&tmp);result?;}
        self.session=Some((h,0));let _=File::open(&self.dir).and_then(|f|f.sync_all());Ok(true)
    }
    pub fn revoke(&mut self)->io::Result<()>{
        match fs::remove_file(self.dir.join("session")){Ok(())=>{},Err(e) if e.kind()==io::ErrorKind::NotFound=>{},Err(e)=>return Err(e)}
        self.session=None; self.ticket=None;
        let _=File::open(&self.dir).and_then(|f|f.sync_all());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_code_limited_and_permanent(){
        let dir=std::env::temp_dir().join(format!("pop-test-{}",random_token().unwrap()));
        let (mut a,t)=Auth::open(&dir,false,false).unwrap();let t=t.unwrap();
        let code=format!("{:08}",u32::from_str_radix(&t[..8],16).unwrap()%100_000_000);
        let wrong=if code=="00000000"{"11111111"}else{"00000000"};
        for _ in 0..5{assert!(a.pair(wrong).unwrap().is_none())}
        assert!(a.pair(&code).unwrap().is_none());
        let token=a.pair(&t).unwrap().unwrap();
        assert!(fs::read_to_string(dir.join("session")).unwrap().ends_with(" 0\n"));
        drop(a);
        let (mut a,_)=Auth::open(&dir,false,false).unwrap();assert!(a.authorized(&token));a.revoke().unwrap();
        let t=a.issue_ticket().unwrap();let code=format!("{:08}",u32::from_str_radix(&t[..8],16).unwrap()%100_000_000);
        assert!(a.pair(&code).unwrap().is_some());assert!(a.pair(&t).unwrap().is_none());
        drop(a);fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn single_use_persistent_and_revocable(){
        let dir=std::env::temp_dir().join(format!("pop-test-{}",random_token().unwrap()));
        let (mut a,t)=Auth::open(&dir,false,false).unwrap();let t=t.unwrap();
        assert!(a.pair(&"0".repeat(64)).unwrap().is_none());
        let session=a.pair(&t).unwrap().unwrap();assert!(a.authorized(&session));
        assert!(a.pair(&t).unwrap().is_none());
        assert!(!fs::read_to_string(dir.join("session")).unwrap().contains(&session));
        assert!(Auth::open(&dir,false,false).is_err());drop(a);
        let (mut a,t)=Auth::open(&dir,false,false).unwrap();assert!(t.is_none());assert!(a.authorized(&session));
        a.revoke().unwrap();assert!(!a.authorized(&session));drop(a);fs::remove_dir_all(dir).unwrap();
    }
}
