//! Punto de encuentro entre la medición y las conexiones: el último estado completo (para quien se conecta) y un canal
//! por el que sale cada cambio, ya convertido a texto una sola vez para todos los clientes.

use axum::extract::ws::Utf8Bytes;
use serde_json::{Map, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use tokio::sync::{broadcast, Notify};

pub struct Hub {
    estado: Mutex<Map<String, Value>>,
    cambios: broadcast::Sender<Utf8Bytes>,
    clientes: AtomicUsize,
    /// Despierta a la medición cuando llega el primer cliente.
    pub despertar: Notify,
}

impl Hub {
    pub fn new() -> Self {
        let (cambios, _) = broadcast::channel(16);
        Self { estado: Mutex::new(Map::new()), cambios, clientes: AtomicUsize::new(0), despertar: Notify::new() }
    }

    pub fn clientes(&self) -> usize {
        self.clientes.load(Ordering::Relaxed)
    }

    /// Un cliente se conecta: recibe el estado completo y se suscribe a los cambios.
    pub fn entrar(&self) -> (Utf8Bytes, broadcast::Receiver<Utf8Bytes>) {
        let rx = self.cambios.subscribe();
        let todo = mensaje("todo", &self.estado.lock().unwrap());
        if self.clientes.fetch_add(1, Ordering::Relaxed) == 0 {
            self.despertar.notify_one();
        }
        (todo, rx)
    }

    pub fn salir(&self) {
        self.clientes.fetch_sub(1, Ordering::Relaxed);
    }

    pub fn estado_completo(&self) -> Utf8Bytes {
        mensaje("todo", &self.estado.lock().unwrap())
    }

    /// Mezcla una lectura nueva: solo las claves cuyo valor cambió salen hacia los clientes.
    pub fn publicar(&self, nuevo: Map<String, Value>) {
        let mut diff = Map::new();
        {
            let mut estado = self.estado.lock().unwrap();
            for (k, v) in nuevo {
                if estado.get(&k) != Some(&v) {
                    diff.insert(k.clone(), v.clone());
                    estado.insert(k, v);
                }
            }
        }
        if !diff.is_empty() {
            let _ = self.cambios.send(mensaje("cambio", &diff));
        }
    }
}

fn mensaje(tipo: &str, datos: &Map<String, Value>) -> Utf8Bytes {
    let mut m = Map::new();
    m.insert("t".into(), Value::String(tipo.into()));
    m.insert("d".into(), Value::Object(datos.clone()));
    Utf8Bytes::from(serde_json::to_string(&Value::Object(m)).unwrap_or_default())
}
