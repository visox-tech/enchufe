//! Rutas que se abrieron de cada servicio, como `/admin/`. Se guardan por servicio y no por puerto.

use std::fs;
use std::path::PathBuf;

use crate::servicios::Servicio;

pub fn carpeta() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("VisoxKit").join("Enchufe")
}

#[derive(Default)]
pub struct Rutas(Vec<(String, String)>);

fn dueno(s: &Servicio) -> String {
    format!("{}/{}/{}", s.proyecto, s.servicio, s.interno)
}

/// Solo caracteres que caben en un enlace; sin espacios ni saltos.
pub fn limpiar(r: &str) -> String {
    r.chars().filter(|c| !c.is_whitespace() && !c.is_control() && !"\"<>\\^`{|}".contains(*c)).collect()
}

impl Rutas {
    pub fn leer() -> Self {
        Self::de_texto(&fs::read_to_string(carpeta().join("rutas.tsv")).unwrap_or_default())
    }

    fn de_texto(t: &str) -> Self {
        Rutas(t.lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.to_owned(), limpiar(b))).filter(|x| !x.1.is_empty()).collect())
    }

    pub fn de<'a>(&'a self, s: &Servicio) -> impl Iterator<Item = &'a str> + 'a {
        let d = dueno(s);
        self.0.iter().filter(move |x| x.0 == d).map(|x| x.1.as_str())
    }

    /// Lo que va tras `?` o `#` puede ser una clave de acceso: eso se abre, pero no se guarda.
    pub fn recordar(&mut self, s: &Servicio, ruta: &str) {
        let nueva = (dueno(s), limpiar(ruta));
        if nueva.1.is_empty() || nueva.1.contains(['?', '#']) || self.0.contains(&nueva) {
            return;
        }
        self.0.push(nueva);
        self.guardar();
    }

    pub fn olvidar(&mut self, s: &Servicio, ruta: &str) {
        let d = dueno(s);
        self.0.retain(|x| !(x.0 == d && x.1 == ruta));
        self.guardar();
    }

    #[cfg(not(test))]
    fn guardar(&self) {
        let t: String = self.0.iter().map(|(a, b)| format!("{a}\t{b}\n")).collect();
        let _ = fs::create_dir_all(carpeta()).and_then(|_| fs::write(carpeta().join("rutas.tsv"), t));
    }

    #[cfg(test)]
    fn guardar(&self) {}
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::servicios::Origen;

    fn servicio(puerto: u16) -> Servicio {
        Servicio {
            proyecto: "Tienda".into(), servicio: "API".into(), puerto: Some(puerto), interno: 3341, origen: Origen::Contenedor("x".into()),
            carpeta: None, web: true, mal: false, fallos: 0, clave: String::new(),
        }
    }

    #[test]
    fn recuerda_por_servicio_aunque_cambie_el_puerto() {
        let mut r = Rutas::default();
        r.recordar(&servicio(3341), "admin/");
        r.recordar(&servicio(3341), "admin/");
        assert_eq!(r.de(&servicio(4000)).collect::<Vec<_>>(), ["admin/"]);
        r.olvidar(&servicio(4000), "admin/");
        assert_eq!(r.de(&servicio(3341)).count(), 0);
    }

    #[test]
    fn no_guarda_claves_ni_caracteres_peligrosos() {
        let mut r = Rutas::default();
        for t in ["entrar?token=abc", "x#clave", "", "  "] {
            r.recordar(&servicio(1), t);
        }
        assert_eq!(r.0.len(), 0);
        assert_eq!(limpiar("a b\"\n<c>"), "abc");
    }
}
