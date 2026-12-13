//! Icono en la bandeja del sistema de Windows, con su menú, y el arranque con Windows.
//!
//! Este hilo (el principal) solo atiende los mensajes de Windows del icono: mientras no tocas el icono, está dormido.

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PostQuitMessage, TranslateMessage, MSG, SW_HIDE, SW_SHOWNORMAL,
};

const NOMBRE: &str = "Phone Deck";
const CLAVE_INICIO: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn ejecutar(puerto: u16) {
    let url = format!("http://127.0.0.1:{puerto}/");
    let menu = Menu::new();
    let abrir = MenuItem::new("Abrir Phone Deck", true, None);
    // el número que se escribe en la app del móvil al cambiar de red (se pone al día al pasar el ratón por el icono)
    let numero = MenuItem::new("Número para el móvil: …", false, None);
    arreglar_autoarranque();
    let inicio = CheckMenuItem::new("Iniciar con Windows", true, autoarranque_activo(), None);
    let actualizar = MenuItem::new("Buscar actualizaciones", true, None);
    let salir = MenuItem::new("Salir", true, None);
    let _ = menu.append_items(&[
        &abrir,
        &numero,
        &PredefinedMenuItem::separator(),
        &inicio,
        &actualizar,
        &PredefinedMenuItem::separator(),
        &salir,
    ]);

    let icono_bandeja = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false) // clic izquierdo: abre la página; clic derecho: el menú
        .with_tooltip(NOMBRE)
        .with_icon(icono())
        .build()
        .expect("icono de la bandeja");

    let mut ultimo: Option<Option<String>> = None;
    let mut nueva_vista: Option<String> = None;
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        let r = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if r == 0 || r == -1 {
            break; // WM_QUIT
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let ahora = crate::wifi::NUMERO.read().unwrap().clone();
        if ultimo.as_ref() != Some(&ahora) {
            let texto = match &ahora {
                Some(n) => format!("Número para el móvil: {n}"),
                None => "Sin red de casa".to_string(),
            };
            numero.set_text(&texto);
            let _ = icono_bandeja.set_tooltip(Some(format!("{NOMBRE} · {texto}")));
            ultimo = Some(ahora);
        }
        // hay versión nueva: el menú lo dice (y al pulsarlo se abre la página del PC, donde está el botón)
        let nueva = crate::actualizar::hay_nueva();
        if nueva != nueva_vista {
            actualizar.set_text(match &nueva {
                Some(v) => format!("★ Actualizar a la versión {v}"),
                None => "Buscar actualizaciones".to_string(),
            });
            nueva_vista = nueva;
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                abrir_navegador(&url);
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == abrir.id() {
                abrir_navegador(&url);
            } else if ev.id == actualizar.id() {
                abrir_navegador(&format!("{url}#actualizar"));
            } else if ev.id == inicio.id() {
                let quiero = inicio.is_checked();
                if set_autoarranque(quiero).is_err() {
                    inicio.set_checked(!quiero);
                }
            } else if ev.id == salir.id() {
                unsafe { PostQuitMessage(0) };
            }
        }
    }
}

pub fn abrir_navegador(url: &str) {
    let ancho = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verbo, destino) = (ancho("open"), ancho(url));
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), verbo.as_ptr(), destino.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    }
}

/// Deja pasar al panel por el cortafuegos de Windows en cualquier red (también las «públicas»), solo desde la red local.
/// Borra antes las reglas que Windows creó solo para este .exe (si en su aviso marcaste solo «privadas», también crea una
/// que lo BLOQUEA en las públicas). Pide permiso de administrador una vez (la ventana azul de Windows).
pub fn abrir_cortafuegos() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
    let orden = format!(
        "/c \"netsh advfirewall firewall delete rule name=all program=\"{exe}\" & \
         netsh advfirewall firewall add rule name=\"Phone Deck\" dir=in action=allow program=\"{exe}\" \
         protocol=TCP localport=8767,8768 remoteip=localsubnet profile=any\""
    );
    let ancho = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verbo, programa, args) = (ancho("runas"), ancho("cmd.exe"), ancho(&orden));
    let r = unsafe {
        ShellExecuteW(std::ptr::null_mut(), verbo.as_ptr(), programa.as_ptr(), args.as_ptr(), std::ptr::null(), SW_HIDE)
    };
    if r as isize > 32 {
        Ok(())
    } else {
        Err("Windows no dio permiso (¿pulsaste «No» en la ventana azul?).".into())
    }
}

/// Valor que se guarda en el registro: la ruta de este .exe entre comillas.
fn orden_inicio() -> Option<String> {
    std::env::current_exe().ok().map(|p| format!("\"{}\"", p.display()))
}

/// Está activado si el registro apunta a ESTE .exe (si lo moviste de carpeta, cuenta como desactivado).
fn autoarranque_activo() -> bool {
    let clave = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(CLAVE_INICIO);
    match (clave.and_then(|k| k.get_value::<String, _>(NOMBRE)), orden_inicio()) {
        (Ok(v), Some(o)) => v.eq_ignore_ascii_case(&o),
        _ => false,
    }
}

/// Si «Iniciar con Windows» estaba puesto pero apunta a otro .exe (lo moviste o bajaste uno nuevo con otro nombre),
/// pasa a apuntar a este, el que acabas de abrir. Así al actualizar no hay que volver a marcarlo.
fn arreglar_autoarranque() {
    let Ok(clave) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(CLAVE_INICIO) else { return };
    if clave.get_value::<String, _>(NOMBRE).is_ok() && !autoarranque_activo() {
        let _ = set_autoarranque(true);
    }
}

/// Sin permisos de administrador: es la lista de inicio de tu usuario (la misma que ves en Administrador de tareas › Inicio).
fn set_autoarranque(activar: bool) -> std::io::Result<()> {
    let (clave, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(CLAVE_INICIO)?;
    if activar {
        clave.set_value(NOMBRE, &orden_inicio().unwrap_or_default())
    } else {
        match clave.delete_value(NOMBRE) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// El icono se dibuja aquí mismo (32×32): un cuadrado redondeado con degradado azul-violeta y un "cristal" claro dentro.
fn icono() -> Icon {
    const N: u32 = 32;
    let mut px = Vec::with_capacity((N * N * 4) as usize);
    let dentro = |x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        let cx = x.clamp(x0 + r, x1 - r);
        let cy = y.clamp(y0 + r, y1 - r);
        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        (r + 0.5 - d).clamp(0.0, 1.0) // suavizado del borde
    };
    for y in 0..N {
        for x in 0..N {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let fondo = dentro(fx, fy, 1.0, 1.0, 31.0, 31.0, 8.0);
            let t = (fx + fy) / 64.0;
            let (mut r, mut g, mut b) = (40.0 + 120.0 * t, 110.0 - 40.0 * t, 255.0 - 20.0 * t);
            let cristal = dentro(fx, fy, 8.0, 9.0, 24.0, 23.0, 4.0) * 0.85;
            r += (255.0 - r) * cristal;
            g += (255.0 - g) * cristal;
            b += (255.0 - b) * cristal;
            px.extend_from_slice(&[r as u8, g as u8, b as u8, (fondo * 255.0) as u8]);
        }
    }
    Icon::from_rgba(px, N, N).expect("icono")
}
