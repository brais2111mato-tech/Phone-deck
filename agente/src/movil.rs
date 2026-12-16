//! La "puerta" del móvil: un segundo servidor, solo en el propio PC (127.0.0.1:8766), al que llega el móvil por el cable
//! gracias a `adb reverse` (en el móvil se abre como http://localhost:8765).
//!
//! Está separado del de la página del PC porque cualquier app del móvil podría llegar por el cable: aquí solo se sirve el
//! panel, y los datos solo a quien tenga la clave de un móvil emparejado (guardada en una cookie de Chrome que ninguna otra
//! app puede leer). Para emparejar hace falta un código del PC: el que se abre solo al enchufar el cable, o uno de 6
//! cifras que pides en la página del PC.

use crate::config::{self, Almacen, Movil};
use crate::hub::Hub;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast::error::RecvError;

/// Puerto en el PC (solo 127.0.0.1) al que apunta el túnel del cable.
pub const PUERTO_PC: u16 = 8766;
/// Puerto que ve el móvil: http://localhost:8765
pub const PUERTO_MOVIL: u16 = 8765;

const COOKIE: &str = "pd_clave";
const DURA_ENLACE: Duration = Duration::from_secs(120);
const DURA_CODIGO: Duration = Duration::from_secs(600);
const MAX_FALLOS: u32 = 5;

/// La app fija del móvil (GitHub Pages). Es la única web que puede meter el panel dentro de sí y preguntar «¿estás ahí?».
/// Así la app se instala una sola vez y sirve en cualquier Wi-Fi: lo único que cambia es la dirección del PC.
pub fn lanzadera() -> &'static str {
    static L: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    L.get_or_init(|| {
        // solo para pruebas (en la versión normal no se puede cambiar)
        if cfg!(debug_assertions) {
            if let Ok(v) = std::env::var("PHONE_DECK_LANZADERA") {
                return v;
            }
        }
        "https://brais2111mato-tech.github.io".into()
    })
}

const PANEL: &str = include_str!("../web/panel.html");
const VINCULAR: &str = include_str!("../web/vincular.html");
const SIN_CONEXION: &str = include_str!("../web/sin-conexion.html");
const MANIFIESTO: &str = include_str!("../web/manifest.webmanifest");
const SW: &str = include_str!("../web/sw.js");
const ICONO_192: &[u8] = include_bytes!("../web/iconos/icono-192.png");
const ICONO_512: &[u8] = include_bytes!("../web/iconos/icono-512.png");
const ICONO_MASCARA: &[u8] = include_bytes!("../web/iconos/icono-mascara-512.png");

/// Códigos de emparejamiento pendientes (en memoria; ninguno sobrevive a un reinicio).
#[derive(Default)]
pub struct Emparejar {
    /// Códigos largos que el PC mete en el enlace que abre en el móvil por adb: (código, nombre del móvil, caduca)
    enlaces: Mutex<Vec<(String, String, Instant)>>,
    /// El código de 6 cifras que muestra la página del PC.
    codigo: Mutex<Option<(String, Instant, u32)>>,
}

impl Emparejar {
    pub fn nuevo_enlace(&self, nombre: &str) -> String {
        self.nuevo_enlace_durante(nombre, DURA_ENLACE)
    }

    pub fn nuevo_enlace_durante(&self, nombre: &str, dura: Duration) -> String {
        let c = config::aleatorio(16);
        let mut e = self.enlaces.lock().unwrap();
        e.retain(|(_, _, caduca)| *caduca > Instant::now());
        e.push((c.clone(), nombre.to_string(), Instant::now() + dura));
        c
    }

    fn usar_enlace(&self, c: &str) -> Option<String> {
        let mut e = self.enlaces.lock().unwrap();
        let pos = e.iter().position(|(x, _, caduca)| x == c && *caduca > Instant::now())?;
        Some(e.remove(pos).1)
    }

    /// Un código de 6 cifras nuevo (vale 10 minutos) (el anterior deja de valer). Devuelve (código, segundos de validez).
    pub fn nuevo_codigo(&self) -> (String, u64) {
        let mut b = [0u8; 4];
        getrandom::fill(&mut b).expect("aleatorio");
        let c = format!("{:06}", u32::from_le_bytes(b) % 1_000_000);
        *self.codigo.lock().unwrap() = Some((c.clone(), Instant::now() + DURA_CODIGO, 0));
        (c, DURA_CODIGO.as_secs())
    }

    fn usar_codigo(&self, c: &str) -> bool {
        let mut g = self.codigo.lock().unwrap();
        let Some((ref bueno, caduca, ref mut fallos)) = *g else { return false };
        if caduca < Instant::now() {
            *g = None;
            return false;
        }
        if bueno == c {
            *g = None; // un código, un móvil
            return true;
        }
        *fallos += 1;
        if *fallos >= MAX_FALLOS {
            *g = None; // demasiados intentos: hay que pedir otro en el PC
        }
        false
    }
}

#[derive(Clone)]
pub struct Estado {
    pub hub: Arc<Hub>,
    pub almacen: Arc<Almacen>,
    pub emparejar: Arc<Emparejar>,
    pub wifi: Option<Arc<crate::wifi::Wifi>>,
}

/// Las rutas del panel: las mismas por cable (puerta en 127.0.0.1:8766) y por Wi-Fi (HTTPS en el puerto 8767).
pub fn rutas(estado: Estado) -> Router {
    crate::recursos::anadir(Router::new())
        .route("/", get(inicio))
        .route("/vincular", get(vincular_enlace))
        .route("/api/vincular", post(vincular_codigo))
        .route("/api/sesion", get(sesion))
        .route("/api/llave", post(llave))
        .route("/api/reconectar", post(reconectar))
        .route("/api/hola", get(hola).options(hola_permiso))
        .route("/ws", get(ws))
        .route("/mezcla/icono/{id}", get(icono_app))
        .route("/icono-boton/{id}", get(icono_boton))
        .route("/sin-conexion.html", get(|| async { Html(SIN_CONEXION) }))
        .route("/manifest.webmanifest", get(|| async { ([(header::CONTENT_TYPE, "application/manifest+json")], MANIFIESTO) }))
        .route("/sw.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript"), (header::CACHE_CONTROL, "no-cache")], SW) }))
        .route("/iconos/icono-192.png", get(|| async { png(ICONO_192) }))
        .route("/iconos/icono-512.png", get(|| async { png(ICONO_512) }))
        .route("/iconos/icono-mascara-512.png", get(|| async { png(ICONO_MASCARA) }))
        .layer(middleware::from_fn(solo_movil))
        .with_state(estado)
}

pub async fn servir(app: Router) {
    let listener = match tokio::net::TcpListener::bind(("127.0.0.1", PUERTO_PC)).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("No se pudo abrir la puerta del móvil (127.0.0.1:{PUERTO_PC}): {e}");
            return;
        }
    };
    if let Err(e) = axum::serve(listener, app).await {
        eprintln!("La puerta del móvil se ha parado: {e}");
    }
}

fn png(b: &'static [u8]) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "max-age=604800")], b)
}

fn host_cable(h: &str) -> bool {
    h == format!("localhost:{PUERTO_MOVIL}") || h == format!("127.0.0.1:{PUERTO_MOVIL}")
}

/// Por cable el móvil pide "localhost:8765"; por Wi-Fi, "<IP del PC>:8767".
fn host_movil(h: &str) -> bool {
    host_cable(h) || crate::wifi::es_host_wifi(h)
}

/// Una web abierta en el PC que intentara llegar a 127.0.0.1:8766 mandaría otro Host (con el puerto 8766), y una web de
/// internet con trucos de DNS mandaría su propio nombre: las dos se quedan fuera.
async fn solo_movil(req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if !host_movil(host) {
        return (StatusCode::FORBIDDEN, "Acceso no permitido").into_response();
    }
    let mut r = next.run(req).await;
    // el panel no se puede meter dentro de otra web (salvo en la app fija del móvil)
    if let Ok(v) = HeaderValue::from_str(&format!("frame-ancestors 'self' {}", lanzadera())) {
        r.headers_mut().insert("content-security-policy", v);
    }
    r.headers_mut().insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    r
}

fn origen_movil(h: &HeaderMap) -> bool {
    h.get(header::ORIGIN)
        .and_then(|o| o.to_str().ok())
        .and_then(|o| o.strip_prefix("http://").filter(|h| host_cable(h)).or_else(|| o.strip_prefix("https://").filter(|h| crate::wifi::es_host_wifi(h))))
        .is_some()
}

/// La clave del móvil: en la cookie (panel abierto directamente) o en la dirección (`?t=`, panel dentro de la app fija,
/// donde Chrome no manda cookies).
#[derive(Deserialize, Default)]
struct ConClave {
    t: Option<String>,
    l: Option<String>,
}

fn clave(h: &HeaderMap, q: &ConClave) -> Option<String> {
    if let Some(t) = q.t.as_ref().filter(|t| !t.is_empty()) {
        return Some(t.clone());
    }
    h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|par| {
        let (k, v) = par.trim().split_once('=')?;
        (k == COOKIE).then(|| v.to_string())
    })
}

fn movil_actual(e: &Estado, h: &HeaderMap, q: &ConClave) -> Option<String> {
    clave(h, q).and_then(|c| e.almacen.movil_de_clave(&c))
}

/// Guarda el móvil nuevo y devuelve la cookie con su clave (y la clave sola, para la app fija).
fn emparejar(e: &Estado, h: &HeaderMap, nombre: &str, reemplazar_mismo_nombre: bool) -> (HeaderValue, String) {
    // por Wi-Fi la conexión es HTTPS: la cookie solo viaja cifrada
    let segura = es_segura(h);
    let clave = config::aleatorio(32);
    let movil = Movil { id: config::aleatorio(6), nombre: nombre.to_string(), huella: config::huella(&clave), creado: config::ahora() };
    e.almacen.cambiar(|c| {
        if reemplazar_mismo_nombre {
            // el mismo móvil emparejándose otra vez (p. ej. borraste los datos de Chrome): no se acumulan copias
            c.moviles.retain(|m| m.nombre != nombre);
        }
        c.moviles.push(movil);
    });
    (cookie_de(segura, &clave), clave)
}

/// 10 años; HttpOnly: el panel no la lee con JavaScript (la copia para reconectar va aparte, en /api/llave)
fn cookie_de(segura: bool, clave: &str) -> HeaderValue {
    let extra = if segura { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{COOKIE}={clave}; Path=/; Max-Age=315360000; HttpOnly; SameSite=Strict{extra}")).unwrap()
}

fn es_segura(h: &HeaderMap) -> bool {
    h.get(header::HOST).and_then(|v| v.to_str().ok()).is_some_and(crate::wifi::es_host_wifi)
}

/// Una clave nueva para este móvil que el panel guarda él mismo: si el PC cambia de dirección en la red, la página
/// «Sin conexión» busca el PC y vuelve a entrar con ella, sin escanear otra vez el QR. La de antes deja de valer.
async fn llave(State(e): State<Estado>, h: HeaderMap) -> Response {
    if !origen_movil(&h) || !es_segura(&h) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(id) = movil_actual(&e, &h, &ConClave::default()) else { return StatusCode::UNAUTHORIZED.into_response() };
    let clave = config::aleatorio(32);
    let huella = config::huella(&clave);
    e.almacen.cambiar(|c| {
        if let Some(m) = c.moviles.iter_mut().find(|m| m.id == id) {
            m.huella = huella;
        }
    });
    ([(header::SET_COOKIE, cookie_de(true, &clave))], Json(serde_json::json!({ "clave": clave }))).into_response()
}

#[derive(Deserialize)]
struct Reconectar {
    clave: String,
}

/// El móvil vuelve con la clave que guardó (el PC ha cambiado de dirección): se le da la cookie en la dirección nueva.
async fn reconectar(State(e): State<Estado>, h: HeaderMap, Json(r): Json<Reconectar>) -> Response {
    if !origen_movil(&h) || !es_segura(&h) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if r.clave.len() > 100 || e.almacen.movil_de_clave(&r.clave).is_none() {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "Este móvil ya no está emparejado" }))).into_response();
    }
    ([(header::SET_COOKIE, cookie_de(true, &r.clave))], Json(serde_json::json!({ "ok": true }))).into_response()
}

async fn inicio(State(e): State<Estado>, h: HeaderMap, Query(q): Query<ConClave>) -> Response {
    // dentro de la app fija el panel siempre se sirve: la clave va aparte y se comprueba al conectar
    let pagina = if q.l.is_some() || movil_actual(&e, &h, &q).is_some() { PANEL } else { VINCULAR };
    ([(header::CACHE_CONTROL, "no-store")], Html(pagina)).into_response()
}

#[derive(Deserialize)]
struct Enlace {
    c: Option<String>,
}

/// El enlace que el PC abre en el móvil al enchufar el cable: http://localhost:8765/vincular?c=…
async fn vincular_enlace(State(e): State<Estado>, h: HeaderMap, Query(q): Query<Enlace>) -> Response {
    let nombre = q.c.as_deref().and_then(|c| e.emparejar.usar_enlace(c));
    match nombre {
        // ya estaba emparejado: el código se gasta igual y se va al panel
        Some(_) if movil_actual(&e, &h, &ConClave::default()).is_some() => Redirect::to("/").into_response(),
        Some(nombre) => {
            let (cookie, _) = emparejar(&e, &h, &nombre, true);
            ([(header::SET_COOKIE, cookie)], Redirect::to("/")).into_response()
        }
        None => Redirect::to("/").into_response(),
    }
}

#[derive(Deserialize)]
struct Codigo {
    codigo: String,
    #[serde(default)]
    lanzadera: bool,
}

async fn vincular_codigo(State(e): State<Estado>, h: HeaderMap, Json(c): Json<Codigo>) -> Response {
    if !origen_movil(&h) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !e.emparejar.usar_codigo(c.codigo.trim()) {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "Código incorrecto o caducado" }))).into_response();
    }
    let nombre = nombre_desde_navegador(&h);
    let (cookie, clave) = emparejar(&e, &h, &nombre, c.lanzadera);
    if c.lanzadera {
        // la app fija guarda la clave ella misma (vale para todas las redes)
        return Json(serde_json::json!({ "ok": true, "clave": clave })).into_response();
    }
    ([(header::SET_COOKIE, cookie)], Json(serde_json::json!({ "ok": true, "clave": clave }))).into_response()
}

/// «¿Estás ahí?» de la app fija: qué PC es (para no confundirlo con otro) y en qué direcciones está. No da ningún dato
/// del PC ni sirve para entrar: para eso hace falta la clave de un móvil emparejado.
async fn hola(State(e): State<Estado>, h: HeaderMap) -> Response {
    let Some(w) = e.wifi.as_ref() else { return StatusCode::NOT_FOUND.into_response() };
    let mut r = Json(serde_json::json!({
        "phoneDeck": 1,
        "pc": w.cifrado.ca.huella_corta(),
        "nombre": nombre_pc(),
        "ips": w.ips().iter().map(|i| i.to_string()).collect::<Vec<_>>(),
    }))
    .into_response();
    permisos_lanzadera(&h, r.headers_mut());
    r
}

/// Chrome pregunta antes si una web de internet puede hablar con un aparato de casa: solo se le dice que sí a la app fija.
async fn hola_permiso(h: HeaderMap) -> Response {
    let mut r = StatusCode::NO_CONTENT.into_response();
    permisos_lanzadera(&h, r.headers_mut());
    r
}

/// ¿Es el panel abierto en otra dirección de casa (https://<IP privada>:8767)? Pasa cuando el PC cambia de IP.
fn origen_panel_antiguo(o: &str) -> bool {
    o.strip_prefix("https://")
        .and_then(|h| h.strip_suffix(&format!(":{}", crate::wifi::PUERTO_PANEL)))
        .and_then(|ip| ip.parse::<std::net::Ipv4Addr>().ok())
        .is_some_and(|ip| ip.is_private())
}

fn permisos_lanzadera(h: &HeaderMap, r: &mut HeaderMap) {
    let origen = h.get(header::ORIGIN).and_then(|o| o.to_str().ok()).unwrap_or("");
    if origen_panel_antiguo(origen) {
        if let Ok(v) = HeaderValue::from_str(origen) {
            r.insert("access-control-allow-origin", v);
            r.insert("vary", HeaderValue::from_static("origin"));
        }
        return;
    }
    if h.get(header::ORIGIN).and_then(|o| o.to_str().ok()) == Some(lanzadera()) {
        if let Ok(v) = HeaderValue::from_str(lanzadera()) {
            r.insert("access-control-allow-origin", v);
        }
        r.insert("access-control-allow-methods", HeaderValue::from_static("GET"));
        r.insert("access-control-allow-private-network", HeaderValue::from_static("true"));
        r.insert("vary", HeaderValue::from_static("origin"));
    }
}

/// El nombre del PC en Windows (COMPUTERNAME), para que la app diga «Conectado a …».
pub fn nombre_pc() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "tu PC".into())
}

/// Un nombre legible para la lista de móviles del PC, sacado del navegador ("Android 16", …).
fn nombre_desde_navegador(h: &HeaderMap) -> String {
    let ua = h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    ua.split(['(', ')', ';'])
        .map(str::trim)
        .find(|p| p.starts_with("Android"))
        .map(|a| format!("Móvil ({a})"))
        .unwrap_or_else(|| "Móvil".into())
}

/// 200 si este navegador está emparejado; 401 si no. La página sin conexión lo usa para saber si el PC ya responde.
async fn sesion(State(e): State<Estado>, h: HeaderMap, Query(q): Query<ConClave>) -> StatusCode {
    if movil_actual(&e, &h, &q).is_some() {
        StatusCode::OK
    } else {
        StatusCode::UNAUTHORIZED
    }
}

/// El icono de una app del mezclador: solo para móviles emparejados (diría qué programas tienen sonido).
async fn icono_app(State(e): State<Estado>, h: HeaderMap, Query(q): Query<ConClave>, axum::extract::Path(id): axum::extract::Path<String>) -> Response {
    if movil_actual(&e, &h, &q).is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match crate::mezcla::icono(&id).filter(|(b, _)| !b.is_empty()) {
        Some((b, tipo)) => ([(header::CONTENT_TYPE, tipo), (header::CACHE_CONTROL, "private, max-age=86400")], b.to_vec()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// El icono de verdad de la app que abre un botón (los botones con el dibujo «Icono de la app»).
async fn icono_boton(State(e): State<Estado>, h: HeaderMap, Query(q): Query<ConClave>, axum::extract::Path(id): axum::extract::Path<String>) -> Response {
    if movil_actual(&e, &h, &q).is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let nombre = e.almacen.leer().botones.iter().find(|b| b.id == id).and_then(|b| crate::iconos_app::nombre_de(&b.accion));
    let Some(nombre) = nombre else { return StatusCode::NOT_FOUND.into_response() };
    match tokio::task::spawn_blocking(move || crate::iconos_app::png(&nombre)).await.ok().flatten() {
        Some(p) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "private, max-age=3600")], p.to_vec()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn ws(State(e): State<Estado>, h: HeaderMap, Query(q): Query<ConClave>, up: WebSocketUpgrade) -> Response {
    if !origen_movil(&h) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(id) = movil_actual(&e, &h, &q) else { return StatusCode::UNAUTHORIZED.into_response() };
    up.max_message_size(64 * 1024).on_upgrade(move |s| cliente(s, e, id))
}

async fn cliente(mut socket: WebSocket, e: Estado, id: String) {
    let (todo, mut rx) = e.hub.entrar(true);
    // si en el PC le das a «Olvidar» a este móvil, su conexión se corta en el siguiente mensaje
    let sigue = |e: &Estado| e.almacen.leer().moviles.iter().any(|m| m.id == id);
    if socket.send(Message::Text(todo)).await.is_ok() {
        loop {
            tokio::select! {
                cambio = rx.recv() => {
                    if !sigue(&e) { break }
                    let texto = match cambio {
                        Ok(t) => t,
                        Err(RecvError::Lagged(_)) => e.hub.estado_completo(),
                        Err(RecvError::Closed) => break,
                    };
                    if socket.send(Message::Text(texto)).await.is_err() { break }
                },
                entrada = socket.recv() => match entrada {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    Some(Ok(Message::Text(t))) if t.len() < 2400 => {
                        let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) else { continue };
                        match v.get("t").and_then(|x| x.as_str()) {
                            // el panel mide la latencia; también se le dice la hora del PC, para que la barra de la
                            // canción avance exacta aunque el reloj del móvil vaya unos segundos adelantado o atrasado
                            Some("ping") => {
                                let resp = serde_json::json!({ "t": "pong", "n": v.get("n"), "pc": crate::musica::ahora_ms() }).to_string();
                                if socket.send(Message::Text(resp.into())).await.is_err() { break }
                            }
                            Some("mezcla") => {
                                if let Some(o) = crate::mezcla::orden_de(&v) { crate::mezcla::mandar(o) }
                            }
                            // el panel avisa mientras el mezclador está a la vista: solo entonces se mide el sonido
                            Some("ver") => crate::mezcla::visto(),
                            // el trackpad: mover, rueda, clics y arrastrar (SendInput es instantáneo, no hace falta otro hilo)
                            Some("raton" | "mov" | "rueda" | "clic" | "arrastre") => {
                                if let Some(r) = crate::acciones::Raton::de(&v) { crate::acciones::raton(r) }
                            }
                            Some("musica") => {
                                if let Some(o) = crate::musica::orden_de(&v) { crate::musica::mandar(o) }
                            }
                            // un botón del panel: se busca en la configuración del PC qué hace y se hace
                            Some("tecla") => {
                                let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
                                let accion = e.almacen.leer().botones.into_iter().find(|b| b.id == id).map(|b| b.accion);
                                let resultado = match accion {
                                    Some(a) => tokio::task::spawn_blocking(move || crate::acciones::ejecutar(&a)).await.unwrap_or(Err("error interno".into())),
                                    None => Err("Ese botón ya no existe".into()),
                                };
                                let resp = serde_json::json!({ "t": "tecla", "id": id, "ok": resultado.is_ok(), "error": resultado.err() }).to_string();
                                if socket.send(Message::Text(resp.into())).await.is_err() { break }
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                },
            }
        }
    }
    e.hub.salir(true);
}
