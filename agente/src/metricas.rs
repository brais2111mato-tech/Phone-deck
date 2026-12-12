//! Lectura de los datos del sistema con `sysinfo`.
//!
//! - Solo se mide mientras hay alguien conectado; sin clientes el bucle duerme y no gasta nada.
//! - Cada lectura se redondea (p. ej. la RAM a MB) para que el ruido no cuente como cambio.
//! - Se refresca solo lo que hace falta: nunca la lista completa de procesos, que es lo caro.

use crate::hub::Hub;
use serde_json::{json, Map, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};
use sysinfo::{
    CpuRefreshKind, DiskRefreshKind, Disks, MemoryRefreshKind, Networks, Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind,
    System,
};

const INTERVALO: Duration = Duration::from_secs(1);
/// El espacio libre de los discos cambia despacio: basta con mirarlo cada 30 s.
const CADA_ESPACIO: u32 = 30;
/// Las temperaturas cambian despacio: cada 3 s.
const CADA_TEMP: u32 = 3;
/// El consumo del propio agente, cada 5 s.
const CADA_AGENTE: u32 = 5;

const MB: f64 = 1024.0 * 1024.0;

pub async fn bucle(hub: Arc<Hub>) {
    let mut lector = Lector::nuevo();
    loop {
        // Sin clientes: a dormir hasta que entre uno.
        while hub.clientes() == 0 {
            hub.despertar.notified().await;
        }
        lector.reiniciar();
        let mut vuelta: u32 = 0;
        let mut proximo = tokio::time::Instant::now();
        while hub.clientes() > 0 {
            hub.publicar(lector.leer(vuelta));
            vuelta = vuelta.wrapping_add(1);
            proximo += INTERVALO;
            tokio::time::sleep_until(proximo).await;
        }
        // Al quedarse sin clientes se suelta lo que más memoria ocupa; se vuelve a crear al volver alguien.
        lector.vaciar();
    }
}

struct Lector {
    sys: System,
    redes: Option<Networks>,
    discos: Option<Disks>,
    #[cfg(windows)]
    gpus: Option<crate::gpu_windows::LectorGpu>,
    #[cfg(windows)]
    temps: Option<crate::temperatura_windows::LectorTemperatura>,
    #[cfg(not(windows))]
    temps: Option<sysinfo::Components>,
    ultima: Instant,
    pid: Option<Pid>,
    nucleos: f32,
}

impl Lector {
    fn nuevo() -> Self {
        let sys = System::new_with_specifics(
            RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing().with_usage()).with_memory(MemoryRefreshKind::nothing().with_ram()),
        )
        .expect("no se pudo leer la información del sistema");
        let nucleos = sys.cpus().len().max(1) as f32;
        Self { sys, redes: None, discos: None, #[cfg(windows)] gpus: None, temps: None, ultima: Instant::now(), pid: sysinfo::get_current_pid().ok(), nucleos }
    }

    fn reiniciar(&mut self) {
        self.sys.refresh_cpu_usage();
        self.redes = Networks::new_with_refreshed_list().ok();
        self.discos = Disks::new_with_refreshed_list().ok();
        #[cfg(windows)]
        {
            self.gpus = crate::gpu_windows::LectorGpu::nuevo();
            self.temps = crate::temperatura_windows::LectorTemperatura::nuevo();
        }
        #[cfg(not(windows))]
        {
            self.temps = sysinfo::Components::new_with_refreshed_list().ok();
        }
        self.ultima = Instant::now();
    }

    fn vaciar(&mut self) {
        self.redes = None;
        self.discos = None;
        self.temps = None;
        #[cfg(windows)]
        {
            self.gpus = None;
        }
    }

    fn leer(&mut self, vuelta: u32) -> Map<String, Value> {
        let ahora = Instant::now();
        let seg = ahora.duration_since(self.ultima).as_secs_f64().max(0.001);
        self.ultima = ahora;
        let mut m = Map::new();

        // CPU (uso total, 0-100)
        self.sys.refresh_cpu_usage();
        m.insert("cpu".into(), json!({ "uso": dec1(self.sys.global_cpu_usage() as f64) }));

        // RAM
        self.sys.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        m.insert(
            "ram".into(),
            json!({ "usadaMb": (self.sys.used_memory() as f64 / MB).round(), "totalMb": (self.sys.total_memory() as f64 / MB).round() }),
        );

        // Red: suma de las interfaces reales (sin bucle local ni adaptadores virtuales)
        if let Some(redes) = self.redes.as_mut() {
            redes.refresh(true);
            let (mut baja, mut sube) = (0u64, 0u64);
            for (nombre, datos) in redes.iter() {
                if es_red_virtual(&nombre.to_string_lossy()) {
                    continue;
                }
                baja += datos.received();
                sube += datos.transmitted();
            }
            m.insert("red".into(), json!({ "bajadaKbs": kb_s(baja, seg), "subidaKbs": kb_s(sube, seg) }));
        }

        // Disco: lectura/escritura cada segundo; espacio cada 30 s
        if let Some(discos) = self.discos.as_mut() {
            let espacio = vuelta % CADA_ESPACIO == 0;
            // disco a disco, sin volver a buscar la lista de discos cada segundo
            let que = if espacio { DiskRefreshKind::nothing().with_io_usage().with_storage() } else { DiskRefreshKind::nothing().with_io_usage() };
            let (mut lee, mut escribe) = (0u64, 0u64);
            let mut unidades = Vec::new();
            let mut vistos = Vec::new();
            for d in discos.iter_mut() {
                d.refresh_specifics(que);
                let u = d.usage();
                lee += u.read_bytes;
                escribe += u.written_bytes;
                let total = d.total_space();
                let nombre = d.mount_point().to_string_lossy().trim_end_matches('\\').to_string();
                if total < 1_000_000_000 || vistos.contains(&nombre) || !es_unidad_real(&nombre) {
                    continue;
                }
                vistos.push(nombre.clone());
                let usado = total.saturating_sub(d.available_space());
                // a 0,1 GB: el espacio libre baila un poco todo el rato
                unidades.push(json!({ "nombre": nombre, "usadoGb": dec1(usado as f64 / 1e9), "totalGb": dec1(total as f64 / 1e9) }));
            }
            m.insert("disco".into(), json!({ "lecturaKbs": kb_s(lee, seg), "escrituraKbs": kb_s(escribe, seg) }));
            // las unidades van en su propia clave, para que no se reenvíen cada segundo con la lectura/escritura
            if espacio {
                m.insert("unidades".into(), Value::Array(unidades));
            }
        }

        // GPU (uso como en el Administrador de tareas y memoria de vídeo de toda la gráfica)
        #[cfg(windows)]
        if let Some(lector) = self.gpus.as_mut() {
            lector.refrescar();
            let lista: Vec<Value> = lector
                .gpus
                .iter()
                .map(|g| {
                    json!({
                        "nombre": g.nombre,
                        "uso": g.uso.map(dec1),
                        "vramUsadaMb": g.vram_usada.map(|b| (b as f64 / MB).round()),
                        "vramTotalMb": (g.vram_total as f64 / MB).round(),
                    })
                })
                .collect();
            m.insert("gpu".into(), Value::Array(lista));
        }

        // Temperaturas (en grados enteros: los decimales solo serían ruido)
        if vuelta % CADA_TEMP == 0 {
            let (cpu, gpu) = self.temperaturas();
            m.insert("temp".into(), json!({ "cpu": cpu.map(f64::round), "gpu": gpu.map(f64::round) }));
        }

        // Lo que gasta este mismo programa, para poder enseñártelo en la página
        if vuelta % CADA_AGENTE == 0 {
            if let Some(pid) = self.pid {
                self.sys.refresh_processes_specifics(
                    ProcessesToUpdate::Some(&[pid]),
                    false,
                    ProcessRefreshKind::nothing().with_memory().with_cpu(),
                );
                if let Some(p) = self.sys.process(pid) {
                    m.insert(
                        "agente".into(),
                        json!({ "ramMb": dec1(p.memory() as f64 / MB), "cpu": dec1((p.cpu_usage() / self.nucleos) as f64) }),
                    );
                }
            }
        }
        m
    }
}

impl Lector {
    #[cfg(windows)]
    fn temperaturas(&mut self) -> (Option<f64>, Option<f64>) {
        // A la gráfica NVIDIA solo se le pregunta si ya está trabajando (si no, se despertaría solo para eso).
        let nvidia_trabajando = self
            .gpus
            .as_ref()
            .and_then(|l| l.gpus.iter().find(|g| g.nombre.to_ascii_lowercase().contains("nvidia")))
            .is_some_and(|g| g.uso.unwrap_or(0.0) >= 1.0 || g.vram_usada.unwrap_or(0) > 64 * 1024 * 1024);
        let Some(t) = self.temps.as_mut() else { return (None, None) };
        (t.cpu(), t.gpu_nvidia(nvidia_trabajando))
    }

    #[cfg(not(windows))]
    fn temperaturas(&mut self) -> (Option<f64>, Option<f64>) {
        let Some(c) = self.temps.as_mut() else { return (None, None) };
        c.refresh(false);
        let mut cpu: Option<f64> = None;
        let mut gpu: Option<f64> = None;
        for comp in c.iter() {
            let Some(t) = comp.temperature().map(|t| t as f64).filter(|t| (5.0..120.0).contains(t)) else { continue };
            let n = comp.label().to_ascii_lowercase();
            if ["package", "tctl", "tdie", "coretemp", "k10temp", "cpu"].iter().any(|x| n.contains(x)) {
                cpu = Some(cpu.map_or(t, |v| v.max(t)));
            } else if ["amdgpu", "nvidia", "gpu", "radeon", "nouveau"].iter().any(|x| n.contains(x)) {
                gpu = Some(gpu.map_or(t, |v| v.max(t)));
            }
        }
        (cpu, gpu)
    }
}

fn dec1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn kb_s(bytes: u64, seg: f64) -> f64 {
    (bytes as f64 / 1024.0 / seg).round()
}

fn es_red_virtual(nombre: &str) -> bool {
    let n = nombre.to_ascii_lowercase();
    n == "lo"
        || ["loopback", "vethernet", "wfp", "qos", "filter", "npcap", "virtualbox", "vmware", "hyper-v", "docker", "veth", "br-", "tailscale", "wsl"]
            .iter()
            .any(|x| n.contains(x))
}

fn es_unidad_real(nombre: &str) -> bool {
    if cfg!(windows) {
        true
    } else {
        // en Linux hay montones de montajes internos; solo interesan la raíz, /home y los discos montados
        nombre == "/" || nombre.starts_with("/home") || nombre.starts_with("/mnt") || nombre.starts_with("/media")
    }
}
