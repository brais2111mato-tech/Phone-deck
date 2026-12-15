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
    /// Para arreglos de una sola vez al actualizar (2: se quitaron los botones de ejemplo).
    pub version: u32,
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
            botones_filas: 2,
            discord: Discord::default(),
            version: 0,
            obs: Obs::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Apariencia {
    /// Nombre de uno de los fondos incluidos (grafito, bosque).
    pub fondo: String,
    /// Ciudad para el tiempo. Sin ciudad, el móvil usa su ubicación (si le das permiso).
    pub ciudad: Option<Ciudad>,
    /// Color principal "#rrggbb". Sin él, los colores salen del fondo.
    pub acento: Option<String>,
    /// "transparente", "normal" o "esmerilado"
    pub cristal: String,
    /// Las 3 tarjetas pequeñas de Inicio: "cpu", "gpu", "ram", "claude" o "p:<plugin>".
    pub minis: Vec<String>,
    /// Dónde va cada tarjeta de Inicio en una rejilla de 24×6: nombre → [x, y, ancho, alto]. Sin ella, el diseño de serie.
    /// Una tarjeta que no está en la lista no se ve.
    pub diseno: Option<std::collections::BTreeMap<String, [u8; 4]>>,
    /// Los 6 huecos de Inicio (3 a la izquierda y 3 a la derecha de la música, de arriba abajo): "reloj", "cpu", "gpu",
    /// "ram", "claude", "botones" (2 de tus botones) o "p:<plugin>". Sin ellos, los de serie.
    #[serde(default)]
    pub huecos: Option<Vec<String>>,
    /// Los botones de Inicio, por su id y en orden (hasta 6). Sin ellos, los primeros de tu lista.
    #[serde(default)]
    pub inicio: Option<Vec<String>>,
    /// Dónde va la música en Inicio: "izquierda", "medio" o "derecha".
    #[serde(default = "musica_medio")]
    pub musica: String,
    /// Enseñar la página Sistema (CPU, GPU, red… en grande).
    pub sistema: bool,
    /// Enseñar el mezclador de volumen en la pestaña Botones.
    pub mezclador: bool,
    /// Vibración al tocar: "no", "suave" (como el teclado) o "normal".
    pub vibracion: String,
    /// Animaciones suaves en el móvil (deslizar, rebotes, canción nueva…).
    #[serde(default = "si")]
    pub animaciones: bool,
}

fn si() -> bool {
    true
}

fn musica_medio() -> String {
    "medio".into()
}

impl Default for Apariencia {
    fn default() -> Self {
        Self {
            fondo: "grafito".into(),
            ciudad: None,
            acento: None,
            cristal: "normal".into(),
            minis: vec!["cpu".into(), "ram".into(), "gpu".into()],
            diseno: None,
            huecos: None,
            inicio: None,
            musica: musica_medio(),
            sistema: true,
            mezclador: true,
            vibracion: "suave".into(),
            animaciones: true,
        }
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
        let a = Self { ruta, datos: Mutex::new(datos) };
        if a.leer().version < 2 {
            a.cambiar(poner_al_dia);
        }
        if a.leer().version < 3 {
            // versión 3: Inicio nuevo (hora pequeña, música compacta, 4 botones…): el diseño vuelve al de serie
            a.cambiar(|c| {
                c.apariencia.diseno = None;
                c.apariencia.minis = vec!["cpu".into(), "ram".into(), "claude".into()];
                c.version = 3;
            });
        }
        // los fondos azules y morados ya no están: quien tuviera uno pasa al grafito
        if !crate::recursos::existe_fondo(&a.leer().apariencia.fondo) {
            a.cambiar(|c| c.apariencia.fondo = "grafito".into());
        }
        if a.leer().version < 4 {
            // versión 4: Claude sale de Inicio; en su sitio, 2 botones más (6 en total)
            a.cambiar(|c| {
                if let Some(h) = c.apariencia.huecos.as_mut() {
                    for m in h.iter_mut().filter(|m| *m == "claude") {
                        *m = "botones".into();
                    }
                }
                for m in c.apariencia.minis.iter_mut().filter(|m| *m == "claude") {
                    *m = "gpu".into();
                }
                c.version = 4;
            });
        }
        if a.leer().version < 5 {
            // versión 5: llega el trackpad; se pone un botón al final de la página principal (si no había ya uno)
            a.cambiar(|c| {
                if !c.botones.iter().any(|b| matches!(b.accion, crate::acciones::Accion::Trackpad)) && c.botones.len() < 150 {
                    let mut id = "trackpad".to_string();
                    while c.botones.iter().any(|b| b.id == id) { id.push('1'); }
                    c.botones.push(crate::acciones::Boton { id, nombre: "Trackpad".into(), icono: "trackpad".into(), color: "#8e8e93".into(), accion: crate::acciones::Accion::Trackpad, carpeta: None });
                }
                c.version = 5;
            });
        }
        a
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

/// Versión 2: fuera los 12 botones de ejemplo que no hayas cambiado; entran los 5 útiles (y se quedan los tuyos).
fn poner_al_dia(c: &mut Config) {
    use crate::acciones::{de_serie, ejemplos_antiguos};
    let clave = |b: &crate::acciones::Boton| serde_json::to_string(&b.accion).unwrap_or_default();
    let viejos: Vec<String> = ejemplos_antiguos().iter().map(clave).collect();
    let nuevos = de_serie();
    let mut lista = nuevos.clone();
    for b in std::mem::take(&mut c.botones) {
        let k = clave(&b);
        if !viejos.contains(&k) && !nuevos.iter().any(|n| clave(n) == k) {
            lista.push(b);
        }
    }
    if lista.len() <= 8 {
        c.botones_filas = 2;
    }
    c.botones = lista;
    c.version = 2;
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
