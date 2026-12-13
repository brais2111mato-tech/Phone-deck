//! Conexión por Wi-Fi.
//!
//! - https://<IP del PC>:8767 — el panel, cifrado con el certificado del PC (ver tls.rs). Mismas reglas que por cable:
//!   solo móviles emparejados.
//! - http://<IP del PC>:8768 — "puerta de instalación": solo sirve el certificado para instalarlo en el móvil, y solo
//!   durante los minutos en que estás emparejando un móvil desde la página del PC. El resto del tiempo no contesta nada.
//! - Las dos rechazan cualquier conexión que no venga de una red privada (tu casa): nunca hay nada expuesto a internet.

use crate::hub::Hub;
use crate::tls::Cifrado;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::service::TowerToHyperService;
use serde_json::{json, Map};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio_rustls::TlsAcceptor;

pub const PUERTO_PANEL: u16 = 8767;
pub const PUERTO_INSTALAR: u16 = 8768;
/// Minutos que la puerta de instalación queda abierta tras pulsar «Emparejar por Wi-Fi».
pub const VENTANA: Duration = Duration::from_secs(10 * 60);

const PAGINA_INSTALAR: &str = include_str!("../web/instalar.html");

/// "IP:8767" de cada dirección privada del PC: los únicos Host que acepta el panel por Wi-Fi.
static HOSTS: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// El «número del PC» de la red actual (lo que se escribe en la app del móvil al cambiar de red), para el icono.
pub static NUMERO: RwLock<Option<String>> = RwLock::new(None);

/// La dirección del PC en cifras, para escribirla en el móvil sin puntos: 192.168.A.B → 5 cifras, 172.16-31.x.x → 7,
/// 10.x.x.x → 8. Por el número de cifras la app sabe qué tipo es. La misma cuenta está en la app (docs/index.html).
pub fn numero(ip: Ipv4Addr) -> Option<String> {
    let [a, b, c, d] = ip.octets();
    let (c, d) = (c as u32, d as u32);
    match (a, b) {
        (192, 168) => Some(format!("{:05}", c * 256 + d)),
        (172, 16..=31) => Some(format!("{:07}", (b as u32 - 16) * 65536 + c * 256 + d)),
        (10, _) => Some(format!("{:08}", b as u32 * 65536 + c * 256 + d)),
        _ => None,
    }
}

pub fn es_host_wifi(h: &str) -> bool {
    HOSTS.read().unwrap().iter().any(|x| x == h)
}

pub struct Wifi {
    pub cifrado: Arc<Cifrado>,
    hub: Arc<Hub>,
    ips: RwLock<Vec<Ipv4Addr>>,
    principal: RwLock<Option<Ipv4Addr>>,
    ventana: Mutex<Option<Instant>>,
    pub error: RwLock<Option<String>>,
}

impl Wifi {
    pub fn nuevo(cifrado: Arc<Cifrado>, hub: Arc<Hub>) -> Arc<Self> {
        Arc::new(Self {
            cifrado,
            hub,
            ips: RwLock::new(Vec::new()),
            principal: RwLock::new(None),
            ventana: Mutex::new(None),
            error: RwLock::new(None),
        })
    }

    pub fn principal(&self) -> Option<Ipv4Addr> {
        *self.principal.read().unwrap()
    }

    pub fn ips(&self) -> Vec<Ipv4Addr> {
        self.ips.read().unwrap().clone()
    }

    pub fn abrir_ventana(&self) {
        *self.ventana.lock().unwrap() = Some(Instant::now() + VENTANA);
    }

    fn ventana_abierta(&self) -> bool {
        self.ventana.lock().unwrap().is_some_and(|t| t > Instant::now())
    }

    /// Revisa las IPs del PC cada 10 s (por si el router le da otra) y renueva el certificado si cambian.
    pub async fn vigilar_red(self: Arc<Self>) {
        loop {
            let ips = ips_privadas();
            let principal = ip_principal().filter(|ip| ips.contains(ip)).or_else(|| ips.first().copied());
            let cambio = *self.ips.read().unwrap() != ips || self.principal() != principal;
            if cambio {
                self.cifrado.actualizar(&ips);
                *HOSTS.write().unwrap() = ips.iter().map(|ip| format!("{ip}:{PUERTO_PANEL}")).collect();
                *self.ips.write().unwrap() = ips.clone();
                *self.principal.write().unwrap() = principal;
                *NUMERO.write().unwrap() = principal.and_then(numero);
                let mut m = Map::new();
                m.insert(
                    "wifi".into(),
                    json!({
                        "ips": ips.iter().map(|i| i.to_string()).collect::<Vec<_>>(),
                        "principal": principal.map(|i| i.to_string()),
                        "numero": principal.and_then(numero),
                        "puerto": PUERTO_PANEL,
                        "error": self.error.read().unwrap().clone(),
                    }),
                );
                self.hub.publicar(m);
            }
            // cada 10 s: si te llevas el portátil a otra red, el número nuevo sale enseguida
            tokio::time::sleep(Duration::from_secs(10)).await;
        }
    }

    /// El panel por Wi-Fi (HTTPS) con el mismo Router que la puerta del cable.
    pub async fn servir_panel(self: Arc<Self>, app: Router) {
        let acceptor = TlsAcceptor::from(self.cifrado.config());
        match tokio::net::TcpListener::bind(("0.0.0.0", PUERTO_PANEL)).await {
            Ok(l) => aceptar(l, app, Some(acceptor)).await,
            Err(e) => *self.error.write().unwrap() = Some(format!("No se pudo abrir el puerto {PUERTO_PANEL}: {e}")),
        }
    }

    /// La puerta de instalación del certificado (HTTP, solo con la ventana abierta).
    pub async fn servir_instalacion(self: Arc<Self>) {
        let app = Router::new()
            .route("/", get(pagina_instalar))
            .route("/phone-deck.crt", get(certificado))
            .with_state(self.clone());
        match tokio::net::TcpListener::bind(("0.0.0.0", PUERTO_INSTALAR)).await {
            Ok(l) => aceptar(l, app, None).await,
            Err(e) => *self.error.write().unwrap() = Some(format!("No se pudo abrir el puerto {PUERTO_INSTALAR}: {e}")),
        }
    }
}

async fn pagina_instalar(State(w): State<Arc<Wifi>>) -> Response {
    if !w.ventana_abierta() {
        return (StatusCode::NOT_FOUND, Html("<h1>Cerrado</h1><p>Pulsa «Emparejar un móvil por Wi-Fi» en el PC.</p>")).into_response();
    }
    let html = PAGINA_INSTALAR.replace("{{HUELLA}}", &w.cifrado.ca.huella_corta());
    ([(header::CACHE_CONTROL, "no-store")], Html(html)).into_response()
}

async fn certificado(State(w): State<Arc<Wifi>>) -> Response {
    if !w.ventana_abierta() {
        return StatusCode::NOT_FOUND.into_response();
    }
    (
        [
            (header::CONTENT_TYPE, "application/x-x509-ca-cert"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"phone-deck.crt\""),
            (header::CACHE_CONTROL, "no-store"),
        ],
        w.cifrado.ca.der.clone(),
    )
        .into_response()
}

/// Acepta conexiones (con o sin TLS) y las pasa al Router. Las que no vienen de una red privada se cierran sin más.
async fn aceptar(listener: tokio::net::TcpListener, app: Router, tls: Option<TlsAcceptor>) {
    loop {
        let Ok((tcp, quien)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        if !es_red_privada(quien) {
            continue;
        }
        let _ = tcp.set_nodelay(true); // sin esperas para juntar paquetes: cada mensaje sale al momento
        let app = app.clone();
        let tls = tls.clone();
        tokio::spawn(async move {
            let servicio = TowerToHyperService::new(app);
            let constructor = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
            match tls {
                Some(acc) => {
                    if let Ok(Ok(flujo)) = tokio::time::timeout(Duration::from_secs(10), acc.accept(tcp)).await {
                        let _ = constructor.serve_connection_with_upgrades(TokioIo::new(flujo), servicio).await;
                    }
                }
                None => {
                    let _ = constructor.serve_connection_with_upgrades(TokioIo::new(tcp), servicio).await;
                }
            }
        });
    }
}

fn es_red_privada(a: SocketAddr) -> bool {
    match a.ip() {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.to_ipv4_mapped().is_some_and(|v4| v4.is_private() || v4.is_loopback()),
    }
}

/// Las IPv4 privadas del PC (sin adaptadores virtuales de WSL, Hyper-V, VirtualBox…).
fn ips_privadas() -> Vec<Ipv4Addr> {
    let mut v = Vec::new();
    if let Ok(redes) = sysinfo::Networks::new_with_refreshed_list() {
        for (nombre, datos) in redes.iter() {
            let n = nombre.to_string_lossy().to_ascii_lowercase();
            if ["vethernet", "wsl", "virtualbox", "vmware", "hyper-v", "docker", "veth", "br-", "tailscale", "zerotier"]
                .iter()
                .any(|x| n.contains(x))
            {
                continue;
            }
            for red in datos.ip_networks() {
                if let IpAddr::V4(ip) = red.addr {
                    if ip.is_private() && !v.contains(&ip) {
                        v.push(ip);
                    }
                }
            }
        }
    }
    v.sort();
    v
}

/// La IP con la que el PC sale a la red (la del Wi-Fi o el cable de red de casa). No envía nada: solo pregunta al sistema
/// qué dirección usaría.
fn ip_principal() -> Option<Ipv4Addr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.255.255:9").ok().or_else(|| s.connect("8.8.8.8:80").ok())?;
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

#[cfg(test)]
mod pruebas {
    use super::numero;
    #[test]
    fn numeros() {
        assert_eq!(numero([192, 168, 1, 50].into()).as_deref(), Some("00306"));
        assert_eq!(numero([192, 168, 255, 255].into()).as_deref(), Some("65535"));
        assert_eq!(numero([172, 20, 10, 2].into()).as_deref(), Some("0264706"));
        assert_eq!(numero([10, 0, 0, 7].into()).as_deref(), Some("00000007"));
        assert_eq!(numero([10, 255, 255, 255].into()).as_deref(), Some("16777215"));
        assert_eq!(numero([8, 8, 8, 8].into()), None);
    }
}
