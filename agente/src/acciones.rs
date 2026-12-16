//! Los botones del panel (tipo Stream Deck) y lo que hace cada uno en el PC.
//!
//! El móvil solo dice "he pulsado el botón X": lo que hace cada botón (qué programa abre, qué orden ejecuta…) se guarda
//! en el PC y solo se puede cambiar desde la página del PC. Así, aunque alguien tuviera el móvil, no podría inventarse
//! una orden nueva.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Boton {
    pub id: String,
    pub nombre: String,
    pub icono: String,
    pub color: String,
    pub accion: Accion,
    /// La carpeta (otro botón con la acción «carpeta») dentro de la que va este botón. Sin ella, va en la página principal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carpeta: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "tipo", rename_all = "camelCase")]
pub enum Accion {
    /// abrir un programa, archivo o carpeta (o una dirección como ms-settings:)
    Abrir {
        ruta: String,
        #[serde(default)]
        args: String,
    },
    Web {
        url: String,
    },
    /// una app del menú Inicio (Spotify, Minecraft, Steam…), por su identificador de Windows (lo da /api/apps)
    App {
        id: String,
        #[serde(default)]
        nombre: String,
    },
    /// combinación de teclas, p. ej. "Ctrl+Shift+M"
    Atajo {
        teclas: String,
    },
    /// play, siguiente, anterior, subir, bajar, silencio
    Multimedia {
        tecla: String,
    },
    /// recorte (Win+Shift+S) o pantalla (Win+ImprPant, se guarda en Imágenes)
    Captura {
        modo: String,
    },
    Bloquear,
    /// una orden de la consola de Windows (cmd), sin ventana
    Comando {
        linea: String,
    },
    /// micro (silenciar el micrófono) o cascos (ensordecer)
    Discord {
        que: String,
    },
    /// grabar, emitir, pausa (de la grabación) o escena (cambiar a `escena`)
    Obs {
        que: String,
        #[serde(default)]
        escena: String,
    },
    /// cambiar la salida de sonido: pasa a la siguiente de la lista (vacía: a la siguiente de todas)
    Salida {
        #[serde(default)]
        salidas: Vec<SalidaBoton>,
    },
    /// abre en el móvil los botones que van dentro de ella (en el PC no hace nada)
    Carpeta,
    /// convierte el móvil en un trackpad para mover el ratón del PC (en el PC, el botón en sí no hace nada)
    Trackpad,
    Nada,
}

/// Una salida de sonido en un botón «Cambiar salida», con el nombre y el dibujo que quieras.
#[derive(Serialize, Deserialize, Clone)]
pub struct SalidaBoton {
    pub id: String,
    pub nombre: String,
    pub icono: String,
}

impl Accion {
    /// Qué estado enciende el botón en el móvil (p. ej. rojo con el micro silenciado). Solo esto sale hacia el móvil.
    pub fn luz(&self) -> Option<String> {
        match self {
            Accion::Discord { que } => Some(format!("discord:{que}")),
            Accion::Obs { que, escena } if que == "escena" => Some(format!("obs:escena:{escena}")),
            Accion::Obs { que, .. } => Some(format!("obs:{que}")),
            Accion::Salida { .. } => Some("salida".into()),
            _ => None,
        }
    }
}

pub const MULTIMEDIA: &[&str] = &["play", "siguiente", "anterior", "subir", "bajar", "silencio"];

/// Botones con los que empieza el panel: pocos y de los que se usan siempre (se pueden cambiar todos en el PC).
pub fn de_serie() -> Vec<Boton> {
    let b = |id: &str, nombre: &str, icono: &str, color: &str, accion: Accion| Boton {
        id: id.into(),
        nombre: nombre.into(),
        icono: icono.into(),
        color: color.into(),
        accion,
        carpeta: None,
    };
    vec![
        b("d1", "Micro", "microfono", "#5865f2", Accion::Discord { que: "micro".into() }),
        b("d2", "Cascos", "cascos", "#5865f2", Accion::Discord { que: "cascos".into() }),
        b("d3", "Silenciar PC", "silencio", "#ec4899", Accion::Multimedia { tecla: "silencio".into() }),
        b("d4", "Captura", "recorte", "#4f8cff", Accion::Captura { modo: "recorte".into() }),
        b("d5", "Bloquear", "candado", "#64748b", Accion::Bloquear),
    ]
}

/// Los 12 de ejemplo de la primera versión: solo para quitarlos al actualizar (los que hayas cambiado se quedan).
pub fn ejemplos_antiguos() -> Vec<Boton> {
    let b = |id: &str, nombre: &str, icono: &str, color: &str, accion: Accion| Boton {
        id: id.into(),
        nombre: nombre.into(),
        icono: icono.into(),
        color: color.into(),
        accion,
        carpeta: None,
    };
    let abrir = |r: &str| Accion::Abrir { ruta: r.into(), args: String::new() };
    vec![
        b("b1", "Captura", "recorte", "#4f8cff", Accion::Captura { modo: "recorte".into() }),
        b("b2", "Bloquear", "candado", "#64748b", Accion::Bloquear),
        b("b3", "Explorador", "carpeta", "#eab308", abrir("explorer.exe")),
        b("b4", "Calculadora", "calculadora", "#f97316", abrir("calc.exe")),
        b("b5", "YouTube", "video", "#ef4444", Accion::Web { url: "https://www.youtube.com".into() }),
        b("b6", "Ajustes", "engranaje", "#8b5cf6", abrir("ms-settings:")),
        b("b7", "Bajar volumen", "volumen-menos", "#14b8a6", Accion::Multimedia { tecla: "bajar".into() }),
        b("b8", "Subir volumen", "volumen-mas", "#14b8a6", Accion::Multimedia { tecla: "subir".into() }),
        b("b9", "Silenciar", "silencio", "#ec4899", Accion::Multimedia { tecla: "silencio".into() }),
        b("b10", "Administrador", "actividad", "#22c55e", Accion::Atajo { teclas: "Ctrl+Shift+Esc".into() }),
        b("b11", "Escritorio", "escritorio", "#06b6d4", Accion::Atajo { teclas: "Win+D".into() }),
        b("b12", "Bloc de notas", "documento", "#94a3b8", abrir("notepad.exe")),
    ]
}

/// Comprueba un botón que llega de la página del PC. Devuelve el motivo si no vale.
pub fn validar(b: &Boton) -> Result<(), String> {
    let corto = |s: &str, n: usize| s.chars().count() <= n;
    if b.id.is_empty() || !corto(&b.id, 40) || !b.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("id no válido".into());
    }
    if !corto(&b.nombre, 40) {
        return Err(format!("«{}»: el nombre es demasiado largo", b.nombre));
    }
    if !icono_valido(&b.icono) {
        return Err("icono no válido".into());
    }
    if b.color.len() != 7 || !b.color.starts_with('#') || !b.color[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("color no válido".into());
    }
    match &b.accion {
        Accion::Abrir { ruta, args } if ruta.trim().is_empty() || !corto(ruta, 500) || !corto(args, 1000) => {
            Err(format!("«{}»: falta qué abrir", b.nombre))
        }
        Accion::Web { url } if !(url.starts_with("https://") || url.starts_with("http://")) || !corto(url, 2000) => {
            Err(format!("«{}»: la dirección web tiene que empezar por https://", b.nombre))
        }
        Accion::App { id, nombre } if id.trim().is_empty() || !corto(id, 400) || !corto(nombre, 100) || id.chars().any(|c| c == '"' || c.is_control()) => {
            Err(format!("«{}»: elige qué app abrir", b.nombre))
        }
        Accion::Atajo { teclas } if teclas_de(teclas).is_none() => Err(format!("«{}»: no entiendo el atajo «{teclas}»", b.nombre)),
        Accion::Multimedia { tecla } if !MULTIMEDIA.contains(&tecla.as_str()) => Err("tecla multimedia no válida".into()),
        Accion::Captura { modo } if modo != "recorte" && modo != "pantalla" => Err("modo de captura no válido".into()),
        Accion::Comando { linea } if linea.trim().is_empty() || !corto(linea, 2000) => Err(format!("«{}»: falta la orden", b.nombre)),
        Accion::Discord { que } if que != "micro" && que != "cascos" => Err("acción de Discord no válida".into()),
        Accion::Obs { que, .. } if !crate::obs::QUE.contains(&que.as_str()) => Err("acción de OBS no válida".into()),
        Accion::Obs { que, escena } if que == "escena" && (escena.trim().is_empty() || !corto(escena, 200)) => {
            Err(format!("«{}»: elige a qué escena cambiar", b.nombre))
        }
        Accion::Salida { salidas } if salidas.len() > 8 => Err(format!("«{}»: como mucho 8 salidas", b.nombre)),
        Accion::Salida { salidas }
            if salidas.iter().any(|x| x.id.is_empty() || !corto(&x.id, 200) || !corto(&x.nombre, 40) || !icono_valido(&x.icono)) =>
        {
            Err(format!("«{}»: alguna salida no vale", b.nombre))
        }
        _ => Ok(()),
    }
}

fn icono_valido(i: &str) -> bool {
    !i.is_empty() && i.chars().count() <= 30 && i.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// "Ctrl+Shift+Esc" → códigos de tecla de Windows (los modificadores primero). `None` si algo no se entiende.
pub fn teclas_de(texto: &str) -> Option<Vec<u16>> {
    let mut v = Vec::new();
    for parte in texto.split('+').map(|p| p.trim()) {
        let p = parte.to_lowercase();
        let codigo: u16 = match p.as_str() {
            "ctrl" | "control" | "ctl" => 0x11,
            "shift" | "mayús" | "mayus" | "mayúsculas" => 0x10,
            "alt" => 0x12,
            "altgr" => 0xA5,
            "win" | "windows" | "super" => 0x5B,
            "enter" | "intro" => 0x0D,
            "esc" | "escape" => 0x1B,
            "tab" => 0x09,
            "espacio" | "space" => 0x20,
            "retroceso" | "backspace" => 0x08,
            "supr" | "suprimir" | "delete" | "del" => 0x2E,
            "insert" | "ins" => 0x2D,
            "inicio" | "home" => 0x24,
            "fin" | "end" => 0x23,
            "repág" | "repag" | "pageup" | "pgup" => 0x21,
            "avpág" | "avpag" | "pagedown" | "pgdn" => 0x22,
            "arriba" | "up" => 0x26,
            "abajo" | "down" => 0x28,
            "izquierda" | "left" => 0x25,
            "derecha" | "right" => 0x27,
            "imprpant" | "printscreen" | "prtsc" | "impr" => 0x2C,
            "pausa" | "pause" => 0x13,
            _ if p.len() == 1 && p.chars().next()?.is_ascii_alphanumeric() => p.to_ascii_uppercase().as_bytes()[0] as u16,
            _ if p.starts_with('f') && p.len() <= 3 => {
                let n: u16 = p[1..].parse().ok()?;
                if !(1..=24).contains(&n) {
                    return None;
                }
                0x6F + n
            }
            _ => return None,
        };
        v.push(codigo);
    }
    (!v.is_empty() && v.len() <= 5).then_some(v)
}

/// Hace lo que dice el botón. Se llama desde un hilo aparte (abrir un programa puede tardar un poco).
pub fn ejecutar(a: &Accion) -> Result<(), String> {
    match a {
        Accion::Discord { que } => {
            if !crate::discord::conectado() {
                return Err("Discord no está conectado (míralo en la página del PC)".into());
            }
            crate::discord::mandar(if que == "cascos" { crate::discord::Orden::Cascos } else { crate::discord::Orden::Micro });
            Ok(())
        }
        Accion::Obs { que, escena } => {
            if !crate::obs::conectado() {
                return Err("OBS no está abierto o no está conectado".into());
            }
            use crate::obs::Orden;
            crate::obs::mandar(match que.as_str() {
                "grabar" => Orden::Grabar,
                "emitir" => Orden::Emitir,
                "pausa" => Orden::Pausa,
                _ => Orden::Escena(escena.clone()),
            });
            Ok(())
        }
        Accion::Salida { salidas } => {
            crate::mezcla::mandar(crate::mezcla::Orden::SiguienteSalida(salidas.iter().map(|x| x.id.clone()).collect()));
            Ok(())
        }
        Accion::Carpeta | Accion::Trackpad => Ok(()),
        _ => sistema::ejecutar(a),
    }
}

#[cfg(windows)]
mod sistema {
    use super::{teclas_de, Accion};
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Shutdown::LockWorkStation;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn ancho(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn abrir(que: &str, args: &str) -> Result<(), String> {
        let (verbo, q, a) = (ancho("open"), ancho(que), ancho(args));
        let r = unsafe {
            ShellExecuteW(std::ptr::null_mut(), verbo.as_ptr(), q.as_ptr(), if args.is_empty() { std::ptr::null() } else { a.as_ptr() }, std::ptr::null(), SW_SHOWNORMAL)
        };
        if r as isize > 32 { Ok(()) } else { Err(format!("Windows no ha podido abrir «{que}»")) }
    }

    /// Teclas que Windows trata como "extendidas" (flechas, Insert, Supr, multimedia…)
    fn extendida(vk: u16) -> bool {
        matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0xA5 | 0xAD..=0xB3)
    }

    fn pulsar(teclas: &[u16]) -> Result<(), String> {
        let ev = |vk: u16, soltar: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: (if soltar { KEYEVENTF_KEYUP } else { 0 }) | (if extendida(vk) { KEYEVENTF_EXTENDEDKEY } else { 0 }),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        // se pulsan en orden y se sueltan al revés, como harías con los dedos
        let mut v: Vec<INPUT> = teclas.iter().map(|&k| ev(k, false)).collect();
        v.extend(teclas.iter().rev().map(|&k| ev(k, true)));
        let n = unsafe { SendInput(v.len() as u32, v.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
        if n as usize == v.len() { Ok(()) } else { Err("Windows no ha dejado pulsar las teclas (¿hay una ventana de administrador delante?)".into()) }
    }

    pub fn ejecutar(a: &Accion) -> Result<(), String> {
        match a {
            Accion::Abrir { ruta, args } => abrir(ruta, args),
            Accion::Web { url } => abrir(url, ""),
            // así abre Windows las apps del menú Inicio, sean de la Tienda o normales
            Accion::App { id, nombre } => abrir("explorer.exe", &format!("shell:AppsFolder\\{id}"))
                .map_err(|_| format!("No se ha podido abrir {}", if nombre.is_empty() { "la app" } else { nombre })),
            Accion::Atajo { teclas } => pulsar(&teclas_de(teclas).ok_or("atajo no válido")?),
            Accion::Multimedia { tecla } => pulsar(&[match tecla.as_str() {
                "play" => 0xB3,
                "siguiente" => 0xB0,
                "anterior" => 0xB1,
                "subir" => 0xAF,
                "bajar" => 0xAE,
                _ => 0xAD,
            }]),
            Accion::Captura { modo } => pulsar(if modo == "pantalla" { &[0x5B, 0x2C] } else { &[0x5B, 0x10, 0x53] }),
            Accion::Bloquear => {
                if unsafe { LockWorkStation() } != 0 { Ok(()) } else { Err("no se ha podido bloquear".into()) }
            }
            Accion::Comando { linea } => std::process::Command::new("cmd")
                .arg("/C")
                .raw_arg(linea)
                .creation_flags(0x0800_0000) // sin ventana de consola
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("no se ha podido ejecutar la orden: {e}")),
            _ => Ok(()),
        }
    }
}

#[cfg(not(windows))]
mod sistema {
    use super::Accion;
    /// Fuera de Windows (pruebas) solo se apunta qué se habría hecho.
    pub fn ejecutar(a: &Accion) -> Result<(), String> {
        println!("[botón] {}", serde_json::to_string(a).unwrap_or_default());
        Ok(())
    }
}

/// Lo que manda el trackpad del móvil.
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Raton {
    Mover(i32, i32),
    /// puntos con la hora del móvil (ms) y cuánto se mueve: [hora, x, y, hora, x, y…]
    Puntos(Vec<f64>),
    /// rueda: vertical y horizontal (120 = un «clic» de rueda)
    Rueda(i32, i32),
    Clic { derecho: bool },
    /// pulsar o soltar el botón izquierdo (para arrastrar)
    Izquierdo(bool),
}

impl Raton {
    pub fn de(v: &serde_json::Value) -> Option<Raton> {
        let n = |k: &str| v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0).clamp(-4000.0, 4000.0).round() as i32;
        Some(match v.get("t")?.as_str()? {
            "raton" => Raton::Mover(n("x"), n("y")),
            "mov" => Raton::Puntos(v.get("m")?.as_array()?.iter().take(180).map(|x| x.as_f64().unwrap_or(0.0)).collect()),
            "rueda" => Raton::Rueda(n("y"), n("x")),
            "clic" => Raton::Clic { derecho: v.get("b").and_then(|x| x.as_str()) == Some("der") },
            "arrastre" => Raton::Izquierdo(v.get("on").and_then(|x| x.as_bool()).unwrap_or(false)),
            _ => return None,
        })
    }
}

#[cfg(windows)]
pub fn raton(r: Raton) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let ev = |dx: i32, dy: i32, datos: i32, flags: u32| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: datos as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    };
    let v: Vec<INPUT> = match r {
        Raton::Mover(x, y) => return suave::mover(x, y),
        Raton::Puntos(p) => return suave::puntos(p),
        Raton::Rueda(y, x) => {
            let mut v = Vec::new();
            if y != 0 { v.push(ev(0, 0, y, MOUSEEVENTF_WHEEL)) }
            if x != 0 { v.push(ev(0, 0, x, MOUSEEVENTF_HWHEEL)) }
            v
        }
        Raton::Clic { derecho: false } => vec![ev(0, 0, 0, MOUSEEVENTF_LEFTDOWN), ev(0, 0, 0, MOUSEEVENTF_LEFTUP)],
        Raton::Clic { derecho: true } => vec![ev(0, 0, 0, MOUSEEVENTF_RIGHTDOWN), ev(0, 0, 0, MOUSEEVENTF_RIGHTUP)],
        Raton::Izquierdo(abajo) => vec![ev(0, 0, 0, if abajo { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP })],
    };
    if !v.is_empty() {
        unsafe { SendInput(v.len() as u32, v.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    }
}

/// El Wi-Fi del móvil entrega los puntos a golpes (varios juntos, luego nada). Cada punto trae la hora a la que
/// lo tocó el dedo, así que aquí se reproducen al mismo ritmo, con un pequeño colchón (unos 20 ms) para que los que
/// llegan tarde aún estén a tiempo. Resultado: el puntero se mueve como el dedo, sin cachos. Sin movimiento, el hilo duerme.
#[cfg(windows)]
mod suave {
    use std::collections::VecDeque;
    use std::sync::{Condvar, Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

    const COLCHON: f64 = 20.0; // ms

    struct Cola {
        puntos: VecDeque<(Instant, f64, f64)>,
        /// diferencia más pequeña vista entre la hora del PC y la del móvil (lo que tarda el Wi-Fi en su mejor momento)
        desfase: Option<f64>,
        ultimo: Instant,
        resto: (f64, f64),
    }
    static COLA: OnceLock<(Mutex<Cola>, Condvar)> = OnceLock::new();
    static ORIGEN: OnceLock<Instant> = OnceLock::new();

    fn cola() -> &'static (Mutex<Cola>, Condvar) {
        COLA.get_or_init(|| {
            std::thread::spawn(bucle);
            (Mutex::new(Cola { puntos: VecDeque::new(), desfase: None, ultimo: Instant::now(), resto: (0.0, 0.0) }), Condvar::new())
        })
    }

    pub fn mover(x: i32, y: i32) {
        let (m, c) = cola();
        m.lock().unwrap().puntos.push_back((Instant::now(), x as f64, y as f64));
        c.notify_one();
    }

    pub fn puntos(p: Vec<f64>) {
        let origen = *ORIGEN.get_or_init(Instant::now);
        let ahora = Instant::now();
        let pc = ahora.duration_since(origen).as_secs_f64() * 1000.0;
        let (m, c) = cola();
        let mut q = m.lock().unwrap();
        // tras un rato quieto (dedo levantado), se vuelve a medir el retraso desde cero
        if ahora.duration_since(q.ultimo) > Duration::from_millis(300) { q.desfase = None; }
        q.ultimo = ahora;
        for t in p.chunks_exact(3) {
            let retraso = pc - t[0];
            let d = match q.desfase {
                Some(d) if retraso >= d => d + (retraso - d).min(0.0), // llegó más tarde que lo mejor: se mantiene
                _ => retraso, // primera vez o el Wi-Fi va más rápido que antes
            };
            q.desfase = Some(d);
            let cuando = t[0] + d + COLCHON; // en la hora del PC
            let instante = origen + Duration::from_secs_f64(cuando.max(0.0) / 1000.0);
            q.puntos.push_back((instante.max(ahora), t[1], t[2]));
        }
        c.notify_one();
    }

    fn bucle() {
        let (m, c) = loop {
            if let Some(x) = COLA.get() { break x }
            std::thread::yield_now();
        };
        loop {
            let (dx, dy, siguiente) = {
                let mut q = m.lock().unwrap();
                while q.puntos.is_empty() { q = c.wait(q).unwrap(); }
                let ahora = Instant::now();
                let (mut x, mut y) = q.resto;
                while let Some(&(t, px, py)) = q.puntos.front() {
                    if t > ahora { break }
                    x += px;
                    y += py;
                    q.puntos.pop_front();
                }
                let (dx, dy) = (x.trunc(), y.trunc());
                q.resto = (x - dx, y - dy);
                (dx as i32, dy as i32, q.puntos.front().map(|p| p.0))
            };
            if dx != 0 || dy != 0 {
                let i = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: 0, dwFlags: MOUSEEVENTF_MOVE, time: 0, dwExtraInfo: 0 } } };
                unsafe { SendInput(1, &i, std::mem::size_of::<INPUT>() as i32) };
            }
            // se espera justo hasta el siguiente punto (como mucho 2 ms, para no pasarse)
            if let Some(t) = siguiente {
                let falta = t.saturating_duration_since(Instant::now());
                std::thread::sleep(falta.min(Duration::from_millis(2)).max(Duration::from_micros(500)));
            }
        }
    }
}

#[cfg(not(windows))]
pub fn raton(r: Raton) {
    if let Raton::Clic { derecho } = r { println!("[ratón] clic {}", if derecho { "derecho" } else { "izquierdo" }) }
}

#[cfg(test)]
mod pruebas {
    use super::teclas_de;
    #[test]
    fn atajos() {
        assert_eq!(teclas_de("Ctrl+Shift+Esc"), Some(vec![0x11, 0x10, 0x1B]));
        assert_eq!(teclas_de("win + d"), Some(vec![0x5B, 0x44]));
        assert_eq!(teclas_de("Alt+F4"), Some(vec![0x12, 0x73]));
        assert_eq!(teclas_de("Ctrl+F25"), None);
        assert_eq!(teclas_de("Ctrl+Cosa"), None);
        assert_eq!(teclas_de(""), None);
    }
}

/// Las apps del menú Inicio de Windows (nombre e identificador), para elegir en la página del PC qué abre un botón.
/// Se le pregunta a Windows con PowerShell (Get-StartApps) y se guarda 10 minutos.
pub fn apps() -> Vec<(String, String)> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static CACHE: Mutex<Option<(Instant, Vec<(String, String)>)>> = Mutex::new(None);
    if let Some((t, v)) = CACHE.lock().unwrap().as_ref() {
        if t.elapsed() < Duration::from_secs(600) {
            return v.clone();
        }
    }
    let v = leer_apps();
    if !v.is_empty() {
        *CACHE.lock().unwrap() = Some((Instant::now(), v.clone()));
    }
    v
}

#[cfg(windows)]
fn leer_apps() -> Vec<(String, String)> {
    use std::os::windows::process::CommandExt;
    let salida = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | Select-Object Name,AppID | ConvertTo-Json -Compress",
        ])
        .creation_flags(0x0800_0000)
        .output();
    let Ok(salida) = salida else { return Vec::new() };
    let texto = String::from_utf8_lossy(&salida.stdout);
    let valor: serde_json::Value = serde_json::from_str(texto.trim().trim_start_matches('\u{feff}')).unwrap_or_default();
    let lista = match valor {
        serde_json::Value::Array(a) => a,
        o @ serde_json::Value::Object(_) => vec![o],
        _ => Vec::new(),
    };
    limpiar_apps(lista.iter().filter_map(|x| Some((x.get("Name")?.as_str()?.to_string(), x.get("AppID")?.as_str()?.to_string()))).collect())
}

#[cfg(not(windows))]
fn leer_apps() -> Vec<(String, String)> {
    // fuera de Windows no hay menú Inicio; para las pruebas, unas cuantas de mentira
    if cfg!(debug_assertions) {
        limpiar_apps(vec![
            ("Spotify".into(), "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".into()),
            ("Minecraft Launcher".into(), "Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft".into()),
            ("Steam".into(), "Valve.Steam".into()),
            ("Discord".into(), "com.squirrel.Discord.Discord".into()),
            ("Desinstalar Steam".into(), "{x}\\uninstall.exe".into()),
            ("Calculadora".into(), "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into()),
        ])
    } else {
        Vec::new()
    }
}

/// Fuera desinstaladores, ayudas y repetidas; por orden alfabético.
fn limpiar_apps(mut v: Vec<(String, String)>) -> Vec<(String, String)> {
    let fuera = ["uninstall", "desinstal", "readme", "léame", "leame", "help", "ayuda", "website", "sitio web"];
    v.retain(|(n, id)| {
        let n = n.to_lowercase();
        !n.is_empty() && !id.is_empty() && !fuera.iter().any(|f| n.contains(f))
    });
    v.sort_by_key(|(n, _)| n.to_lowercase());
    v.dedup_by(|a, b| a.0 == b.0);
    v
}
