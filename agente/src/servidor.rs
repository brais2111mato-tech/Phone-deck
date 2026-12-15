//! Servidor de la página del PC en 127.0.0.1:8765: la página de estado, el WebSocket con los datos y las órdenes de la
//! página (emparejar, descargar adb…).
//!
//! Seguridad: solo escucha en el propio PC. Además se rechaza cualquier petición cuyo `Host` no sea esta misma dirección
//! (evita que una web maliciosa llegue aquí con trucos de DNS), cualquier WebSocket abierto desde otra web (`Origin`) y
//! cualquier orden (POST/DELETE) que no venga de esta misma página.

use crate::adb::Adb;
use crate::config::{Almacen, Ciudad};
use crate::hub::Hub;
use crate::movil::Emparejar;
use crate::wifi::{Wifi, PUERTO_INSTALAR, VENTANA};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use tokio::sync::broadcast::error::RecvError;

const PAGINA_ESTADO: &str = include_str!("../web/estado.html");

#[derive(Clone)]
pub struct Estado {
    pub hub: Arc<Hub>,
    pub almacen: Arc<Almacen>,
    pub emparejar: Arc<Emparejar>,
    pub adb: Arc<Adb>,
    pub wifi: Option<Arc<Wifi>>,
}

pub async fn servir(listener: std::net::TcpListener, estado: Estado) {
    let app = crate::recursos::anadir(Router::new())
        .route("/", get(|| async { Html(PAGINA_ESTADO.replace("{{VERSION}}", env!("CARGO_PKG_VERSION"))) }))
        .route("/ws", get(ws))
        .route("/api/moviles", get(moviles))
        .route("/api/moviles/{id}", delete(olvidar))
        .route("/api/codigo", post(codigo))
        .route("/api/adb/descargar", post(descargar))
        .route("/api/abrir-en-movil", post(abrir_en_movil))
        .route("/api/ajustes", get(ajustes).post(guardar_ajustes))
        .route("/api/wifi/emparejar", post(emparejar_wifi))
        .route("/api/cortafuegos", post(cortafuegos))
        .route("/api/actualizar/mirar", post(mirar_actualizacion))
        .route("/api/actualizar", post(actualizar))
        .route("/api/apariencia", get(apariencia).post(guardar_apariencia))
        .route("/api/botones", get(botones).post(guardar_botones))
        .route("/api/botones/probar", post(probar_boton))
        .route("/api/apps", get(apps))
        .route("/api/icono", get(icono_pc))
        .route("/api/discord", get(discord).post(guardar_discord))
        .route("/api/discord/conectar", post(|| async { crate::discord::mandar(crate::discord::Orden::Permiso); StatusCode::NO_CONTENT }))
        .route("/api/obs", get(obs).post(guardar_obs))
        .route("/api/fondo-propio", post(subir_fondo).layer(axum::extract::DefaultBodyLimit::max(8 << 20)))
        .route("/api/diseno", get(exportar).post(importar))
        .route("/api/plugins", get(plugins_lista))
        .route("/api/plugins/abrir", post(abrir_plugins))
        .layer(middleware::from_fn(solo_local))
        .with_state(estado);
    let listener = tokio::net::TcpListener::from_std(listener).expect("listener");
    if let Err(e) = axum::serve(listener, app).await {
        eprintln!("El servidor se ha parado: {e}");
    }
}

fn host_valido(h: &str) -> bool {
    let p = crate::puerto();
    h == format!("127.0.0.1:{p}") || h == format!("localhost:{p}")
}

fn origen_valido(h: &HeaderMap) -> bool {
    h.get(header::ORIGIN).and_then(|o| o.to_str().ok()).and_then(|o| o.strip_prefix("http://")).is_some_and(host_valido)
}

async fn solo_local(req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if !host_valido(host) {
        return (StatusCode::FORBIDDEN, "Acceso no permitido").into_response();
    }
    // Las órdenes solo desde esta página: un navegador siempre manda Origin en un POST, y otra web no puede falsearlo.
    if req.method() != Method::GET && !origen_valido(req.headers()) {
        return (StatusCode::FORBIDDEN, "Origen no permitido").into_response();
    }
    next.run(req).await
}

async fn ws(headers: HeaderMap, State(e): State<Estado>, up: WebSocketUpgrade) -> Response {
    // Un navegador siempre manda Origin: tiene que ser esta misma página. Sin Origin (programas, no webs) se acepta.
    if headers.contains_key(header::ORIGIN) && !origen_valido(&headers) {
        return (StatusCode::FORBIDDEN, "Origen no permitido").into_response();
    }
    up.max_message_size(64 * 1024).on_upgrade(move |s| cliente(s, e.hub))
}

async fn cliente(mut socket: WebSocket, hub: Arc<Hub>) {
    let (todo, mut rx) = hub.entrar(false);
    if socket.send(Message::Text(todo)).await.is_ok() {
        loop {
            tokio::select! {
                cambio = rx.recv() => match cambio {
                    Ok(texto) => if socket.send(Message::Text(texto)).await.is_err() { break },
                    // el cliente iba retrasado: se le manda todo de nuevo en vez de los cambios perdidos
                    Err(RecvError::Lagged(_)) => if socket.send(Message::Text(hub.estado_completo())).await.is_err() { break },
                    Err(RecvError::Closed) => break,
                },
                entrada = socket.recv() => match entrada {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                },
            }
        }
    }
    hub.salir(false);
}

async fn moviles(State(e): State<Estado>) -> impl IntoResponse {
    let lista: Vec<_> = e
        .almacen
        .leer()
        .moviles
        .into_iter()
        .map(|m| json!({ "id": m.id, "nombre": m.nombre, "creado": m.creado }))
        .collect();
    Json(json!({ "moviles": lista, "conectados": e.hub.paneles_movil() }))
}

async fn olvidar(State(e): State<Estado>, Path(id): Path<String>) -> StatusCode {
    e.almacen.cambiar(|c| c.moviles.retain(|m| m.id != id));
    // los paneles abiertos de ese móvil se enteran en el siguiente mensaje y se cierran
    e.hub.empujar();
    StatusCode::NO_CONTENT
}

async fn codigo(State(e): State<Estado>) -> impl IntoResponse {
    let (codigo, segundos) = e.emparejar.nuevo_codigo();
    Json(json!({ "codigo": codigo, "segundos": segundos }))
}

async fn descargar(State(e): State<Estado>) -> StatusCode {
    e.adb.pedir_descarga.notify_one();
    StatusCode::ACCEPTED
}

async fn abrir_en_movil(State(e): State<Estado>) -> StatusCode {
    e.adb.abrir_en_moviles().await;
    StatusCode::NO_CONTENT
}

async fn ajustes(State(e): State<Estado>) -> impl IntoResponse {
    let c = e.almacen.leer();
    Json(json!({ "abrirAlConectar": c.abrir_al_conectar, "usarCable": c.usar_cable }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ajustes {
    abrir_al_conectar: Option<bool>,
    usar_cable: Option<bool>,
}

async fn guardar_ajustes(State(e): State<Estado>, Json(a): Json<Ajustes>) -> StatusCode {
    e.almacen.cambiar(|c| {
        if let Some(v) = a.abrir_al_conectar {
            c.abrir_al_conectar = v;
        }
        if let Some(v) = a.usar_cable {
            c.usar_cable = v;
        }
    });
    if a.usar_cable == Some(true) {
        e.adb.activar.notify_one();
    }
    StatusCode::NO_CONTENT
}

/// Al móvil solo le llega cómo se ve cada botón (nombre, icono, color), nunca lo que hace.
pub fn publicar_botones(hub: &Hub, almacen: &Almacen) {
    let c = almacen.leer();
    let lista: Vec<_> = c.botones.iter().map(|b| {
            let mut t = json!({ "id": b.id, "nombre": b.nombre, "icono": b.icono, "color": b.color, "luz": b.accion.luz() });
            // carpetas: la carpeta en sí se marca, y cada botón dice en cuál va
            if matches!(b.accion, crate::acciones::Accion::Carpeta) {
                t["abre"] = json!(true);
            }
            if matches!(b.accion, crate::acciones::Accion::Trackpad) {
                t["trackpad"] = json!(true);
            }
            if let Some(c) = &b.carpeta {
                t["carpeta"] = json!(c);
            }
            // «Cambiar salida»: el botón enseña el nombre y el dibujo de la salida que suena ahora
            if let crate::acciones::Accion::Salida { salidas } = &b.accion {
                t["salidas"] = json!(salidas);
            }
            // «Icono de la app»: una marca que cambia si cambia la app, para que el móvil no use el icono viejo
            if b.icono == "real" {
                if let Some(n) = crate::iconos_app::nombre_de(&b.accion) {
                    t["iv"] = json!(crate::config::huella(&n).chars().take(8).collect::<String>());
                }
            }
            t
        }).collect();
    let mut m = serde_json::Map::new();
    m.insert("botones".into(), json!({ "filas": c.botones_filas, "lista": lista }));
    hub.publicar(m);
}

async fn botones(State(e): State<Estado>) -> impl IntoResponse {
    let c = e.almacen.leer();
    Json(json!({ "filas": c.botones_filas, "lista": c.botones }))
}

#[derive(Deserialize)]
struct CambioBotones {
    filas: u8,
    lista: Vec<crate::acciones::Boton>,
}

#[derive(Deserialize)]
struct PideIcono {
    app: Option<String>,
    ruta: Option<String>,
}

/// El icono de verdad de una app instalada (?app=) o de un programa (?ruta=), para la página del PC.
async fn icono_pc(Query(q): Query<PideIcono>) -> Response {
    use crate::acciones::Accion;
    let accion = match (q.app, q.ruta) {
        (Some(id), _) => Accion::App { id, nombre: String::new() },
        (_, Some(ruta)) => Accion::Abrir { ruta, args: String::new() },
        _ => return StatusCode::BAD_REQUEST.into_response(),
    };
    let Some(nombre) = crate::iconos_app::nombre_de(&accion) else { return StatusCode::NOT_FOUND.into_response() };
    match tokio::task::spawn_blocking(move || crate::iconos_app::png(&nombre)).await.ok().flatten() {
        Some(p) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "max-age=3600")], p.to_vec()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Las apps instaladas (menú Inicio), para el botón «Abrir una app».
async fn apps() -> impl IntoResponse {
    let v = tokio::task::spawn_blocking(crate::acciones::apps).await.unwrap_or_default();
    Json(json!({ "apps": v.into_iter().map(|(nombre, id)| json!({ "nombre": nombre, "id": id })).collect::<Vec<_>>() }))
}

async fn guardar_botones(State(e): State<Estado>, Json(b): Json<CambioBotones>) -> Response {
    if !(2..=3).contains(&b.filas) || b.lista.len() > 150 {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Demasiados botones (máximo 150)" }))).into_response();
    }
    // una carpeta va siempre en la página principal, y un botón solo puede ir en una carpeta que exista
    let carpetas: std::collections::HashSet<&str> =
        b.lista.iter().filter(|x| matches!(x.accion, crate::acciones::Accion::Carpeta)).map(|x| x.id.as_str()).collect();
    for x in &b.lista {
        let mal = match &x.carpeta {
            Some(c) => matches!(x.accion, crate::acciones::Accion::Carpeta) || !carpetas.contains(c.as_str()),
            None => false,
        };
        if mal {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": format!("«{}»: esa carpeta no existe", x.nombre) }))).into_response();
        }
    }
    let mut ids = std::collections::HashSet::new();
    for x in &b.lista {
        if let Err(motivo) = crate::acciones::validar(x) {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": motivo }))).into_response();
        }
        if !ids.insert(x.id.clone()) {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Hay dos botones con el mismo id" }))).into_response();
        }
    }
    e.almacen.cambiar(|c| {
        c.botones = b.lista;
        c.botones_filas = b.filas;
    });
    publicar_botones(&e.hub, &e.almacen);
    StatusCode::NO_CONTENT.into_response()
}

/// «Probar» en el editor: hace la acción ya, sin guardarla.
async fn probar_boton(Json(b): Json<crate::acciones::Boton>) -> Response {
    if let Err(motivo) = crate::acciones::validar(&b) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": motivo }))).into_response();
    }
    match tokio::task::spawn_blocking(move || crate::acciones::ejecutar(&b.accion)).await {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(motivo)) => (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "error": motivo }))).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub fn publicar_apariencia(hub: &Hub, almacen: &Almacen) {
    let a = almacen.leer().apariencia;
    let mut m = serde_json::Map::new();
    m.insert("apariencia".into(), serde_json::to_value(&a).unwrap_or_default());
    hub.publicar(m);
}

async fn apariencia(State(e): State<Estado>) -> impl IntoResponse {
    let fondos: Vec<_> = crate::recursos::FONDOS.iter().map(|(id, nombre, _)| json!({ "id": id, "nombre": nombre })).collect();
    Json(json!({ "actual": e.almacen.leer().apariencia, "fondos": fondos, "propio": crate::recursos::fondo_propio() }))
}

#[derive(Deserialize)]
struct CambioApariencia {
    fondo: Option<String>,
    /// `null` quita la ciudad (se vuelve a usar la ubicación del móvil)
    #[serde(default, deserialize_with = "presente")]
    ciudad: Option<Option<Ciudad>>,
    /// `null` vuelve a los colores automáticos
    #[serde(default, deserialize_with = "presente")]
    acento: Option<Option<String>>,
    cristal: Option<String>,
    minis: Option<Vec<String>>,
    /// `null` vuelve al diseño de serie
    #[serde(default, deserialize_with = "presente")]
    diseno: Option<Option<std::collections::BTreeMap<String, [u8; 4]>>>,
    /// `null` vuelve a los huecos de serie
    #[serde(default, deserialize_with = "presente")]
    huecos: Option<Option<Vec<String>>>,
    /// `null` vuelve a los primeros botones de la lista
    #[serde(default, deserialize_with = "presente")]
    inicio: Option<Option<Vec<String>>>,
    musica: Option<String>,
    sistema: Option<bool>,
    mezclador: Option<bool>,
    vibracion: Option<String>,
    animaciones: Option<bool>,
}

/// Los 6 huecos de Inicio: cada tarjeta una vez como mucho (los botones pueden ir en varios).
pub fn huecos_validos(l: &[String]) -> bool {
    let valida = |m: &String| {
        ["reloj", "cpu", "gpu", "ram", "claude", "botones"].contains(&m.as_str())
            || m.strip_prefix("p:").is_some_and(|id| !id.is_empty() && id.len() <= 30 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    };
    let mut vistas = std::collections::HashSet::new();
    l.len() == 6 && l.iter().all(|m| valida(m) && (m == "botones" || vistas.insert(m.clone())))
}

/// Distingue "ciudad": null (quitarla) de no mandar "ciudad" (no tocarla).
fn presente<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

async fn guardar_apariencia(State(e): State<Estado>, Json(a): Json<CambioApariencia>) -> StatusCode {
    if let Some(f) = &a.fondo {
        if !crate::recursos::existe_fondo(f) {
            return StatusCode::BAD_REQUEST;
        }
    }
    if let Some(Some(c)) = &a.ciudad {
        if !(-90.0..=90.0).contains(&c.lat) || !(-180.0..=180.0).contains(&c.lon) || c.nombre.chars().count() > 80 {
            return StatusCode::BAD_REQUEST;
        }
    }
    if let Some(Some(h)) = &a.acento {
        if h.len() != 7 || !h.starts_with('#') || !h[1..].chars().all(|c| c.is_ascii_hexdigit()) {
            return StatusCode::BAD_REQUEST;
        }
    }
    if a.vibracion.as_deref().is_some_and(|v| !["no", "suave", "normal"].contains(&v)) {
        return StatusCode::BAD_REQUEST;
    }
    if a.cristal.as_deref().is_some_and(|c| !["transparente", "normal", "esmerilado"].contains(&c)) {
        return StatusCode::BAD_REQUEST;
    }
    let mini_valida = |m: &String| {
        ["cpu", "gpu", "ram", "claude"].contains(&m.as_str())
            || m.strip_prefix("p:").is_some_and(|id| !id.is_empty() && id.len() <= 30 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    };
    if a.minis.as_ref().is_some_and(|l| l.len() != 3 || !l.iter().all(mini_valida)) {
        return StatusCode::BAD_REQUEST;
    }
    if let Some(Some(d)) = &a.diseno {
        if validar_diseno(d).is_err() {
            return StatusCode::BAD_REQUEST;
        }
    }
    if a.huecos.as_ref().is_some_and(|h| h.as_ref().is_some_and(|l| !huecos_validos(l))) {
        return StatusCode::BAD_REQUEST;
    }
    if a.inicio.as_ref().is_some_and(|i| i.as_ref().is_some_and(|l| {
        l.len() > 6 || l.iter().any(|id| id.len() > 40 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    })) {
        return StatusCode::BAD_REQUEST;
    }
    if a.musica.as_deref().is_some_and(|m| !["izquierda", "medio", "derecha"].contains(&m)) {
        return StatusCode::BAD_REQUEST;
    }
    e.almacen.cambiar(|c| {
        if let Some(f) = a.fondo {
            c.apariencia.fondo = f;
        }
        if let Some(acento) = a.acento {
            c.apariencia.acento = acento;
        }
        if let Some(cr) = a.cristal {
            c.apariencia.cristal = cr;
        }
        if let Some(ciudad) = a.ciudad {
            c.apariencia.ciudad = ciudad;
        }
        if let Some(m) = a.minis {
            c.apariencia.minis = m;
        }
        if let Some(d) = a.diseno {
            c.apariencia.diseno = d;
        }
        if let Some(h) = a.huecos {
            c.apariencia.huecos = h;
        }
        if let Some(i) = a.inicio {
            c.apariencia.inicio = i;
        }
        if let Some(m) = a.musica {
            c.apariencia.musica = m;
        }
        if let Some(v) = a.sistema {
            c.apariencia.sistema = v;
        }
        if let Some(v) = a.mezclador {
            c.apariencia.mezclador = v;
        }
        if let Some(v) = a.vibracion {
            c.apariencia.vibracion = v;
        }
        if let Some(v) = a.animaciones {
            c.apariencia.animaciones = v;
        }
    });
    publicar_apariencia(&e.hub, &e.almacen);
    StatusCode::NO_CONTENT
}

/// Emparejar un móvil: abre 10 minutos la puerta del certificado y da un código. El QR abre el panel del PC con el código
/// ya puesto: escanear y listo.
async fn emparejar_wifi(State(e): State<Estado>) -> Response {
    let Some(w) = e.wifi.as_ref() else {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "El Wi-Fi no está disponible (no se pudo crear el certificado)." })))
            .into_response();
    };
    let Some(ip) = w.principal() else {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "El PC no está conectado a ninguna red." }))).into_response();
    };
    let Some(numero) = crate::wifi::numero(ip) else {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "Esta red no es de casa (dirección rara): conéctate a otro Wi-Fi." }))).into_response();
    };
    w.abrir_ventana();
    let (codigo, _) = e.emparejar.nuevo_codigo();
    let url_cert = format!("http://{ip}:{PUERTO_INSTALAR}/");
    // el QR abre el panel directamente en el PC (sin pasar por ninguna web de internet: Chrome no pide permisos raros)
    let url_app = format!("https://{ip}:{}/#c={codigo}", crate::wifi::PUERTO_PANEL);
    Json(json!({
        "ip": ip.to_string(),
        "numero": numero,
        "codigo": codigo,
        "huella": w.cifrado.ca.huella_corta(),
        "minutos": VENTANA.as_secs() / 60,
        "urlCertificado": url_cert,
        "urlApp": url_app,
        "qrApp": qr(&url_app),
        "qrCertificado": qr(&url_cert),
        "error": w.error.read().unwrap().clone(),
    }))
    .into_response()
}

/// Para usarlo fuera de casa (otro Wi-Fi, o los datos del móvil compartidos con el portátil): Windows suele marcar esas
/// redes como «públicas» y su cortafuegos corta el panel. Esto pide permiso de administrador UNA vez y deja pasar al
/// panel en cualquier red, pero solo desde la propia red local (el programa, además, ya rechaza todo lo que no sea de casa).
async fn mirar_actualizacion(State(e): State<Estado>) -> Response {
    let hub = e.hub.clone();
    match tokio::task::spawn_blocking(move || crate::actualizar::mirar(&hub)).await {
        Ok(None) => Json(json!({ "nueva": crate::actualizar::hay_nueva() })).into_response(),
        Ok(Some(m)) => (StatusCode::BAD_GATEWAY, Json(json!({ "error": m }))).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn actualizar(State(e): State<Estado>) -> Response {
    let hub = e.hub.clone();
    match tokio::task::spawn_blocking(move || crate::actualizar::instalar(&hub)).await {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(m)) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": m }))).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn cortafuegos() -> Response {
    #[cfg(windows)]
    {
        match tokio::task::spawn_blocking(crate::bandeja::abrir_cortafuegos).await {
            Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
            Ok(Err(m)) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": m }))).into_response(),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        }
    }
    #[cfg(not(windows))]
    {
        (StatusCode::NOT_IMPLEMENTED, Json(json!({ "error": "Solo hace falta en Windows." }))).into_response()
    }
}

fn qr(texto: &str) -> String {
    use qrcode::render::svg;
    qrcode::QrCode::new(texto.as_bytes())
        .map(|c| c.render::<svg::Color>().min_dimensions(200, 200).dark_color(svg::Color("#0b1020")).light_color(svg::Color("#ffffff")).build())
        .unwrap_or_default()
}

// ---------- Discord y OBS ----------
// Los secretos (Client Secret, contraseña de OBS, llave de Discord) nunca salen hacia la página: solo si están puestos.

async fn discord(State(e): State<Estado>) -> impl IntoResponse {
    let d = e.almacen.leer().discord;
    Json(json!({ "clientId": d.client_id, "haySecreto": !d.client_secret.is_empty(), "redireccion": crate::discord::REDIRECCION }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CambioDiscord {
    client_id: Option<String>,
    client_secret: Option<String>,
    /// quitar el permiso guardado (habrá que volver a darlo en Discord)
    #[serde(default)]
    olvidar: bool,
}

async fn guardar_discord(State(e): State<Estado>, Json(c): Json<CambioDiscord>) -> Response {
    let id = c.client_id.as_deref().map(str::trim);
    if id.is_some_and(|i| i.len() > 25 || !i.chars().all(|x| x.is_ascii_digit())) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "El Client ID son solo números (unos 18 o 19)." }))).into_response();
    }
    let secreto = c.client_secret.as_deref().map(str::trim);
    if secreto.is_some_and(|s| s.len() > 100 || !s.chars().all(|x| x.is_ascii_graphic())) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "El Client Secret no parece correcto: cópialo otra vez." }))).into_response();
    }
    e.almacen.cambiar(|cfg| {
        let d = &mut cfg.discord;
        if let Some(i) = id {
            if i != d.client_id {
                d.token = None;
            }
            d.client_id = i.to_string();
        }
        if let Some(s) = secreto {
            if s != d.client_secret {
                d.token = None;
            }
            d.client_secret = s.to_string();
        }
        if c.olvidar {
            d.token = None;
        }
    });
    crate::discord::mandar(crate::discord::Orden::Recargar);
    StatusCode::NO_CONTENT.into_response()
}

async fn obs(State(e): State<Estado>) -> impl IntoResponse {
    let o = e.almacen.leer().obs;
    Json(json!({ "activo": o.activo, "puerto": o.puerto, "hayContrasena": !o.contrasena.is_empty() }))
}

#[derive(Deserialize)]
struct CambioObs {
    activo: Option<bool>,
    puerto: Option<u16>,
    contrasena: Option<String>,
}

async fn guardar_obs(State(e): State<Estado>, Json(c): Json<CambioObs>) -> Response {
    if c.puerto == Some(0) || c.contrasena.as_ref().is_some_and(|p| p.chars().count() > 200) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Puerto o contraseña no válidos." }))).into_response();
    }
    e.almacen.cambiar(|cfg| {
        if let Some(a) = c.activo {
            cfg.obs.activo = a;
        }
        if let Some(p) = c.puerto {
            cfg.obs.puerto = p;
        }
        if let Some(p) = c.contrasena {
            cfg.obs.contrasena = p;
        }
    });
    crate::obs::mandar(crate::obs::Orden::Recargar);
    StatusCode::NO_CONTENT.into_response()
}

// ---------- plugins ----------
/// Vuelve a leer la carpeta de plugins y dice cuáles hay (y cuáles tienen algún fallo en su plugin.json).
async fn plugins_lista() -> impl IntoResponse {
    let lista: Vec<_> = crate::plugins::cargar()
        .into_iter()
        .map(|(id, nombre, error)| json!({ "id": id, "nombre": nombre, "error": error }))
        .collect();
    Json(json!({ "lista": lista, "carpeta": crate::plugins::carpeta().to_string_lossy() }))
}

async fn abrir_plugins() -> StatusCode {
    let a = crate::acciones::Accion::Abrir { ruta: crate::plugins::carpeta().to_string_lossy().to_string(), args: String::new() };
    let _ = tokio::task::spawn_blocking(move || crate::acciones::ejecutar(&a)).await;
    StatusCode::NO_CONTENT
}

// ---------- diseño de Inicio, foto de fondo, exportar / importar ----------

/// Tamaño mínimo de cada tarjeta en la rejilla de 24×6 (más pequeña no cabe lo que lleva dentro).
fn minimo(nombre: &str) -> Option<(u8, u8)> {
    match nombre {
        "reloj" => Some((4, 2)),
        "musica" => Some((9, 4)),
        "s1" | "s2" | "s3" => Some((4, 2)),
        // los primeros botones de tu lista, en Inicio
        "teclas" => Some((4, 2)),
        _ => None,
    }
}

pub fn validar_diseno(d: &std::collections::BTreeMap<String, [u8; 4]>) -> Result<(), String> {
    let mut ocupado = [[false; 24]; 6];
    for (n, &[x, y, w, h]) in d {
        let (mw, mh) = minimo(n).ok_or("tarjeta desconocida")?;
        if w < mw || h < mh || x as usize + w as usize > 24 || y as usize + h as usize > 6 {
            return Err(format!("«{n}» no cabe ahí"));
        }
        for fila in ocupado.iter_mut().skip(y as usize).take(h as usize) {
            for c in fila.iter_mut().skip(x as usize).take(w as usize) {
                if *c {
                    return Err("dos tarjetas se pisan".into());
                }
                *c = true;
            }
        }
    }
    Ok(())
}

/// Sube tu propia foto de fondo (la página del PC ya la manda reducida, en JPEG).
async fn subir_fondo(State(e): State<Estado>, cuerpo: axum::body::Bytes) -> Response {
    if cuerpo.len() < 100 || !cuerpo.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Eso no parece una foto (JPEG)." }))).into_response();
    }
    use sha2::{Digest, Sha256};
    let id = format!("propio-{}", crate::config::hex(&Sha256::digest(&cuerpo)[..8]));
    let dir = crate::recursos::carpeta_fondos();
    let _ = std::fs::create_dir_all(&dir);
    // solo se guarda la última foto
    if let Ok(l) = std::fs::read_dir(&dir) {
        for f in l.flatten() {
            if f.file_name().to_string_lossy().starts_with("propio-") {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
    if std::fs::write(dir.join(format!("{id}.jpg")), &cuerpo).is_err() {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": "No se pudo guardar la foto." }))).into_response();
    }
    let n = id.clone();
    e.almacen.cambiar(|c| c.apariencia.fondo = n);
    publicar_apariencia(&e.hub, &e.almacen);
    Json(json!({ "id": id })).into_response()
}

/// Tu diseño en un archivo: aspecto, tarjetas y botones. Nada de móviles, llaves ni contraseñas.
async fn exportar(State(e): State<Estado>) -> Response {
    let c = e.almacen.leer();
    let cuerpo = json!({ "phoneDeck": 1, "apariencia": c.apariencia, "botones": c.botones, "botonesFilas": c.botones_filas });
    (
        [(axum::http::header::CONTENT_DISPOSITION, "attachment; filename=\"phone-deck-diseno.json\"")],
        Json(cuerpo),
    )
        .into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Importar {
    phone_deck: u32,
    apariencia: crate::config::Apariencia,
    botones: Vec<crate::acciones::Boton>,
    botones_filas: u8,
}

async fn importar(State(e): State<Estado>, cuerpo: axum::body::Bytes) -> Response {
    let mal = |m: &str| (StatusCode::BAD_REQUEST, Json(json!({ "error": m }))).into_response();
    let Ok(mut d) = serde_json::from_slice::<Importar>(&cuerpo) else { return mal("Ese archivo no es un diseño de Phone Deck.") };
    if d.phone_deck != 1 {
        return mal("Ese diseño es de otra versión de Phone Deck.");
    }
    if !(2..=3).contains(&d.botones_filas) || d.botones.len() > 60 {
        return mal("Los botones del archivo no son válidos.");
    }
    for b in &d.botones {
        if let Err(m) = crate::acciones::validar(b) {
            return mal(&m);
        }
    }
    let a = &mut d.apariencia;
    // lo que no sirva en este PC se deja como estaba de serie (la foto propia no viaja en el archivo)
    if !crate::recursos::existe_fondo(&a.fondo) {
        a.fondo = "grafito".into();
    }
    if a.diseno.as_ref().is_some_and(|x| validar_diseno(x).is_err()) {
        a.diseno = None;
    }
    if a.huecos.as_ref().is_some_and(|l| !huecos_validos(l)) {
        a.huecos = None;
    }
    if !["izquierda", "medio", "derecha"].contains(&a.musica.as_str()) {
        a.musica = "medio".into();
    }
    let mini_valida = |m: &String| {
        ["cpu", "gpu", "ram", "claude"].contains(&m.as_str())
            || m.strip_prefix("p:").is_some_and(|id| !id.is_empty() && id.len() <= 30 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    };
    if a.minis.len() != 3 || !a.minis.iter().all(mini_valida) {
        a.minis = crate::config::Apariencia::default().minis;
    }
    if a.ciudad.as_ref().is_some_and(|c| !(-90.0..=90.0).contains(&c.lat) || !(-180.0..=180.0).contains(&c.lon) || c.nombre.chars().count() > 80) {
        a.ciudad = None;
    }
    if !["transparente", "normal", "esmerilado"].contains(&a.cristal.as_str()) {
        a.cristal = "normal".into();
    }
    if a.acento.as_ref().is_some_and(|h| h.len() != 7 || !h.starts_with('#') || !h[1..].chars().all(|c| c.is_ascii_hexdigit())) {
        a.acento = None;
    }
    e.almacen.cambiar(|c| {
        c.apariencia = d.apariencia;
        c.botones = d.botones;
        c.botones_filas = d.botones_filas;
    });
    publicar_apariencia(&e.hub, &e.almacen);
    publicar_botones(&e.hub, &e.almacen);
    StatusCode::NO_CONTENT.into_response()
}
