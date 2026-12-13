//! Música en Windows: controles multimedia del sistema (lo que suena y sus botones) y el volumen de la app que suena.

use crate::hub::Hub;
use crate::musica::{self, Cancion, Orden};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Sesion, GlobalSystemMediaTransportControlsSessionManager as Gestor,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as EstadoRep,
};
use windows::Media::MediaPlaybackAutoRepeatMode as Repetir;
use windows::Storage::Streams::DataReader;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::core::Interface;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

/// 100 ns entre 1601 y 1970 (las fechas de Windows cuentan desde 1601)
const DE_1601_A_1970: i64 = 116_444_736_000_000_000;

struct Suscrita {
    sesion: Sesion,
    fichas: [i64; 3],
}

impl Drop for Suscrita {
    fn drop(&mut self) {
        let _ = self.sesion.RemoveMediaPropertiesChanged(self.fichas[0]);
        let _ = self.sesion.RemovePlaybackInfoChanged(self.fichas[1]);
        let _ = self.sesion.RemoveTimelinePropertiesChanged(self.fichas[2]);
    }
}

pub fn ejecutar(hub: Arc<Hub>, tx: Sender<Orden>, rx: Receiver<Orden>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let gestor = Gestor::RequestAsync().and_then(|o| o.join()).ok();
    if let Some(g) = &gestor {
        let t = tx.clone();
        let _ = g.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(Orden::CambioSesion);
            Ok(())
        }));
    }
    let mut suscrita: Option<Suscrita> = None;
    let mut cancion: Option<Cancion> = None;
    let mut volumen = Volumen::default();
    // al empezar, como si acabara de cambiar todo
    let mut pendiente = Some(Orden::CambioSesion);

    loop {
        let primera = match pendiente.take() {
            Some(o) => o,
            None => match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(o) => o,
                Err(RecvTimeoutError::Timeout) => {
                    // el volumen se mira cada segundo, solo con alguien mirando el panel
                    if hub.clientes() > 0 {
                        volumen.publicar(&hub);
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            },
        };
        // Windows avisa varias veces seguidas por un mismo cambio: se juntan todos los avisos que ya estén en cola.
        let (mut sesion_nueva, mut medios, mut estado) = (false, false, false);
        let mut ordenes = Vec::new();
        let apuntar = |o: Orden, s: &mut bool, m: &mut bool, e: &mut bool, ord: &mut Vec<Orden>| match o {
            Orden::CambioSesion => *s = true,
            Orden::CambioCancion => *m = true,
            Orden::CambioEstado => *e = true,
            otra => ord.push(otra),
        };
        apuntar(primera, &mut sesion_nueva, &mut medios, &mut estado, &mut ordenes);
        std::thread::sleep(Duration::from_millis(15));
        while let Ok(o) = rx.try_recv() {
            apuntar(o, &mut sesion_nueva, &mut medios, &mut estado, &mut ordenes);
        }

        for o in ordenes {
            match o {
                Orden::Volumen(v) => volumen.poner(v),
                Orden::Silencio(s) => volumen.silenciar(s),
                otra => {
                    if let Some(s) = &suscrita {
                        mando(&s.sesion, otra, cancion.as_ref());
                    }
                }
            }
            estado = true;
            volumen.publicar(&hub);
        }

        if sesion_nueva {
            suscrita = None;
            volumen.app = None;
            if let Some(s) = gestor.as_ref().and_then(|g| g.GetCurrentSession().ok()) {
                volumen.app = s.SourceAppUserModelId().ok().map(|h| musica::clave_app(&h.to_string())).filter(|k| !k.is_empty());
                suscrita = suscribir(s, &tx);
            }
            medios = true;
            estado = true;
            volumen.publicar(&hub);
        }
        let Some(s) = &suscrita else {
            if cancion.take().is_some() || sesion_nueva {
                musica::publicar_cancion(&hub, None);
            }
            continue;
        };
        let mut c = cancion.clone().unwrap_or_default();
        if medios {
            leer_medios(&s.sesion, &mut c);
            estado = true;
        }
        if estado {
            leer_estado(&s.sesion, &mut c);
        }
        if c.titulo.is_empty() && !c.sonando {
            if cancion.take().is_some() || sesion_nueva {
                musica::publicar_cancion(&hub, None);
            }
            continue;
        }
        if cancion.as_ref() != Some(&c) {
            musica::publicar_cancion(&hub, Some(&c));
            cancion = Some(c);
        }
    }
}

fn suscribir(sesion: Sesion, tx: &Sender<Orden>) -> Option<Suscrita> {
    let (t1, t2, t3) = (tx.clone(), tx.clone(), tx.clone());
    let f0 = sesion.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t1.send(Orden::CambioCancion);
        Ok(())
    }));
    let f1 = sesion.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t2.send(Orden::CambioEstado);
        Ok(())
    }));
    let f2 = sesion.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t3.send(Orden::CambioEstado);
        Ok(())
    }));
    Some(Suscrita { sesion, fichas: [f0.unwrap_or(0), f1.unwrap_or(0), f2.unwrap_or(0)] })
}

fn leer_medios(s: &Sesion, c: &mut Cancion) {
    c.app = s.SourceAppUserModelId().map(|h| musica::nombre_app(&h.to_string())).unwrap_or_default();
    let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|o| o.join()) else { return };
    c.titulo = p.Title().map(|h| h.to_string()).unwrap_or_default();
    c.artista = p.Artist().map(|h| h.to_string()).unwrap_or_default();
    c.album = p.AlbumTitle().map(|h| h.to_string()).unwrap_or_default();
    // la carátula: se lee entera (suelen ser 20-100 KB); la misma imagen da el mismo id y el móvil no la vuelve a pedir
    let leida = (|| -> windows::core::Result<(Vec<u8>, String)> {
        let flujo = p.Thumbnail()?.OpenReadAsync()?.join()?;
        let tam = flujo.Size()?;
        if tam == 0 || tam > 5 * 1024 * 1024 {
            return Err(windows::core::Error::empty());
        }
        let tipo = flujo.ContentType().map(|h| h.to_string()).unwrap_or_default();
        let lector = DataReader::CreateDataReader(&flujo)?;
        lector.LoadAsync(tam as u32)?.join()?;
        let mut b = vec![0u8; tam as usize];
        lector.ReadBytes(&mut b)?;
        Ok((b, tipo))
    })();
    c.caratula = match leida {
        Ok((b, tipo)) => musica::guardar_caratula(b, &tipo),
        Err(_) => None,
    };
}

fn leer_estado(s: &Sesion, c: &mut Cancion) {
    if let Ok(info) = s.GetPlaybackInfo() {
        c.sonando = info.PlaybackStatus().map(|e| e == EstadoRep::Playing).unwrap_or(false);
        if let Ok(m) = info.Controls() {
            c.puede_anterior = m.IsPreviousEnabled().unwrap_or(false);
            c.puede_siguiente = m.IsNextEnabled().unwrap_or(false);
            c.puede_alternar = m.IsPlayPauseToggleEnabled().unwrap_or(false) || m.IsPlayEnabled().unwrap_or(false) || m.IsPauseEnabled().unwrap_or(false);
            c.puede_posicion = m.IsPlaybackPositionEnabled().unwrap_or(false);
            c.puede_aleatorio = m.IsShuffleEnabled().unwrap_or(false);
            c.puede_repetir = m.IsRepeatEnabled().unwrap_or(false);
        }
        c.aleatorio = info.IsShuffleActive().and_then(|r| r.Value()).ok();
        c.repetir = info
            .AutoRepeatMode()
            .and_then(|r| r.Value())
            .ok()
            .map(|m| if m == Repetir::Track { "una" } else if m == Repetir::List { "todas" } else { "no" });
    }
    if let Ok(t) = s.GetTimelineProperties() {
        let ini = t.StartTime().map(|x| x.Duration).unwrap_or(0);
        let fin = t.EndTime().map(|x| x.Duration).unwrap_or(0);
        let pos = t.Position().map(|x| x.Duration).unwrap_or(0);
        let actualizado = t.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
        let ahora = musica::ahora_ms();
        c.dur_ms = ((fin - ini).max(0) / 10_000) as u64;
        let mut pos_ms = ((pos - ini).max(0) / 10_000) as u64;
        // Windows da la posición del último aviso del reproductor: se avanza hasta ahora si está sonando
        if c.sonando && actualizado > DE_1601_A_1970 {
            let desde = (actualizado - DE_1601_A_1970) / 10_000;
            pos_ms += ahora.saturating_sub(desde as u64);
        }
        c.pos_ms = if c.dur_ms > 0 { pos_ms.min(c.dur_ms) } else { pos_ms };
        c.marca_ms = ahora;
    }
}

fn mando(s: &Sesion, o: Orden, c: Option<&Cancion>) {
    let r = match o {
        Orden::Alternar => s.TryTogglePlayPauseAsync(),
        Orden::Siguiente => s.TrySkipNextAsync(),
        Orden::Anterior => s.TrySkipPreviousAsync(),
        Orden::Posicion(ms) => {
            let ini = s.GetTimelineProperties().and_then(|t| t.StartTime()).map(|x| x.Duration).unwrap_or(0);
            s.TryChangePlaybackPositionAsync(ini + ms as i64 * 10_000)
        }
        Orden::Aleatorio(si) => s.TryChangeShuffleActiveAsync(si),
        Orden::Repetir(m) => s.TryChangeAutoRepeatModeAsync(match m {
            "una" => Repetir::Track,
            "todas" => Repetir::List,
            _ => Repetir::None,
        }),
        _ => return,
    };
    let _ = c;
    if let Ok(op) = r {
        let _ = op.join();
    }
}

/// Nombre del programa de un proceso, en minúsculas y sin ".exe".
fn clave_proceso(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 520];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        (ok != 0).then(|| musica::clave_app(&String::from_utf16_lossy(&buf[..n as usize])))
    }
}

/// Volumen de la app que está sonando (Spotify, el navegador…), como en el mezclador de volumen de Windows.
/// Si no se encuentra su sonido (algún reproductor raro), se usa el volumen general.
#[derive(Default)]
struct Volumen {
    ep: Option<IAudioEndpointVolume>,
    sesiones: Option<IAudioSessionManager2>,
    buscado: Option<Instant>,
    /// la app que suena ahora, p. ej. "spotify"
    app: Option<String>,
}

impl Volumen {
    fn salida(&mut self) -> Option<&IAudioEndpointVolume> {
        // cada 10 s se vuelve a pedir la salida por defecto (por si enchufas unos auriculares)
        if self.buscado.is_none_or(|t| t.elapsed() > Duration::from_secs(10)) {
            self.buscado = Some(Instant::now());
            let disp = unsafe {
                CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .and_then(|e| e.GetDefaultAudioEndpoint(eRender, eMultimedia))
                    .ok()
            };
            self.ep = disp.as_ref().and_then(|d| unsafe { d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok() });
            self.sesiones = disp.as_ref().and_then(|d| unsafe { d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).ok() });
        }
        self.ep.as_ref()
    }

    /// Los volúmenes de la app que suena (un programa puede tener varios, p. ej. el navegador).
    fn de_la_app(&mut self) -> Vec<ISimpleAudioVolume> {
        self.salida();
        let (Some(app), Some(m)) = (self.app.clone(), self.sesiones.as_ref()) else { return Vec::new() };
        let mut v = Vec::new();
        unsafe {
            let Ok(lista) = m.GetSessionEnumerator() else { return v };
            for i in 0..lista.GetCount().unwrap_or(0) {
                let Ok(c) = lista.GetSession(i) else { continue };
                let Ok(c2) = c.cast::<IAudioSessionControl2>() else { continue };
                let Ok(pid) = c2.GetProcessId() else { continue };
                if pid != 0 && clave_proceso(pid).as_deref() == Some(app.as_str()) {
                    if let Ok(sv) = c.cast::<ISimpleAudioVolume>() {
                        v.push(sv);
                    }
                }
            }
        }
        v
    }

    fn publicar(&mut self, hub: &Hub) {
        if let Some(sv) = self.de_la_app().first() {
            unsafe {
                if let (Ok(n), Ok(m)) = (sv.GetMasterVolume(), sv.GetMute()) {
                    musica::publicar_volumen(hub, (n * 100.0).round() as u8, m.as_bool());
                    return;
                }
            }
        }
        let Some(ep) = self.salida() else { return };
        unsafe {
            let (Ok(n), Ok(m)) = (ep.GetMasterVolumeLevelScalar(), ep.GetMute()) else { return };
            musica::publicar_volumen(hub, (n * 100.0).round() as u8, m.as_bool());
        }
    }

    fn poner(&mut self, v: u8) {
        let app = self.de_la_app();
        if !app.is_empty() {
            for sv in app {
                unsafe {
                    let _ = sv.SetMasterVolume(v as f32 / 100.0, std::ptr::null());
                    if v > 0 {
                        let _ = sv.SetMute(false, std::ptr::null());
                    }
                }
            }
            return;
        }
        if let Some(ep) = self.salida() {
            unsafe {
                let _ = ep.SetMasterVolumeLevelScalar(v as f32 / 100.0, std::ptr::null());
                if v > 0 {
                    let _ = ep.SetMute(false, std::ptr::null());
                }
            }
        }
    }

    fn silenciar(&mut self, s: bool) {
        let app = self.de_la_app();
        if !app.is_empty() {
            for sv in app {
                unsafe {
                    let _ = sv.SetMute(s, std::ptr::null());
                }
            }
            return;
        }
        if let Some(ep) = self.salida() {
            unsafe {
                let _ = ep.SetMute(s, std::ptr::null());
            }
        }
    }
}
