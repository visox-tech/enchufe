//! Búsqueda por nombre. Sin acentos ni mayúsculas, con iniciales y letras sueltas en orden.

pub fn normalizar(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Puntos de `nombre` para `busca`, ambos normalizados. `None` si no coincide.
pub fn puntos(nombre: &str, busca: &str) -> Option<i32> {
    let busca = busca.trim();
    if busca.is_empty() {
        return Some(0);
    }
    let corto = 40 - nombre.chars().count().min(40) as i32; // a igualdad, el nombre más corto
    if nombre == busca {
        return Some(1000);
    }
    if nombre.starts_with(busca) {
        return Some(800 + corto);
    }
    let palabras = || nombre.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty());
    let partes: Vec<&str> = busca.split_whitespace().collect();
    if partes.iter().all(|b| palabras().any(|p| p.starts_with(b))) {
        return Some(600 + corto);
    }
    let iniciales: String = palabras().filter_map(|p| p.chars().next()).collect();
    if busca.len() > 1 && iniciales.starts_with(busca) {
        return Some(500 + corto);
    }
    if partes.iter().all(|b| nombre.contains(b)) {
        return Some(300 + corto);
    }
    // Letras en orden, empezando por el inicio de una palabra: «fgma» -> figma
    let mut resto = busca.chars().filter(|c| !c.is_whitespace());
    let primera = resto.next()?;
    if busca.chars().count() < 3 || !palabras().any(|p| p.starts_with(primera)) {
        return None;
    }
    let desde = nombre.find(primera)?;
    let mut letras = nombre[desde..].chars().skip(1);
    let mut saltos = 0;
    for b in resto {
        loop {
            match letras.next() {
                Some(c) if c == b => break,
                Some(_) => saltos += 1,
                None => return None,
            }
        }
    }
    (saltos <= 6).then_some(100 - saltos * 10 + corto)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn mejor<'a>(apps: &[&'a str], busca: &str) -> Option<&'a str> {
        let b = normalizar(busca);
        let mut v: Vec<_> = apps.iter().filter_map(|a| puntos(&normalizar(a), &b).map(|p| (p, *a))).collect();
        v.sort_by_key(|(p, _)| -p);
        v.first().map(|x| x.1)
    }

    const APPS: &[&str] = &[
        "Visual Studio Code", "Visual Studio Installer", "Brave", "Figma", "Android Studio",
        "Administración de equipos", "Configuración", "Word", "WordPad", "Docker Desktop", "Bloc de notas",
    ];

    #[test]
    fn encuentra_por_prefijo_palabra_iniciales_y_acentos() {
        assert_eq!(mejor(APPS, "bra"), Some("Brave"));
        assert_eq!(mejor(APPS, "code"), Some("Visual Studio Code"));
        assert_eq!(mejor(APPS, "vsc"), Some("Visual Studio Code"));
        assert_eq!(mejor(APPS, "configuracion"), Some("Configuración"));
        assert_eq!(mejor(APPS, "CONFIGURACIÓN"), Some("Configuración"));
        assert_eq!(mejor(APPS, "stu cod"), Some("Visual Studio Code"));
        assert_eq!(mejor(APPS, "notas"), Some("Bloc de notas"));
    }

    #[test]
    fn el_nombre_exacto_gana() {
        assert_eq!(mejor(APPS, "word"), Some("Word"));
    }

    #[test]
    fn tolera_letras_faltantes_pero_no_cualquier_cosa() {
        assert_eq!(mejor(APPS, "fgma"), Some("Figma"));
        assert_eq!(mejor(APPS, "dckr"), Some("Docker Desktop"));
        assert_eq!(mejor(APPS, "xyz"), None);
        assert_eq!(mejor(APPS, "zz"), None);
    }

    #[test]
    fn no_falla_con_texto_raro() {
        for b in ["", "   ", "ñ", "🙂", "🙂🙂🙂", "((", "a\u{301}bc"] {
            for a in APPS {
                puntos(&normalizar(a), &normalizar(b));
            }
            puntos("", &normalizar(b));
        }
    }
}
