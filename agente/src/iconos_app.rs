//! El icono de verdad de una app o programa (el mismo que sale en el menú Inicio), para los botones
//! «Abrir una app» y «Abrir un programa». Se saca una vez y se guarda en memoria.

use crate::acciones::Accion;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub type Png = Arc<Vec<u8>>;

fn cache() -> &'static Mutex<HashMap<String, Option<Png>>> {
    static C: OnceLock<Mutex<HashMap<String, Option<Png>>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// Lo que Windows entiende como «este elemento»: la app del menú Inicio o la ruta del programa, archivo o carpeta.
/// Las direcciones (spotify:, steam://…) no tienen icono propio.
pub fn nombre_de(a: &Accion) -> Option<String> {
    match a {
        Accion::App { id, .. } if !id.is_empty() => Some(format!("shell:AppsFolder\\{id}")),
        Accion::Abrir { ruta, .. } => {
            let r = ruta.trim().trim_matches('"');
            let es_direccion = r.contains("://") || (r.ends_with(':') && !r.starts_with("shell:"));
            (!r.is_empty() && !es_direccion).then(|| r.to_string())
        }
        _ => None,
    }
}

/// El PNG (96×96) del icono, o None si Windows no da ninguno. Tarda un poco la primera vez: llámalo fuera del hilo
/// del servidor (spawn_blocking).
pub fn png(nombre: &str) -> Option<Png> {
    if nombre.len() > 600 {
        return None;
    }
    if let Some(p) = cache().lock().unwrap().get(nombre) {
        return p.clone();
    }
    let p = sistema::png(nombre).map(Arc::new);
    let mut c = cache().lock().unwrap();
    if c.len() > 300 {
        c.clear();
    }
    c.insert(nombre.to_string(), p.clone());
    p
}

#[cfg(windows)]
mod sistema {
    use std::ffi::c_void;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::System::Com::{CoInitializeEx, IBindCtx, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY};

    const LADO: i32 = 96;

    pub fn png(nombre: &str) -> Option<Vec<u8>> {
        unsafe {
            // cada hilo necesita COM encendido; si ya lo estaba, no pasa nada
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let fabrica: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(nombre), None::<&IBindCtx>).ok()?;
            let bmp = fabrica.GetImage(SIZE { cx: LADO, cy: LADO }, SIIGBF_ICONONLY).ok()?;
            let dc = CreateCompatibleDC(None);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: LADO,
                biHeight: -LADO,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..std::mem::zeroed()
            };
            let mut px = vec![0u8; (LADO * LADO * 4) as usize];
            let filas = GetDIBits(dc, bmp, 0, LADO as u32, Some(px.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS);
            let _ = DeleteDC(dc);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            if filas != LADO {
                return None;
            }
            super::a_png(px, LADO as u32, true)
        }
    }
}

#[cfg(not(windows))]
mod sistema {
    /// Fuera de Windows (pruebas): con PHONE_DECK_ICONOS_FALSOS, un círculo de color para cualquier cosa.
    pub fn png(nombre: &str) -> Option<Vec<u8>> {
        std::env::var_os("PHONE_DECK_ICONOS_FALSOS")?;
        const L: u32 = 96;
        let h = nombre.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
        let (r, g, b) = ((h & 0xff) as u8 | 0x40, ((h >> 8) & 0xff) as u8 | 0x40, ((h >> 16) & 0xff) as u8 | 0x40);
        let mut px = Vec::with_capacity((L * L * 4) as usize);
        for y in 0..L {
            for x in 0..L {
                let (dx, dy) = (x as f32 - 47.5, y as f32 - 47.5);
                let dentro = dx * dx + dy * dy < 40.0 * 40.0;
                px.extend_from_slice(&[b, g, r, if dentro { 255 } else { 0 }]);
            }
        }
        super::a_png(px, L, false)
    }
}

/// BGRA → PNG. Windows a veces da los colores ya multiplicados por la transparencia: si es así, se deshace
/// (si no, los bordes saldrían oscuros).
fn a_png(mut px: Vec<u8>, lado: u32, quizas_premultiplicado: bool) -> Option<Vec<u8>> {
    if px.chunks(4).all(|p| p[3] == 0) {
        return None; // icono vacío
    }
    let premultiplicado = quizas_premultiplicado && px.chunks(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
    for p in px.chunks_mut(4) {
        p.swap(0, 2);
        let a = p[3] as u32;
        if premultiplicado && a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    let mut salida = Vec::new();
    {
        let mut enc = ::png::Encoder::new(&mut salida, lado, lado);
        enc.set_color(::png::ColorType::Rgba);
        enc.set_depth(::png::BitDepth::Eight);
        let mut wr = enc.write_header().ok()?;
        wr.write_image_data(&px).ok()?;
    }
    Some(salida)
}
