//! Mezclador en Windows: las "sesiones de sonido" de cada programa (lo mismo que el mezclador de volumen de Windows),
//! su medidor de sonido, los iconos de los programas y la salida de sonido por defecto.

use crate::hub::Hub;
use crate::mezcla::{self, Canal, Orden};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{Interface, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    eCommunications, eConsole, eMultimedia, eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};

/// Interfaz de Windows (sin documentar, pero la usan desde Windows 7 todos los programas que cambian la salida de
/// sonido) para elegir el dispositivo de sonido por defecto.
#[allow(non_snake_case, dead_code)]
mod politica {
    use std::ffi::c_void;
    use windows::core::{HRESULT, PCWSTR};
    #[windows::core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: windows::core::IUnknown {
        fn GetMixFormat(&self, id: PCWSTR, f: *mut *mut c_void) -> HRESULT;
        fn GetDeviceFormat(&self, id: PCWSTR, def: i32, f: *mut *mut c_void) -> HRESULT;
        fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
        fn SetDeviceFormat(&self, id: PCWSTR, a: *mut c_void, b: *mut c_void) -> HRESULT;
        fn GetProcessingPeriod(&self, id: PCWSTR, def: i32, a: *mut i64, b: *mut i64) -> HRESULT;
        fn SetProcessingPeriod(&self, id: PCWSTR, a: *mut i64) -> HRESULT;
        fn GetShareMode(&self, id: PCWSTR, m: *mut c_void) -> HRESULT;
        fn SetShareMode(&self, id: PCWSTR, m: *mut c_void) -> HRESULT;
        fn GetPropertyValue(&self, id: PCWSTR, k: *const c_void, v: *mut c_void) -> HRESULT;
        fn SetPropertyValue(&self, id: PCWSTR, k: *const c_void, v: *mut c_void) -> HRESULT;
        fn SetDefaultEndpoint(&self, id: PCWSTR, role: i32) -> HRESULT;
        fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
    }

    pub fn poner_por_defecto(pc: &IPolicyConfig, id: PCWSTR, rol: i32) -> HRESULT {
        unsafe { pc.SetDefaultEndpoint(id, rol) }
    }
}
use politica::IPolicyConfig;
const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const NOMBRE_DISPOSITIVO: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };

/// Un programa con sonido (puede tener varias sesiones: el navegador, p. ej.).
struct Grupo {
    nombre: String,
    volumenes: Vec<ISimpleAudioVolume>,
    medidores: Vec<IAudioMeterInformation>,
    /// orden de llegada, para que la lista no baile
    orden: u64,
}

#[derive(Default)]
struct Salida {
    disp: Option<IMMDevice>,
    id: String,
    ep: Option<IAudioEndpointVolume>,
    medidor: Option<IAudioMeterInformation>,
    sesiones: Option<IAudioSessionManager2>,
}

pub fn ejecutar(hub: Arc<Hub>, rx: Receiver<Orden>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let Ok(enumerador) = (unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) }) else { return };
    let mut salida = Salida::default();
    let mut grupos: HashMap<String, Grupo> = HashMap::new();
    // pid → (clave, nombre, ruta del programa): abrir cada proceso una sola vez
    let mut procesos: HashMap<u32, Option<(String, String, String)>> = HashMap::new();
    let mut contador = 0u64;
    let mut ultimo_repaso = Instant::now() - Duration::from_secs(60);
    let mut ultimas_salidas = Instant::now() - Duration::from_secs(60);
    let mut mostrados: HashMap<String, u8> = HashMap::new();

    loop {
        let espera = if mezcla::mirando() { 100 } else { 1000 };
        let mut cambio = false;
        match rx.recv_timeout(Duration::from_millis(espera)) {
            Ok(o) => {
                atender(o, &enumerador, &mut salida, &grupos);
                while let Ok(o) = rx.try_recv() {
                    atender(o, &enumerador, &mut salida, &grupos);
                }
                cambio = true;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // nadie mirando el panel: no se pregunta nada a Windows
        if hub.clientes() == 0 {
            continue;
        }
        // la lista de salidas (y si ha cambiado la de por defecto) cada 3 s
        if cambio || ultimas_salidas.elapsed() >= Duration::from_secs(3) {
            ultimas_salidas = Instant::now();
            if repasar_salida(&enumerador, &mut salida) {
                grupos.clear();
            }
            let lista = lista_salidas(&enumerador);
            mezcla::publicar_salidas(&hub, &salida.id, &lista);
        }
        // las apps con sonido y sus volúmenes, cada segundo
        if cambio || ultimo_repaso.elapsed() >= Duration::from_secs(1) {
            ultimo_repaso = Instant::now();
            repasar_sesiones(&salida, &mut grupos, &mut procesos, &mut contador);
            mezcla::publicar_mezcla(&hub, &canales(&salida, &grupos));
        }
        // el medidor, solo con el mezclador a la vista
        if mezcla::mirando() {
            let mut niveles = Vec::with_capacity(grupos.len() + 1);
            let pico_general = salida.medidor.as_ref().and_then(|m| unsafe { m.GetPeakValue().ok() }).unwrap_or(0.0);
            niveles.push(("general".to_string(), pico_general));
            for (clave, g) in &grupos {
                let p = g.medidores.iter().filter_map(|m| unsafe { m.GetPeakValue().ok() }).fold(0.0f32, f32::max);
                niveles.push((clave.clone(), p));
            }
            // cae poco a poco (como un medidor de verdad) en vez de saltar a cero
            let suaves: Vec<(String, u8)> = niveles
                .into_iter()
                .map(|(id, p)| {
                    let nuevo = mezcla::escalon(p);
                    let antes = mostrados.get(&id).copied().unwrap_or(0);
                    let v = nuevo.max(antes.saturating_sub(3));
                    mostrados.insert(id.clone(), v);
                    (id, v)
                })
                .collect();
            mezcla::publicar_niveles(&hub, &suaves);
        }
    }
}

fn atender(o: Orden, enumerador: &IMMDeviceEnumerator, salida: &mut Salida, grupos: &HashMap<String, Grupo>) {
    match o {
        Orden::Volumen { id, nivel } => {
            let f = nivel as f32 / 100.0;
            unsafe {
                if id == "general" {
                    if let Some(ep) = &salida.ep {
                        let _ = ep.SetMasterVolumeLevelScalar(f, std::ptr::null());
                        if nivel > 0 {
                            let _ = ep.SetMute(false, std::ptr::null());
                        }
                    }
                } else if let Some(g) = grupos.get(&id) {
                    for v in &g.volumenes {
                        let _ = v.SetMasterVolume(f, std::ptr::null());
                        if nivel > 0 {
                            let _ = v.SetMute(false, std::ptr::null());
                        }
                    }
                }
            }
        }
        Orden::Silencio { id, si } => unsafe {
            if id == "general" {
                if let Some(ep) = &salida.ep {
                    let _ = ep.SetMute(si, std::ptr::null());
                }
            } else if let Some(g) = grupos.get(&id) {
                for v in &g.volumenes {
                    let _ = v.SetMute(si, std::ptr::null());
                }
            }
        },
        Orden::Salida(id) => {
            if lista_salidas(enumerador).iter().any(|(i, _)| *i == id) {
                poner_salida(&id);
            }
        }
        Orden::SiguienteSalida(elegidas) => {
            repasar_salida(enumerador, salida);
            let todas: Vec<String> = lista_salidas(enumerador).into_iter().map(|(i, _)| i).collect();
            // solo las elegidas que estén enchufadas ahora mismo
            let lista: Vec<String> = elegidas.into_iter().filter(|i| todas.contains(i)).collect();
            if let Some(s) = mezcla::siguiente(&salida.id, if lista.is_empty() { &todas } else { &lista }) {
                poner_salida(s);
            }
        }
    }
}

/// Mira cuál es la salida por defecto. Devuelve true si ha cambiado (p. ej. has enchufado unos cascos).
fn repasar_salida(enumerador: &IMMDeviceEnumerator, s: &mut Salida) -> bool {
    let Ok(disp) = (unsafe { enumerador.GetDefaultAudioEndpoint(eRender, eMultimedia) }) else {
        *s = Salida::default();
        return true;
    };
    let id = id_de(&disp).unwrap_or_default();
    if id == s.id && s.disp.is_some() {
        return false;
    }
    unsafe {
        s.ep = disp.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok();
        s.medidor = disp.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).ok();
        s.sesiones = disp.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).ok();
    }
    s.disp = Some(disp);
    s.id = id;
    true
}

fn id_de(d: &IMMDevice) -> Option<String> {
    unsafe {
        let p: PWSTR = d.GetId().ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

fn nombre_de(d: &IMMDevice) -> Option<String> {
    unsafe {
        let props = d.OpenPropertyStore(STGM_READ).ok()?;
        let v = props.GetValue(&NOMBRE_DISPOSITIVO).ok()?;
        let p = PropVariantToStringAlloc(&v).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

/// Salidas de sonido enchufadas: (id, nombre), por nombre.
fn lista_salidas(enumerador: &IMMDeviceEnumerator) -> Vec<(String, String)> {
    let mut v = Vec::new();
    unsafe {
        let Ok(col) = enumerador.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return v };
        for i in 0..col.GetCount().unwrap_or(0) {
            let Ok(d) = col.Item(i) else { continue };
            if let Some(id) = id_de(&d) {
                let nombre = nombre_de(&d).unwrap_or_else(|| "Salida de sonido".into());
                v.push((id, nombre));
            }
        }
    }
    v.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    v
}

fn poner_salida(id: &str) {
    let ancho: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let Ok(pc) = CoCreateInstance::<_, IPolicyConfig>(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL) else { return };
        for rol in [eConsole, eMultimedia, eCommunications] {
            let _ = politica::poner_por_defecto(&pc, PCWSTR(ancho.as_ptr()), rol.0);
        }
    }
}

fn repasar_sesiones(s: &Salida, grupos: &mut HashMap<String, Grupo>, procesos: &mut HashMap<u32, Option<(String, String, String)>>, contador: &mut u64) {
    let Some(m) = &s.sesiones else {
        grupos.clear();
        return;
    };
    let mut nuevos: HashMap<String, Grupo> = HashMap::new();
    let mut vistos = Vec::new();
    unsafe {
        let Ok(lista) = m.GetSessionEnumerator() else { return };
        for i in 0..lista.GetCount().unwrap_or(0) {
            let Ok(c) = lista.GetSession(i) else { continue };
            if c.GetState().map(|e| e == AudioSessionStateExpired).unwrap_or(true) {
                continue;
            }
            let Ok(c2) = c.cast::<IAudioSessionControl2>() else { continue };
            // los sonidos de Windows (avisos) no salen, como en el mezclador del sistema
            if c2.IsSystemSoundsSession() == windows::Win32::Foundation::S_OK {
                continue;
            }
            let Ok(pid) = c2.GetProcessId() else { continue };
            if pid == 0 {
                continue;
            }
            vistos.push(pid);
            let info = procesos.entry(pid).or_insert_with(|| info_proceso(pid)).clone();
            let Some((clave, nombre, ruta)) = info else { continue };
            if !mezcla::hay_icono(&clave) {
                match icono_png(&ruta) {
                    Some(png) => mezcla::guardar_icono(&clave, png, "image/png"),
                    // sin icono: se apunta igual para no volver a intentarlo cada segundo
                    None => mezcla::guardar_icono(&clave, Vec::new(), "image/png"),
                }
            }
            let orden = grupos.get(&clave).map(|g| g.orden).unwrap_or_else(|| {
                *contador += 1;
                *contador
            });
            let g = nuevos.entry(clave).or_insert_with(|| Grupo { nombre, volumenes: Vec::new(), medidores: Vec::new(), orden });
            if let Ok(v) = c.cast::<ISimpleAudioVolume>() {
                g.volumenes.push(v);
            }
            if let Ok(med) = c.cast::<IAudioMeterInformation>() {
                g.medidores.push(med);
            }
        }
    }
    procesos.retain(|pid, _| vistos.contains(pid));
    *grupos = nuevos;
}

fn canales(s: &Salida, grupos: &HashMap<String, Grupo>) -> Vec<Canal> {
    let mut v = Vec::with_capacity(grupos.len() + 1);
    if let Some(ep) = &s.ep {
        unsafe {
            let vol = ep.GetMasterVolumeLevelScalar().unwrap_or(0.0);
            let mudo = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            v.push(Canal { id: "general".into(), nombre: "General".into(), vol: (vol * 100.0).round() as u8, mudo, icono: false });
        }
    }
    let mut ordenados: Vec<_> = grupos.iter().collect();
    ordenados.sort_by_key(|(_, g)| g.orden);
    for (clave, g) in ordenados {
        let Some(sv) = g.volumenes.first() else { continue };
        unsafe {
            let vol = sv.GetMasterVolume().unwrap_or(1.0);
            let mudo = sv.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let icono = mezcla::icono(clave).is_some_and(|(b, _)| !b.is_empty());
            v.push(Canal { id: clave.clone(), nombre: g.nombre.clone(), vol: (vol * 100.0).round() as u8, mudo, icono });
        }
    }
    v
}

fn ancho(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// (clave, nombre bonito, ruta del .exe) de un proceso.
fn info_proceso(pid: u32) -> Option<(String, String, String)> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    let ruta = unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 520];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        String::from_utf16_lossy(&buf[..n as usize])
    };
    let clave: String = crate::musica::clave_app(&ruta).chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.').take(40).collect();
    if clave.is_empty() {
        return None;
    }
    let nombre = match clave.as_str() {
        "javaw" | "java" => "Minecraft".to_string(),
        _ => descripcion(&ruta).filter(|d| !d.is_empty() && d.chars().count() <= 28).unwrap_or_else(|| {
            let mut c = clave.chars();
            c.next().map(|p| p.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }),
    };
    Some((clave, nombre, ruta))
}

/// La "descripción" del .exe (p. ej. "Google Chrome", "Spotify"), que es el nombre que enseña Windows.
fn descripcion(ruta: &str) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    let w = ancho(ruta);
    unsafe {
        let n = GetFileVersionInfoSizeW(w.as_ptr(), std::ptr::null_mut());
        if n == 0 || n > 4 << 20 {
            return None;
        }
        let mut buf = vec![0u8; n as usize];
        if GetFileVersionInfoW(w.as_ptr(), 0, n, buf.as_mut_ptr() as *mut c_void) == 0 {
            return None;
        }
        let mut p: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let tr = ancho("\\VarFileInfo\\Translation");
        if VerQueryValueW(buf.as_ptr() as *const c_void, tr.as_ptr(), &mut p, &mut len) == 0 || len < 4 || p.is_null() {
            return None;
        }
        let (idioma, pagina) = (*(p as *const u16), *(p as *const u16).add(1));
        let q = ancho(&format!("\\StringFileInfo\\{idioma:04x}{pagina:04x}\\FileDescription"));
        if VerQueryValueW(buf.as_ptr() as *const c_void, q.as_ptr(), &mut p, &mut len) == 0 || len == 0 || p.is_null() {
            return None;
        }
        let t = std::slice::from_raw_parts(p as *const u16, len as usize);
        let t = t.split(|c| *c == 0).next().unwrap_or(&[]);
        Some(String::from_utf16_lossy(t).trim().to_string())
    }
}

/// El icono del programa, a 64×64, en PNG.
fn icono_png(ruta: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO};
    const LADO: i32 = 64;
    let w = ancho(ruta);
    unsafe {
        let mut h: HICON = std::ptr::null_mut();
        let mut id = 0u32;
        let n = PrivateExtractIconsW(w.as_ptr(), 0, LADO, LADO, &mut h, &mut id, 1, 0);
        if n == 0 || n == u32::MAX || h.is_null() {
            return None;
        }
        let mut info: ICONINFO = std::mem::zeroed();
        let ok = GetIconInfo(h, &mut info);
        DestroyIcon(h);
        if ok == 0 {
            return None;
        }
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let leer = |bmp| {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: LADO,
                biHeight: -LADO,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut px = vec![0u8; (LADO * LADO * 4) as usize];
            let filas = GetDIBits(dc, bmp, 0, LADO as u32, px.as_mut_ptr() as *mut c_void, &mut bi, DIB_RGB_COLORS);
            (filas == LADO).then_some(px)
        };
        let color = if info.hbmColor.is_null() { None } else { leer(info.hbmColor) };
        let mascara = if color.as_ref().is_some_and(|px| px.chunks(4).all(|p| p[3] == 0)) { leer(info.hbmMask) } else { None };
        DeleteDC(dc);
        if !info.hbmColor.is_null() {
            DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_null() {
            DeleteObject(info.hbmMask);
        }
        let mut px = color?;
        for (i, p) in px.chunks_mut(4).enumerate() {
            p.swap(0, 2); // BGRA → RGBA
            // iconos viejos sin transparencia: la máscara dice qué puntos se ven
            if let Some(m) = &mascara {
                p[3] = if m[i * 4] == 0 { 255 } else { 0 };
            }
        }
        let mut salida = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut salida, LADO as u32, LADO as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().ok()?;
            wr.write_image_data(&px).ok()?;
        }
        Some(salida)
    }
}
