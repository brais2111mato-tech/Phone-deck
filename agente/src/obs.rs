//! OBS: botones para grabar, emitir, pausar y cambiar de escena, que se encienden con el estado real.
//!
//! Usa obs-websocket, que viene dentro de OBS (versión 28 o más nueva): Herramientas → Ajustes del servidor WebSocket.
//! La conexión es solo dentro del PC (127.0.0.1); la contraseña se queda en el PC.

use crate::config::Almacen;
use crate::hub::Hub;
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

pub enum Orden {
    Grabar,
    Emitir,
    Pausa,
    Escena(String),
    /// cambió la configuración (puerto, contraseña…): volver a empezar
    Recargar,
}

pub const QUE: &[&str] = &["grabar", "emitir", "pausa", "escena"];

static TX: OnceLock<mpsc::UnboundedSender<Orden>> = OnceLock::new();
static CONECTADO: AtomicBool = AtomicBool::new(false);

pub fn mandar(o: Orden) {
    if let Some(t) = TX.get() {
        let _ = t.send(o);
    }
}

pub fn conectado() -> bool {
    CONECTADO.load(Ordering::Relaxed)
}

pub fn iniciar(hub: Arc<Hub>, almacen: Arc<Almacen>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let _ = TX.set(tx);
    let _ = std::thread::Builder::new().name("obs".into()).spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build().expect("runtime");
        rt.block_on(bucle(hub, almacen, rx));
    });
}

fn publicar(hub: &Hub, v: Value) {
    let mut m = serde_json::Map::new();
    m.insert("obs".into(), v);
    hub.publicar(m);
}

enum Fin {
    Recargar,
    Cerrado,
    Salir,
}

async fn bucle(hub: Arc<Hub>, almacen: Arc<Almacen>, mut rx: mpsc::UnboundedReceiver<Orden>) {
    loop {
        CONECTADO.store(false, Ordering::Relaxed);
        let cfg = almacen.leer().obs;
        if !cfg.activo {
            publicar(&hub, json!({ "estado": "apagado" }));
            loop {
                match rx.recv().await {
                    None => return,
                    Some(Orden::Recargar) => break,
                    _ => {}
                }
            }
            continue;
        }
        let url = format!("ws://127.0.0.1:{}", cfg.puerto);
        let ws = match tokio::time::timeout(Duration::from_secs(3), tokio_tungstenite::connect_async(url)).await {
            Ok(Ok((ws, _))) => ws,
            _ => {
                publicar(&hub, json!({ "estado": "sin-obs" }));
                if esperar(&mut rx, Duration::from_secs(4)).await {
                    return;
                }
                continue;
            }
        };
        let r = sesion(ws, &hub, &cfg.contrasena, &mut rx).await;
        CONECTADO.store(false, Ordering::Relaxed);
        match r {
            Ok(Fin::Salir) => return,
            Ok(Fin::Recargar) => {}
            Ok(Fin::Cerrado) => {
                publicar(&hub, json!({ "estado": "sin-obs" }));
                if esperar(&mut rx, Duration::from_secs(2)).await {
                    return;
                }
            }
            Err(e) => {
                eprintln!("[obs] {e}");
                publicar(&hub, json!({ "estado": "error", "mensaje": e }));
                if esperar(&mut rx, Duration::from_secs(10)).await {
                    return;
                }
            }
        }
    }
}

/// Espera un rato (o hasta que cambie la configuración). `true` si el programa se está cerrando.
async fn esperar(rx: &mut mpsc::UnboundedReceiver<Orden>, t: Duration) -> bool {
    let fin = tokio::time::sleep(t);
    tokio::pin!(fin);
    loop {
        tokio::select! {
            _ = &mut fin => return false,
            o = rx.recv() => match o {
                None => return true,
                Some(Orden::Recargar) => return false,
                _ => {}
            }
        }
    }
}

fn b64_sha(s: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(Sha256::digest(s.as_bytes()))
}

#[derive(Default)]
struct Estado {
    grabando: bool,
    pausado: bool,
    emitiendo: bool,
    escena: String,
    escenas: Vec<String>,
}

impl Estado {
    fn json(&self) -> Value {
        json!({ "estado": "conectado", "grabando": self.grabando, "pausado": self.pausado, "emitiendo": self.emitiendo,
                "escena": self.escena, "escenas": self.escenas })
    }
    fn poner_escenas(&mut self, d: &Value) {
        if let Some(l) = d["scenes"].as_array() {
            // OBS las da de abajo arriba: se ponen en el mismo orden que se ven en OBS
            self.escenas = l.iter().rev().filter_map(|s| s["sceneName"].as_str().map(String::from)).collect();
        }
        if let Some(e) = d["currentProgramSceneName"].as_str() {
            self.escena = e.to_string();
        }
    }
}

async fn sesion<S>(mut ws: S, hub: &Hub, contrasena: &str, rx: &mut mpsc::UnboundedReceiver<Orden>) -> Result<Fin, String>
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + futures_util::Sink<Message> + Unpin,
{
    let mut n = 0u64;
    macro_rules! enviar {
        ($op:expr, $d:expr) => {
            if ws.send(Message::Text(json!({ "op": $op, "d": $d }).to_string().into())).await.is_err() {
                return Ok(Fin::Cerrado);
            }
        };
    }
    macro_rules! pedir {
        ($tipo:expr, $datos:expr) => {{
            n += 1;
            enviar!(6, json!({ "requestType": $tipo, "requestId": format!("pd-{n}"), "requestData": $datos }));
        }};
    }

    // saludo de OBS → identificarse (con la contraseña, si OBS la pide)
    let mut identificado = false;
    let mut e = Estado::default();
    let limite = tokio::time::Instant::now() + Duration::from_secs(10);
    while !identificado {
        let m = match tokio::time::timeout_at(limite, ws.next()).await {
            Err(_) => return Err("OBS no contesta".into()),
            Ok(None) | Ok(Some(Err(_))) => return Ok(Fin::Cerrado),
            Ok(Some(Ok(m))) => m,
        };
        match m {
            Message::Text(t) => {
                let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
                match v["op"].as_u64() {
                    Some(0) => {
                        let mut d = json!({ "rpcVersion": 1, "eventSubscriptions": 1 | 4 | 64 });
                        let a = &v["d"]["authentication"];
                        if a.is_object() {
                            if contrasena.is_empty() {
                                return Err("OBS pide contraseña: escríbela en la página del PC (la ves en OBS → Herramientas → Ajustes del servidor WebSocket → Mostrar información de conexión).".into());
                            }
                            let secreto = b64_sha(&format!("{contrasena}{}", a["salt"].as_str().unwrap_or("")));
                            d["authentication"] = b64_sha(&format!("{secreto}{}", a["challenge"].as_str().unwrap_or(""))).into();
                        }
                        enviar!(1, d);
                    }
                    Some(2) => identificado = true,
                    _ => {}
                }
            }
            Message::Close(f) => {
                return Err(match f.map(|f| u16::from(f.code)) {
                    Some(4009) => "La contraseña de OBS no es correcta.".into(),
                    Some(4010) => "Tu OBS es demasiado antiguo: actualízalo (hace falta la versión 28 o más nueva).".into(),
                    _ => "OBS cerró la conexión".into(),
                });
            }
            _ => {}
        }
    }

    pedir!("GetRecordStatus", json!({}));
    pedir!("GetStreamStatus", json!({}));
    pedir!("GetSceneList", json!({}));
    CONECTADO.store(true, Ordering::Relaxed);
    publicar(hub, e.json());

    loop {
        tokio::select! {
            m = ws.next() => {
                let t = match m {
                    None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return Ok(Fin::Cerrado),
                    Some(Ok(Message::Text(t))) => t,
                    Some(Ok(_)) => continue,
                };
                let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
                let d = &v["d"];
                let antes = e.json();
                match v["op"].as_u64() {
                    // respuestas
                    Some(7) => {
                        let r = &d["responseData"];
                        if d["requestStatus"]["result"] == false {
                            eprintln!("[obs] {} falló: {}", d["requestType"], d["requestStatus"]["comment"]);
                        }
                        match d["requestType"].as_str() {
                            Some("GetRecordStatus") => {
                                e.grabando = r["outputActive"].as_bool().unwrap_or(false);
                                e.pausado = r["outputPaused"].as_bool().unwrap_or(false);
                            }
                            Some("GetStreamStatus") => e.emitiendo = r["outputActive"].as_bool().unwrap_or(false),
                            Some("GetSceneList") => e.poner_escenas(r),
                            _ => {}
                        }
                    }
                    // avisos
                    Some(5) => {
                        let r = &d["eventData"];
                        match d["eventType"].as_str() {
                            Some("RecordStateChanged") => {
                                e.grabando = r["outputActive"].as_bool().unwrap_or(false);
                                match r["outputState"].as_str() {
                                    Some("OBS_WEBSOCKET_OUTPUT_PAUSED") => e.pausado = true,
                                    Some("OBS_WEBSOCKET_OUTPUT_RESUMED") => e.pausado = false,
                                    _ => {}
                                }
                                if !e.grabando { e.pausado = false }
                            }
                            Some("StreamStateChanged") => e.emitiendo = r["outputActive"].as_bool().unwrap_or(false),
                            Some("CurrentProgramSceneChanged") => e.escena = r["sceneName"].as_str().unwrap_or("").to_string(),
                            Some("SceneListChanged") => e.poner_escenas(r),
                            Some("SceneNameChanged") | Some("SceneCreated") | Some("SceneRemoved") => pedir!("GetSceneList", json!({})),
                            Some("ExitStarted") => return Ok(Fin::Cerrado),
                            _ => {}
                        }
                    }
                    _ => {}
                }
                if e.json() != antes { publicar(hub, e.json()); }
            }
            o = rx.recv() => match o {
                None => return Ok(Fin::Salir),
                Some(Orden::Recargar) => return Ok(Fin::Recargar),
                Some(Orden::Grabar) => pedir!("ToggleRecord", json!({})),
                Some(Orden::Emitir) => pedir!("ToggleStream", json!({})),
                Some(Orden::Pausa) => pedir!("ToggleRecordPause", json!({})),
                Some(Orden::Escena(s)) => pedir!("SetCurrentProgramScene", json!({ "sceneName": s })),
            }
        }
    }
}
