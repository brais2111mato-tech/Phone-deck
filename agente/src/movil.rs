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
const DURA_CODIGO: Duration = Duration::from_secs(300);
const MAX_FALLOS: u32 = 5;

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

    /// Un código de 6 cifras nuevo (el anterior deja de valer). Devuelve (código, segundos de validez).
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
}

/// Las rutas del panel: las mismas por cable (puerta en 127.0.0.1:8766) y por Wi-Fi (HTTPS en el puerto 8767).
pub fn rutas(estado: Estado) -> Router {
    crate::recursos::anadir(Router::new())
        .route("/", get(inicio))
        .route("/vincular", get(vincular_enlace))
        .route("/api/vincular", post(vincular_codigo))
        .route("/api/sesion", get(sesion))
        .route("/ws", get(ws))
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
    // el panel no se puede meter dentro de otra web
    r.headers_mut().insert("x-frame-options", HeaderValue::from_static("DENY"));
    r.headers_mut().insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    r
}

fn origen_movil(h: &HeaderMap) -> bool {
    h.get(header::ORIGIN)
        .and_then(|o| o.to_str().ok())
        .and_then(|o| o.strip_prefix("http://").filter(|h| host_cable(h)).or_else(|| o.strip_prefix("https://").filter(|h| crate::wifi::es_host_wifi(h))))
        .is_some()
}

fn clave(h: &HeaderMap) -> Option<String> {
    h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|par| {
        let (k, v) = par.trim().split_once('=')?;
        (k == COOKIE).then(|| v.to_string())
    })
}

fn movil_actual(e: &Estado, h: &HeaderMap) -> Option<String> {
    clave(h).and_then(|c| e.almacen.movil_de_clave(&c))
}

/// Guarda el móvil nuevo y devuelve la cookie con su clave.
fn emparejar(e: &Estado, h: &HeaderMap, nombre: &str, reemplazar_mismo_nombre: bool) -> HeaderValue {
    // por Wi-Fi la conexión es HTTPS: la cookie solo viaja cifrada
    let segura = h.get(header::HOST).and_then(|v| v.to_str().ok()).is_some_and(crate::wifi::es_host_wifi);
    let clave = config::aleatorio(32);
    let movil = Movil { id: config::aleatorio(6), nombre: nombre.to_string(), huella: config::huella(&clave), creado: config::ahora() };
    e.almacen.cambiar(|c| {
        if reemplazar_mismo_nombre {
            // el mismo móvil emparejándose otra vez (p. ej. borraste los datos de Chrome): no se acumulan copias
            c.moviles.retain(|m| m.nombre != nombre);
        }
        c.moviles.push(movil);
    });
    // 10 años; HttpOnly: ni siquiera el propio panel puede leerla con JavaScript
    let extra = if segura { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{COOKIE}={clave}; Path=/; Max-Age=315360000; HttpOnly; SameSite=Strict{extra}")).unwrap()
}

async fn inicio(State(e): State<Estado>, h: HeaderMap) -> Response {
    let pagina = if movil_actual(&e, &h).is_some() { PANEL } else { VINCULAR };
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
        Some(_) if movil_actual(&e, &h).is_some() => Redirect::to("/").into_response(),
        Some(nombre) => {
            let cookie = emparejar(&e, &h, &nombre, true);
            ([(header::SET_COOKIE, cookie)], Redirect::to("/")).into_response()
        }
        None => Redirect::to("/").into_response(),
    }
}

#[derive(Deserialize)]
struct Codigo {
    codigo: String,
}

async fn vincular_codigo(State(e): State<Estado>, h: HeaderMap, Json(c): Json<Codigo>) -> Response {
    if !origen_movil(&h) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !e.emparejar.usar_codigo(c.codigo.trim()) {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "Código incorrecto o caducado" }))).into_response();
    }
    let cookie = emparejar(&e, &h, &nombre_desde_navegador(&h), false);
    ([(header::SET_COOKIE, cookie)], Json(serde_json::json!({ "ok": true }))).into_response()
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
async fn sesion(State(e): State<Estado>, h: HeaderMap) -> StatusCode {
    if movil_actual(&e, &h).is_some() {
        StatusCode::OK
    } else {
        StatusCode::UNAUTHORIZED
    }
}

async fn ws(State(e): State<Estado>, h: HeaderMap, up: WebSocketUpgrade) -> Response {
    if !origen_movil(&h) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(id) = movil_actual(&e, &h) else { return StatusCode::UNAUTHORIZED.into_response() };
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
                    Some(Ok(Message::Text(t))) if t.len() < 300 => {
                        let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) else { continue };
                        match v.get("t").and_then(|x| x.as_str()) {
                            // el panel mide la latencia; también se le dice la hora del PC, para que la barra de la
                            // canción avance exacta aunque el reloj del móvil vaya unos segundos adelantado o atrasado
                            Some("ping") => {
                                let resp = serde_json::json!({ "t": "pong", "n": v.get("n"), "pc": crate::musica::ahora_ms() }).to_string();
                                if socket.send(Message::Text(resp.into())).await.is_err() { break }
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
