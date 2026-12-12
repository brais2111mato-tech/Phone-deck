//! Panel Cristal: agente del PC.
//!
//! Sirve la página de estado (y más adelante el editor y el panel) en http://127.0.0.1:8765 y manda los datos del sistema
//! por WebSocket a quien esté conectado. Solo mide mientras alguien escucha y solo envía lo que cambia.

// Sin ventana de consola en Windows: el programa vive en la bandeja del sistema.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod hub;
mod metricas;
mod servidor;
#[cfg(windows)]
mod bandeja;

use std::sync::Arc;

pub const PUERTO: u16 = 8765;

fn main() {
    // Una sola copia en marcha: si el puerto ya está ocupado, ya hay otra (abrimos su página y salimos).
    let listener = match std::net::TcpListener::bind(("127.0.0.1", PUERTO)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("No se pudo abrir 127.0.0.1:{PUERTO} ({e}). ¿Ya hay otra copia en marcha?");
            #[cfg(windows)]
            bandeja::abrir_navegador(&format!("http://127.0.0.1:{PUERTO}/"));
            std::process::exit(1);
        }
    };
    listener.set_nonblocking(true).expect("socket no bloqueante");

    let hub = Arc::new(hub::Hub::new());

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
                tokio::join!(metricas::bucle(hub_rt.clone()), servidor::servir(listener, hub_rt));
            });
        })
        .expect("hilo del agente");

    println!("Panel Cristal en marcha: http://127.0.0.1:{PUERTO}/");

    #[cfg(windows)]
    {
        let _ = hilo;
        bandeja::ejecutar(PUERTO); // vuelve cuando eliges «Salir»
        std::process::exit(0);
    }
    #[cfg(not(windows))]
    {
        let _ = hilo.join();
    }
}
