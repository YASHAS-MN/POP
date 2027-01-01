// Managed mode survives DHCP changes without a polling process. Only accept
// connections whose destination belongs to the explicitly selected interface,
// and whose peer is on its private IPv4 subnet. Fail closed on lookup errors.
use std::{ffi::CStr,net::{Ipv4Addr,SocketAddr}};
pub fn valid_hostname(h:&str)->bool{
    h.len()<=253 && h.contains('.') && h.split('.').all(|s|{
        !s.is_empty()&&s.len()<=63&&s.as_bytes()[0].is_ascii_alphanumeric()&&s.as_bytes()[s.len()-1].is_ascii_alphanumeric()&&
        s.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-')
    })
}
pub fn valid_interface(i:&str)->bool{!i.is_empty()&&i.len()<libc::IFNAMSIZ&&i.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'||b==b'.')}
fn private(ip:Ipv4Addr)->bool{ip.is_private()||ip.is_link_local()||ip.is_loopback()}
fn subnet(local:Ipv4Addr,peer:Ipv4Addr,mask:Ipv4Addr)->bool{
    private(local)&&private(peer)&&!mask.is_unspecified()&&
        (u32::from(local)&u32::from(mask))==(u32::from(peer)&u32::from(mask))
}
pub fn allowed(iface:&str,local:SocketAddr,peer:SocketAddr)->bool{
    let (SocketAddr::V4(local),SocketAddr::V4(peer))=(local,peer)else{return false};
    if (local.ip().is_loopback()||peer.ip().is_loopback())&&iface!="lo"{return false}
    unsafe{
        let mut head=std::ptr::null_mut();
        if libc::getifaddrs(&mut head)!=0{return false}
        let mut p=head;
        let mut ok=false;
        while !p.is_null(){
            let a=&*p;
            if !a.ifa_addr.is_null()&&!a.ifa_netmask.is_null()&&!a.ifa_name.is_null()&&
                (*a.ifa_addr).sa_family as i32==libc::AF_INET&&
                (*a.ifa_netmask).sa_family as i32==libc::AF_INET&&
                a.ifa_flags & libc::IFF_UP as u32 !=0&&CStr::from_ptr(a.ifa_name).to_bytes()==iface.as_bytes(){
                let ip=Ipv4Addr::from((*(a.ifa_addr as *const libc::sockaddr_in)).sin_addr.s_addr.to_ne_bytes());
                let mask=Ipv4Addr::from((*(a.ifa_netmask as *const libc::sockaddr_in)).sin_addr.s_addr.to_ne_bytes());
                if ip==*local.ip()&&subnet(ip,*peer.ip(),mask){ok=true;break}
            }
            p=a.ifa_next;
        }
        libc::freeifaddrs(head);
        ok
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn limits(){
        assert!(valid_hostname("magellan-victus.local"));assert!(!valid_hostname("bad..local"));assert!(!valid_hostname("x.example;"));
        assert!(subnet("192.168.1.2".parse().unwrap(),"192.168.1.3".parse().unwrap(),"255.255.255.0".parse().unwrap()));
        assert!(!subnet("192.168.1.2".parse().unwrap(),"192.168.2.3".parse().unwrap(),"255.255.255.0".parse().unwrap()));
        assert!(allowed("lo","127.0.0.1:8733".parse().unwrap(),"127.0.0.1:33333".parse().unwrap()));
        assert!(!allowed("nonexistent","127.0.0.1:8733".parse().unwrap(),"127.0.0.1:33333".parse().unwrap()));
    }
}
