//! Phone Deck: agente del PC.
//!
//! Sirve la página de estado (y más adelante el editor y el panel) en http://127.0.0.1:8765 y manda los datos del sistema
//! por WebSocket a quien esté conectado. Solo mide mientras alguien escucha y solo envía lo que cambia.

// Sin ventana de consola en Windows: el programa vive en la bandeja del sistema.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod acciones;
mod actualizar;
mod adb;
#[allow(dead_code)]
mod claude;
mod config;
mod discord;
mod hub;
mod iconos_app;
mod metricas;
mod mezcla;
mod movil;
mod musica;
mod obs;
mod plugins;
mod recursos;
mod servidor;
mod tls;
mod wifi;
#[cfg(windows)]
mod bandeja;
#[cfg(windows)]
mod gpu_windows;
#[cfg(windows)]
mod temperatura_windows;
#[cfg(windows)]
mod musica_windows;
#[cfg(windows)]
mod mezcla_windows;

use std::sync::Arc;

/// Puerto de la página del PC (http://127.0.0.1:8765). Solo para pruebas se puede cambiar con PHONE_DECK_PUERTO.
pub fn puerto() -> u16 {
    static P: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
    *P.get_or_init(|| std::env::var("PHONE_DECK_PUERTO").ok().and_then(|p| p.parse().ok()).unwrap_or(8765))
}

fn main() {
    // Una sola copia en marcha: si el puerto ya está ocupado, ya hay otra (abrimos su página y salimos).
    // Recién actualizado: la versión anterior tarda un momento en cerrarse y soltar el puerto.
    if std::env::args().any(|a| a == "--tras-actualizar") {
        for _ in 0..40 {
            if std::net::TcpListener::bind(("127.0.0.1", puerto())).is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    let listener = match std::net::TcpListener::bind(("127.0.0.1", puerto())) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("No se pudo abrir 127.0.0.1:{} ({e}). ¿Ya hay otra copia en marcha?", puerto());
            #[cfg(windows)]
            bandeja::abrir_navegador(&format!("http://127.0.0.1:{}/", puerto()));
            std::process::exit(1);
        }
    };
    listener.set_nonblocking(true).expect("socket no bloqueante");

    let hub = Arc::new(hub::Hub::new());
    let almacen = Arc::new(config::Almacen::cargar());
    let emparejar = Arc::new(movil::Emparejar::default());
    let adb = adb::Adb::nuevo(hub.clone(), almacen.clone(), emparejar.clone());
    // Wi-Fi: el certificado del PC (se crea la primera vez). Sin él no hay Wi-Fi, pero todo lo demás funciona.
    let wifi = match tls::Autoridad::cargar() {
        Ok(ca) => Some(wifi::Wifi::nuevo(tls::Cifrado::nuevo(ca), hub.clone())),
        Err(e) => {
            eprintln!("Sin Wi-Fi: no se pudo preparar el certificado ({e})");
            None
        }
    };
    // El aspecto del panel va con los datos: al cambiarlo en el PC, el móvil lo cambia al momento.
    servidor::publicar_apariencia(&hub, &almacen);
    servidor::publicar_botones(&hub, &almacen);
    musica::iniciar(hub.clone());
    mezcla::iniciar(hub.clone());
    actualizar::iniciar(hub.clone());
    discord::iniciar(hub.clone(), almacen.clone());
    obs::iniciar(hub.clone(), almacen.clone());
    // el uso de Claude ya no sale en el panel: no se consulta (ni se gasta internet en ello)
    #[cfg(any())]
    claude::iniciar(hub.clone());
    plugins::iniciar(hub.clone());
    let pc = servidor::Estado { hub: hub.clone(), almacen: almacen.clone(), emparejar: emparejar.clone(), adb: adb.clone(), wifi: wifi.clone() };
    let rutas_movil = movil::rutas(movil::Estado { hub: hub.clone(), almacen, emparejar, wifi: wifi.clone() });

    // Un solo hilo para todo el trabajo (servidor + medición): es lo que menos memoria gasta.
    let hub_rt = hub.clone();
    let hilo = std::thread::Builder::new()
        .name("agente".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_io()
                .enable_time()
                .build()
                .expect("runtime");
            rt.block_on(async move {
                // las dos tareas comparten el mismo hilo (la lectura del sistema no puede cambiar de hilo en Windows)
                tokio::spawn(adb.bucle());
                if let Some(w) = wifi {
                    tokio::spawn(w.clone().vigilar_red());
                    tokio::spawn(w.clone().servir_panel(rutas_movil.clone()));
                    tokio::spawn(w.servir_instalacion());
                }
                tokio::join!(metricas::bucle(hub_rt), servidor::servir(listener, pc), movil::servir(rutas_movil));
            });
        })
        .expect("hilo del agente");

    println!("Phone Deck en marcha: http://127.0.0.1:{}/ · puerta del móvil en 127.0.0.1:{}", puerto(), movil::PUERTO_PC);

    #[cfg(windows)]
    {
        let _ = hilo;
        bandeja::ejecutar(puerto()); // vuelve cuando eliges «Salir»
        std::process::exit(0);
    }
    #[cfg(not(windows))]
    {
        let _ = hilo.join();
    }
}
