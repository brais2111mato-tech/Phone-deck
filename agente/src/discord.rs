//! Discord: botones para silenciar el micro y los cascos, con el estado real (se ponen en rojo).
//!
//! Habla con la app de Discord de este mismo PC por su conexión local (RPC): en Windows una tubería con nombre
//! (\\.\pipe\discord-ipc-0), en Linux un socket. Lo único que sale a internet es un paso: cambiar el permiso que das
//! una vez en Discord por una llave de acceso (https://discord.com/api/oauth2/token). La llave se guarda en el PC.
//!
//! Ojo: Discord deja el micro como estaba si este programa se desconecta (así lo hace Discord con todas las apps).

use crate::config::{ahora, Almacen, TokenDiscord};
use crate::hub::Hub;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::sync::mpsc;

pub enum Orden {
    /// silenciar / activar el micro
    Micro,
    /// ensordecer / volver a oír
    Cascos,
    /// el botón "Conectar con Discord" de la página del PC: pide permiso en Discord
    Permiso,
    /// cambió la configuración (Client ID…): volver a empezar
    Recargar,
}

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
    let _ = std::thread::Builder::new().name("discord".into()).spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build().expect("runtime");
        rt.block_on(bucle(hub, almacen, rx));
    });
}

fn publicar(hub: &Hub, v: Value) {
    let mut m = serde_json::Map::new();
    m.insert("discord".into(), v);
    hub.publicar(m);
}

enum Fin {
    Recargar,
    Cerrado,
    Salir,
}

async fn bucle(hub: Arc<Hub>, almacen: Arc<Almacen>, mut rx: mpsc::UnboundedReceiver<Orden>) {
    let mut pedir = false;
    loop {
        CONECTADO.store(false, Ordering::Relaxed);
        let cfg = almacen.leer().discord;
        if cfg.client_id.trim().is_empty() || cfg.client_secret.trim().is_empty() {
            publicar(&hub, json!({ "estado": "sin-configurar" }));
            loop {
                match rx.recv().await {
                    None => return,
                    Some(Orden::Recargar) => break,
                    Some(Orden::Permiso) => {
                        pedir = true;
                        break;
                    }
                    _ => {}
                }
            }
            continue;
        }
        let Some(tubo) = abrir().await else {
            publicar(&hub, json!({ "estado": "sin-discord" }));
            if esperar(&mut rx, Duration::from_secs(4), &mut pedir).await {
                return;
            }
            continue;
        };
        let r = sesion(tubo, &hub, &almacen, &mut rx, &mut pedir).await;
        CONECTADO.store(false, Ordering::Relaxed);
        match r {
            Ok(Fin::Salir) => return,
            Ok(Fin::Recargar) => {}
            Ok(Fin::Cerrado) => {
                publicar(&hub, json!({ "estado": "sin-discord" }));
                if esperar(&mut rx, Duration::from_secs(2), &mut pedir).await {
                    return;
                }
            }
            Err(e) => {
                eprintln!("[discord] {e}");
                publicar(&hub, json!({ "estado": "error", "mensaje": e }));
                if esperar(&mut rx, Duration::from_secs(10), &mut pedir).await {
                    return;
                }
            }
        }
    }
}

/// Espera un rato (o hasta que cambie la configuración). `true` si el programa se está cerrando.
async fn esperar(rx: &mut mpsc::UnboundedReceiver<Orden>, t: Duration, pedir: &mut bool) -> bool {
    let fin = tokio::time::sleep(t);
    tokio::pin!(fin);
    loop {
        tokio::select! {
            _ = &mut fin => return false,
            o = rx.recv() => match o {
                None => return true,
                Some(Orden::Recargar) => return false,
                Some(Orden::Permiso) => { *pedir = true; return false }
                _ => {}
            }
        }
    }
}

trait TuboT: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> TuboT for T {}
type Tubo = Box<dyn TuboT>;

#[cfg(windows)]
async fn abrir() -> Option<Tubo> {
    for i in 0..10 {
        let nombre = format!(r"\\.\pipe\discord-ipc-{i}");
        if let Ok(c) = tokio::net::windows::named_pipe::ClientOptions::new().open(&nombre) {
            return Some(Box::new(c));
        }
    }
    None
}

#[cfg(not(windows))]
async fn abrir() -> Option<Tubo> {
    use std::path::PathBuf;
    let mut dirs: Vec<PathBuf> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    dirs.push("/tmp".into());
    for d in dirs {
        for sub in ["", "app/com.discordapp.Discord", "snap.discord"] {
            for i in 0..10 {
                if let Ok(s) = tokio::net::UnixStream::connect(d.join(sub).join(format!("discord-ipc-{i}"))).await {
                    return Some(Box::new(s));
                }
            }
        }
    }
    None
}

/// Lee los mensajes de Discord en una tarea aparte (así no se pierde nada a medias si llega una orden).
async fn leer(mut r: ReadHalf<Tubo>, tx: mpsc::UnboundedSender<(u32, Value)>) {
    loop {
        let mut cab = [0u8; 8];
        if r.read_exact(&mut cab).await.is_err() {
            break;
        }
        let op = u32::from_le_bytes([cab[0], cab[1], cab[2], cab[3]]);
        let largo = u32::from_le_bytes([cab[4], cab[5], cab[6], cab[7]]) as usize;
        if largo > 1 << 20 {
            break;
        }
        let mut b = vec![0u8; largo];
        if r.read_exact(&mut b).await.is_err() {
            break;
        }
        if tx.send((op, serde_json::from_slice(&b).unwrap_or(Value::Null))).is_err() {
            break;
        }
    }
}

struct Conexion {
    escritor: WriteHalf<Tubo>,
    frx: mpsc::UnboundedReceiver<(u32, Value)>,
    n: u64,
}

/// Error de Discord a una petición (por ejemplo, "no diste permiso"), distinto de que se corte la conexión.
type Respuesta = Result<Value, String>;

impl Conexion {
    async fn escribir(&mut self, op: u32, v: &Value) -> Result<(), String> {
        let cuerpo = v.to_string();
        let mut b = Vec::with_capacity(8 + cuerpo.len());
        b.extend_from_slice(&op.to_le_bytes());
        b.extend_from_slice(&(cuerpo.len() as u32).to_le_bytes());
        b.extend_from_slice(cuerpo.as_bytes());
        self.escritor.write_all(&b).await.map_err(|_| "se cortó la conexión con Discord".to_string())
    }

    /// Siguiente mensaje (contesta solo a los "ping"). `None` si Discord cerró.
    async fn siguiente(&mut self, t: Duration) -> Result<Option<(u32, Value)>, String> {
        loop {
            match tokio::time::timeout(t, self.frx.recv()).await {
                Err(_) => return Err("Discord no contesta".into()),
                Ok(None) => return Ok(None),
                Ok(Some((3, v))) => self.escribir(4, &v).await?,
                Ok(Some(m)) => return Ok(Some(m)),
            }
        }
    }

    async fn enviar(&mut self, cmd: &str, args: Value, evt: Option<&str>) -> Result<String, String> {
        self.n += 1;
        let nonce = format!("pd-{}", self.n);
        let mut m = json!({ "cmd": cmd, "args": args, "nonce": nonce });
        if let Some(e) = evt {
            m["evt"] = e.into();
        }
        self.escribir(1, &m).await?;
        Ok(nonce)
    }

    /// Manda una orden y espera su respuesta (lo demás que llegue mientras tanto se ignora).
    async fn peticion(&mut self, cmd: &str, args: Value, evt: Option<&str>, t: Duration) -> Result<Respuesta, String> {
        let nonce = self.enviar(cmd, args, evt).await?;
        loop {
            match self.siguiente(t).await? {
                None => return Err("Discord se ha cerrado".into()),
                Some((2, v)) => return Err(motivo_cierre(&v)),
                Some((_, v)) if v["nonce"] == nonce.as_str() => {
                    return Ok(if v["evt"] == "ERROR" {
                        Err(v["data"]["message"].as_str().unwrap_or("error de Discord").to_string())
                    } else {
                        Ok(v["data"].clone())
                    });
                }
                _ => {}
            }
        }
    }

    async fn autenticar(&mut self, acceso: &str) -> Result<bool, String> {
        Ok(self.peticion("AUTHENTICATE", json!({ "access_token": acceso }), None, Duration::from_secs(10)).await?.is_ok())
    }
}

fn motivo_cierre(v: &Value) -> String {
    let m = v["message"].as_str().unwrap_or("");
    if m.to_lowercase().contains("client id") {
        "Discord dice que el Client ID no es válido: cópialo otra vez de su web de desarrolladores.".into()
    } else if m.is_empty() {
        "Discord cerró la conexión".into()
    } else {
        format!("Discord cerró la conexión ({m})")
    }
}

async fn sesion(
    tubo: Tubo,
    hub: &Hub,
    almacen: &Almacen,
    rx: &mut mpsc::UnboundedReceiver<Orden>,
    pedir: &mut bool,
) -> Result<Fin, String> {
    let (lector, escritor) = tokio::io::split(tubo);
    let (ftx, frx) = mpsc::unbounded_channel();
    let lectura = tokio::spawn(leer(lector, ftx));
    struct Parar(tokio::task::JoinHandle<()>);
    impl Drop for Parar {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let _parar = Parar(lectura);
    let mut c = Conexion { escritor, frx, n: 0 };
    let cfg = almacen.leer().discord;

    c.escribir(0, &json!({ "v": 1, "client_id": cfg.client_id.trim() })).await?;
    match c.siguiente(Duration::from_secs(10)).await? {
        None => return Ok(Fin::Cerrado),
        Some((2, v)) => return Err(motivo_cierre(&v)),
        Some((_, v)) if v["evt"] == "READY" => {}
        Some(_) => return Err("Discord contestó algo inesperado".into()),
    }

    // 1) con la llave guardada (renovándola si está a punto de caducar)
    let mut autenticado = false;
    if let Some(mut t) = cfg.token.clone() {
        if t.caduca < ahora() + 86_400 {
            if let Ok(n) = renovar(&cfg, &t).await {
                guardar_token(almacen, &n);
                t = n;
            }
        }
        autenticado = c.autenticar(&t.acceso).await?;
        if !autenticado {
            if let Ok(n) = renovar(&cfg, &t).await {
                guardar_token(almacen, &n);
                autenticado = c.autenticar(&n.acceso).await?;
            }
        }
        if !autenticado {
            almacen.cambiar(|c| c.discord.token = None);
        }
    }

    // 2) si no, pedir permiso en Discord (solo cuando pulsas "Conectar" en la página del PC)
    let mut aviso: Option<String> = None;
    while !autenticado {
        if !*pedir {
            publicar(hub, json!({ "estado": "sin-permiso", "mensaje": aviso }));
            tokio::select! {
                f = c.frx.recv() => match f {
                    None => return Ok(Fin::Cerrado),
                    Some((2, v)) => return Err(motivo_cierre(&v)),
                    Some((3, v)) => c.escribir(4, &v).await?,
                    _ => {}
                },
                o = rx.recv() => match o {
                    None => return Ok(Fin::Salir),
                    Some(Orden::Recargar) => return Ok(Fin::Recargar),
                    Some(Orden::Permiso) => *pedir = true,
                    _ => {}
                }
            }
            continue;
        }
        *pedir = false;
        publicar(hub, json!({ "estado": "esperando-permiso" }));
        let scopes = json!(["rpc", "rpc.voice.read", "rpc.voice.write"]);
        match c.peticion("AUTHORIZE", json!({ "client_id": cfg.client_id.trim(), "scopes": scopes }), None, Duration::from_secs(180)).await {
            Err(e) if e == "Discord no contesta" => aviso = Some("No se aceptó el permiso a tiempo en Discord. Vuelve a intentarlo.".into()),
            Err(e) => return Err(e),
            Ok(Err(e)) => aviso = Some(format!("Discord no dio permiso: {e}")),
            Ok(Ok(d)) => {
                let codigo = d["code"].as_str().unwrap_or("").to_string();
                match canjear(&cfg, codigo).await {
                    Err(e) => aviso = Some(e),
                    Ok(t) => {
                        guardar_token(almacen, &t);
                        autenticado = c.autenticar(&t.acceso).await?;
                        if !autenticado {
                            aviso = Some("Discord no aceptó la llave de acceso.".into());
                        }
                    }
                }
            }
        }
    }

    // 3) conectado: estado real del micro y los cascos, y avisos cuando cambien
    let v = c
        .peticion("GET_VOICE_SETTINGS", json!({}), None, Duration::from_secs(10))
        .await?
        .map_err(|e| format!("Discord no deja leer el micro ({e})"))?;
    let (mut micro, mut cascos) = (v["mute"].as_bool().unwrap_or(false), v["deaf"].as_bool().unwrap_or(false));
    let _ = c.peticion("SUBSCRIBE", json!({}), Some("VOICE_SETTINGS_UPDATE"), Duration::from_secs(10)).await?;
    CONECTADO.store(true, Ordering::Relaxed);
    let pintar = |micro: bool, cascos: bool| publicar(hub, json!({ "estado": "conectado", "micro": micro, "cascos": cascos }));
    pintar(micro, cascos);
    loop {
        tokio::select! {
            f = c.frx.recv() => match f {
                None => return Ok(Fin::Cerrado),
                Some((2, v)) => return Err(motivo_cierre(&v)),
                Some((3, v)) => c.escribir(4, &v).await?,
                Some((_, v)) => {
                    let d = &v["data"];
                    if v["evt"] == "VOICE_SETTINGS_UPDATE" || (v["cmd"] == "SET_VOICE_SETTINGS" && v["evt"].is_null()) {
                        micro = d["mute"].as_bool().unwrap_or(micro);
                        cascos = d["deaf"].as_bool().unwrap_or(cascos);
                        pintar(micro, cascos);
                    } else if v["evt"] == "ERROR" {
                        eprintln!("[discord] {}", d["message"]);
                    }
                }
            },
            o = rx.recv() => match o {
                None => return Ok(Fin::Salir),
                Some(Orden::Recargar) => return Ok(Fin::Recargar),
                Some(Orden::Micro) => { c.enviar("SET_VOICE_SETTINGS", json!({ "mute": !micro }), None).await?; }
                Some(Orden::Cascos) => { c.enviar("SET_VOICE_SETTINGS", json!({ "deaf": !cascos }), None).await?; }
                Some(Orden::Permiso) => {}
            }
        }
    }
}

fn guardar_token(almacen: &Almacen, t: &TokenDiscord) {
    let t = t.clone();
    almacen.cambiar(|c| c.discord.token = Some(t));
}

/// Dirección de la API de Discord (en las pruebas se puede cambiar por un servidor falso).
fn api() -> String {
    let defecto = "https://discord.com/api".to_string();
    if cfg!(debug_assertions) {
        std::env::var("PHONE_DECK_DISCORD_API").unwrap_or(defecto)
    } else {
        defecto
    }
}

/// La dirección de vuelta que hay que añadir en la web de Discord (OAuth2 → Redirects).
pub const REDIRECCION: &str = "http://localhost";

async fn canjear(cfg: &crate::config::Discord, codigo: String) -> Result<TokenDiscord, String> {
    pedir_token(cfg, vec![("grant_type", "authorization_code".into()), ("code", codigo), ("redirect_uri", REDIRECCION.into())]).await
}

async fn renovar(cfg: &crate::config::Discord, t: &TokenDiscord) -> Result<TokenDiscord, String> {
    pedir_token(cfg, vec![("grant_type", "refresh_token".into()), ("refresh_token", t.renovar.clone())]).await
}

async fn pedir_token(cfg: &crate::config::Discord, campos: Vec<(&'static str, String)>) -> Result<TokenDiscord, String> {
    let mut form = vec![("client_id", cfg.client_id.trim().to_string()), ("client_secret", cfg.client_secret.trim().to_string())];
    form.extend(campos);
    tokio::task::spawn_blocking(move || {
        let agente: ureq::Agent =
            ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(15))).build().into();
        let mut r = agente
            .post(format!("{}/oauth2/token", api()))
            .send_form(form.iter().map(|(k, v)| (*k, v.as_str())))
            .map_err(|e| format!("No se pudo hablar con discord.com ({e}). ¿Hay internet en el PC?"))?;
        let v: Value = r.body_mut().read_json().map_err(|_| "discord.com contestó algo raro".to_string())?;
        match v["access_token"].as_str() {
            Some(a) => Ok(TokenDiscord {
                acceso: a.to_string(),
                renovar: v["refresh_token"].as_str().unwrap_or("").to_string(),
                caduca: ahora() + v["expires_in"].as_u64().unwrap_or(604_800),
            }),
            None => {
                let e = v["error_description"].as_str().or(v["error"].as_str()).unwrap_or("error desconocido");
                Err(if e.contains("redirect") {
                    format!("Falta la dirección de vuelta: en la web de Discord, OAuth2 → Redirects, añade {REDIRECCION}")
                } else if e.contains("client") || e.contains("secret") {
                    "Discord no acepta el Client Secret: cópialo otra vez (botón Reset Secret si hace falta).".to_string()
                } else {
                    format!("Discord no aceptó el permiso ({e})")
                })
            }
        }
    })
    .await
    .map_err(|_| "error interno".to_string())?
}
