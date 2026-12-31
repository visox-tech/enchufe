//! Conversación con Docker por su canal local. No abre su consola salvo para encender o apagar proyectos enteros.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Read, Write};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use serde_json::Value;

const CANALES: [&str; 2] = [r"\\.\pipe\docker_engine", r"\\.\pipe\dockerDesktopLinuxEngine"];
/// Con --demo no se habla con Docker, sino con un canal de ejemplo.
const CANAL_DEMO: [&str; 1] = [r"\\.\pipe\enchufe_demo"];
pub const LINEAS: usize = 500;
const OCUPADO: i32 = 231; // ERROR_PIPE_BUSY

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
    const SIN_VENTANA: u32 = 0x0800_0000;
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
    fn explica_los_errores() {
        assert!(explicar("Bind for 127.0.0.1:3340 failed: port is already allocated").contains("ocupado"));
        assert_eq!(explicar(""), "Docker: sin detalle");
        assert_eq!(explicar("uno\nfallo ñ\n\n"), "Docker: fallo ñ");
    }
}
