//! Servidor local en 127.0.0.1:8765: la página de estado y el WebSocket con los datos.
//!
//! Seguridad: solo escucha en el propio PC. Además se rechaza cualquier petición cuyo `Host` no sea esta misma dirección
//! (evita que una web maliciosa llegue aquí con trucos de DNS) y cualquier WebSocket abierto desde otra web (`Origin`).

use crate::hub::Hub;
use crate::PUERTO;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use std::sync::Arc;
use tokio::sync::broadcast::error::RecvError;

const PAGINA_ESTADO: &str = include_str!("../web/estado.html");

pub async fn servir(listener: std::net::TcpListener, hub: Arc<Hub>) {
    let app = Router::new()
        .route("/", get(|| async { Html(PAGINA_ESTADO) }))
        .route("/ws", get(ws))
        .layer(middleware::from_fn(solo_local))
        .with_state(hub);
    let listener = tokio::net::TcpListener::from_std(listener).expect("listener");
    if let Err(e) = axum::serve(listener, app).await {
        eprintln!("El servidor se ha parado: {e}");
    }
}

fn host_valido(h: &str) -> bool {
    h == format!("127.0.0.1:{PUERTO}") || h == format!("localhost:{PUERTO}")
}

async fn solo_local(req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if !host_valido(host) {
        return (StatusCode::FORBIDDEN, "Acceso no permitido").into_response();
    }
    next.run(req).await
}

async fn ws(headers: HeaderMap, State(hub): State<Arc<Hub>>, up: WebSocketUpgrade) -> Response {
    // Un navegador siempre manda Origin: tiene que ser esta misma página. Sin Origin (programas, no webs) se acepta.
    if let Some(origen) = headers.get(header::ORIGIN) {
        let ok = origen
            .to_str()
            .ok()
            .and_then(|o| o.strip_prefix("http://"))
            .is_some_and(host_valido);
        if !ok {
            return (StatusCode::FORBIDDEN, "Origen no permitido").into_response();
        }
    }
    up.max_message_size(64 * 1024).on_upgrade(move |s| cliente(s, hub))
}

async fn cliente(mut socket: WebSocket, hub: Arc<Hub>) {
    let (todo, mut rx) = hub.entrar();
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
                    _ => {} // de momento el panel no manda órdenes (llegarán en la fase 3)
                },
            }
        }
    }
    hub.salir();
}
