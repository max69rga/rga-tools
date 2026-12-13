//! Partage des rapports sur le réseau local : un petit serveur HTTP sert chaque rapport
//! à une adresse non devinable (jeton dérivé d'un secret propre au PC), pour l'ouvrir
//! sur un smartphone en scannant le QR code du rapport.

use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::path::Path;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::Duration;

use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::util;

pub const PORT: u16 = 47610;
const FW_RULE: &str = "RGA Tools - rapports sur smartphone";

struct State {
    port: Option<u16>,
    route_ip: Option<Ipv4Addr>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State { port: None, route_ip: None }));
static SECRET: OnceLock<String> = OnceLock::new();
static FIREWALL: OnceLock<&'static str> = OnceLock::new();

fn secret() -> &'static str {
    SECRET.get_or_init(|| {
        let f = util::data_dir().join("share.key");
        let s = std::fs::read_to_string(&f).unwrap_or_default().trim().to_string();
        if s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return s;
        }
        let mut buf = [0u8; 32];
        let _ = getrandom::fill(&mut buf);
        let s: String = buf.iter().map(|b| format!("{b:02x}")).collect();
        let _ = std::fs::create_dir_all(util::data_dir());
        let _ = std::fs::write(&f, &s);
        s
    })
}

pub fn token(name: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret().as_bytes()).expect("hmac");
    mac.update(name.as_bytes());
    mac.finalize().into_bytes().iter().take(12).map(|b| format!("{b:02x}")).collect()
}

fn private(ip: &Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 10 || (o[0] == 192 && o[1] == 168) || (o[0] == 172 && (16..=31).contains(&o[1]))
}

/// IP locale utilisée par la route par défaut (celle que voit la box) : un « connect » UDP
/// ne fait que choisir la route, aucun paquet n'est envoyé.
fn default_route_ip() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("1.1.1.1:53").ok()?;
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if private(&ip) => Some(ip),
        _ => None,
    }
}

/// Autorise les connexions entrantes sur le port des rapports, depuis le réseau local seulement
/// (réseaux privés et d'entreprise). Sans cette règle, le pare-feu Windows bloque le téléphone.
fn ensure_firewall() -> &'static str {
    FIREWALL.get_or_init(|| {
        if util::run(&format!("netsh advfirewall firewall show rule name=\"{FW_RULE}\"")).code == 0 {
            return "present";
        }
        let r = util::run(&format!(
            "netsh advfirewall firewall add rule name=\"{FW_RULE}\" dir=in action=allow protocol=TCP localport={PORT} remoteip=localsubnet profile=private,domain"
        ));
        if r.code == 0 { "added" } else { "failed" }
    })
}

pub fn firewall() -> Option<&'static str> {
    FIREWALL.get().copied()
}

/// Adresse IPv4 privée de la carte réseau réelle (Wi-Fi / Ethernet), hors adaptateurs virtuels.
fn lan_ip() -> Option<Ipv4Addr> {
    if let Some(ip) = STATE.lock().unwrap().route_ip {
        return Some(ip);
    }
    let virt = regex::Regex::new(r"(?i)vethernet|virtualbox|vmware|hyper-v|wsl|docker|loopback|bluetooth|tailscale|zerotier|vpn|tap|tun").unwrap();
    let real = regex::Regex::new(r"(?i)wi-?fi|wlan|sans fil|ethernet").unwrap();
    let mut c: Vec<(i32, Ipv4Addr)> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| match a.ip() {
            IpAddr::V4(ip) if !a.is_loopback() && private(&ip) => Some((
                (if virt.is_match(&a.name) { 0 } else { 2 }) + real.is_match(&a.name) as i32 + (ip.octets()[0] == 192) as i32,
                ip,
            )),
            _ => None,
        })
        .collect();
    c.sort_by(|a, b| b.0.cmp(&a.0));
    c.first().map(|x| x.1)
}

fn strip_qr(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(a) = rest.find("<!--qr-->") {
        out.push_str(&rest[..a]);
        match rest[a..].find("<!--/qr-->") {
            Some(b) => rest = &rest[a + b + "<!--/qr-->".len()..],
            None => {
                rest = &rest[a..];
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

fn handle(mut s: TcpStream) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    let mut rd = BufReader::new(match s.try_clone() {
        Ok(c) => c,
        Err(_) => return,
    });
    if rd.read_line(&mut line).is_err() {
        return;
    }
    // Lit (et ignore) les en-têtes.
    loop {
        let mut h = String::new();
        match rd.read_line(&mut h) {
            Ok(0) | Err(_) => break,
            Ok(_) if h.trim().is_empty() => break,
            _ => {}
        }
    }
    let mut parts = line.split_whitespace();
    let (method, url) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let tok = url.strip_prefix("/r/").filter(|t| t.len() == 24 && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    let dir = util::reports_dir();
    let file = match (method, tok) {
        ("GET", Some(t)) => std::fs::read_dir(&dir).ok().and_then(|rd| {
            rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).find(|f| f.ends_with(".html") && token(f) == t)
        }),
        _ => None,
    };
    let html = file.and_then(|f| std::fs::read_to_string(dir.join(f)).ok());
    let resp = match html {
        Some(h) => {
            let body = strip_qr(&h);
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; img-src data:; style-src 'unsafe-inline'\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        }
        None => {
            let body = "Rapport introuvable.";
            format!("HTTP/1.1 404 Not Found\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
        }
    };
    let _ = s.write_all(resp.as_bytes());
    let _ = s.flush();
}

/// Démarre le serveur (une seule fois) ; renvoie le port d'écoute.
pub fn start() -> Option<u16> {
    let rip = default_route_ip();
    STATE.lock().unwrap().route_ip = rip;
    ensure_firewall();
    let mut st = STATE.lock().unwrap();
    if st.port.is_some() {
        return st.port;
    }
    let l = TcpListener::bind(("0.0.0.0", PORT)).or_else(|_| TcpListener::bind(("0.0.0.0", 0))).ok()?;
    let port = l.local_addr().ok()?.port();
    st.port = Some(port);
    std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            std::thread::spawn(move || handle(c));
        }
    });
    Some(port)
}

/// Adresse à mettre dans le QR code du rapport, ou None si le partage est impossible.
pub fn url_for(file: &Path) -> Option<String> {
    let port = STATE.lock().unwrap().port?;
    let ip = lan_ip()?;
    let name = file.file_name()?.to_string_lossy().to_string();
    Some(format!("http://{ip}:{port}/r/{}", token(&name)))
}
