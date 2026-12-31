//! Conversación con Docker por su canal local. No abre su consola salvo para encender o apagar proyectos enteros.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde_json::Value;

const CANALES: [&str; 2] = [r"\\.\pipe\docker_engine", r"\\.\pipe\dockerDesktopLinuxEngine"];
/// Con --demo no se habla con Docker, sino con un canal de ejemplo.
const CANAL_DEMO: [&str; 1] = [r"\\.\pipe\enchufe_demo"];
pub const LINEAS: usize = 500;
const OCUPADO: i32 = 231; // ERROR_PIPE_BUSY
const SIN_VENTANA: u32 = 0x0800_0000;

fn pedir(metodo: &str, ruta: &str) -> Result<(u16, Vec<u8>), String> {
    let apagado = || "Docker está apagado".to_owned();
    let mut canal = None;
    let demo = crate::DEMO.load(Relaxed);
    'buscar: for c in if demo { &CANAL_DEMO[..] } else { &CANALES[..] } {
        for _ in 0..10 {
            match OpenOptions::new().read(true).write(true).open(c) {
                Ok(f) => {
                    canal = Some(f);
                    break 'buscar;
                }
                Err(e) if e.raw_os_error() == Some(OCUPADO) => std::thread::sleep(Duration::from_millis(30)),
                Err(_) => break,
            }
        }
    }
    let mut f = canal.ok_or_else(apagado)?;
    let pedido = format!("{metodo} {ruta} HTTP/1.0\r\nHost: docker\r\nContent-Length: 0\r\n\r\n");
    f.write_all(pedido.as_bytes()).map_err(|_| apagado())?;
    let mut b = Vec::new();
    match f.take(8 << 20).read_to_end(&mut b) {
        Err(e) if e.kind() != ErrorKind::BrokenPipe => return Err("Docker dejó de responder".into()),
        _ => {}
    }
    separar(&b).ok_or_else(|| "Docker respondió algo inesperado".into())
}

fn separar(b: &[u8]) -> Option<(u16, Vec<u8>)> {
    let fin = b.windows(4).position(|w| w == b"\r\n\r\n")?;
    let codigo = std::str::from_utf8(&b[..fin]).ok()?.split(' ').nth(1)?.parse().ok()?;
    Some((codigo, b[fin + 4..].to_vec()))
}

pub fn lista() -> Option<Value> {
    let (codigo, b) = pedir("GET", "/containers/json?all=1").ok()?;
    (codigo == 200).then(|| serde_json::from_slice(&b).ok())?
}

/// Estado del contenedor y sus últimas líneas.
pub fn registro(id: &str) -> Result<(Value, Vec<u8>), String> {
    let error = |b: &[u8]| {
        let v: Value = serde_json::from_slice(b).unwrap_or_default();
        explicar(v["message"].as_str().unwrap_or_default())
    };
    let (codigo, b) = pedir("GET", &format!("/containers/{id}/json"))?;
    if codigo != 200 {
        return Err(error(&b));
    }
    let estado = serde_json::from_slice(&b).map_err(|_| "Docker respondió algo inesperado".to_owned())?;
    let (codigo, b) = pedir("GET", &format!("/containers/{id}/logs?stdout=1&stderr=1&timestamps=1&tail={LINEAS}"))?;
    if codigo != 200 {
        return Err(error(&b));
    }
    Ok((estado, b))
}

/// `que` es start, stop o restart. 304 significa que ya estaba así.
pub fn contenedor(id: &str, que: &str) -> Result<(), String> {
    match pedir("POST", &format!("/containers/{id}/{que}"))? {
        (200..=299 | 304, _) => Ok(()),
        (_, b) => {
            let v: Value = serde_json::from_slice(&b).unwrap_or_default();
            Err(explicar(v["message"].as_str().unwrap_or_default()))
        }
    }
}

/// Proyecto entero: Compose respeta el orden y espera a las bases de datos.
pub fn proyecto(nombre: &str, que: &str) -> Result<(), String> {
    if crate::DEMO.load(Relaxed) {
        return contenedor(nombre, que); // el canal de ejemplo atiende el proyecto como si fuera uno solo
    }
    let s = Command::new("docker")
        .args(["compose", "-p", nombre, que])
        .creation_flags(SIN_VENTANA)
        .output()
        .map_err(|_| "No encontré el programa docker".to_owned())?;
    if s.status.success() {
        return Ok(());
    }
    Err(explicar(&String::from_utf8_lossy(&s.stderr)))
}

/// Docker Desktop, si está instalado: para todo el equipo o solo para este usuario.
pub fn programa() -> Option<PathBuf> {
    if crate::DEMO.load(Relaxed) {
        return Some(PathBuf::new());
    }
    [("ProgramFiles", r"Docker\Docker"), ("LOCALAPPDATA", r"Programs\DockerDesktop")]
        .iter()
        .filter_map(|(base, c)| Some(PathBuf::from(std::env::var_os(base)?).join(c).join("Docker Desktop.exe")))
        .find(|p| p.is_file())
}

/// Lanza Docker Desktop y vuelve enseguida, sin esperar a que responda.
pub fn encender() -> Result<(), String> {
    let exe = programa().ok_or("No encontré Docker Desktop")?;
    if crate::DEMO.load(Relaxed) {
        return Ok(()); // el canal de ejemplo lo abre quien hace la prueba
    }
    // Sin tuberías: Docker Desktop las heredaría y esta espera no terminaría hasta cerrarlo.
    let callado = |c: &mut Command| {
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(SIN_VENTANA);
        if let Some(casa) = std::env::var_os("USERPROFILE") {
            c.current_dir(casa);
        }
    };
    let mut c = Command::new(exe.with_file_name("resources").join("bin").join("docker.exe"));
    callado(c.args(["desktop", "start", "--detach"]));
    if c.status().is_ok_and(|s| s.success()) {
        return Ok(());
    }
    // Las versiones anteriores a la 4.37 no tienen esa orden.
    let mut c = Command::new(exe);
    callado(&mut c);
    c.spawn().map(drop).map_err(|_| "No se pudo abrir Docker Desktop".into())
}

/// Lista de contenedores en cuanto Docker conteste. Con un límite de cero pregunta una sola vez.
pub fn esperar(limite: Duration) -> Option<Value> {
    insistir(limite, Duration::from_secs(1), Duration::from_secs(10), lista)
}

/// Repite `f` hasta que dé algo. Mientras arranca, Docker puede aceptar una pregunta y no contestarla nunca:
/// cada intento va en su hilo y se abandona al pasar `paciencia`.
fn insistir<T: Send + 'static>(limite: Duration, pausa: Duration, paciencia: Duration, f: fn() -> Option<T>) -> Option<T> {
    let t = Instant::now();
    loop {
        let (da, toma) = channel();
        std::thread::spawn(move || da.send(f()));
        match toma.recv_timeout(paciencia) {
            Ok(Some(v)) => return Some(v),
            Ok(None) | Err(RecvTimeoutError::Disconnected | RecvTimeoutError::Timeout) => {}
        }
        if t.elapsed() + pausa > limite {
            return None;
        }
        std::thread::sleep(pausa);
    }
}

fn explicar(e: &str) -> String {
    let m = e.to_lowercase();
    if ["port is already allocated", "ports are not available", "address already in use"].iter().any(|x| m.contains(x)) {
        "No encendió: su puerto está ocupado".into()
    } else if m.contains("no such container") || m.contains("no container found") {
        "Ese contenedor ya no existe".into()
    } else if m.contains("unhealthy") {
        "No encendió: una dependencia está fallando".into()
    } else {
        let l = e.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("sin detalle").trim();
        format!("Docker: {}", l.chars().take(120).collect::<String>())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn separa_la_respuesta() {
        assert_eq!(separar(b"HTTP/1.0 200 OK\r\nA: b\r\n\r\n[]"), Some((200, b"[]".to_vec())));
        assert_eq!(separar(b"HTTP/1.0 304 Not Modified\r\n\r\n"), Some((304, vec![])));
        assert_eq!(separar(b""), None);
        assert_eq!(separar(b"basura\r\n\r\n"), None);
    }

    #[test]
    fn insiste_aunque_un_intento_se_cuelgue() {
        use std::sync::atomic::AtomicUsize;
        static N: AtomicUsize = AtomicUsize::new(0);
        fn tercero() -> Option<usize> {
            match N.fetch_add(1, Relaxed) {
                0 => None,
                1 => {
                    std::thread::sleep(Duration::from_secs(5));
                    None
                }
                n => Some(n),
            }
        }
        let ms = Duration::from_millis;
        let t = Instant::now();
        assert_eq!(insistir(ms(3000), ms(10), ms(100), tercero), Some(2));
        assert!(t.elapsed() < ms(2000), "no espera al intento colgado");
        assert_eq!(insistir(Duration::ZERO, ms(10), ms(100), || None::<u8>), None);
    }

    #[test]
    fn explica_los_errores() {
        assert!(explicar("Bind for 127.0.0.1:3340 failed: port is already allocated").contains("ocupado"));
        assert_eq!(explicar(""), "Docker: sin detalle");
        assert_eq!(explicar("uno\nfallo ñ\n\n"), "Docker: fallo ñ");
    }
}
