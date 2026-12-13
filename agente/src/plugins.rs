//! Plugins: tus propios widgets para las tarjetas pequeñas de Inicio.
//!
//! Cada plugin es una carpeta dentro de `plugins` (junto a config.json) con un archivo `plugin.json`:
//!
//! ```json
//! { "nombre": "Mi widget", "icono": "estrella", "comando": "echo 42", "cada": 60 }
//! ```
//!
//! Phone Deck ejecuta `comando` en el PC cada `cada` segundos (solo mientras miras el panel) y enseña lo que escriba.
//! Si escribe JSON, se usan sus campos: `{"valor": "42 %", "detalle": "texto pequeño", "barra": 42}`.
//! Si no, la primera línea es el valor. Los plugins solo se pueden poner en el PC: el móvil no puede añadir ni cambiar
//! ninguno, solo ver lo que muestran.

use crate::hub::Hub;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Deserialize, Clone)]
struct Archivo {
    nombre: String,
    #[serde(default = "estrella")]
    icono: String,
    comando: String,
    #[serde(default = "sesenta")]
    cada: u64,
}

fn estrella() -> String {
    "estrella".into()
}
fn sesenta() -> u64 {
    60
}

#[derive(Clone)]
struct Plugin {
    id: String,
    a: Archivo,
}

static LISTA: OnceLock<Mutex<Vec<Plugin>>> = OnceLock::new();

pub fn carpeta() -> PathBuf {
    crate::config::carpeta().join("plugins")
}

const LEEME: &str = "Plugins de Phone Deck: tus propios widgets para las tarjetas pequeñas de Inicio.

Cada plugin es una carpeta aquí dentro con un archivo plugin.json, por ejemplo:

  {
    \"nombre\": \"Mi widget\",
    \"icono\": \"estrella\",
    \"comando\": \"powershell -NoProfile -Command \\\"(Get-Date).ToString('HH:mm')\\\"\",
    \"cada\": 60
  }

- comando: lo que se ejecuta en el PC (como en la consola cmd). Lo que escriba es lo que sale en el móvil.
  Si escribe JSON se usan sus campos: {\"valor\": \"42 %\", \"detalle\": \"texto pequeño\", \"barra\": 42}
- cada: cada cuántos segundos (mínimo 5). Solo se ejecuta mientras miras el panel.
- icono: uno de los iconos de los botones (estrella, rayo, nube, corazon...).

Después, en la página del PC: Aspecto del panel → Tarjetas de Inicio, y elige tu plugin.
";

/// Lee la carpeta de plugins (se llama al arrancar y con el botón "Volver a leer" de la página del PC).
pub fn cargar() -> Vec<(String, String, Option<String>)> {
    let dir = carpeta();
    let _ = std::fs::create_dir_all(&dir);
    let leeme = dir.join("LEEME.txt");
    if !leeme.exists() {
        let _ = std::fs::write(&leeme, LEEME);
    }
    let mut lista = Vec::new();
    let mut informe = Vec::new();
    if let Ok(entradas) = std::fs::read_dir(&dir) {
        let mut entradas: Vec<_> = entradas.flatten().filter(|e| e.path().is_dir()).collect();
        entradas.sort_by_key(|e| e.file_name());
        for e in entradas.into_iter().take(20) {
            let id: String = e
                .file_name()
                .to_string_lossy()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' })
                .take(30)
                .collect();
            let nombre_carpeta = e.file_name().to_string_lossy().to_string();
            match std::fs::read(e.path().join("plugin.json")).map_err(|_| "falta plugin.json".to_string()).and_then(|b| {
                serde_json::from_slice::<Archivo>(&b).map_err(|err| format!("plugin.json no se entiende: {err}"))
            }) {
                Ok(mut a) => {
                    a.nombre = a.nombre.chars().take(30).collect();
                    a.cada = a.cada.max(5);
                    informe.push((id.clone(), a.nombre.clone(), None));
                    lista.push(Plugin { id, a });
                }
                Err(err) => informe.push((id, nombre_carpeta, Some(err))),
            }
        }
    }
    *LISTA.get_or_init(Default::default).lock().unwrap() = lista;
    informe
}

pub fn iniciar(hub: Arc<Hub>) {
    cargar();
    let _ = std::thread::Builder::new().name("plugins".into()).spawn(move || bucle(hub));
}

fn bucle(hub: Arc<Hub>) {
    let mut cuando: HashMap<String, Instant> = HashMap::new();
    let mut datos: serde_json::Map<String, Value> = serde_json::Map::new();
    let mut publicado = Value::Null;
    loop {
        let lista = LISTA.get_or_init(Default::default).lock().unwrap().clone();
        datos.retain(|id, _| lista.iter().any(|p| &p.id == id));
        if hub.clientes() > 0 {
            for p in &lista {
                if cuando.get(&p.id).is_some_and(|t| t.elapsed() < Duration::from_secs(p.a.cada)) {
                    continue;
                }
                cuando.insert(p.id.clone(), Instant::now());
                let mut v = ejecutar(&p.a.comando);
                v["nombre"] = p.a.nombre.clone().into();
                v["icono"] = p.a.icono.clone().into();
                datos.insert(p.id.clone(), v);
            }
        }
        // la lista sale aunque no se haya ejecutado nada, para que la página del PC sepa qué plugins hay
        for p in &lista {
            datos.entry(p.id.clone()).or_insert_with(|| json!({ "nombre": p.a.nombre, "icono": p.a.icono }));
        }
        let ahora = Value::Object(datos.clone());
        if ahora != publicado {
            let mut m = serde_json::Map::new();
            m.insert("plugins".into(), ahora.clone());
            hub.publicar(m);
            publicado = ahora;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn corto(s: &str, n: usize) -> String {
    s.trim().chars().take(n).collect()
}

/// Ejecuta el comando (sin ventana, 10 s como mucho) y saca valor, detalle y barra de lo que escriba.
fn ejecutar(comando: &str) -> Value {
    let mut c = orden(comando);
    c.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).stdin(std::process::Stdio::null());
    let Ok(mut hijo) = c.spawn() else { return json!({ "error": "no se pudo ejecutar el comando" }) };
    let inicio = Instant::now();
    loop {
        match hijo.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if inicio.elapsed() > Duration::from_secs(10) => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                return json!({ "error": "el comando tarda demasiado" });
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return json!({ "error": "el comando falló" }),
        }
    }
    let mut salida = String::new();
    if let Some(mut o) = hijo.stdout.take() {
        use std::io::Read;
        let _ = o.by_ref().take(8192).read_to_string(&mut salida);
    }
    match serde_json::from_str::<Value>(salida.trim()) {
        Ok(Value::Object(o)) => {
            let texto = |k: &str| match &o.get(k) {
                Some(Value::String(s)) => Some(corto(s, 40)),
                Some(Value::Number(n)) => Some(n.to_string()),
                _ => None,
            };
            json!({ "valor": texto("valor"), "detalle": texto("detalle"),
                    "barra": o.get("barra").and_then(|b| b.as_f64()).map(|b| b.clamp(0.0, 100.0)) })
        }
        _ => json!({ "valor": corto(salida.lines().next().unwrap_or(""), 40) }),
    }
}

#[cfg(windows)]
fn orden(comando: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("cmd");
    c.arg("/C").raw_arg(comando).creation_flags(0x0800_0000);
    c
}

#[cfg(not(windows))]
fn orden(comando: &str) -> std::process::Command {
    let mut c = std::process::Command::new("sh");
    c.arg("-c").arg(comando);
    c
}
