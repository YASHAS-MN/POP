mod activity;
mod auth;
mod hypr;
mod metrics;
mod lan;
mod lyrics;
mod names;
mod power;
mod usage;
use axum::{body::{Body,to_bytes},extract::{Request,State,WebSocketUpgrade,ws::{Message,WebSocket}},http::{HeaderMap,HeaderValue,Method,StatusCode},response::Response,routing::get,Router};
use hyper::server::conn::http1;
use hyper_util::{rt::{TokioIo,TokioTimer},service::TowerToHyperService};
use std::{fs::{File,OpenOptions},io::{BufReader,Read,Write},net::Ipv4Addr,os::unix::fs::OpenOptionsExt,path::{Path,PathBuf},process::{Command,Stdio},sync::{Arc,Mutex},time::{Duration,Instant}};
use tokio::{net::TcpListener,sync::{Semaphore,OwnedSemaphorePermit},time::timeout};
use tokio_rustls::{TlsAcceptor,rustls::ServerConfig};
use serde_json::{Value,json};
use auth::{Auth,COOKIE,SESSION_SECONDS};

const CSP:&str="default-src 'self'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'";
struct App {
    web:PathBuf, state:PathBuf, hosts:Vec<String>, managed:Option<PathBuf>, auth:Mutex<Auth>, metrics:Mutex<metrics::Metrics>,
    ws_slots:Arc<Semaphore>, controls:bool, desktop_controls:bool, power_controls:bool,
    pending_power:Mutex<Option<power::Pending>>, last_atlas:Mutex<Option<Instant>>,
    last_sample:Mutex<Option<(Instant,String)>>,
    last_switch:Mutex<Option<Instant>>,
    last_desktop:Mutex<Option<Instant>>,
    last_media:Mutex<Option<Instant>>, last_activity:Mutex<Option<Instant>>,
    spectrum_slots:Arc<Semaphore>,
    last_usage:Mutex<Option<Instant>>, usage:Mutex<Option<usage::Snapshot>>,
    last_lyrics:Mutex<Option<Instant>>, lyrics:Mutex<Option<(String,Value)>>,
}
type Shared=Arc<App>;
fn headers(r:&mut Response){
    for (k,v) in [("cache-control","no-store"),("x-content-type-options","nosniff"),("x-frame-options","DENY"),
        ("referrer-policy","no-referrer"),("content-security-policy",CSP)]{r.headers_mut().insert(k,HeaderValue::from_static(v));}
}
fn response(status:StatusCode,mime:&'static str,body:impl Into<Body>)->Response{
    let mut r=Response::new(body.into());*r.status_mut()=status;
    r.headers_mut().insert("content-type",HeaderValue::from_static(mime));headers(&mut r);r
}
fn plain(status:StatusCode,msg:&'static str)->Response{response(status,"text/plain; charset=utf-8",msg)}
fn js(status:StatusCode,v:Value)->Response{response(status,"application/json; charset=utf-8",v.to_string())}
fn deny()->Response{plain(StatusCode::UNAUTHORIZED,"Pairing required")}
fn host_ok(app:&App,h:&HeaderMap)->bool{h.get_all("host").iter().count()==1 && h.get("host").and_then(|v|v.to_str().ok()).is_some_and(|v|app.hosts.iter().any(|x|x==v))}
fn origin_ok(app:&App,h:&HeaderMap)->bool{host_ok(app,h) && h.get_all("origin").iter().count()==1 && h.get("origin").and_then(|v|v.to_str().ok()).zip(h.get("host").and_then(|v|v.to_str().ok())).is_some_and(|(o,host)|o.strip_prefix("https://")==Some(host))}
fn cookie(h:&HeaderMap)->Option<String>{
    let mut found=None;
    for v in h.get_all("cookie").iter() {
        for part in v.to_str().ok()?.split(';') {
            if let Some((k,v))=part.trim().split_once('='){
                if k==COOKIE {if found.is_some(){return None}found=Some(v.to_owned());}
            }
        }
    }found
}
fn authorized(app:&App,h:&HeaderMap)->bool{
    cookie(h).is_some_and(|t|app.auth.lock().expect("auth lock").authorized(&t))
}
fn with_cookie(mut r:Response,value:&str,age:u64)->Response{
    let value=format!("{COOKIE}={value}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={age}");
    r.headers_mut().insert("set-cookie",value.parse::<HeaderValue>().expect("cookie header"));r
}
fn static_file(app:&App,name:&str,mime:&'static str)->Response{
    let f=OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(app.web.join(name));
    if let Ok(f)=f{
        if f.metadata().is_ok_and(|m|m.is_file()&&m.len()<=131072){
            let mut data=Vec::new();
            if f.take(131073).read_to_end(&mut data).is_ok()&&data.len()<=131072{return response(StatusCode::OK,mime,data)}
        }
    }plain(StatusCode::NOT_FOUND,"Not found")
}
fn sample(app:&App)->String{
    let mut cached=app.last_sample.lock().expect("cache lock");
    if let Some((t,v))=cached.as_ref(){if t.elapsed()<Duration::from_secs(1){return v.clone()}}
    let data=app.metrics.lock().expect("metrics lock").json();
    *cached=Some((Instant::now(),data.clone()));data
}
fn permit(last:&Mutex<Option<Instant>>,spacing:Duration)->bool{
    let mut last=last.lock().expect("rate lock");
    if last.is_some_and(|t|t.elapsed()<spacing){return false}
    *last=Some(Instant::now());true
}
async fn body(req:Request)->Result<Value,Response>{
    if req.headers().get("content-type").and_then(|v|v.to_str().ok())!=Some("application/json"){
        return Err(plain(StatusCode::UNSUPPORTED_MEDIA_TYPE,"Expected JSON"))
    }
    let bytes=timeout(Duration::from_secs(3),to_bytes(req.into_body(),1024)).await
        .map_err(|_|plain(StatusCode::REQUEST_TIMEOUT,"Body timeout"))?
        .map_err(|_|plain(StatusCode::PAYLOAD_TOO_LARGE,"Body exceeds limit"))?;
    serde_json::from_slice(&bytes).map_err(|_|plain(StatusCode::BAD_REQUEST,"Invalid JSON"))
}
async fn http(State(app):State<Shared>,req:Request)->Response{
    if !host_ok(&app,req.headers()){return plain(StatusCode::FORBIDDEN,"Unexpected host")}
    let method=req.method().clone();
    let path=req.uri().path_and_query().map(|v|v.as_str()).unwrap_or("").to_owned();
    if method==Method::GET {
        match path.as_str(){
            "/"=>return static_file(&app,"index.html","text/html; charset=utf-8"),
            "/index.html"=>return static_file(&app,"index.html","text/html; charset=utf-8"),
            "/app.css"=>return static_file(&app,"app.css","text/css; charset=utf-8"),
            "/app.js"=>return static_file(&app,"app.js","application/javascript; charset=utf-8"),
            "/manifest.webmanifest"=>return static_file(&app,"manifest.webmanifest","application/manifest+json"),
            "/sw.js"=>return static_file(&app,"sw.js","application/javascript; charset=utf-8"),
            "/icon-192.png"=>return static_file(&app,"icon-192.png","image/png"),
            "/icon-512.png"=>return static_file(&app,"icon-512.png","image/png"),
            "/logo.svg"=>return static_file(&app,"logo.svg","image/svg+xml"),
            "/halo.png"=>return static_file(&app,"halo.png","image/png"),
            "/health"=>return plain(StatusCode::OK,"POP 0.5 TLS ready\n"),
            "/api/session"=>{
                let Some(t)=cookie(req.headers())else{return deny()};
                match app.auth.lock().expect("auth lock").renew(&t){
                    Ok(true)=>return with_cookie(js(StatusCode::OK,json!({"paired":true,"can_control":app.desktop_controls,"can_power":app.power_controls,"threads":std::thread::available_parallelism().map_or(0,|n|n.get())})),&t,SESSION_SECONDS),
                    Ok(false)=>return deny(),Err(_)=>return plain(StatusCode::INTERNAL_SERVER_ERROR,"Could not renew pairing")
                }
            }
            "/api/android/update"=>{
                if !authorized(&app,req.headers()){return deny()}
                let f=OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(app.state.join("android-update.apk"));
                if let Ok(f)=f{
                    if f.metadata().is_ok_and(|m|m.is_file()&&m.len()>0&&m.len()<=2*1024*1024){
                        let mut data=Vec::new();
                        if f.take(2*1024*1024+1).read_to_end(&mut data).is_ok()&&data.len()<=2*1024*1024{
                            let mut r=response(StatusCode::OK,"application/vnd.android.package-archive",data);
                            r.headers_mut().insert("content-disposition",HeaderValue::from_static("attachment; filename=POP.apk"));
                            return r
                        }
                    }
                }
                return plain(StatusCode::NOT_FOUND,"No staged Android update")
            }
            "/api/metrics"=>return if authorized(&app,req.headers()){response(StatusCode::OK,"application/json; charset=utf-8",sample(&app))}else{deny()},
            "/api/media"|"/api/activity"=>{
                if !authorized(&app,req.headers()){return deny()}
                if !app.desktop_controls{return plain(StatusCode::FORBIDDEN,"Activity disabled locally")}
                if path=="/api/media"{
                    if !permit(&app.last_media,Duration::from_secs(2)){return plain(StatusCode::TOO_MANY_REQUESTS,"Busy")}
                    return js(StatusCode::OK,activity::media(true).await)
                }
                if !permit(&app.last_activity,Duration::from_secs(10)){return plain(StatusCode::TOO_MANY_REQUESTS,"Busy")}
                return js(StatusCode::OK,activity::productivity())
            }
            "/api/usage/cpu"|"/api/usage/ram"=>{
                if !authorized(&app,req.headers()){return deny()}
                if !app.desktop_controls{return plain(StatusCode::FORBIDDEN,"Activity disabled locally")}
                if !permit(&app.last_usage,Duration::from_secs(1)){return plain(StatusCode::TOO_MANY_REQUESTS,"Busy")}
                // Reading every process can take a while: keep it off the network thread.
                let value=if path=="/api/usage/ram"{tokio::task::spawn_blocking(usage::memory).await.ok()}else{
                    let last=app.usage.lock().expect("usage lock").take().filter(|s|s.fresh());
                    let before=match last{Some(s)=>Some(s),None=>tokio::task::spawn_blocking(usage::snapshot).await.ok()};
                    if before.as_ref().is_some_and(|s|!s.old_enough()){tokio::time::sleep(Duration::from_millis(500)).await}
                    match before{
                        Some(b)=>tokio::task::spawn_blocking(move||usage::cpu(&b)).await.ok().map(|(s,v)|{*app.usage.lock().expect("usage lock")=Some(s);v}),
                        None=>None
                    }
                };
                return value.map_or_else(||plain(StatusCode::SERVICE_UNAVAILABLE,"Usage unavailable"),|v|js(StatusCode::OK,v))
            }
            "/api/lyrics"=>{
                if !authorized(&app,req.headers()){return deny()}
                if !app.desktop_controls{return plain(StatusCode::FORBIDDEN,"Activity disabled locally")}
                if !permit(&app.last_lyrics,Duration::from_secs(2)){return plain(StatusCode::TOO_MANY_REQUESTS,"Busy")}
                let Some(track)=activity::track().await else{return js(StatusCode::OK,json!({"title":null,"lines":[]}))};
                let key=track.key();
                let saved=app.lyrics.lock().expect("lyrics lock").as_ref().filter(|(k,_)|*k==key).map(|(_,v)|v.clone());
                let mut v=match saved{Some(v)=>v,None=>{
                    let Some(v)=lyrics::find(&track).await else{return plain(StatusCode::SERVICE_UNAVAILABLE,"Lyrics unavailable")};
                    *app.lyrics.lock().expect("lyrics lock")=Some((key,v.clone()));v
                }};
                v["title"]=track.title.into();
                return js(StatusCode::OK,v)
            }
            "/api/desktop"=>{
                if !authorized(&app,req.headers()){return deny()}
                if !permit(&app.last_desktop,Duration::from_millis(500)){return plain(StatusCode::TOO_MANY_REQUESTS,"Busy")}
                return match hypr::snapshot(app.controls,app.desktop_controls,app.power_controls).await{Ok(v)=>js(StatusCode::OK,v),Err(_)=>plain(StatusCode::SERVICE_UNAVAILABLE,"Hyprland unavailable")}
            }
            "/api/atlas"=>{
                if !authorized(&app,req.headers()){return deny()}
                if !app.desktop_controls{return plain(StatusCode::FORBIDDEN,"Desktop control disabled locally")}
                if !permit(&app.last_atlas,Duration::from_secs(2)){return plain(StatusCode::TOO_MANY_REQUESTS,"Busy")}
                return match hypr::shortcuts().await{Ok(v)=>js(StatusCode::OK,v),Err(_)=>plain(StatusCode::SERVICE_UNAVAILABLE,"Hyprland unavailable")}
            }
            _=>return plain(StatusCode::NOT_FOUND,"Not found")
        }
    }
    if method!=Method::POST{return plain(StatusCode::METHOD_NOT_ALLOWED,"Method not allowed")}
    if !origin_ok(&app,req.headers()){return plain(StatusCode::FORBIDDEN,"Unexpected origin")}
    match path.as_str(){
        "/api/pair"=>{
            let v=match body(req).await{Ok(v)=>v,Err(r)=>return r};
            let Some(ticket)=v.get("ticket").and_then(Value::as_str) else{return plain(StatusCode::BAD_REQUEST,"Missing ticket")};
            match app.auth.lock().expect("auth lock").pair(ticket){
                Ok(Some(t))=>{if let Some(p)=&app.managed{let _=std::fs::remove_file(p);}with_cookie(js(StatusCode::OK,json!({"paired":true})),&t,SESSION_SECONDS)},
                Ok(None)=>deny(),Err(_)=>plain(StatusCode::INTERNAL_SERVER_ERROR,"Could not save pairing")
            }
        }
        "/api/logout"=>{
            if !authorized(&app,req.headers()){return deny()}
            match app.auth.lock().expect("auth lock").revoke(){
                Ok(())=>with_cookie(js(StatusCode::OK,json!({"paired":false})),"",0),
                Err(_)=>plain(StatusCode::INTERNAL_SERVER_ERROR,"Could not revoke pairing")
            }
        }
        "/api/workspace"=>{
            if !authorized(&app,req.headers()){return deny()}
            if !app.controls{return plain(StatusCode::FORBIDDEN,"Workspace control disabled locally")}
            let token=cookie(req.headers()).unwrap_or_default();
            let v=match body(req).await{Ok(v)=>v,Err(r)=>return r};
            if !app.auth.lock().expect("auth lock").authorized(&token){return deny()}
            let Some(n)=v.get("id").and_then(Value::as_u64).filter(|n|(1..=10).contains(n))else{return plain(StatusCode::BAD_REQUEST,"Workspace must be 1–10")};
            if !permit(&app.last_switch,Duration::from_millis(750)){return plain(StatusCode::TOO_MANY_REQUESTS,"Busy")}
            match hypr::switch(n as u8).await{Ok(())=>js(StatusCode::OK,json!({"ok":true})),Err(_)=>plain(StatusCode::SERVICE_UNAVAILABLE,"Hyprland unavailable")}
        }
        "/api/media/action"=>{
            if !authorized(&app,req.headers()){return deny()}
            if !app.desktop_controls{return plain(StatusCode::FORBIDDEN,"Media control disabled locally")}
            let token=cookie(req.headers()).unwrap_or_default();
            let v=match body(req).await{Ok(v)=>v,Err(r)=>return r};
            if !app.auth.lock().expect("auth lock").authorized(&token){return deny()}
            let Some(id)=v.get("id").and_then(Value::as_str).filter(|s|activity::valid_action(s))else{return plain(StatusCode::BAD_REQUEST,"Unknown media action")};
            if !permit(&app.last_switch,Duration::from_millis(750)){return plain(StatusCode::TOO_MANY_REQUESTS,"Busy")}
            if activity::action(id).await{js(StatusCode::OK,json!({"ok":true}))}else{plain(StatusCode::SERVICE_UNAVAILABLE,"Player unavailable")}
        }
        "/api/focus"|"/api/window/close"|"/api/action"=>{
            if !authorized(&app,req.headers()){return deny()}
            if !app.desktop_controls{return plain(StatusCode::FORBIDDEN,"Desktop controls disabled locally")}
            let token=cookie(req.headers()).unwrap_or_default();
            let v=match body(req).await{Ok(v)=>v,Err(r)=>return r};
            if !app.auth.lock().expect("auth lock").authorized(&token){return deny()}
            let Some(id)=v.get("id").and_then(Value::as_str)else{return plain(StatusCode::BAD_REQUEST,"Missing action")};
            if path=="/api/action"&&id!="desktop"&&hypr::command(id).is_none(){return plain(StatusCode::BAD_REQUEST,"Unknown action")}
            if !permit(&app.last_switch,Duration::from_millis(750)){return plain(StatusCode::TOO_MANY_REQUESTS,"Busy")}
            let result=match path.as_str(){"/api/focus"=>hypr::focus(id).await,"/api/window/close"=>hypr::close(id).await,_=>hypr::action(id).await};
            match result{Ok(())=>js(StatusCode::OK,json!({"ok":true})),Err(_)=>plain(StatusCode::SERVICE_UNAVAILABLE,"Action unavailable")}
        }
        "/api/power/prepare"|"/api/power/confirm"=>{
            if !authorized(&app,req.headers()){return deny()}
            if !app.power_controls{return plain(StatusCode::FORBIDDEN,"Power controls disabled locally")}
            let token=cookie(req.headers()).unwrap_or_default();
            let v=match body(req).await{Ok(v)=>v,Err(r)=>return r};
            if !app.auth.lock().expect("auth lock").authorized(&token){return deny()}
            let Some(action)=v.get("action").and_then(Value::as_str).filter(|x|power::valid(x))else{return plain(StatusCode::BAD_REQUEST,"Invalid power action")};
            if path=="/api/power/prepare"{
                if !permit(&app.last_switch,Duration::from_secs(1)){return plain(StatusCode::TOO_MANY_REQUESTS,"Busy")}
                return match power::Pending::new(action,&token){
                    Ok(p)=>{let reply=js(StatusCode::OK,json!({"challenge":p.token(),"expires_in":20}));*app.pending_power.lock().expect("power lock")=Some(p);reply},
                    Err(_)=>plain(StatusCode::INTERNAL_SERVER_ERROR,"Cannot prepare power action")
                }
            }
            let Some(challenge)=v.get("challenge").and_then(Value::as_str)else{return plain(StatusCode::BAD_REQUEST,"Missing confirmation")};
            // Consume even an unsuccessful confirmation attempt; never replay.
            let p=app.pending_power.lock().expect("power lock").take();
            if !p.is_some_and(|p|p.matches(action,&token,challenge)){return plain(StatusCode::FORBIDDEN,"Confirmation expired or invalid")}
            match power::execute(action).await{Ok(())=>js(StatusCode::OK,json!({"ok":true})),Err(_)=>plain(StatusCode::SERVICE_UNAVAILABLE,"Power action denied or unavailable")}
        }
        _=>plain(StatusCode::NOT_FOUND,"Not found")
    }
}
async fn websocket(State(app):State<Shared>,h:HeaderMap,ws:WebSocketUpgrade)->Response{
    if !host_ok(&app,&h)||!origin_ok(&app,&h){return plain(StatusCode::FORBIDDEN,"Unexpected host or origin")}
    let Some(t)=cookie(&h)else{return deny()};
    if !app.auth.lock().expect("auth lock").authorized(&t){return deny()}
    let Ok(slot)=app.ws_slots.clone().try_acquire_owned()else{return plain(StatusCode::SERVICE_UNAVAILABLE,"Too many connections")};
    let mut r=ws.max_message_size(64).max_frame_size(64).on_upgrade(move|s|session(s,app,t,slot));
    headers(&mut r);r
}
async fn spectrum_ws(State(app):State<Shared>,h:HeaderMap,ws:WebSocketUpgrade)->Response{
    if !origin_ok(&app,&h){return plain(StatusCode::FORBIDDEN,"Unexpected host or origin")}
    let Some(t)=cookie(&h)else{return deny()};
    if !app.auth.lock().expect("auth lock").authorized(&t){return deny()}
    if !app.desktop_controls{return plain(StatusCode::FORBIDDEN,"Activity disabled locally")}
    let Ok(slot)=app.spectrum_slots.clone().try_acquire_owned()else{return plain(StatusCode::SERVICE_UNAVAILABLE,"Spectrum already in use")};
    let config=app.web.join("cava.conf");
    let mut r=ws.max_message_size(64).max_frame_size(64).on_upgrade(move|s|async move{
        let _slot=slot;
        activity::spectrum(s,config,move||app.auth.lock().expect("auth lock").authorized(&t)).await;
    });
    headers(&mut r);r
}
async fn session(mut s:WebSocket,app:Shared,token:String,_slot:OwnedSemaphorePermit){
    let mut last:Option<Instant>=None;
    while let Ok(Some(Ok(msg)))=timeout(Duration::from_secs(15),s.recv()).await {
        if !app.auth.lock().expect("auth lock").authorized(&token){let _=s.send(Message::Close(None)).await;break}
        match msg{
            Message::Text(t) if t.as_str()=="metrics"=>{
                if last.is_some_and(|t|t.elapsed()<Duration::from_millis(750)){break}
                last=Some(Instant::now());
                if !matches!(timeout(Duration::from_secs(3),s.send(Message::Text(sample(&app).into()))).await,Ok(Ok(()))){break}
            }
            Message::Ping(_)|Message::Pong(_)=>{},
            Message::Close(_)=>break,
            _=>break
        }
    }
}
struct Config{ip:Ipv4Addr,port:u16,web:PathBuf,state:PathBuf,pair:bool,revoke:bool,controls:bool,desktop_controls:bool,power_controls:bool,hostname:Option<String>,interface:Option<String>,managed:bool,watch_address:bool}
fn config()->Result<Config,Box<dyn std::error::Error>>{
    let state=std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).or_else(||std::env::var_os("HOME").map(|h|PathBuf::from(h).join(".local/state"))).ok_or("HOME unavailable")?.join("pop");
    let mut c=Config{ip:Ipv4Addr::LOCALHOST,port:8733,web:"web".into(),state,pair:false,revoke:false,controls:false,desktop_controls:false,power_controls:false,hostname:None,interface:None,managed:false,watch_address:false};
    let mut a=std::env::args().skip(1);
    while let Some(k)=a.next(){match k.as_str(){
        "--hostname"=>c.hostname=Some(a.next().ok_or("missing hostname")?),
        "--lan-interface"=>c.interface=Some(a.next().ok_or("missing interface")?),
        "--managed"=>c.managed=true,
        "--watch-address"=>c.watch_address=true,
        "--enable-desktop-controls"=>{c.controls=true;c.desktop_controls=true},
        "--enable-power-controls"=>c.power_controls=true,
        "--pair"=>c.pair=true,"--revoke"=>c.revoke=true,"--enable-workspace-switch"=>c.controls=true,
        "--bind"=>c.ip=a.next().ok_or("missing IP")?.parse()?,
        "--port"=>c.port=a.next().ok_or("missing port")?.parse()?,
        "--web"=>c.web=a.next().ok_or("missing web path")?.into(),
        "--state-dir"=>c.state=a.next().ok_or("missing state path")?.into(),
        _=>return Err(format!("Unknown option {k}").into())
    }}
    if c.watch_address&&(!c.managed||c.interface.is_none()){return Err("Address watch requires managed LAN mode".into())}
    if c.power_controls&&!c.desktop_controls{return Err("Power controls require desktop controls".into())}
    if c.hostname.as_ref().is_some_and(|h|!lan::valid_hostname(h)) ||
       c.interface.as_ref().is_some_and(|i|!lan::valid_interface(i)) ||
       (c.interface.is_some() && c.hostname.is_none()) ||
       (c.ip.is_unspecified() && c.interface.is_none()) ||c.ip.is_multicast()||c.port<1024{return Err("Use a specific LAN IPv4 address and port >=1024".into())}
    Ok(c)
}
fn tls(state:&Path)->Result<TlsAcceptor,Box<dyn std::error::Error>>{
    let mut cert=BufReader::new(File::open(state.join("tls/server.pem"))?);
    let mut key=BufReader::new(File::open(state.join("tls/server.key"))?);
    let certs=rustls_pemfile::certs(&mut cert).collect::<Result<Vec<_>,_>>()?;
    let key=rustls_pemfile::private_key(&mut key)?.ok_or("missing TLS key")?;
    let mut cfg=ServerConfig::builder().with_no_client_auth().with_single_cert(certs,key)?;
    cfg.alpn_protocols=vec![b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(cfg)))
}
fn qr(url:&str){
    println!("Pairing link (one use, expires in 5 minutes):\n{url}");
    match Command::new("qrencode").args(["-t","ANSIUTF8"]).stdin(Stdio::piped()).spawn(){
        Ok(mut child)=>{if let Some(mut input)=child.stdin.take(){let _=input.write_all(url.as_bytes());}let _=child.wait();}
        Err(_)=>eprintln!("qrencode unavailable; install it or open the complete URL.")
    }
}
fn publish_pair(origin:&str,ticket:&str,managed:Option<&Path>)->std::io::Result<()>{
    let url=format!("{origin}/#{ticket}");
    if let Some(p)=managed{
        let tmp=p.with_file_name(format!(".pair-{}",auth::random_token()?));
        let result=(||{
            let mut f=OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
            writeln!(f,"{url}")?;
            std::fs::rename(&tmp,p)
        })();
        if result.is_err(){let _=std::fs::remove_file(&tmp);}
        result?;
        println!("Pairing ticket ready; retrieve it locally (expires in 5 minutes).");
    }else{qr(&url)}
    Ok(())
}
#[tokio::main(flavor="current_thread")]
async fn main()->Result<(),Box<dyn std::error::Error>>{
    if unsafe{libc::geteuid()}==0{return Err("Run POP as your normal desktop user, not root".into())}
    let c=config()?;
    // Subscribe before checking the startup address, closing the race between
    // certificate creation in service-run.sh and opening the listening socket.
    let address_events=if c.watch_address{
        let events=lan::AddressEvents::new()?;
        if lan::current_ip(c.interface.as_deref().unwrap())?!=c.ip{
            return Err("LAN address changed during TLS preparation; restart required".into())
        }
        Some(events)
    }else{None};
    let (auth,ticket)=Auth::open(&c.state,c.pair,c.revoke)?;
    let acceptor=tls(&c.state)?;
    let bind=if c.interface.is_some(){Ipv4Addr::UNSPECIFIED}else{c.ip};
    let listener=TcpListener::bind((bind,c.port)).await?;
    let mut hosts=Vec::new();
    if let Some(h)=&c.hostname{hosts.push(format!("{h}:{}",c.port));}
    if !c.ip.is_unspecified(){hosts.push(format!("{}:{}",c.ip,c.port));}
    let origin=format!("https://{}",hosts[0]);
    let managed=c.managed.then(||c.state.join("pair-url"));
    if let Some(p)=&managed{let _=std::fs::remove_file(p);}
    let mut revoke_signal=tokio::signal::unix::signal(tokio::signal::unix::SignalKind::user_defined2())?;
    let mut pair_signal=tokio::signal::unix::signal(tokio::signal::unix::SignalKind::user_defined1())?;
    println!("POP v0.5 | single-threaded TLS | {origin}/");
    if let Some(t)=ticket{publish_pair(&origin,&t,managed.as_deref())?}else{println!("Paired device remembered. Use the local pairing command for a fresh link.")}
    if c.managed{
        let p=c.state.join("managed-ready");
        let _=std::fs::remove_file(&p);
        let mut ready=OpenOptions::new().write(true).create_new(true).mode(0o600).open(p)?;
        writeln!(ready,"{}",std::process::id())?;
    }
    let app=Arc::new(App{web:c.web,state:c.state.clone(),hosts,managed:managed.clone(),auth:Mutex::new(auth),metrics:Mutex::new(metrics::Metrics::new()),ws_slots:Arc::new(Semaphore::new(4)),controls:c.controls,desktop_controls:c.desktop_controls,power_controls:c.power_controls,pending_power:Mutex::new(None),last_atlas:Mutex::new(None),last_sample:Mutex::new(None),last_switch:Mutex::new(None),last_desktop:Mutex::new(None),last_media:Mutex::new(None),last_activity:Mutex::new(None),spectrum_slots:Arc::new(Semaphore::new(1)),last_usage:Mutex::new(None),usage:Mutex::new(None),last_lyrics:Mutex::new(None),lyrics:Mutex::new(None)});
    let router=Router::new().route("/api/ws",get(websocket)).route("/api/spectrum",get(spectrum_ws)).fallback(http).with_state(app.clone());
    let connections=Arc::new(Semaphore::new(16));
    let mut terminate=tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let interrupt=tokio::signal::ctrl_c();tokio::pin!(interrupt);
    loop {
        tokio::select!{
            _=&mut interrupt=>break,
            _=terminate.recv()=>break,
            _=revoke_signal.recv()=>{
                app.auth.lock().expect("auth lock").revoke()?;
                if let Some(p)=&managed{let _=std::fs::remove_file(p);}
                println!("Paired device revoked locally.");
            },
            _=pair_signal.recv()=>{
                let t=app.auth.lock().expect("auth lock").issue_ticket()?;
                publish_pair(&origin,&t,managed.as_deref())?;
            },
            event=async{
                match &address_events{
                    Some(events)=>events.changed().await,
                    None=>std::future::pending::<std::io::Result<()>>().await
                }
            }=>{
                event?;
                if lan::current_ip(c.interface.as_deref().unwrap())?!=c.ip{
                    // systemd restarts the same service, regenerating only its
                    // leaf when needed. Auth's lock is released by process exit.
                    return Err("LAN address changed; refreshing TLS through managed restart".into())
                }
            },
            incoming=listener.accept()=>{
                // One failed accept (for example, too many open files) must not end the service.
                let Ok((stream,peer))=incoming else{tokio::time::sleep(Duration::from_millis(100)).await;continue};
                if let Some(iface)=&c.interface{
                    if !stream.local_addr().is_ok_and(|a|lan::allowed(iface,a,peer)){continue}
                }
                let Ok(slot)=connections.clone().try_acquire_owned()else{continue};
                let acceptor=acceptor.clone();let service=router.clone();
                tokio::spawn(async move{
                    let _slot=slot;
                    if let Ok(Ok(tls))=timeout(Duration::from_secs(5),acceptor.accept(stream)).await{
                        let mut builder=http1::Builder::new();
                        builder.timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(5)).max_buf_size(16384);
                        let _=builder.serve_connection(TokioIo::new(tls),TowerToHyperService::new(service)).with_upgrades().await;
                    }
                });
            }
        }
    }
    Ok(())
}
