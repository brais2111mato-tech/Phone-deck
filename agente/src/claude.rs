//! Widget de uso de Claude: cuánto llevas gastado del límite de 5 horas y del semanal, y cuándo se renuevan.
//!
//! Lo lee con la sesión del Claude Code de este PC (el archivo `.credentials.json` de la carpeta `.claude` de tu
//! usuario), así que no hay nada que configurar. Phone Deck solo LEE esa llave: nunca la renueva ni la cambia (eso lo hace
//! Claude Code al usarlo), y la llave no sale del PC salvo hacia api.anthropic.com. Al móvil solo llegan los porcentajes.
//!
//! Se pregunta cada 5 minutos, y solo mientras hay alguien mirando el panel.

use crate::hub::Hub;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const CADA: Duration = Duration::from_secs(300);

pub fn iniciar(hub: Arc<Hub>) {
    let _ = std::thread::Builder::new().name("claude".into()).spawn(move || bucle(hub));
}

fn publicar(hub: &Hub, v: Value) {
    let mut m = serde_json::Map::new();
    m.insert("claude".into(), v);
    hub.publicar(m);
}

fn bucle(hub: Arc<Hub>) {
    let mut ultima: Option<Instant> = None;
    let mut antes = Value::Null;
    loop {
        let toca = ultima.is_none_or(|t| t.elapsed() >= CADA);
        if toca && hub.clientes() > 0 {
            ultima = Some(Instant::now());
            let v = consultar();
            if v != antes {
                publicar(&hub, v.clone());
                antes = v;
            }
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

/// Dónde guarda Claude Code su sesión.
fn archivo_sesion() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        return Some(PathBuf::from(d).join(".credentials.json"));
    }
    let casa = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    Some(PathBuf::from(casa).join(".claude").join(".credentials.json"))
}

fn api() -> String {
    let defecto = "https://api.anthropic.com".to_string();
    if cfg!(debug_assertions) {
        std::env::var("PHONE_DECK_CLAUDE_API").unwrap_or(defecto)
    } else {
        defecto
    }
}

fn consultar() -> Value {
    let Some(ruta) = archivo_sesion() else { return json!({ "estado": "sin-claude-code" }) };
    let Ok(texto) = std::fs::read_to_string(&ruta) else { return json!({ "estado": "sin-claude-code" }) };
    let s: Value = serde_json::from_str(&texto).unwrap_or(Value::Null);
    let o = &s["claudeAiOauth"];
    let Some(llave) = o["accessToken"].as_str() else { return json!({ "estado": "sin-claude-code" }) };
    let plan = o["subscriptionType"].as_str().unwrap_or("");
    // si ya ha caducado, no se pregunta: Claude Code la renovará la próxima vez que lo abras
    let caduca = o["expiresAt"].as_u64().unwrap_or(u64::MAX);
    if caduca < crate::config::ahora() * 1000 {
        return json!({ "estado": "caducado", "plan": plan });
    }
    let agente: ureq::Agent =
        ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(15))).build().into();
    let r = agente
        .get(format!("{}/api/oauth/usage", api()))
        .header("Authorization", format!("Bearer {llave}"))
        .header("anthropic-beta", "oauth-2025-04-20")
        .header("User-Agent", "phone-deck")
        .call();
    let mut r = match r {
        Ok(r) => r,
        Err(_) => return json!({ "estado": "sin-internet", "plan": plan }),
    };
    let codigo = r.status().as_u16();
    if codigo == 401 || codigo == 403 {
        return json!({ "estado": "caducado", "plan": plan });
    }
    let Ok(v) = r.body_mut().read_json::<Value>() else { return json!({ "estado": "error", "plan": plan }) };
    if codigo != 200 {
        return json!({ "estado": "error", "plan": plan });
    }
    let franja = |k: &str| {
        let f = &v[k];
        f["utilization"].as_f64().map(|u| json!({ "uso": u.clamp(0.0, 100.0).round(), "renueva": f["resets_at"].as_str() }))
    };
    json!({ "estado": "ok", "plan": plan, "sesion": franja("five_hour"), "semana": franja("seven_day") })
}
