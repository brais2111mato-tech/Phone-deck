//! Actualizaciones con un clic.
//!
//! Cada 6 horas (y un minuto después de arrancar) se mira en GitHub, en el propio proyecto, el archivo
//! `entregas/version.json` (`{ "version": "1.2.0", "sha256": "…", "notas": "…" }`). Si hay una versión más nueva, la
//! página del PC lo dice y el menú del icono también. Al pulsar «Actualizar»:
//! 1. se baja `entregas/phone-deck.exe` (solo de esa dirección fija, por HTTPS) y se comprueba que su huella SHA-256
//!    es la de `version.json` (si la descarga llega rota o cambiada, no se instala);
//! 2. el .exe que está en marcha se renombra a `.viejo` (Windows lo permite), el nuevo ocupa su sitio con el mismo nombre
//!    (así «Iniciar con Windows» sigue valiendo) y se abre;
//! 3. este se cierra; el nuevo borra el `.viejo` al arrancar.
//! Nunca se instala una versión más vieja que la que tienes. Nada se manda a GitHub: solo se descargan dos archivos.

use crate::hub::Hub;
use serde_json::{json, Map};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const BASE: &str = "https://raw.githubusercontent.com/brais2111mato-tech/Phone-deck/main/entregas/";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Default)]
pub struct Nueva {
    pub version: String,
    sha256: String,
    notas: String,
}

static NUEVA: Mutex<Option<Nueva>> = Mutex::new(None);

/// La versión nueva que hay, si hay (para el menú del icono).
pub fn hay_nueva() -> Option<String> {
    NUEVA.lock().unwrap().as_ref().map(|n| n.version.clone())
}

fn base() -> String {
    // solo para pruebas: otra dirección (p. ej. un servidor local)
    #[cfg(debug_assertions)]
    if let Ok(b) = std::env::var("PHONE_DECK_ACTUALIZAR_URL") {
        return b;
    }
    BASE.to_string()
}

fn agente() -> ureq::Agent {
    ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(120))).build().into()
}

/// "1.10.2" → [1, 10, 2]
fn partes(v: &str) -> Vec<u64> {
    v.trim().split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

pub fn es_mas_nueva(v: &str, actual: &str) -> bool {
    partes(v) > partes(actual)
}

fn publicar(hub: &Hub, estado: &str, error: Option<&str>) {
    let n = NUEVA.lock().unwrap().clone();
    let mut m = Map::new();
    m.insert(
        "actualizacion".into(),
        json!({ "actual": VERSION, "nueva": n.as_ref().map(|n| &n.version), "notas": n.as_ref().map(|n| &n.notas), "estado": estado, "error": error }),
    );
    hub.publicar(m);
}

/// Al arrancar: borra el .exe viejo de la última actualización y se pone a mirar de vez en cuando.
pub fn iniciar(hub: Arc<Hub>) {
    if let Ok(exe) = std::env::current_exe() {
        let viejo = exe.with_extension("exe.viejo");
        for _ in 0..10 {
            if !viejo.exists() || std::fs::remove_file(&viejo).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    publicar(&hub, "al-dia", None);
    let _ = std::thread::Builder::new().name("actualizar".into()).spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            mirar(&hub);
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}

/// Mira si hay versión nueva. Devuelve el error si no se pudo mirar.
pub fn mirar(hub: &Hub) -> Option<String> {
    let r = (|| -> Result<Option<Nueva>, String> {
        let mut resp = agente().get(&format!("{}version.json", base())).call().map_err(|_| "Sin conexión con GitHub")?;
        if resp.status() != 200 {
            return Err(format!("GitHub ha contestado {}", resp.status()));
        }
        let v: serde_json::Value = resp.body_mut().with_config().limit(64 * 1024).read_json().map_err(|_| "Respuesta rara de GitHub")?;
        let version = v["version"].as_str().unwrap_or_default().to_string();
        let sha256 = v["sha256"].as_str().unwrap_or_default().to_lowercase();
        if version.is_empty() || sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("Respuesta rara de GitHub".into());
        }
        let notas = v["notas"].as_str().unwrap_or_default().chars().take(400).collect();
        Ok(es_mas_nueva(&version, VERSION).then_some(Nueva { version, sha256, notas }))
    })();
    match r {
        Ok(n) => {
            *NUEVA.lock().unwrap() = n;
            publicar(hub, if hay_nueva().is_some() { "hay-nueva" } else { "al-dia" }, None);
            None
        }
        Err(e) => {
            publicar(hub, if hay_nueva().is_some() { "hay-nueva" } else { "al-dia" }, None);
            Some(e)
        }
    }
}

/// Baja la versión nueva, la comprueba, la pone en lugar de esta y la abre. Si todo va bien, este programa se cierra.
pub fn instalar(hub: &Hub) -> Result<(), String> {
    let Some(n) = NUEVA.lock().unwrap().clone() else { return Err("No hay ninguna versión nueva".into()) };
    publicar(hub, "descargando", None);
    let r = (|| -> Result<(), String> {
        let mut resp = agente().get(&format!("{}phone-deck.exe", base())).call().map_err(|_| "No se ha podido descargar (¿hay internet?)")?;
        if resp.status() != 200 {
            return Err(format!("GitHub ha contestado {} al descargar", resp.status()));
        }
        let bytes = resp.body_mut().with_config().limit(64 << 20).read_to_vec().map_err(|_| "La descarga se ha cortado")?;
        let huella: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if huella != n.sha256 {
            return Err("La descarga no coincide con la versión publicada: no se instala".into());
        }
        // un .exe de Windows empieza por "MZ"
        if bytes.len() < 1024 || &bytes[..2] != b"MZ" {
            return Err("La descarga no es un programa de Windows".into());
        }
        reemplazar(&bytes)
    })();
    if let Err(e) = &r {
        publicar(hub, "hay-nueva", Some(e));
    }
    r
}

#[cfg(windows)]
fn reemplazar(bytes: &[u8]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let nuevo = exe.with_extension("exe.nuevo");
    let viejo = exe.with_extension("exe.viejo");
    std::fs::write(&nuevo, bytes).map_err(|_| "No se puede escribir en la carpeta del programa")?;
    let _ = std::fs::remove_file(&viejo);
    std::fs::rename(&exe, &viejo).map_err(|_| "No se ha podido apartar la versión actual")?;
    if std::fs::rename(&nuevo, &exe).is_err() {
        let _ = std::fs::rename(&viejo, &exe);
        return Err("No se ha podido poner la versión nueva".into());
    }
    // el nuevo espera a que este suelte el puerto
    if std::process::Command::new(&exe).arg("--tras-actualizar").spawn().is_err() {
        let _ = std::fs::rename(&exe, &nuevo);
        let _ = std::fs::rename(&viejo, &exe);
        return Err("No se ha podido abrir la versión nueva".into());
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(400));
        std::process::exit(0);
    });
    Ok(())
}

#[cfg(not(windows))]
fn reemplazar(_bytes: &[u8]) -> Result<(), String> {
    Err("Las actualizaciones automáticas son solo para Windows".into())
}

#[cfg(test)]
mod pruebas {
    use super::es_mas_nueva;
    #[test]
    fn versiones() {
        assert!(es_mas_nueva("1.2.0", "1.1.0"));
        assert!(es_mas_nueva("1.10.0", "1.9.3"));
        assert!(!es_mas_nueva("1.1.0", "1.1.0"));
        assert!(!es_mas_nueva("1.0.9", "1.1.0"));
        assert!(!es_mas_nueva("basura", "1.1.0"));
    }
}
