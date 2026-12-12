//! Servidor de la página del PC en 127.0.0.1:8765: la página de estado, el WebSocket con los datos y las órdenes de la
//! página (emparejar, descargar adb…).
//!
//! Seguridad: solo escucha en el propio PC. Además se rechaza cualquier petición cuyo `Host` no sea esta misma dirección
//! (evita que una web maliciosa llegue aquí con trucos de DNS), cualquier WebSocket abierto desde otra web (`Origin`) y
//! cualquier orden (POST/DELETE) que no venga de esta misma página.

use crate::adb::Adb;
use crate::config::Almacen;
use crate::hub::Hub;
use crate::movil::Emparejar;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Request, State};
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
}

pub async fn servir(listener: std::net::TcpListener, estado: Estado) {
    let app = Router::new()
        .route("/", get(|| async { Html(PAGINA_ESTADO) }))
        .route("/ws", get(ws))
        .route("/api/moviles", get(moviles))
        .route("/api/moviles/{id}", delete(olvidar))
        .route("/api/codigo", post(codigo))
        .route("/api/adb/descargar", post(descargar))
        .route("/api/abrir-en-movil", post(abrir_en_movil))
        .route("/api/ajustes", get(ajustes).post(guardar_ajustes))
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
    Json(json!({ "moviles": lista }))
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
    Json(json!({ "abrirAlConectar": e.almacen.leer().abrir_al_conectar }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ajustes {
    abrir_al_conectar: Option<bool>,
}

async fn guardar_ajustes(State(e): State<Estado>, Json(a): Json<Ajustes>) -> StatusCode {
    e.almacen.cambiar(|c| {
        if let Some(v) = a.abrir_al_conectar {
            c.abrir_al_conectar = v;
        }
    });
    StatusCode::NO_CONTENT
}
