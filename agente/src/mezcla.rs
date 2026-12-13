//! Mezclador de volumen: el volumen de cada app que suena en el PC (como el mezclador de Windows), cuánto sonido está
//! sacando cada una en este momento y la salida de sonido (altavoces, cascos…).
//!
//! Claves que se publican:
//! - `mezcla`: `{ apps: [{ id, nombre, vol, mudo, icono }] }` (la primera es "general", el volumen de todo el PC)
//! - `niveles`: `{ id: 0-20 }` el sonido de cada una ahora mismo. Solo se manda (unas 10 veces por segundo) mientras el
//!   mezclador se está viendo en algún móvil, así no gasta nada el resto del tiempo.
//! - `salidas`: `{ actual, lista: [{ id, nombre }] }`
//!
//! Todo pasa en un hilo propio (preguntarle a Windows por el sonido puede tardar unos milisegundos).

use crate::hub::Hub;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};

pub enum Orden {
    /// 0-100; id "general" es el volumen de todo el PC
    Volumen { id: String, nivel: u8 },
    Silencio { id: String, si: bool },
    /// poner esta salida de sonido para todo
    Salida(String),
    /// un botón: pasa a la siguiente salida de esta lista (vacía: a la siguiente de todas)
    SiguienteSalida(Vec<String>),
}

pub struct Canal {
    pub id: String,
    pub nombre: String,
    pub vol: u8,
    pub mudo: bool,
    pub icono: bool,
}

static TX: OnceLock<Sender<Orden>> = OnceLock::new();
/// Cuándo dijo un móvil por última vez que está viendo el mezclador (ms desde 1970).
static VISTO: AtomicU64 = AtomicU64::new(0);

type Icono = (Arc<Vec<u8>>, &'static str);
fn iconos() -> &'static Mutex<HashMap<String, Icono>> {
    static I: OnceLock<Mutex<HashMap<String, Icono>>> = OnceLock::new();
    I.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn iniciar(hub: Arc<Hub>) {
    let (tx, rx) = mpsc::channel();
    if TX.set(tx).is_err() {
        return;
    }
    let _ = std::thread::Builder::new().name("mezcla".into()).spawn(move || {
        #[cfg(windows)]
        crate::mezcla_windows::ejecutar(hub, rx);
        #[cfg(not(windows))]
        if std::env::var_os("PHONE_DECK_MUSICA_FALSA").is_some() {
            falsa(hub, rx);
        }
    });
}

pub fn mandar(o: Orden) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(o);
    }
}

/// El panel avisa cada 2 s mientras el mezclador está en pantalla.
pub fn visto() {
    VISTO.store(crate::musica::ahora_ms(), Ordering::Relaxed);
}

pub fn mirando() -> bool {
    crate::musica::ahora_ms().saturating_sub(VISTO.load(Ordering::Relaxed)) < 3500
}

/// Una orden que llega del panel del móvil: `{ t: "mezcla", a: "volumen" | "silencio" | "salida", id, nivel | si }`.
pub fn orden_de(v: &Value) -> Option<Orden> {
    let id = v.get("id")?.as_str()?;
    if id.is_empty() || id.len() > 200 {
        return None;
    }
    let id = id.to_string();
    Some(match v.get("a")?.as_str()? {
        "volumen" => Orden::Volumen { id, nivel: v.get("nivel")?.as_u64()?.min(100) as u8 },
        "silencio" => Orden::Silencio { id, si: v.get("si")?.as_bool()? },
        "salida" => Orden::Salida(id),
        _ => return None,
    })
}

pub fn icono(id: &str) -> Option<Icono> {
    iconos().lock().unwrap().get(id).cloned()
}

pub fn guardar_icono(id: &str, bytes: Vec<u8>, tipo: &'static str) {
    iconos().lock().unwrap().insert(id.to_string(), (Arc::new(bytes), tipo));
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn hay_icono(id: &str) -> bool {
    iconos().lock().unwrap().contains_key(id)
}

pub fn publicar_mezcla(hub: &Hub, canales: &[Canal]) {
    let apps: Vec<_> = canales
        .iter()
        .map(|c| json!({ "id": c.id, "nombre": c.nombre, "vol": c.vol, "mudo": c.mudo, "icono": c.icono }))
        .collect();
    let mut m = Map::new();
    m.insert("mezcla".into(), json!({ "apps": apps }));
    hub.publicar(m);
}

pub fn publicar_niveles(hub: &Hub, niveles: &[(String, u8)]) {
    let mut n = Map::new();
    for (id, v) in niveles {
        n.insert(id.clone(), json!(v));
    }
    let mut m = Map::new();
    m.insert("niveles".into(), Value::Object(n));
    hub.publicar(m);
}

pub fn publicar_salidas(hub: &Hub, actual: &str, lista: &[(String, String)]) {
    let l: Vec<_> = lista.iter().map(|(id, nombre)| json!({ "id": id, "nombre": nombre })).collect();
    let mut m = Map::new();
    m.insert("salidas".into(), json!({ "actual": actual, "lista": l }));
    hub.publicar(m);
}

/// Cuál toca después de `actual` en `lista` (si `actual` no está, la primera).
pub fn siguiente<'a>(actual: &str, lista: &'a [String]) -> Option<&'a String> {
    let i = lista.iter().position(|x| x == actual);
    lista.get(i.map_or(0, |i| (i + 1) % lista.len()))
}

/// Nivel de sonido (pico 0.0-1.0) → 0-20, con una curva que deja ver también los sonidos flojos.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn escalon(pico: f32) -> u8 {
    (pico.clamp(0.0, 1.0).sqrt() * 20.0).round() as u8
}

/// Mezclador de mentira para probar el panel sin Windows (PHONE_DECK_MUSICA_FALSA=1).
#[cfg(not(windows))]
fn falsa(hub: Arc<Hub>, rx: mpsc::Receiver<Orden>) {
    use std::time::Duration;
    let dibujos: [(&str, &str, &str); 4] = [
        ("spotify", "#1db954", r##"<path d="M14 21c9-3 19-2 27 2M15 29c7-2 15-1 22 2M16 36c6-1 11-1 17 2" stroke="#000" stroke-width="3.6" fill="none" stroke-linecap="round"/>"##),
        ("discord", "#5865f2", r##"<path d="M17 18c5-2 9-2 14 0 3 4 5 9 5 15-3 2-5 3-7 3l-1-3c-3 1-5 1-8 0l-1 3c-2 0-4-1-7-3 0-6 2-11 5-15z" fill="#fff"/><circle cx="20" cy="28" r="2.3" fill="#5865f2"/><circle cx="28" cy="28" r="2.3" fill="#5865f2"/>"##),
        ("chrome", "#ffffff", r##"<circle cx="24" cy="24" r="17" fill="#db4437"/><path d="M24 24 9.3 32.5A17 17 0 0 0 24 41z" fill="#0f9d58"/><path d="M24 24v17a17 17 0 0 0 14.7-25.5z" fill="#f4b400"/><path d="M24 24 9.3 32.5A17 17 0 0 1 9.3 15.5L24 24z" fill="#0f9d58"/><circle cx="24" cy="24" r="7.5" fill="#fff"/><circle cx="24" cy="24" r="5.8" fill="#4285f4"/>"##),
        ("minecraft", "#62b47a", r##"<rect x="10" y="10" width="28" height="28" rx="2" fill="#7c5a3a"/><rect x="10" y="10" width="28" height="10" fill="#5fae4e"/><rect x="14" y="20" width="4" height="4" fill="#5fae4e"/><rect x="26" y="20" width="4" height="4" fill="#5fae4e"/><rect x="20" y="26" width="6" height="5" fill="#6b4a2e"/>"##),
    ];
    for (id, fondo, dibujo) in dibujos {
        let s = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><rect width="48" height="48" rx="11" fill="{fondo}"/>{dibujo}</svg>"##);
        guardar_icono(id, s.into_bytes(), "image/svg+xml");
    }
    let mut canales = vec![
        Canal { id: "general".into(), nombre: "General".into(), vol: 64, mudo: false, icono: false },
        Canal { id: "spotify".into(), nombre: "Spotify".into(), vol: 78, mudo: false, icono: true },
        Canal { id: "discord".into(), nombre: "Discord".into(), vol: 55, mudo: false, icono: true },
        Canal { id: "chrome".into(), nombre: "Google Chrome".into(), vol: 40, mudo: false, icono: true },
        Canal { id: "minecraft".into(), nombre: "Minecraft".into(), vol: 30, mudo: false, icono: true },
    ];
    let salidas = vec![
        ("altavoces".to_string(), "Altavoces (Realtek Audio)".to_string()),
        ("cascos".to_string(), "Auriculares (HyperX Cloud II)".to_string()),
        ("monitor".to_string(), "LG ULTRAGEAR (NVIDIA High Definition Audio)".to_string()),
    ];
    let mut actual = "cascos".to_string();
    publicar_mezcla(&hub, &canales);
    publicar_salidas(&hub, &actual, &salidas);
    let mut t = 0f32;
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(o) => {
                match o {
                    Orden::Volumen { id, nivel } => canales.iter_mut().filter(|c| c.id == id).for_each(|c| {
                        c.vol = nivel;
                        if nivel > 0 {
                            c.mudo = false;
                        }
                    }),
                    Orden::Silencio { id, si } => canales.iter_mut().filter(|c| c.id == id).for_each(|c| c.mudo = si),
                    Orden::Salida(id) => {
                        if salidas.iter().any(|(i, _)| *i == id) {
                            actual = id;
                        }
                    }
                    Orden::SiguienteSalida(lista) => {
                        let todas: Vec<String> = salidas.iter().map(|(i, _)| i.clone()).collect();
                        let lista: Vec<String> = lista.into_iter().filter(|i| todas.contains(i)).collect();
                        if let Some(s) = siguiente(&actual, if lista.is_empty() { &todas } else { &lista }) {
                            actual = s.clone();
                        }
                    }
                }
                publicar_mezcla(&hub, &canales);
                publicar_salidas(&hub, &actual, &salidas);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if mirando() {
            t += 0.1;
            let onda = |f: f32, fase: f32| ((t * f + fase).sin() * 0.5 + 0.5) * ((t * f * 2.7 + fase).sin() * 0.3 + 0.7);
            let picos = [onda(3.1, 0.0) * 0.8, onda(3.1, 0.0) * 0.75, onda(1.7, 2.0) * 0.45, 0.0, onda(2.3, 1.0) * 0.55];
            let niveles: Vec<(String, u8)> = canales
                .iter()
                .zip(picos)
                .map(|(c, p)| (c.id.clone(), if c.mudo { 0 } else { escalon(p * c.vol as f32 / 100.0) }))
                .collect();
            publicar_niveles(&hub, &niveles);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn rueda_de_salidas() {
        let l = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(siguiente("a", &l).unwrap(), "b");
        assert_eq!(siguiente("c", &l).unwrap(), "a");
        assert_eq!(siguiente("x", &l).unwrap(), "a");
        assert!(siguiente("a", &[]).is_none());
        assert_eq!(escalon(1.0), 20);
        assert_eq!(escalon(0.0), 0);
    }
}
