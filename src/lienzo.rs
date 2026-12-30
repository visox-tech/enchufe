//! Mapa de bits propio, texto y letras. Mismo dibujo que Atajo.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;

use crate::cristal;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Mapa de bits de 32 bits que GDI y nosotros podemos escribir.
pub struct Lienzo {
    pub dc: HDC,
    bmp: HBITMAP,
    antes: HGDIOBJ,
    px: *mut u32,
    pub w: usize,
    pub h: usize,
}

impl Lienzo {
    pub unsafe fn nuevo(w: usize, h: usize) -> Option<Self> {
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w as i32;
        bi.bmiHeader.biHeight = -(h as i32);
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            return None;
        }
        let antes = SelectObject(dc, bmp);
        Some(Lienzo { dc, bmp, antes, px: bits as _, w, h })
    }

    pub fn px(&mut self) -> &mut [u32] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.px, self.w * self.h)
        }
    }
}

impl Drop for Lienzo {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.antes);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

pub unsafe fn fuente(alto: f32, peso: u32, letra: &str) -> HFONT {
    CreateFontW(
        -alto.round() as i32, 0, 0, 0, peso as i32, 0, 0, 0, DEFAULT_CHARSET as _, OUT_DEFAULT_PRECIS as _,
        CLIP_DEFAULT_PRECIS as _, ANTIALIASED_QUALITY as _, 0, wide(letra).as_ptr(),
    )
}

/// Escribe una línea centrada en vertical y devuelve su ancho.
/// GDI dibuja blanco sobre negro y eso sirve de máscara.
pub unsafe fn escribir(
    l: &mut Lienzo, trazo: &mut Lienzo, fuente: HFONT, t: &str, caja: (f32, f32, f32, f32), color: u32, alinear: DRAW_TEXT_FORMAT,
) -> f32 {
    if caja.2 < 1.0 {
        return 0.0;
    }
    let (x, y, w, h) = (caja.0 as usize, caja.1 as usize, (caja.2 as usize).min(trazo.w), (caja.3 as usize).min(trazo.h));
    trazo.px().fill(0);
    let antes = SelectObject(trazo.dc, fuente);
    SetBkMode(trazo.dc, TRANSPARENT as _);
    SetTextColor(trazo.dc, 0xFFFFFF);
    let t = wide(t);
    let mut r = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
    DrawTextW(trazo.dc, t.as_ptr(), -1, &mut r, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | alinear);
    let mut m = SIZE { cx: 0, cy: 0 };
    GetTextExtentPoint32W(trazo.dc, t.as_ptr(), t.len() as i32 - 1, &mut m);
    SelectObject(trazo.dc, antes);

    let (tw, lw) = (trazo.w, l.w);
    let mascara = trazo.px();
    let px = l.px();
    for j in 0..h {
        for i in 0..w {
            let a = mascara[j * tw + i] >> 8 & 255;
            if a > 0 {
                if let Some(p) = px.get_mut((y + j) * lw + x + i) {
                    cristal::sobre(p, color, a);
                }
            }
        }
    }
    (m.cx as f32).min(w as f32)
}

/// Ancho de una letra de una fuente de ancho fijo.
pub unsafe fn paso(l: &Lienzo, fuente: HFONT) -> f32 {
    let antes = SelectObject(l.dc, fuente);
    let mut m = SIZE { cx: 0, cy: 0 };
    GetTextExtentPoint32W(l.dc, wide("MMMMMMMMMM").as_ptr(), 10, &mut m);
    SelectObject(l.dc, antes);
    (m.cx as f32 / 10.0).max(1.0)
}

/// Pinta un trazo de grosor `2 g` según la distancia a la figura.
fn trazar(px: &mut [u32], w: usize, (cx, cy): (f32, f32), alcance: f32, g: f32, color: u32, d: impl Fn(f32, f32) -> f32) {
    for y in (cy - alcance) as usize..(cy + alcance) as usize {
        for x in (cx - alcance) as usize..(cx + alcance) as usize {
            let k = (g + 0.5 - d(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy)).clamp(0.0, 1.0);
            if k > 0.0 {
                cristal::sobre(&mut px[y * w + x], color, (k * 255.0) as u32);
            }
        }
    }
}

fn segmento(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((x - a.0 - t * dx).powi(2) + (y - a.1 - t * dy).powi(2)).sqrt()
}

pub fn lupa(px: &mut [u32], w: usize, c: (f32, f32), e: f32, color: u32) {
    let r = 5.6 * e;
    let (a, b) = (r * 0.72, r * 0.72 + 4.0 * e);
    trazar(px, w, c, 12.0 * e, 0.85 * e, color, |x, y| ((x * x + y * y).sqrt() - r).abs().min(segmento(x, y, (a, a), (b, b))));
}

/// Punta de flecha. `lado` es 1.0 hacia la derecha y -1.0 hacia la izquierda.
pub fn flecha(px: &mut [u32], w: usize, c: (f32, f32), e: f32, lado: f32, color: u32) {
    let (a, b) = (2.2 * e * lado, 4.2 * e);
    trazar(px, w, c, 8.0 * e, 0.8 * e, color, |x, y| segmento(x, y, (-a, -b), (a, 0.0)).min(segmento(x, y, (a, 0.0), (-a, b))));
}
