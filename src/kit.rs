//! Mensajes entre las aplicaciones de Visox Kit. Este archivo es igual en Atajo y en Enchufe.
//! Van por WM_COPYDATA: solo dentro de esta sesión de Windows, sin red ni archivos.

use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_COPYDATA};

/// Atajo pide los proyectos. Enchufe responde después con `LISTA`.
pub const PEDIR_LISTA: usize = 0x564B_0001;
/// Atajo pide encender lo que tiene ese identificador.
pub const ENCENDER: usize = 0x564B_0002;
/// Atajo pide ver las acciones de un servicio: identificador, ruta y ventana a la que volver.
pub const MOSTRAR: usize = 0x564B_0003;
/// Proyectos. Primera línea: versión, Docker y, si no se pudo encender, por qué. Docker es `1` encendido,
/// `0` apagado, `2` apagado pero Enchufe puede encenderlo o `3` encendiendo. Luego una línea por fila, con campos separados
/// por tabulador: identificador, ruta, proyecto, servicio, puerto, marcas, avance, fallos, nota y otros nombres.
/// Marcas: `e` encendido, `w` web, `m` con problemas.
pub const LISTA: usize = 0x564B_0004;
/// Atajo pide encender Docker Desktop.
pub const ENCENDER_DOCKER: usize = 0x564B_0005;
pub const VERSION: &str = "1";

/// Devuelve si la otra aplicación aceptó el mensaje. No debe llamarse con el estado prestado: puede contestar dentro.
pub unsafe fn enviar(a: HWND, de: HWND, que: usize, texto: &str) -> bool {
    let d = COPYDATASTRUCT { dwData: que, cbData: texto.len() as u32, lpData: texto.as_ptr() as _ };
    let mut r = 0;
    let l = &d as *const COPYDATASTRUCT as LPARAM;
    SendMessageTimeoutW(a, WM_COPYDATA, de as WPARAM, l, SMTO_ABORTIFHUNG, 1000, &mut r) != 0 && r == 1
}

pub unsafe fn recibir(l: LPARAM) -> Option<(usize, String)> {
    let d = (l as *const COPYDATASTRUCT).as_ref()?;
    if d.cbData > 1 << 20 || (d.lpData.is_null() && d.cbData > 0) {
        return None;
    }
    let b = if d.cbData == 0 { &[] } else { std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize) };
    Some((d.dwData, std::str::from_utf8(b).ok()?.to_owned()))
}
