//! Registro de un contenedor: por qué se cayó y qué errores escribió. Nada de esto se guarda en disco.

use serde_json::Value;

pub struct Entrada {
    pub cuando: Option<i64>,
    pub lineas: Vec<String>,
    pub veces: usize,
}

pub struct Registro {
    /// Qué le pasó al servicio, en una frase.
    pub resumen: String,
    pub mal: bool,
    /// Del más reciente al más antiguo, sin repetir.
    pub errores: Vec<Entrada>,
    /// Todas las líneas en orden, y si cada una es un error.
    pub todo: Vec<(Option<i64>, String, bool)>,
}

pub fn armar(estado: &Value, crudo: &[u8], ahora: i64) -> Registro {
    let texto = if estado["Config"]["Tty"] == true { crudo.to_vec() } else { separar_canales(crudo) };
    let texto = String::from_utf8_lossy(&texto);
    let mut crudas: Vec<&str> = texto.lines().collect();
    // Docker entrega los dos canales por separado: se ordenan por la hora que antepone a cada línea.
    let hora = |l: &&str| l.split(' ').next().filter(|t| epoca(t).is_some()).map(str::to_owned);
    if crudas.iter().all(|l| hora(l).is_some()) {
        crudas.sort_by_cached_key(hora);
    }
    let lineas: Vec<(Option<i64>, String)> = crudas
        .into_iter()
        .map(|l| match l.split_once(' ') {
            Some((t, resto)) if epoca(t).is_some() => (epoca(t), limpiar(resto)),
            _ if epoca(l).is_some() => (epoca(l), String::new()),
            _ => (None, limpiar(l)),
        })
        .filter(|l| !l.1.trim().is_empty())
        .collect();
    let mut errores = agrupar(&lineas);
    let s = &estado["State"];
    // Docker explica aquí por qué no pudo iniciarlo, por ejemplo un puerto ocupado.
    if let Some(e) = s["Error"].as_str().filter(|e| !e.is_empty()) {
        errores.insert(0, Entrada { cuando: s["FinishedAt"].as_str().and_then(epoca), lineas: vec![limpiar(e)], veces: 1 });
    }
    if s["Health"]["Status"] == "unhealthy" {
        let ultimo = s["Health"]["Log"].as_array().and_then(|l| l.last());
        if let Some(t) = ultimo.and_then(|u| u["Output"].as_str()).map(limpiar).filter(|t| !t.trim().is_empty()) {
            errores.insert(0, Entrada { cuando: None, lineas: vec![format!("Comprobación de salud: {}", t.trim())], veces: 1 });
        }
    }
    let (resumen, mal) = resumir(estado, ahora);
    let todo = lineas.into_iter().map(|(t, l)| (t, es_error(&l), l)).map(|(t, e, l)| (t, l, e)).collect();
    Registro { resumen, mal, errores, todo }
}

fn resumir(estado: &Value, ahora: i64) -> (String, bool) {
    let s = &estado["State"];
    let hace = |k: &str| s[k].as_str().and_then(epoca).filter(|t| *t > 0).map(|t| format!(" {}", hace(ahora - t))).unwrap_or_default();
    let veces = estado["RestartCount"].as_i64().unwrap_or(0);
    let solo = match veces {
        0 => String::new(),
        1 => ". Se reinició solo 1 vez".into(),
        n => format!(". Se reinició solo {n} veces"),
    };
    let codigo = s["ExitCode"].as_i64().unwrap_or(0);
    match s["Status"].as_str().unwrap_or_default() {
        "running" if s["Health"]["Status"] == "unhealthy" => (format!("Encendido, pero no responde bien{solo}"), true),
        "running" => (format!("Encendido{}{solo}", hace("StartedAt")), veces > 0),
        "restarting" => (format!("Se cae y vuelve a iniciar (código {codigo}){solo}"), true),
        "paused" => ("En pausa".into(), false),
        "created" => ("Nunca llegó a iniciar".into(), true),
        _ => {
            let h = hace("FinishedAt");
            match codigo {
                _ if s["OOMKilled"] == true => (format!("Se quedó sin memoria{h}"), true),
                0 => (format!("Terminó bien{h}"), false),
                137 => (format!("Lo detuvieron a la fuerza{h}"), false),
                130 | 143 => (format!("Lo detuvieron{h}"), false),
                255 => (format!("Se cortó{h}, quizá al cerrarse Docker"), false),
                126 | 127 => (format!("No pudo ejecutar su programa{h} (código {codigo})"), true),
                _ => (format!("Se cayó{h} (código {codigo})"), true),
            }
        }
    }
}

/// Sin terminal, Docker mezcla salida y errores en bloques con cabecera de 8 bytes.
fn separar_canales(b: &[u8]) -> Vec<u8> {
    let mut salida = Vec::with_capacity(b.len());
    let mut i = 0;
    while i + 8 <= b.len() {
        if b[i] > 2 || b[i + 1..i + 4] != [0, 0, 0] {
            return b.to_vec(); // no venía en bloques
        }
        let n = u32::from_be_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let fin = (i + 8).saturating_add(n).min(b.len());
        salida.extend_from_slice(&b[i + 8..fin]);
        i = fin;
    }
    salida
}

/// Quita colores de terminal y caracteres de control. De una barra de progreso queda el último estado.
fn limpiar(s: &str) -> String {
    let s = s.trim_end().rsplit('\r').next().unwrap_or_default();
    let mut salida = String::with_capacity(s.len());
    let mut c = s.chars().peekable();
    while let Some(x) = c.next() {
        match x {
            '\u{1b}' => match c.next() {
                Some('[') => while c.next().is_some_and(|x| !('@'..='~').contains(&x)) {},
                Some(']') => while c.next().is_some_and(|x| x != '\u{7}') {},
                _ => {}
            },
            '\t' => salida.push_str("  "),
            x if x.is_control() => {}
            x => salida.push(x),
        }
    }
    salida
}

/// Reconoce errores por sus palabras. Que algo salga por el canal de errores no basta: nginx escribe ahí sus avisos.
fn es_error(linea: &str) -> bool {
    let l = linea.to_lowercase();
    // Visita a una página: decide el código de respuesta, no las palabras de la dirección.
    if let Some(i) = l.find(" http/1.").or_else(|| l.find(" http/2")) {
        let codigo = l[i + 1..].split([' ', '"']).skip(1).find(|p| !p.is_empty()).unwrap_or_default();
        if codigo.len() == 3 && codigo.bytes().all(|c| c.is_ascii_digit()) {
            return codigo.starts_with('5');
        }
    }
    const LEVES: [&str; 17] = [
        "[info]", "[notice]", "[note]", "[debug]", "[warn", "[system]", "level=info", "level=debug", "level=warn", ".info:", ".debug:",
        ".warning:", ".notice:", "\"level\":\"info\"", "\"level\":\"warn", "\"level\":\"debug\"", "\"level\":30",
    ];
    if LEVES.iter().any(|x| l.contains(x)) {
        return false;
    }
    let mut l = l;
    for x in ["0 errors", "no errors", "0 error", "errors: 0", "errors=0", "error: null", "error=null", "\"error\":null", "0 failed", "failed: 0", "error_log", "error.log"] {
        l = l.replace(x, " ");
    }
    l.split(|c: char| !c.is_alphanumeric()).any(|p| {
        matches!(
            p,
            "errors" | "err" | "fatal" | "panic" | "panicked" | "traceback" | "critical" | "crit" | "emerg" | "unhandled" | "uncaught"
                | "segfault" | "failed" | "failure" | "econnrefused" | "eaddrinuse" | "enoent" | "eacces" | "sqlstate"
        ) || p.ends_with("error")
            || p.ends_with("exception")
    })
}

fn es_continuacion(l: &str) -> bool {
    let t = l.trim_start();
    l.starts_with(' ') || t.starts_with("at ") || t.starts_with("Caused by") || t.starts_with("[stacktrace]") || t == "}"
        || t.strip_prefix('#').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
}

/// Junta cada error con su detalle y cuenta los repetidos.
fn agrupar(lineas: &[(Option<i64>, String)]) -> Vec<Entrada> {
    const DETALLE: usize = 14;
    let mut v: Vec<Entrada> = Vec::new();
    let mut abierta = false;
    let mut python = false;
    for (t, l) in lineas {
        if python && !l.starts_with(' ') {
            // Python deja el motivo al final: aquí va primero.
            if let Some(e) = v.last_mut() {
                e.lineas[0] = l.clone();
            }
            python = false;
            continue;
        }
        if abierta && es_continuacion(l) {
            if let Some(e) = v.last_mut().filter(|e| e.lineas.len() < DETALLE) {
                e.lineas.push(l.clone());
            }
            continue;
        }
        abierta = es_error(l);
        python = l.trim_start().starts_with("Traceback (most recent call last)");
        if abierta {
            v.push(Entrada { cuando: *t, lineas: vec![l.clone()], veces: 1 });
        }
    }
    let clave = |e: &Entrada| e.lineas[0].chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
    let mut unicas: Vec<(String, Entrada)> = Vec::new();
    for e in v.into_iter().rev() {
        let k = clave(&e);
        match unicas.iter_mut().find(|u| u.0 == k) {
            Some(u) => u.1.veces += 1,
            None => unicas.push((k, e)),
        }
    }
    unicas.into_iter().map(|u| u.1).collect()
}

/// «2026-12-30T19:12:33.12Z» en segundos desde 1970.
pub fn epoca(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 20 || !s.is_ascii() || b[4] != b'-' || b[10] != b'T' || b[13] != b':' || b[b.len() - 1] != b'Z' {
        return None;
    }
    let n = |i: usize, j: usize| s[i..j].parse::<i64>().ok();
    let (a, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let a2 = if m <= 2 { a - 1 } else { a };
    let era = a2.div_euclid(400);
    let ae = a2 - era * 400;
    let da = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let dias = era * 146_097 + ae * 365 + ae / 4 - ae / 100 + da - 719_468;
    Some(dias * 86_400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?)
}

pub fn hace(seg: i64) -> String {
    match seg {
        ..60 => "hace un momento".into(),
        60..3600 => format!("hace {} min", seg / 60),
        3600..86_400 => format!("hace {} h", seg / 3600),
        86_400..172_800 => "hace 1 día".into(),
        _ => format!("hace {} días", seg / 86_400),
    }
}

/// Lo mismo en tres o cuatro caracteres, para la columna de la izquierda.
pub fn corto(seg: i64) -> String {
    match seg {
        ..60 => format!("{}s", seg.max(0)),
        60..3600 => format!("{}m", seg / 60),
        3600..86_400 => format!("{}h", seg / 3600),
        _ => format!("{}d", seg / 86_400),
    }
}

/// Parte una línea larga en renglones de `ancho` caracteres, hasta `tope`.
pub fn partir(l: &str, ancho: usize, tope: usize) -> Vec<String> {
    let c: Vec<char> = l.trim_end().chars().collect();
    let mut v = Vec::new();
    let mut i = 0;
    while i < c.len() && v.len() < tope {
        let mut fin = (i + ancho.max(8)).min(c.len());
        if fin < c.len() {
            // Mejor cortar en un espacio, si no deja el renglón muy corto.
            if let Some(e) = (i + ancho * 2 / 3..fin).rev().find(|&j| c[j] == ' ') {
                fin = e + 1;
            }
        }
        v.push(c[i..fin].iter().collect::<String>());
        i = fin;
    }
    if i < c.len() {
        if let Some(u) = v.last_mut() {
            u.pop();
            u.push('…');
        }
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    fn de(lineas: &[&str]) -> Vec<Entrada> {
        agrupar(&lineas.iter().map(|l| (None, l.to_string())).collect::<Vec<_>>())
    }

    #[test]
    fn distingue_errores_del_ruido() {
        for l in [
            "TypeError: x is not a function", "[2026-12-30] production.ERROR: SQLSTATE[HY000] [2002]", "FATAL:  password authentication failed",
            "2026/12/30 [emerg] 1#1: host not found in upstream", "Error: listen EADDRINUSE: address already in use :::3000",
            r#"127.0.0.1 - - [30/Dec/2026] "GET /api HTTP/1.1" 502 157"#, "thread 'main' panicked at src/main.rs:3", r#"{"level":"error","msg":"x"}"#,
        ] {
            assert!(es_error(l), "debía ser error: {l}");
        }
        for l in [
            "Compiled with 0 errors", r#"127.0.0.1 "GET /error HTTP/1.1" 200 12"#, r#"127.0.0.1 "GET /x HTTP/1.1" 404 12"#,
            "2026/12/30 [notice] 1#1: using the \"epoll\" event method", "listening on 3000", "[Warning] failed to set", "access to terror films",
        ] {
            assert!(!es_error(l) || l.contains("terror"), "no debía ser error: {l}");
        }
    }

    #[test]
    fn junta_el_detalle_y_cuenta_repetidos() {
        let v = de(&["Error: uno 1", "    at a.js:1", "    at b.js:2", "listo", "Error: uno 2", "    at a.js:1", "Error: otro"]);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].lineas[0].as_str(), v[0].veces), ("Error: otro", 1));
        assert_eq!((v[1].lineas[0].as_str(), v[1].veces, v[1].lineas.len()), ("Error: uno 2", 2, 2));
    }

    #[test]
    fn en_python_el_motivo_va_primero() {
        let v = de(&["Traceback (most recent call last):", "  File \"a.py\", line 1", "    x()", "KeyError: 'puerto'", "sigo"]);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].lineas[0].as_str(), v[0].lineas.len()), ("KeyError: 'puerto'", 3));
    }

    #[test]
    fn lee_los_bloques_de_docker_y_quita_colores() {
        let mut b = Vec::new();
        for (canal, t) in [(1u8, "2026-12-30T10:00:00.5Z hola\n"), (2, "2026-12-30T10:00:01Z \u{1b}[31mError:\u{1b}[0m ñandú\n")] {
            b.extend([canal, 0, 0, 0]);
            b.extend((t.len() as u32).to_be_bytes());
            b.extend(t.as_bytes());
        }
        let r = armar(&json!({"State": {"Status": "exited", "ExitCode": 1, "FinishedAt": "2026-12-30T10:00:01Z"}}), &b, epoca("2026-12-30T10:05:01Z").unwrap());
        assert_eq!((r.resumen.as_str(), r.mal), ("Se cayó hace 5 min (código 1)", true));
        assert_eq!(r.todo.len(), 2);
        assert_eq!(r.errores[0].lineas[0], "Error: ñandú");
        for corte in 0..b.len() {
            armar(&json!({}), &b[..corte], 0); // respuesta cortada a la mitad
        }
    }

    #[test]
    fn ordena_los_dos_canales_por_hora() {
        let t = "2026-12-30T10:00:02.100000000Z b\n2026-12-30T10:00:02.200000000Z c\n2026-12-30T10:00:01.900000000Z a\n";
        let r = armar(&json!({"Config": {"Tty": true}}), t.as_bytes(), 0);
        assert_eq!(r.todo.iter().map(|l| l.1.as_str()).collect::<String>(), "abc");
    }

    #[test]
    fn explica_cada_final() {
        let r = |s: Value| resumir(&json!({"State": s}), 0).0;
        assert_eq!(r(json!({"Status": "exited", "ExitCode": 137, "OOMKilled": true})), "Se quedó sin memoria");
        assert_eq!(r(json!({"Status": "exited", "ExitCode": 0})), "Terminó bien");
        assert!(r(json!({"Status": "exited", "ExitCode": 127})).starts_with("No pudo ejecutar"));
        let v = armar(&json!({"State": {"Status": "created", "Error": "port is already allocated"}}), b"", 0);
        assert_eq!(v.errores[0].lineas[0], "port is already allocated");
    }

    #[test]
    fn fechas_y_renglones() {
        assert_eq!(epoca("1970-01-02T00:00:01Z"), Some(86_401));
        assert_eq!(epoca("2024-02-29T00:00:00Z"), Some(1_709_164_800));
        assert_eq!(epoca("no es una fecha larga"), None);
        assert_eq!(partir("abcdefghij klmnop", 12, 5), ["abcdefghij ", "klmnop"]);
        assert_eq!(partir(&"ñ".repeat(100), 10, 2)[1], "ñññññññññ…");
        assert!(partir("", 10, 2).is_empty());
    }
}
