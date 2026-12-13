//! Al compilar para Windows mete en el .exe su icono y su versión (los que ves en el Explorador).
//! Necesita `windres` (viene con MinGW). Si no está, el programa se compila igual, solo que sin icono propio.
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=recursos/phone-deck.rc");
    println!("cargo:rerun-if-changed=recursos/icono.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        return;
    }
    let salida = PathBuf::from(env::var("OUT_DIR").unwrap()).join("recursos.o");
    let host_windows = env::var("HOST").map(|h| h.contains("windows")).unwrap_or(false);
    let windres = if host_windows { "windres" } else { "x86_64-w64-mingw32-windres" };
    let ok = Command::new(windres)
        .args(["--input", "recursos/phone-deck.rc", "--output-format=coff", "--output"])
        .arg(&salida)
        .current_dir(env::var("CARGO_MANIFEST_DIR").unwrap())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        println!("cargo:rustc-link-arg-bins={}", salida.display());
    } else {
        println!("cargo:warning=Sin windres: el .exe no llevará icono propio");
    }
}
