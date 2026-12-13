//! Archivos que comparten la página del PC y el panel del móvil: la fuente Inter y los fondos de pantalla.
//! Van metidos dentro del .exe, así que no hace falta internet ni ninguna carpeta aparte.

use axum::extract::Path;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;

const ICONOS: &str = include_str!("../web/iconos.js");
const INTER: &[u8] = include_bytes!("../web/fuentes/inter-latin.woff2");

/// (nombre, nombre para enseñar, imagen)
pub const FONDOS: &[(&str, &str, &[u8])] = &[
    ("aurora", "Aurora", include_bytes!("../web/fondos/aurora.jpg")),
    ("atardecer", "Atardecer", include_bytes!("../web/fondos/atardecer.jpg")),
    ("oceano", "Océano", include_bytes!("../web/fondos/oceano.jpg")),
    ("bosque", "Bosque", include_bytes!("../web/fondos/bosque.jpg")),
    ("grafito", "Grafito", include_bytes!("../web/fondos/grafito.jpg")),
    ("pastel", "Pastel", include_bytes!("../web/fondos/pastel.jpg")),
];

pub fn existe_fondo(n: &str) -> bool {
    FONDOS.iter().any(|(x, _, _)| *x == n) || archivo_propio(n).is_some_and(|r| r.exists())
}

/// Tu propia foto de fondo: "propio-<16 cifras hex>" (sale de la propia imagen, así que la caché nunca enseña una vieja).
pub fn archivo_propio(n: &str) -> Option<std::path::PathBuf> {
    let id = n.strip_prefix("propio-")?;
    (id.len() == 16 && id.chars().all(|c| c.is_ascii_hexdigit())).then(|| carpeta_fondos().join(format!("{n}.jpg")))
}

pub fn carpeta_fondos() -> std::path::PathBuf {
    crate::config::carpeta().join("fondos")
}

/// El nombre de tu foto de fondo, si has subido una.
pub fn fondo_propio() -> Option<String> {
    std::fs::read_dir(carpeta_fondos()).ok()?.flatten().find_map(|e| {
        let n = e.file_name().to_string_lossy().strip_suffix(".jpg")?.to_string();
        archivo_propio(&n).map(|_| n)
    })
}

pub fn anadir<S: Clone + Send + Sync + 'static>(r: Router<S>) -> Router<S> {
    r.route("/fuentes/inter.woff2", get(|| async { ([(header::CONTENT_TYPE, "font/woff2"), (header::CACHE_CONTROL, "max-age=31536000, immutable")], INTER) }))
        .route("/fondos/{nombre}", get(fondo))
        .route("/musica/caratula/{id}", get(caratula))
        .route("/iconos.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], ICONOS) }))
}

async fn fondo(Path(nombre): Path<String>) -> Response {
    let n = nombre.strip_suffix(".jpg").unwrap_or(&nombre);
    match FONDOS.iter().find(|(x, _, _)| *x == n) {
        // una semana en caché: el móvil no vuelve a bajarlo cada vez que abres el panel
        Some((_, _, b)) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "max-age=604800")], *b).into_response(),
        None => match archivo_propio(n).and_then(|r| std::fs::read(r).ok()) {
            Some(b) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "max-age=31536000, immutable")], b).into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        },
    }
}

/// La carátula de la canción que suena. El id sale de la propia imagen, así que se puede guardar en caché para siempre.
async fn caratula(Path(id): Path<String>) -> Response {
    match crate::musica::caratula(&id) {
        Some((b, tipo)) => ([(header::CONTENT_TYPE, tipo), (header::CACHE_CONTROL, "max-age=86400, immutable".into())], b.to_vec()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

