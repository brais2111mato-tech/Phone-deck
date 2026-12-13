//! Configuración guardada en disco: los móviles emparejados y las preferencias.
//!
//! Windows: %APPDATA%\PhoneDeck\config.json · Linux: ~/.config/phone-deck/config.json
//! De cada móvil solo se guarda la huella (SHA-256) de su clave, nunca la clave.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Movil {
    pub id: String,
    pub nombre: String,
    pub huella: String,
    pub creado: u64,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub moviles: Vec<Movil>,
    /// Abrir el panel en el móvil al enchufar el cable.
    pub abrir_al_conectar: bool,
    /// Conexión por cable USB (necesita la depuración USB del móvil). Apagada salvo que la actives.
    pub usar_cable: bool,
    /// Cómo se ve el panel del móvil.
    pub apariencia: Apariencia,
    /// Los botones del panel (tipo Stream Deck), en orden.
    pub botones: Vec<crate::acciones::Boton>,
    /// Filas de botones por página: 2 (grandes) o 3.
    pub botones_filas: u8,
    /// Conexión con Discord (silenciar micro y cascos).
    pub discord: Discord,
    /// Conexión con OBS (grabar, emitir, escenas).
    pub obs: Obs,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            moviles: Vec::new(),
            abrir_al_conectar: true,
            usar_cable: false,
            apariencia: Apariencia::default(),
            botones: crate::acciones::de_serie(),
            botones_filas: 3,
            discord: Discord::default(),
            obs: Obs::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Apariencia {
    /// Nombre de uno de los fondos incluidos (aurora, atardecer…).
    pub fondo: String,
    /// Ciudad para el tiempo. Sin ciudad, el móvil usa su ubicación (si le das permiso).
    pub ciudad: Option<Ciudad>,
    /// Color principal "#rrggbb". Sin él, los colores salen del fondo.
    pub acento: Option<String>,
    /// "transparente", "normal" o "esmerilado"
    pub cristal: String,
}

impl Default for Apariencia {
    fn default() -> Self {
        Self { fondo: "aurora".into(), ciudad: None, acento: None, cristal: "normal".into() }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Ciudad {
    pub nombre: String,
    pub lat: f64,
    pub lon: f64,
}

/// Tu propia "aplicación" de Discord (se crea gratis en su web de desarrolladores). Nada de esto sale del PC.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Discord {
    pub client_id: String,
    pub client_secret: String,
    pub token: Option<TokenDiscord>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TokenDiscord {
    pub acceso: String,
    pub renovar: String,
    /// segundos desde 1970
    pub caduca: u64,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Obs {
    pub activo: bool,
    pub puerto: u16,
    pub contrasena: String,
}

impl Default for Obs {
    fn default() -> Self {
        Self { activo: false, puerto: 4455, contrasena: String::new() }
    }
}

pub struct Almacen {
    ruta: PathBuf,
    datos: Mutex<Config>,
}

impl Almacen {
    pub fn cargar() -> Self {
        let ruta = carpeta().join("config.json");
        let datos = std::fs::read(&ruta).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { ruta, datos: Mutex::new(datos) }
    }

    pub fn leer(&self) -> Config {
        self.datos.lock().unwrap().clone()
    }

    pub fn cambiar(&self, f: impl FnOnce(&mut Config)) {
        let mut d = self.datos.lock().unwrap();
        f(&mut d);
        if let Some(dir) = self.ruta.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // se escribe en un archivo aparte y se renombra: un corte de luz no deja el archivo a medias
        let tmp = self.ruta.with_extension("json.tmp");
        if std::fs::write(&tmp, serde_json::to_vec_pretty(&*d).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&tmp, &self.ruta);
        }
    }

    /// ¿Es esta la clave de algún móvil emparejado? Devuelve su id.
    pub fn movil_de_clave(&self, clave: &str) -> Option<String> {
        let h = huella(clave);
        self.datos.lock().unwrap().moviles.iter().find(|m| m.huella == h).map(|m| m.id.clone())
    }
}

pub fn carpeta() -> PathBuf {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| ".".into()).join("PhoneDeck")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| ".".into())
            .join("phone-deck")
    }
}

pub fn huella(clave: &str) -> String {
    hex(&Sha256::digest(clave.as_bytes()))
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// `n` bytes aleatorios del sistema, en hexadecimal.
pub fn aleatorio(n: usize) -> String {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).expect("generador aleatorio del sistema");
    hex(&b)
}

pub fn ahora() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
