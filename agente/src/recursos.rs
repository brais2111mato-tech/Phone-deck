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
    FONDOS.iter().any(|(x, _, _)| *x == n)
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
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// La carátula de la canción que suena. El id sale de la propia imagen, así que se puede guardar en caché para siempre.
async fn caratula(Path(id): Path<String>) -> Response {
    match crate::musica::caratula(&id) {
        Some((b, tipo)) => ([(header::CONTENT_TYPE, tipo), (header::CACHE_CONTROL, "max-age=86400, immutable".into())], b.to_vec()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
