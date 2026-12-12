//! GPU en Windows, leída como lo hace el Administrador de tareas: con los contadores de rendimiento del sistema
//! ("GPU Engine" y "GPU Adapter Memory"). No hace falta ningún programa de NVIDIA, AMD o Intel.
//!
//! Los nombres de las gráficas se leen UNA vez (con DXGI) al empezar a medir; después solo se consultan los contadores,
//! que no despiertan la gráfica dedicada de un portátil.

use std::collections::HashMap;
use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW, PDH_FMT,
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_FMT_LARGE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
};

/// LUID de una gráfica (identificador que Windows le da mientras el equipo está encendido).
type Luid = (u32, u32);

pub struct Gpu {
    pub nombre: String,
    pub vram_total: u64,
    pub uso: Option<f64>,
    pub vram_usada: Option<u64>,
    luid: Luid,
}

pub struct LectorGpu {
    consulta: PDH_HQUERY,
    motores: PDH_HCOUNTER,
    memoria: PDH_HCOUNTER,
    pub gpus: Vec<Gpu>,
}

impl LectorGpu {
    pub fn nuevo() -> Option<Self> {
        let gpus = adaptadores();
        if gpus.is_empty() {
            return None;
        }
        unsafe {
            let mut consulta: PDH_HQUERY = std::ptr::null_mut();
            if PdhOpenQueryW(std::ptr::null(), 0, &mut consulta) != 0 {
                return None;
            }
            let mut motores: PDH_HCOUNTER = std::ptr::null_mut();
            let mut memoria: PDH_HCOUNTER = std::ptr::null_mut();
            let r1 = PdhAddEnglishCounterW(consulta, ancho(r"\GPU Engine(*)\Utilization Percentage").as_ptr(), 0, &mut motores);
            let r2 = PdhAddEnglishCounterW(consulta, ancho(r"\GPU Adapter Memory(*)\Dedicated Usage").as_ptr(), 0, &mut memoria);
            if r1 != 0 {
                PdhCloseQuery(consulta);
                return None;
            }
            if r2 != 0 {
                memoria = std::ptr::null_mut();
            }
            // el uso es un porcentaje entre dos lecturas: la primera solo sirve de punto de partida
            PdhCollectQueryData(consulta);
            Some(Self { consulta, motores, memoria, gpus })
        }
    }

    pub fn refrescar(&mut self) {
        unsafe {
            if PdhCollectQueryData(self.consulta) != 0 {
                return;
            }
        }
        // Uso: se suman todos los procesos de cada tipo de motor (3D, Copy, Video Decode…) y se queda el tipo más alto.
        let mut por_motor: HashMap<(Luid, String), f64> = HashMap::new();
        for (instancia, valor) in leer(self.motores, PDH_FMT_DOUBLE) {
            let (Some(luid), Some(tipo)) = (luid_de(&instancia), instancia.split("engtype_").nth(1)) else { continue };
            *por_motor.entry((luid, tipo.to_string())).or_default() += valor.as_f64();
        }
        let mut uso: HashMap<Luid, f64> = HashMap::new();
        for ((luid, _), v) in por_motor {
            let e = uso.entry(luid).or_default();
            *e = e.max(v.min(100.0));
        }
        let mut memoria: HashMap<Luid, u64> = HashMap::new();
        if !self.memoria.is_null() {
            for (instancia, valor) in leer(self.memoria, PDH_FMT_LARGE) {
                if let Some(luid) = luid_de(&instancia) {
                    *memoria.entry(luid).or_default() += valor.as_u64();
                }
            }
        }
        for g in &mut self.gpus {
            g.uso = Some(uso.get(&g.luid).copied().unwrap_or(0.0));
            g.vram_usada = memoria.get(&g.luid).copied();
        }
    }
}

impl Drop for LectorGpu {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.consulta);
        }
    }
}

pub(crate) enum Valor {
    Doble(f64),
    Entero(i64),
}

impl Valor {
    pub(crate) fn as_f64(&self) -> f64 {
        match *self {
            Valor::Doble(d) => d,
            Valor::Entero(i) => i as f64,
        }
    }
    fn as_u64(&self) -> u64 {
        match *self {
            Valor::Doble(d) => d.max(0.0) as u64,
            Valor::Entero(i) => i.max(0) as u64,
        }
    }
}

/// Todas las instancias de un contador comodín (*), con su nombre.
pub(crate) fn leer(contador: PDH_HCOUNTER, formato: PDH_FMT) -> Vec<(String, Valor)> {
    let mut salida = Vec::new();
    unsafe {
        let (mut tam, mut cuantos) = (0u32, 0u32);
        let r = PdhGetFormattedCounterArrayW(contador, formato, &mut tam, &mut cuantos, std::ptr::null_mut());
        if r != PDH_MORE_DATA || tam == 0 {
            return salida;
        }
        // búfer alineado a 8 bytes (las estructuras llevan punteros y números de 64 bits)
        let mut buf = vec![0u64; (tam as usize).div_ceil(8)];
        let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(contador, formato, &mut tam, &mut cuantos, items) != 0 {
            return salida;
        }
        for item in std::slice::from_raw_parts(items, cuantos as usize) {
            if item.FmtValue.CStatus != 0 && item.FmtValue.CStatus != 1 {
                continue; // PDH_CSTATUS_VALID_DATA = 0, PDH_CSTATUS_NEW_DATA = 1
            }
            let nombre = desde_ancho(item.szName);
            let valor = if formato == PDH_FMT_DOUBLE {
                Valor::Doble(item.FmtValue.Anonymous.doubleValue)
            } else {
                Valor::Entero(item.FmtValue.Anonymous.largeValue)
            };
            salida.push((nombre, valor));
        }
    }
    salida
}

/// "pid_1234_luid_0x00000000_0x0000D1A5_phys_0_eng_0_engtype_3D" → (0x0, 0xD1A5)
fn luid_de(instancia: &str) -> Option<Luid> {
    let resto = &instancia[instancia.find("luid_0x")? + 7..];
    let mut partes = resto.split('_');
    let alto = u32::from_str_radix(partes.next()?, 16).ok()?;
    let bajo = u32::from_str_radix(partes.next()?.strip_prefix("0x")?, 16).ok()?;
    Some((alto, bajo))
}

/// Las gráficas reales del equipo (sin el adaptador por software de Microsoft).
fn adaptadores() -> Vec<Gpu> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
    let mut lista = Vec::new();
    unsafe {
        let Ok(fabrica) = CreateDXGIFactory1::<IDXGIFactory1>() else { return lista };
        let mut i = 0;
        while let Ok(adaptador) = fabrica.EnumAdapters1(i) {
            i += 1;
            let Ok(desc) = adaptador.GetDesc1() else { continue };
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let luid = (desc.AdapterLuid.HighPart as u32, desc.AdapterLuid.LowPart);
            if lista.iter().any(|g: &Gpu| g.luid == luid) {
                continue;
            }
            let fin = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
            lista.push(Gpu {
                nombre: String::from_utf16_lossy(&desc.Description[..fin]),
                vram_total: desc.DedicatedVideoMemory as u64,
                uso: None,
                vram_usada: None,
                luid,
            });
        }
    }
    // la dedicada (más memoria propia) primero
    lista.sort_by(|a, b| b.vram_total.cmp(&a.vram_total));
    lista
}

pub(crate) fn ancho(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

unsafe fn desde_ancho(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn luid() {
        assert_eq!(super::luid_de("pid_1234_luid_0x00000000_0x0000D1A5_phys_0_eng_0_engtype_3D"), Some((0, 0xD1A5)));
        assert_eq!(super::luid_de("luid_0x00000001_0x0000ABCD_phys_0"), Some((1, 0xABCD)));
        assert_eq!(super::luid_de("otra cosa"), None);
    }
}
