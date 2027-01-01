// Friendly application names, shared by screen time, open windows and usage.
const KNOWN:&[(&str,&str)]=&[
    ("google-chrome","Chrome"),("chrome","Chrome"),("chromium","Chromium"),
    ("com.anthropic.claude","Claude"),("claude-desktop","Claude"),("claude","Claude"),
    ("org.gnome.terminal","Terminal"),("gnome-terminal","Terminal"),("gnome-terminal-server","Terminal"),("gnome-terminal-","Terminal"),
    ("brave-browser","Brave"),("brave-browser-nightly","Brave"),("brave","Brave"),
    ("nemo","Files"),("nemo-desktop","Files"),("zed","Zed"),("zed-editor","Zed"),("dev.zed.zed","Zed"),
    ("obsidian","Obsidian"),("md.obsidian.obsidian","Obsidian"),("phoneboxagent","PhoneBox"),("pop","POP"),
    ("code","VS Code"),("vlc","VLC"),("hyprland","Hyprland"),("noctalia","Noctalia"),("xwayland","Xwayland"),
];
pub fn friendly(raw:&str)->String{
    let low=raw.to_ascii_lowercase();
    if let Some((_,n))=KNOWN.iter().find(|(k,_)|*k==low){return (*n).to_owned()}
    // Reverse-DNS identifiers (org.example.App) read best as their last part.
    let parts:Vec<_>=raw.split('.').collect();
    let last=parts.last().copied().unwrap_or(raw);
    let base=if parts.len()>=3&&last.starts_with(|c:char|c.is_ascii_alphabetic()){last}else{raw};
    let mut c=base.chars().filter(|c|!c.is_control()).take(40);
    c.next().map(|f|f.to_uppercase().chain(c).collect()).unwrap_or_else(||"Unknown".into())
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn names(){
        assert_eq!(friendly("google-chrome"),"Chrome");assert_eq!(friendly("com.anthropic.Claude"),"Claude");
        assert_eq!(friendly("org.x.Warpinator"),"Warpinator");assert_eq!(friendly("python3.14"),"Python3.14");
        assert_eq!(friendly(""),"Unknown");
    }
}
