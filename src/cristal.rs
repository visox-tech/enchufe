//! Cristal dibujado por CPU a partir de una foto de lo que hay detrás.
//! Los píxeles son 0xAARRGGBB; en el lienzo van premultiplicados.

pub struct Imagen {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

#[derive(Clone, Copy)]
pub struct Caja {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub r: f32,
}

type Rgb = [f32; 3];

fn rgb(p: u32) -> Rgb {
    [(p >> 16 & 255) as f32, (p >> 8 & 255) as f32, (p & 255) as f32]
}

fn mezcla(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn luma(c: Rgb) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

impl Imagen {
    fn en(&self, x: f32, y: f32) -> Rgb {
        let x = x.clamp(0.0, (self.w - 1) as f32);
        let y = y.clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let t = |x: usize, y: usize| rgb(self.px[y * self.w + x]);
        mezcla(mezcla(t(x0, y0), t(x1, y0), fx), mezcla(t(x0, y1), t(x1, y1), fx), fy)
    }

    /// Solo las primeras `h` filas: lo que no se ve no hace falta desenfocarlo.
    pub fn hasta(&self, h: usize) -> Imagen {
        let h = h.min(self.h);
        Imagen { w: self.w, h, px: self.px[..self.w * h].to_vec() }
    }

    /// Mitad de tamaño y tres pasadas de media: parecido a un desenfoque gaussiano.
    pub fn borrosa(&self, radio: usize) -> Imagen {
        let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
        let mut px = vec![0u32; w * h];
        for y in 0..h {
            for x in 0..w {
                let (a, b) = ((x * 2).min(self.w - 1), (y * 2).min(self.h - 1));
                let (c, d) = ((a + 1).min(self.w - 1), (b + 1).min(self.h - 1));
                let q = [self.px[b * self.w + a], self.px[b * self.w + c], self.px[d * self.w + a], self.px[d * self.w + c]];
                let s = |k: u32| q.iter().map(|p| p >> k & 255).sum::<u32>() / 4;
                px[y * w + x] = s(16) << 16 | s(8) << 8 | s(0);
            }
        }
        let mut otra = px.clone();
        for _ in 0..3 {
            for y in 0..h {
                media(&px[y * w..], &mut otra[y * w..], w, 1, radio);
            }
            for x in 0..w {
                media(&otra[x..], &mut px[x..], h, w, radio);
            }
        }
        Imagen { w, h, px }
    }
}

fn media(de: &[u32], a: &mut [u32], n: usize, paso: usize, r: usize) {
    let v = |i: isize| de[i.clamp(0, n as isize - 1) as usize * paso];
    let r = r as isize;
    let total = (2 * r + 1) as u32;
    let mut s = [0u32; 3];
    for i in -r..=r {
        let p = v(i);
        s[0] += p >> 16 & 255;
        s[1] += p >> 8 & 255;
        s[2] += p & 255;
    }
    for i in 0..n as isize {
        a[i as usize * paso] = (s[0] / total) << 16 | (s[1] / total) << 8 | s[2] / total;
        let (e, f) = (v(i + r + 1), v(i - r));
        s[0] = s[0] + (e >> 16 & 255) - (f >> 16 & 255);
        s[1] = s[1] + (e >> 8 & 255) - (f >> 8 & 255);
        s[2] = s[2] + (e & 255) - (f & 255);
    }
}

/// Distancia al borde (negativa dentro) y dirección hacia fuera.
fn borde(x: f32, y: f32, c: Caja) -> (f32, f32, f32) {
    let (px, py) = (x - c.x - c.w / 2.0, y - c.y - c.h / 2.0);
    let (qx, qy) = (px.abs() - (c.w / 2.0 - c.r), py.abs() - (c.h / 2.0 - c.r));
    if qx > 0.0 && qy > 0.0 {
        let l = (qx * qx + qy * qy).sqrt().max(1e-4);
        (l - c.r, qx / l * px.signum(), qy / l * py.signum())
    } else if qx > qy {
        (qx - c.r, px.signum(), 0.0)
    } else {
        (qy - c.r, 0.0, py.signum())
    }
}

const TINTE: Rgb = [15.0, 12.0, 22.0];

/// Cuánto oscurecer para que el texto claro se lea también sobre una página blanca.
pub fn tinte_para(fondo: &Imagen, c: Caja) -> f32 {
    let (mut v, mut y) = (Vec::with_capacity(1024), c.y);
    while y < c.y + c.h {
        let mut x = c.x;
        while x < c.x + c.w {
            v.push(luma(fondo.en(x / 2.0, y / 2.0)) as u32);
            x += 12.0;
        }
        y += 12.0;
    }
    v.sort_unstable();
    let claro = v.get(v.len() * 9 / 10).copied().unwrap_or(0) as f32;
    // El 10 % más claro no debe pasar de 88 de 255 tras el tinte.
    (1.0 - (88.0 - 13.0) / (claro - 13.0).max(1.0)).clamp(0.46, 0.80)
}

/// Pinta el panel de cristal y su sombra. `foto` cubre exactamente el lienzo.
pub fn cristal(lienzo: &mut [u32], w: usize, foto: &Imagen, borrosa: &Imagen, c: Caja, esc: f32, tinte: f32) {
    let h = lienzo.len() / w;
    let (aro, sombra) = (15.0 * esc, 24.0 * esc);
    // El centro no dobla la imagen: se tiñe a media resolución y se amplía con enteros.
    let tenida: Vec<u32> = borrosa
        .px
        .iter()
        .map(|p| {
            let col = rgb(*p);
            let col = mezcla(mezcla([luma(col); 3], col, 1.35), TINTE, tinte);
            let k = |v: f32| v.clamp(0.0, 255.0) as u32;
            k(col[0]) << 16 | k(col[1]) << 8 | k(col[2])
        })
        .collect();
    let (bw, bh) = (borrosa.w, borrosa.h);
    let hueco = aro.max(c.r) + 1.0;
    let (x0, x1) = ((c.x + aro + 1.0) as usize, (c.x + c.w - aro - 1.0) as usize);
    let (y0, y1) = ((c.y + hueco) as usize, (c.y + c.h - hueco) as usize);
    for y in 0..h {
        for x in 0..w {
            if (x0..x1).contains(&x) && (y0..y1).contains(&y) {
                let (i, j) = ((x / 2).min(bw - 1), (y / 2).min(bh - 1));
                let i2 = if x & 1 == 0 { i.saturating_sub(1) } else { (i + 1).min(bw - 1) };
                let j2 = if y & 1 == 0 { j.saturating_sub(1) } else { (j + 1).min(bh - 1) };
                let t = |i: usize, j: usize| tenida[j * bw + i];
                let (a, b, d, e) = (t(i, j), t(i2, j), t(i, j2), t(i2, j2));
                let k = |m: u32| (((a & m) * 9 + (b & m) * 3 + (d & m) * 3 + (e & m)) >> 4) & m;
                lienzo[y * w + x] = 0xFF00_0000 | k(0xFF_00FF) | k(0x00_FF00);
                continue;
            }
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (d, nx, ny) = borde(fx, fy, c);
            let dentro = (0.5 - d).clamp(0.0, 1.0);

            let mut a_sombra = 0.0;
            if dentro < 1.0 {
                let (ds, ..) = borde(fx, fy - 5.0 * esc, c);
                let t = (1.0 - ds.max(0.0) / sombra).clamp(0.0, 1.0);
                a_sombra = 0.42 * t * t * t;
            }
            if dentro == 0.0 {
                lienzo[y * w + x] = ((a_sombra * 255.0) as u32) << 24;
                continue;
            }

            // Cerca del borde el cristal dobla la imagen y se ve más nítida.
            let t = (1.0 + d / aro).clamp(0.0, 1.0);
            let dobla = t * t * t * 20.0 * esc;
            let (sx, sy) = (fx - 0.5 - nx * dobla, fy - 0.5 - ny * dobla);
            let mut col = borrosa.en(sx / 2.0 - 0.25, sy / 2.0 - 0.25);
            if t > 0.0 {
                col = mezcla(col, foto.en(sx, sy), t * 0.6);
            }
            let l = luma(col);
            col = mezcla([l; 3], col, 1.35);
            col = mezcla(col, TINTE, tinte - 0.12 * t * t);

            // Luz desde arriba a la izquierda, con reflejo en la esquina opuesta.
            let luz = -(nx + ny) * std::f32::consts::FRAC_1_SQRT_2;
            let linea = (1.0 - (d + 0.8 * esc).abs() / esc).clamp(0.0, 1.0);
            let brillo = linea * (0.16 + 0.44 * luz.max(0.0).powi(2) + 0.24 * (-luz).max(0.0).powi(2)) + 0.05 * t * t;
            col = mezcla(col, [255.0; 3], brillo.min(0.7));

            let a = dentro + a_sombra * (1.0 - dentro);
            let k = |v: f32| (v.clamp(0.0, 255.0) * dentro) as u32;
            lienzo[y * w + x] = ((a * 255.0) as u32) << 24 | k(col[0]) << 16 | k(col[1]) << 8 | k(col[2]);
        }
    }
}

/// Pone `color` (0xRRGGBB) con opacidad `a` (0..=255) sobre un píxel premultiplicado.
pub fn sobre(p: &mut u32, color: u32, a: u32) {
    let k = |i: u32| ((color >> i & 255) * a + (*p >> i & 255) * (255 - a)) / 255;
    *p = (a + (*p >> 24) * (255 - a) / 255) << 24 | k(16) << 16 | k(8) << 8 | k(0);
}

pub fn relleno(lienzo: &mut [u32], w: usize, c: Caja, color: u32, a: f32) {
    let h = lienzo.len() / w;
    for y in c.y.max(0.0) as usize..((c.y + c.h).ceil() as usize).min(h) {
        for x in c.x.max(0.0) as usize..((c.x + c.w).ceil() as usize).min(w) {
            let (d, ..) = borde(x as f32 + 0.5, y as f32 + 0.5, c);
            let k = (0.5 - d).clamp(0.0, 1.0) * a;
            if k > 0.0 {
                sobre(&mut lienzo[y * w + x], color, (k * 255.0) as u32);
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn panel(gris: u32) -> (Vec<u32>, usize) {
        let (w, h) = (300, 200);
        let foto = Imagen { w, h, px: vec![gris * 0x010101; w * h] };
        let mut l = vec![0; w * h];
        let (borrosa, caja) = (foto.borrosa(5), Caja { x: 30.0, y: 30.0, w: 240.0, h: 140.0, r: 20.0 });
        cristal(&mut l, w, &foto, &borrosa, caja, 1.0, tinte_para(&borrosa, caja));
        (l, w)
    }

    fn contraste(fondo: u32, texto: u32) -> f32 {
        let lin = |v: u32| { let s = v as f32 / 255.0; if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) } };
        let l = |p: u32| 0.2126 * lin(p >> 16 & 255) + 0.7152 * lin(p >> 8 & 255) + 0.0722 * lin(p & 255);
        (l(texto) + 0.05) / (l(fondo) + 0.05)
    }

    #[test]
    fn el_texto_se_lee_sobre_negro_gris_y_blanco() {
        for gris in [0, 13, 90, 128, 200, 255] {
            let (l, w) = panel(gris);
            for texto in [crate::TEXTO, crate::SUAVE, crate::AMBAR, crate::VERDE, crate::ROSA] {
                let c = contraste(l[100 * w + 150], texto);
                assert!(c >= 4.5, "fondo {gris}, texto {texto:06x}: contraste {c:.1}");
            }
        }
    }

    #[test]
    fn es_translucido_y_con_esquinas_redondas() {
        let (oscuro, w) = panel(20);
        let (claro, _) = panel(140);
        let centro = 100 * w + 150;
        assert!((claro[centro] & 255) > (oscuro[centro] & 255) + 25, "no deja ver el fondo");
        assert_eq!(claro[centro] >> 24, 255);
        assert!(claro[31 * w + 31] >> 24 < 200, "esquina cuadrada");
        assert_eq!(claro[0] >> 24, 0);
    }

    /// El centro rápido y el borde exacto deben dar el mismo color donde se juntan.
    #[test]
    fn no_se_nota_la_union_del_centro() {
        let (w, h) = (300, 200);
        let px = (0..w * h).map(|i| ((i % w) * 255 / w) as u32 * 0x010001 + ((i / w) * 255 / h) as u32 * 0x100).collect();
        let foto = Imagen { w, h, px };
        let (borrosa, caja) = (foto.borrosa(5), Caja { x: 30.0, y: 30.0, w: 240.0, h: 140.0, r: 20.0 });
        let mut l = vec![0; w * h];
        cristal(&mut l, w, &foto, &borrosa, caja, 1.0, 0.5);
        for x in 40..258 {
            let (a, b) = (l[100 * w + x], l[100 * w + x + 1]);
            for k in [0, 8, 16] {
                assert!((a >> k & 255).abs_diff(b >> k & 255) <= 4, "salto en x={x}: {a:08x} {b:08x}");
            }
        }
    }
}
