//! Conexión por cable USB con `adb`, la herramienta oficial de Google.
//!
//! - Busca adb (descargado por Phone Deck, en el PATH o en el SDK de Android). En Windows, si no está, la página del PC
//!   ofrece descargarlo de Google (solo con tu permiso).
//! - No pregunta cada X segundos si hay un móvil: le pide al servidor de adb que le AVISE (`host:track-devices`).
//! - Al enchufar un móvil autorizado: `adb reverse tcp:8765 tcp:8766` (el localhost:8765 del móvil llega a la puerta del
//!   móvil en el PC) y, si está activado, enciende la pantalla y abre el panel en Chrome con un código de un solo uso.

use crate::config::{self, Almacen};
use crate::hub::Hub;
use crate::movil::{Emparejar, PUERTO_MOVIL, PUERTO_PC};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Notify;

const URL_HERRAMIENTAS: &str = "https://dl.google.com/android/repository/platform-tools-latest-windows.zip";

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Dispositivo {
    pub serie: String,
    /// "conectado", "sin-autorizar" (falta aceptar el aviso en el móvil), "sin-permiso" u otro estado de adb
    pub estado: String,
    pub modelo: Option<String>,
    /// El túnel del cable está puesto
    pub tunel: bool,
}

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EstadoUsb {
    /// "buscando", "falta" (no hay adb), "descargando", "error", "listo"
    pub herramienta: String,
    pub detalle: Option<String>,
    pub puede_descargar: bool,
    pub dispositivos: Vec<Dispositivo>,
}

pub struct Adb {
    hub: Arc<Hub>,
    almacen: Arc<Almacen>,
    emparejar: Arc<Emparejar>,
    estado: Mutex<EstadoUsb>,
    ruta: Mutex<Option<PathBuf>>,
    /// La página del PC pulsó «Descargar adb»
    pub pedir_descarga: Notify,
    /// Se activó «Usar también el cable USB»
    pub activar: Notify,
}

impl Adb {
    pub fn nuevo(hub: Arc<Hub>, almacen: Arc<Almacen>, emparejar: Arc<Emparejar>) -> Arc<Self> {
        Arc::new(Self {
            hub,
            almacen,
            emparejar,
            estado: Mutex::new(EstadoUsb {
                herramienta: "buscando".into(),
                detalle: None,
                puede_descargar: cfg!(windows),
                dispositivos: Vec::new(),
            }),
            ruta: Mutex::new(None),
            pedir_descarga: Notify::new(),
            activar: Notify::new(),
        })
    }

    fn cambiar(&self, f: impl FnOnce(&mut EstadoUsb)) {
        let nuevo = {
            let mut e = self.estado.lock().unwrap();
            let antes = e.clone();
            f(&mut e);
            if *e == antes {
                return;
            }
            e.clone()
        };
        let mut m = Map::new();
        m.insert("usb".into(), serde_json::to_value(nuevo).unwrap_or(Value::Null));
        self.hub.publicar(m);
    }

    /// Abre (otra vez) el panel en los móviles conectados por cable. Para el botón de la página del PC.
    pub async fn abrir_en_moviles(self: &Arc<Self>) {
        let series: Vec<(String, String)> = self
            .estado
            .lock()
            .unwrap()
            .dispositivos
            .iter()
            .filter(|d| d.estado == "conectado")
            .map(|d| (d.serie.clone(), d.modelo.clone().unwrap_or_else(|| "Móvil".into())))
            .collect();
        for (serie, modelo) in series {
            self.abrir_panel(&serie, &modelo).await;
        }
    }

    pub async fn bucle(self: Arc<Self>) {
        // el cable está apartado salvo que lo actives en la página del PC: hasta entonces no se toca adb para nada
        while !self.almacen.leer().usar_cable {
            self.cambiar(|e| {
                e.herramienta = "apagado".into();
                e.detalle = None;
            });
            self.activar.notified().await;
        }
        self.cambiar(|e| e.herramienta = "buscando".into());
        let adb = loop {
            if let Some(r) = buscar() {
                break r;
            }
            self.cambiar(|e| {
                e.herramienta = "falta".into();
                e.detalle = Some(if cfg!(windows) {
                    "Falta la herramienta adb de Google. Pulsa «Descargar adb» para bajarla (unos 7 MB).".into()
                } else {
                    "Instala adb con el gestor de paquetes (por ejemplo: sudo apt install adb).".into()
                });
            });
            if cfg!(windows) {
                self.pedir_descarga.notified().await;
                self.cambiar(|e| {
                    e.herramienta = "descargando".into();
                    e.detalle = Some("Descargando adb de Google…".into());
                });
                if let Err(err) = descargar().await {
                    self.cambiar(|e| {
                        e.herramienta = "error".into();
                        e.detalle = Some(format!("No se pudo descargar adb: {err}"));
                    });
                    tokio::time::sleep(Duration::from_secs(3)).await;
                }
            } else {
                tokio::time::sleep(Duration::from_secs(30)).await;
            }
        };
        *self.ruta.lock().unwrap() = Some(adb.clone());

        loop {
            // arranca el servidor de adb si no está en marcha (si ya lo está, no hace nada)
            let _ = ejecutar(&adb, &["start-server"], 30).await;
            self.cambiar(|e| {
                e.herramienta = "listo".into();
                e.detalle = None;
            });
            if let Err(err) = self.vigilar().await {
                self.cambiar(|e| {
                    e.herramienta = "error".into();
                    e.detalle = Some(format!("Se perdió la conexión con adb ({err}). Reintentando…"));
                    e.dispositivos.clear();
                });
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    /// Escucha los avisos del servidor de adb: cada vez que se enchufa, se desenchufa o se autoriza un móvil.
    async fn vigilar(self: &Arc<Self>) -> std::io::Result<()> {
        let mut s = TcpStream::connect(("127.0.0.1", 5037)).await?;
        pedir(&mut s, "host:track-devices").await?;
        let mut conocidos: HashMap<String, String> = HashMap::new();
        loop {
            let lista = leer_bloque(&mut s).await?;
            let mut ahora: HashMap<String, String> = HashMap::new();
            for linea in lista.lines() {
                if let Some((serie, estado)) = linea.split_once('\t') {
                    ahora.insert(serie.to_string(), estado.to_string());
                }
            }
            // los que se han ido
            self.cambiar(|e| e.dispositivos.retain(|d| ahora.contains_key(&d.serie)));
            for (serie, estado) in &ahora {
                if conocidos.get(serie) == Some(estado) {
                    continue;
                }
                let legible = match estado.as_str() {
                    "device" => "conectado",
                    "unauthorized" => "sin-autorizar",
                    "no permissions" => "sin-permiso",
                    "offline" => "desconectado",
                    otro => otro,
                }
                .to_string();
                let serie2 = serie.clone();
                self.cambiar(|e| match e.dispositivos.iter_mut().find(|d| d.serie == serie2) {
                    Some(d) => {
                        d.estado = legible.clone();
                        d.tunel = false;
                    }
                    None => e.dispositivos.push(Dispositivo { serie: serie2.clone(), estado: legible.clone(), modelo: None, tunel: false }),
                });
                if estado == "device" {
                    let yo = self.clone();
                    let serie = serie.clone();
                    tokio::spawn(async move { yo.preparar(&serie).await });
                }
            }
            conocidos = ahora;
        }
    }

    /// Un móvil recién conectado y autorizado: túnel, nombre y, si toca, abrir el panel.
    async fn preparar(self: Arc<Self>, serie: &str) {
        let Some(adb) = self.ruta.lock().unwrap().clone() else { return };
        let regla = (format!("tcp:{PUERTO_MOVIL}"), format!("tcp:{PUERTO_PC}"));
        let tunel = ejecutar(&adb, &["-s", serie, "reverse", &regla.0, &regla.1], 15).await.is_ok();
        let modelo = modelo(&adb, serie).await;
        let s = serie.to_string();
        let m = modelo.clone();
        self.cambiar(|e| {
            if let Some(d) = e.dispositivos.iter_mut().find(|d| d.serie == s) {
                d.tunel = tunel;
                d.modelo = m;
            }
        });
        if !tunel {
            self.cambiar(|e| e.detalle = Some("No se pudo crear el túnel por el cable. Desenchufa y vuelve a enchufar el móvil.".into()));
            return;
        }
        // si ya hay un panel abierto en algún móvil no hace falta abrirlo otra vez
        if self.almacen.leer().abrir_al_conectar && self.hub.paneles_movil() == 0 {
            self.abrir_panel(serie, modelo.as_deref().unwrap_or("Móvil")).await;
        }
    }

    async fn abrir_panel(&self, serie: &str, nombre: &str) {
        let Some(adb) = self.ruta.lock().unwrap().clone() else { return };
        let codigo = self.emparejar.nuevo_enlace(nombre);
        let url = format!("http://localhost:{PUERTO_MOVIL}/vincular?c={codigo}");
        let _ = ejecutar(&adb, &["-s", serie, "shell", "input keyevent KEYCODE_WAKEUP"], 10).await;
        // en Chrome si está instalado (si añadiste el panel a la pantalla de inicio, Chrome lo abre como app)
        let chrome = ejecutar(&adb, &["-s", serie, "shell", "pm path com.android.chrome"], 10)
            .await
            .is_ok_and(|s| s.contains("package:"));
        let paquete = if chrome { " -p com.android.chrome" } else { "" };
        let orden = format!("am start -a android.intent.action.VIEW{paquete} -d '{url}'");
        let _ = ejecutar(&adb, &["-s", serie, "shell", &orden], 15).await;
    }
}

/// Nombre comercial del móvil ("Redmi Note 15 Pro+ 5G"); si no lo da, el modelo.
async fn modelo(adb: &PathBuf, serie: &str) -> Option<String> {
    for prop in ["ro.product.marketname", "ro.product.vendor.marketname", "ro.product.model"] {
        if let Ok(s) = ejecutar(adb, &["-s", serie, "shell", &format!("getprop {prop}")], 10).await {
            let s = s.trim();
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

// ---------- protocolo del servidor de adb (127.0.0.1:5037) ----------

async fn pedir(s: &mut TcpStream, orden: &str) -> std::io::Result<()> {
    s.write_all(format!("{:04x}{orden}", orden.len()).as_bytes()).await?;
    let mut ok = [0u8; 4];
    s.read_exact(&mut ok).await?;
    if &ok != b"OKAY" {
        let msg = leer_bloque(s).await.unwrap_or_default();
        return Err(std::io::Error::other(format!("adb respondió: {msg}")));
    }
    Ok(())
}

/// Un bloque: 4 cifras hexadecimales con la longitud y luego el texto.
async fn leer_bloque(s: &mut TcpStream) -> std::io::Result<String> {
    let mut lon = [0u8; 4];
    s.read_exact(&mut lon).await?;
    let n = usize::from_str_radix(std::str::from_utf8(&lon).unwrap_or("0"), 16).unwrap_or(0);
    let mut buf = vec![0u8; n];
    s.read_exact(&mut buf).await?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

// ---------- el ejecutable adb ----------

async fn ejecutar(adb: &PathBuf, args: &[&str], segundos: u64) -> Result<String, String> {
    let mut cmd = tokio::process::Command::new(adb);
    cmd.args(args).kill_on_drop(true).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: que no parpadee una ventana negra
    let salida = tokio::time::timeout(Duration::from_secs(segundos), cmd.output())
        .await
        .map_err(|_| "tardó demasiado".to_string())?
        .map_err(|e| e.to_string())?;
    if salida.status.success() {
        Ok(String::from_utf8_lossy(&salida.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&salida.stderr).trim().to_string())
    }
}

fn nombre_exe() -> &'static str {
    if cfg!(windows) {
        "adb.exe"
    } else {
        "adb"
    }
}

fn carpeta_propia() -> PathBuf {
    config::carpeta().join("platform-tools")
}

fn buscar() -> Option<PathBuf> {
    let mut sitios = vec![carpeta_propia().join(nombre_exe())];
    if let Some(path) = std::env::var_os("PATH") {
        sitios.extend(std::env::split_paths(&path).map(|p| p.join(nombre_exe())));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        sitios.push(PathBuf::from(local).join(r"Android\Sdk\platform-tools").join(nombre_exe()));
    }
    sitios.into_iter().find(|p| p.is_file())
}

/// Descarga las platform-tools oficiales de Google con las herramientas que trae Windows 10/11 (curl y tar).
async fn descargar() -> Result<(), String> {
    let destino = config::carpeta();
    std::fs::create_dir_all(&destino).map_err(|e| e.to_string())?;
    let zip = destino.join("platform-tools.zip");
    let sistema = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into()).join("System32");
    let correr = |exe: PathBuf, args: Vec<std::ffi::OsString>| async move {
        let mut cmd = tokio::process::Command::new(exe);
        cmd.args(args).kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        match tokio::time::timeout(Duration::from_secs(300), cmd.status()).await {
            Ok(Ok(s)) if s.success() => Ok(()),
            Ok(Ok(s)) => Err(format!("terminó con código {:?}", s.code())),
            Ok(Err(e)) => Err(e.to_string()),
            Err(_) => Err("tardó demasiado".into()),
        }
    };
    correr(sistema.join("curl.exe"), vec!["-L".into(), "--fail".into(), "-s".into(), "-o".into(), zip.clone().into(), URL_HERRAMIENTAS.into()]).await?;
    correr(sistema.join("tar.exe"), vec!["-xf".into(), zip.clone().into(), "-C".into(), destino.clone().into()]).await?;
    let _ = std::fs::remove_file(&zip);
    if carpeta_propia().join(nombre_exe()).is_file() {
        Ok(())
    } else {
        Err("el archivo descargado no contiene adb".into())
    }
}
