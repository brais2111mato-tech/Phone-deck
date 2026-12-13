//! Música: lo que suena en el PC (Spotify o cualquier reproductor) y sus mandos, más el volumen del sistema.
//!
//! En Windows se lee de los "controles multimedia del sistema" (los mismos que salen al subir el volumen con el teclado),
//! así que vale para Spotify, el navegador, el reproductor de Windows… sin cuentas ni contraseñas.
//! Todo pasa en un hilo propio: preguntarle a Windows puede tardar unos milisegundos y así nunca frena los datos.
//!
//! Claves que se publican: `musica` (canción, estado, posición…, o `null` si no suena nada) y `volumen`.

use crate::hub::Hub;
use serde_json::{json, Map, Value};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};

pub enum Orden {
    Alternar,
    Siguiente,
    Anterior,
    /// ir a este punto de la canción (milisegundos)
    Posicion(u64),
    Aleatorio(bool),
    /// "no", "una" o "todas"
    Repetir(&'static str),
    /// 0-100
    Volumen(u8),
    Silencio(bool),
    // avisos internos (de Windows al hilo de la música)
    #[allow(dead_code)]
    CambioSesion,
    #[allow(dead_code)]
    CambioCancion,
    #[allow(dead_code)]
    CambioEstado,
}

struct Musica {
    tx: Sender<Orden>,
    /// (id, bytes, tipo) de la carátula actual
    caratula: Mutex<Option<(String, Arc<Vec<u8>>, String)>>,
}

static MUSICA: OnceLock<Musica> = OnceLock::new();

/// Arranca el hilo de la música. Sin reproductor ni sistema compatible, simplemente no publica nada.
pub fn iniciar(hub: Arc<Hub>) {
    let (tx, rx) = mpsc::channel();
    if MUSICA.set(Musica { tx: tx.clone(), caratula: Mutex::new(None) }).is_err() {
        return;
    }
    let _ = std::thread::Builder::new().name("musica".into()).spawn(move || ejecutar(hub, tx, rx));
}

#[cfg(windows)]
fn ejecutar(hub: Arc<Hub>, tx: Sender<Orden>, rx: Receiver<Orden>) {
    crate::musica_windows::ejecutar(hub, tx, rx);
}

#[cfg(not(windows))]
fn ejecutar(hub: Arc<Hub>, _tx: Sender<Orden>, rx: Receiver<Orden>) {
    // En Linux solo hay un reproductor de mentira, para probar el panel (PHONE_DECK_MUSICA_FALSA=1).
    if std::env::var_os("PHONE_DECK_MUSICA_FALSA").is_some() {
        falsa(hub, rx);
    }
}

/// Manda una orden al hilo de la música (desde el panel del móvil).
pub fn mandar(o: Orden) {
    if let Some(m) = MUSICA.get() {
        let _ = m.tx.send(o);
    }
}

/// Convierte un mensaje del panel ({"t":"musica","a":"siguiente",...}) en una orden.
pub fn orden_de(v: &Value) -> Option<Orden> {
    Some(match v.get("a")?.as_str()? {
        "alternar" => Orden::Alternar,
        "siguiente" => Orden::Siguiente,
        "anterior" => Orden::Anterior,
        "posicion" => Orden::Posicion(v.get("ms")?.as_u64()?.min(24 * 3600 * 1000)),
        "aleatorio" => Orden::Aleatorio(v.get("si")?.as_bool()?),
        "repetir" => Orden::Repetir(match v.get("modo")?.as_str()? {
            "una" => "una",
            "todas" => "todas",
            _ => "no",
        }),
        "volumen" => Orden::Volumen(v.get("nivel")?.as_u64()?.min(100) as u8),
        "silencio" => Orden::Silencio(v.get("si")?.as_bool()?),
        _ => return None,
    })
}

/// La carátula, si `id` es la actual: (bytes, tipo).
pub fn caratula(id: &str) -> Option<(Arc<Vec<u8>>, String)> {
    let g = MUSICA.get()?.caratula.lock().unwrap();
    let (actual, b, tipo) = g.as_ref()?;
    (actual == id).then(|| (b.clone(), tipo.clone()))
}

/// Guarda una carátula nueva y devuelve su id (sale de su contenido: la misma imagen, el mismo id).
pub fn guardar_caratula(bytes: Vec<u8>, tipo: &str) -> Option<String> {
    let m = MUSICA.get()?;
    let id = crate::config::hex(&<sha2::Sha256 as sha2::Digest>::digest(&bytes)[..8]);
    let tipo = if tipo.starts_with("image/") && tipo.len() < 40 { tipo.to_string() } else { "image/jpeg".into() };
    *m.caratula.lock().unwrap() = Some((id.clone(), Arc::new(bytes), tipo));
    Some(id)
}

/// Lo que suena ahora.
#[derive(Default, Clone, PartialEq)]
pub struct Cancion {
    pub app: String,
    pub titulo: String,
    pub artista: String,
    pub album: String,
    pub sonando: bool,
    /// posición en el instante `marca` (hora del PC en ms desde 1970)
    pub pos_ms: u64,
    pub marca_ms: u64,
    pub dur_ms: u64,
    pub caratula: Option<String>,
    pub puede_anterior: bool,
    pub puede_siguiente: bool,
    pub puede_alternar: bool,
    pub puede_posicion: bool,
    pub puede_aleatorio: bool,
    pub puede_repetir: bool,
    pub aleatorio: Option<bool>,
    pub repetir: Option<&'static str>,
}

pub fn publicar_cancion(hub: &Hub, c: Option<&Cancion>) {
    let v = match c {
        None => Value::Null,
        Some(c) => json!({
            "app": c.app, "titulo": c.titulo, "artista": c.artista, "album": c.album,
            "sonando": c.sonando, "posMs": c.pos_ms, "marcaMs": c.marca_ms, "durMs": c.dur_ms,
            "caratula": c.caratula,
            "puede": { "anterior": c.puede_anterior, "siguiente": c.puede_siguiente, "alternar": c.puede_alternar,
                       "posicion": c.puede_posicion, "aleatorio": c.puede_aleatorio, "repetir": c.puede_repetir },
            "aleatorio": c.aleatorio, "repetir": c.repetir,
        }),
    };
    let mut m = Map::new();
    m.insert("musica".into(), v);
    hub.publicar(m);
}

pub fn publicar_volumen(hub: &Hub, nivel: u8, silencio: bool) {
    let mut m = Map::new();
    m.insert("volumen".into(), json!({ "nivel": nivel, "silencio": silencio }));
    hub.publicar(m);
}

pub fn ahora_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// "Spotify.exe", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Chrome"… → un nombre para enseñar.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn nombre_app(id: &str) -> String {
    let n = id.to_ascii_lowercase();
    for (clave, nombre) in [
        ("spotify", "Spotify"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("firefox", "Firefox"),
        ("opera", "Opera"),
        ("brave", "Brave"),
        ("zunemusic", "Reproductor multimedia"),
        ("media.player", "Reproductor multimedia"),
        ("vlc", "VLC"),
        ("itunes", "iTunes"),
        ("applemusic", "Apple Music"),
        ("tidal", "TIDAL"),
        ("deezer", "Deezer"),
        ("youtube", "YouTube Music"),
        ("discord", "Discord"),
    ] {
        if n.contains(clave) {
            return nombre.into();
        }
    }
    let base = id.rsplit(['\\', '/', '!']).next().unwrap_or(id);
    base.trim_end_matches(".exe").trim_end_matches(".EXE").chars().take(30).collect()
}

/// Reproductor de mentira para probar el panel sin Windows.
#[cfg(not(windows))]
fn falsa(hub: Arc<Hub>, rx: Receiver<Orden>) {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::Duration;
    let lista = [("Luces de la ciudad", "Nova Costa", "Noches", 214_000u64, 0usize), ("Marea alta", "Los Faros", "Orilla", 187_000, 2)];
    let mut pista = 0usize;
    let (mut nivel, mut silencio) = (42u8, false);
    let mut c = Cancion { app: "Spotify".into(), sonando: true, ..Default::default() };
    let poner = |c: &mut Cancion, i: usize| {
        let (t, a, al, d, f) = lista[i];
        c.titulo = t.into();
        c.artista = a.into();
        c.album = al.into();
        c.dur_ms = d;
        c.pos_ms = 0;
        c.marca_ms = ahora_ms();
        c.caratula = guardar_caratula(crate::recursos::FONDOS[f].2.to_vec(), "image/jpeg");
        (c.puede_anterior, c.puede_siguiente, c.puede_alternar, c.puede_posicion, c.puede_aleatorio, c.puede_repetir) = (true, true, true, true, true, true);
        c.aleatorio.get_or_insert(false);
        c.repetir.get_or_insert("no");
    };
    poner(&mut c, 0);
    let pos = |c: &Cancion| if c.sonando { (c.pos_ms + ahora_ms() - c.marca_ms).min(c.dur_ms) } else { c.pos_ms };
    publicar_cancion(&hub, Some(&c));
    publicar_volumen(&hub, nivel, silencio);
    loop {
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(o) => {
                let p = pos(&c);
                match o {
                    Orden::Alternar => {
                        c.sonando = !c.sonando;
                        c.pos_ms = p;
                        c.marca_ms = ahora_ms();
                    }
                    Orden::Siguiente => {
                        pista = (pista + 1) % lista.len();
                        poner(&mut c, pista);
                    }
                    Orden::Anterior => {
                        if p > 3000 {
                            c.pos_ms = 0;
                            c.marca_ms = ahora_ms();
                        } else {
                            pista = (pista + lista.len() - 1) % lista.len();
                            poner(&mut c, pista);
                        }
                    }
                    Orden::Posicion(ms) => {
                        c.pos_ms = ms.min(c.dur_ms);
                        c.marca_ms = ahora_ms();
                    }
                    Orden::Aleatorio(s) => c.aleatorio = Some(s),
                    Orden::Repetir(m) => c.repetir = Some(m),
                    Orden::Volumen(v) => nivel = v,
                    Orden::Silencio(s) => silencio = s,
                    _ => {}
                }
                publicar_cancion(&hub, Some(&c));
                publicar_volumen(&hub, nivel, silencio);
            }
            Err(RecvTimeoutError::Timeout) => {
                if c.sonando && pos(&c) >= c.dur_ms {
                    pista = (pista + 1) % lista.len();
                    poner(&mut c, pista);
                    publicar_cancion(&hub, Some(&c));
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// "C:\...\Spotify.exe" o "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify" → "spotify": para emparejar la app que suena
/// con su proceso de sonido.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn clave_app(id: &str) -> String {
    let id = id.rsplit('!').next().unwrap_or(id);
    let nombre = id.rsplit(['\\', '/']).next().unwrap_or(id).to_lowercase();
    nombre.strip_suffix(".exe").unwrap_or(&nombre).to_string()
}


#[cfg(test)]
mod pruebas {
    use super::clave_app;
    #[test]
    fn apps() {
        assert_eq!(clave_app(r"C:\Users\yo\AppData\Roaming\Spotify\Spotify.exe"), "spotify");
        assert_eq!(clave_app("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "spotify");
        assert_eq!(clave_app("Spotify.exe"), "spotify");
        assert_eq!(clave_app("Chrome"), "chrome");
        assert_eq!(clave_app("MSEdge"), "msedge");
    }
}
