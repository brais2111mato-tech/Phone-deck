//! Temperaturas en Windows, sin permisos de administrador y sin programas extra.
//!
//! - Equipo/CPU: contador del sistema "Thermal Zone Information" (la zona térmica ACPI que da la placa). En muchos
//!   portátiles sigue de cerca a la CPU; en algunos equipos no existe o da un valor fijo, y entonces no se enseña.
//! - Gráfica NVIDIA: la biblioteca nvml.dll que instala el propio driver. Solo se le pregunta mientras la gráfica ya está
//!   trabajando: preguntarle con la gráfica dormida la despertaría y gastaría batería.

use crate::gpu_windows::{ancho, leer};
use std::ffi::c_void;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhOpenQueryW, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
};

pub struct LectorTemperatura {
    consulta: PDH_HQUERY,
    zonas: PDH_HCOUNTER,
    /// el contador en décimas de kelvin (Windows 10 2004+) o en kelvin
    decimas: bool,
    nvml: Option<Nvml>,
    nvml_probado: bool,
    /// lecturas anteriores de la zona térmica: si nunca cambia, es un valor de relleno de la placa
    vistas: Vec<i32>,
}

impl LectorTemperatura {
    pub fn nuevo() -> Option<Self> {
        unsafe {
            let mut consulta: PDH_HQUERY = std::ptr::null_mut();
            if PdhOpenQueryW(std::ptr::null(), 0, &mut consulta) != 0 {
                return None;
            }
            let mut zonas: PDH_HCOUNTER = std::ptr::null_mut();
            let mut decimas = true;
            if PdhAddEnglishCounterW(consulta, ancho(r"\Thermal Zone Information(*)\High Precision Temperature").as_ptr(), 0, &mut zonas) != 0 {
                decimas = false;
                if PdhAddEnglishCounterW(consulta, ancho(r"\Thermal Zone Information(*)\Temperature").as_ptr(), 0, &mut zonas) != 0 {
                    zonas = std::ptr::null_mut();
                }
            }
            Some(Self { consulta, zonas, decimas, nvml: None, nvml_probado: false, vistas: Vec::new() })
        }
    }

    /// Temperatura del equipo en °C (la zona más caliente), si la placa la da y es creíble.
    pub fn cpu(&mut self) -> Option<f64> {
        if self.zonas.is_null() || unsafe { PdhCollectQueryData(self.consulta) } != 0 {
            return None;
        }
        let max = leer(self.zonas, PDH_FMT_DOUBLE)
            .into_iter()
            .map(|(_, v)| v.as_f64() / if self.decimas { 10.0 } else { 1.0 } - 273.15)
            .filter(|c| (15.0..115.0).contains(c))
            .fold(f64::NAN, f64::max);
        if max.is_nan() {
            return None;
        }
        // Algunas placas devuelven siempre lo mismo (p. ej. 27,8 °C). Tras un rato sin ningún cambio, se deja de enseñar.
        let r = max.round() as i32;
        if self.vistas.len() < 40 {
            self.vistas.push(r);
        }
        if self.vistas.len() >= 40 && self.vistas.iter().all(|&x| x == self.vistas[0]) {
            return None;
        }
        Some(max)
    }

    /// Temperatura de la gráfica NVIDIA, solo si `despierta` (la gráfica ya está trabajando).
    pub fn gpu_nvidia(&mut self, despierta: bool) -> Option<f64> {
        if !despierta {
            return None;
        }
        if !self.nvml_probado {
            self.nvml_probado = true;
            self.nvml = Nvml::cargar();
        }
        self.nvml.as_ref()?.temperatura()
    }
}

impl Drop for LectorTemperatura {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.consulta);
        }
        if let Some(n) = &self.nvml {
            unsafe { (n.apagar)() };
        }
    }
}

type FnInit = unsafe extern "C" fn() -> i32;
type FnHandle = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type FnTemp = unsafe extern "C" fn(*mut c_void, i32, *mut u32) -> i32;

struct Nvml {
    apagar: FnInit,
    temp: FnTemp,
    dispositivo: *mut c_void,
}

impl Nvml {
    fn cargar() -> Option<Self> {
        unsafe {
            // Solo desde System32 (o la carpeta de NVIDIA): nunca una nvml.dll que alguien deje junto al programa.
            let mut lib = LoadLibraryExW(ancho("nvml.dll").as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if lib.is_null() {
                lib = LoadLibraryExW(ancho(r"C:\Program Files\NVIDIA Corporation\NVSMI\nvml.dll").as_ptr(), std::ptr::null_mut(), 0);
            }
            if lib.is_null() {
                return None;
            }
            let f = |n: &[u8]| GetProcAddress(lib, n.as_ptr());
            let init: FnInit = std::mem::transmute(f(b"nvmlInit_v2\0")?);
            let apagar: FnInit = std::mem::transmute(f(b"nvmlShutdown\0")?);
            let handle: FnHandle = std::mem::transmute(f(b"nvmlDeviceGetHandleByIndex_v2\0")?);
            let temp: FnTemp = std::mem::transmute(f(b"nvmlDeviceGetTemperature\0")?);
            if init() != 0 {
                return None;
            }
            let mut dispositivo = std::ptr::null_mut();
            if handle(0, &mut dispositivo) != 0 {
                apagar();
                return None;
            }
            Some(Self { apagar, temp, dispositivo })
        }
    }

    fn temperatura(&self) -> Option<f64> {
        let mut t = 0u32;
        // 0 = NVML_TEMPERATURE_GPU
        (unsafe { (self.temp)(self.dispositivo, 0, &mut t) } == 0 && t > 0 && t < 130).then_some(t as f64)
    }
}
