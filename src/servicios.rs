//! Qué está escuchando en esta laptop y a qué proyecto pertenece. Solo lee.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use serde_json::Value;
use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::*;

use crate::buscar::normalizar;

#[derive(Clone, Debug, PartialEq)]
pub enum Origen {
    /// Contenedor encendido.
    Contenedor(String),
    /// Proceso de Windows que pertenece a un proyecto. La fecha evita confundirlo con otro que herede su número.
    Proceso { pid: u32, creado: u64 },
    /// Servicios apagados de un proyecto de Docker Compose.
    Grupo(String, Vec<Caido>),
    /// Contenedor apagado que no es de Compose.
    Apagado(String),
    /// Windows y otras aplicaciones: solo se muestran.
    Ajeno(u32),
}

/// Contenedor apagado de un proyecto.
#[derive(Clone, Debug, PartialEq)]
pub struct Caido {
    pub id: String,
    pub nombre: String,
    pub fallo: bool,
}

#[derive(Clone, Debug)]
pub struct Servicio {
    pub proyecto: String,
    pub servicio: String,
    pub puerto: Option<u16>,
    /// Puerto dentro del contenedor: identifica el servicio aunque cambie el de fuera.
    pub interno: u16,
    pub origen: Origen,
    pub carpeta: Option<PathBuf>,
    pub web: bool,
    pub mal: bool,
    /// Cuántos de sus contenedores apagados terminaron con error.
    pub fallos: usize,
    pub clave: String,
}

impl Servicio {
    pub fn id(&self) -> String {
        match &self.origen {
            Origen::Contenedor(c) => format!("c{c}:{}", self.interno),
            Origen::Proceso { pid, .. } => format!("p{pid}:{}", self.interno),
            Origen::Grupo(p, _) => format!("g{p}"),
            Origen::Apagado(c) => format!("a{c}"),
            Origen::Ajeno(pid) => format!("x{pid}:{}", self.interno),
        }
    }

    pub fn encendido(&self) -> bool {
        matches!(self.origen, Origen::Contenedor(_) | Origen::Proceso { .. })
    }

    pub fn nombre(&self) -> String {
        format!("{} {}", self.proyecto, self.servicio)
    }

    /// Para encontrar los apagados escribiendo su estado.
    fn con_estado(self, extra: &str) -> Self {
        let fallo = if self.fallos > 0 { "fallo error" } else { "" };
        self.con_clave(&format!("{extra} apagado {fallo}"))
    }

    fn con_clave(mut self, extra: &str) -> Self {
        let p = self.puerto.map(|p| p.to_string()).unwrap_or_default();
        self.clave = normalizar(&format!("{} {} {p} {extra}", self.proyecto, self.servicio));
        self
    }
}

/// Puertos conocidos que no son páginas: bases de datos, correo, colas.
fn es_web(interno: u16) -> bool {
    !matches!(
        interno,
        21 | 22 | 25 | 53 | 465 | 587 | 1025 | 1433 | 1521 | 2181 | 3306 | 5432 | 5672 | 6379 | 9092 | 11211 | 27017 | 33060
    )
}

/// «tienda-web» -> «Tienda web»
pub fn bonito(s: &str) -> String {
    let s = s.replace(['-', '_'], " ");
    let mut c = s.trim().chars();
    c.next().map(|p| p.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// «Exited (1) 2 hours ago». Que lo detengan (130, 137, 143) o se cierre Docker (255) no es un fallo suyo.
fn fallo(estado: &str) -> bool {
    let codigo = estado.strip_prefix("Exited (").and_then(|r| r.split(')').next()).and_then(|c| c.parse::<i32>().ok());
    codigo.is_some_and(|c| !matches!(c, 0 | 130 | 137 | 143 | 255))
}

fn nombre_servicio(s: &str) -> String {
    match s.to_lowercase().as_str() {
        "api" => "API".into(),
        "db" | "database" => "Base de datos".into(),
        "mariadb" => "MariaDB".into(),
        "mysql" => "MySQL".into(),
        "postgres" | "postgresql" => "PostgreSQL".into(),
        _ => bonito(s),
    }
}

// ---------- Docker ----------

/// Convierte la respuesta de `/containers/json?all=1`.
pub fn de_docker(lista: &Value) -> Vec<Servicio> {
    let mut salida = Vec::new();
    let mut apagados: BTreeMap<String, (Vec<Caido>, Option<PathBuf>, String)> = BTreeMap::new();
    for c in lista.as_array().into_iter().flatten() {
        let id = c["Id"].as_str().unwrap_or_default().to_owned();
        let nombre = c["Names"][0].as_str().unwrap_or_default().trim_start_matches('/').to_owned();
        if id.is_empty() || nombre.is_empty() {
            continue;
        }
        let marca = |k: &str| c["Labels"][format!("com.docker.compose.{k}").as_str()].as_str().filter(|s| !s.is_empty());
        let compose = marca("oneoff").is_some_and(|v| v.eq_ignore_ascii_case("false"));
        if marca("oneoff").is_some() && !compose {
            continue; // tarea suelta de «docker compose run»
        }
        let grupo = marca("project").map(str::to_owned);
        let carpeta = marca("project.working_dir").map(PathBuf::from);
        // Un contenedor creado a mano puede llevar la marca del proyecto, pero Compose no lo maneja.
        let servicio = match (marca("service"), &grupo) {
            (Some(s), _) if compose => s.to_owned(),
            (_, Some(g)) => nombre.strip_prefix(g.as_str()).unwrap_or(&nombre).trim_start_matches(['-', '_']).to_owned(),
            _ => "contenedor".to_owned(),
        };
        let proyecto = bonito(grupo.as_deref().unwrap_or(&nombre));
        let estado = c["State"].as_str().unwrap_or_default();
        let base = Servicio {
            proyecto,
            servicio: nombre_servicio(&servicio),
            puerto: None,
            interno: 0,
            origen: Origen::Contenedor(id.clone()),
            carpeta: carpeta.clone(),
            web: false,
            mal: estado != "running" || c["Status"].as_str().unwrap_or_default().contains("(unhealthy)"),
            fallos: fallo(c["Status"].as_str().unwrap_or_default()) as usize,
            clave: String::new(),
        };
        if !matches!(estado, "running" | "paused" | "restarting") {
            match grupo {
                Some(g) if compose => {
                    let a = apagados.entry(g).or_insert((Vec::new(), carpeta, String::new()));
                    a.0.push(Caido { id, nombre: base.servicio, fallo: base.fallos > 0 });
                    a.2 += &format!("{servicio} ");
                }
                _ => salida.push(Servicio { origen: Origen::Apagado(id), mal: false, ..base }.con_estado(&nombre)),
            }
            continue;
        }
        let mut puertos: Vec<(u16, u16)> = c["Ports"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["Type"] == "tcp")
            .filter_map(|p| Some((p["PublicPort"].as_u64()? as u16, p["PrivatePort"].as_u64()? as u16)))
            .collect();
        puertos.sort_unstable();
        puertos.dedup();
        for &(fuera, dentro) in &puertos {
            let s = Servicio { puerto: Some(fuera), interno: dentro, web: es_web(dentro), ..base.clone() };
            salida.push(s.con_clave(&nombre));
        }
        if puertos.is_empty() {
            salida.push(base.con_clave(&nombre));
        }
    }
    for (g, (mut caidos, carpeta, nombres)) in apagados {
        caidos.sort_by_key(|c| (!c.fallo, normalizar(&c.nombre)));
        let n = caidos.len();
        let s = Servicio {
            proyecto: bonito(&g),
            servicio: if n == 1 { "1 servicio".into() } else { format!("{n} servicios") },
            puerto: None,
            interno: 0,
            origen: Origen::Grupo(g.clone(), caidos.clone()),
            carpeta,
            web: false,
            mal: false,
            fallos: caidos.iter().filter(|c| c.fallo).count(),
            clave: String::new(),
        };
        salida.push(s.con_estado(&format!("{g} {nombres}")));
    }
    salida
}

// ---------- Windows ----------

/// Puertos TCP en escucha y el proceso que los tiene, sin repetir IPv4 e IPv6.
pub fn escuchando() -> Vec<(u16, u32)> {
    unsafe fn tabla(familia: u16) -> Vec<u32> {
        let mut bytes = 16 * 1024u32;
        for _ in 0..5 {
            let mut b = vec![0u32; bytes as usize / 4 + 1];
            let r = GetExtendedTcpTable(b.as_mut_ptr() as _, &mut bytes, 0, familia as u32, TCP_TABLE_OWNER_PID_LISTENER, 0);
            match r {
                NO_ERROR => return b,
                ERROR_INSUFFICIENT_BUFFER => bytes += 4096,
                _ => break,
            }
        }
        vec![0]
    }
    let puerto = |p: u32| u16::from_be(p as u16);
    let mut v = Vec::new();
    unsafe {
        let b = tabla(AF_INET);
        let filas = b.as_ptr().add(1) as *const MIB_TCPROW_OWNER_PID;
        v.extend((0..b[0] as usize).map(|i| filas.add(i).read_unaligned()).map(|f| (puerto(f.dwLocalPort), f.dwOwningPid)));
        let b = tabla(AF_INET6);
        let filas = b.as_ptr().add(1) as *const MIB_TCP6ROW_OWNER_PID;
        v.extend((0..b[0] as usize).map(|i| filas.add(i).read_unaligned()).map(|f| (puerto(f.dwLocalPort), f.dwOwningPid)));
    }
    v.sort_unstable();
    v.dedup();
    v
}

struct Asa(HANDLE);

impl Drop for Asa {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn abrir(pid: u32, permiso: u32) -> Option<Asa> {
    let h = unsafe { OpenProcess(permiso, 0, pid) };
    (!h.is_null()).then_some(Asa(h))
}

fn creado(p: &Asa) -> Option<u64> {
    let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
    let [a, b, c, d] = &mut t;
    let bien = unsafe { GetProcessTimes(p.0, a, b, c, d) } != 0;
    bien.then(|| (t[0].dwHighDateTime as u64) << 32 | t[0].dwLowDateTime as u64)
}

fn ejecutable(p: &Asa) -> Option<PathBuf> {
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    let bien = unsafe { QueryFullProcessImageNameW(p.0, PROCESS_NAME_WIN32, b.as_mut_ptr(), &mut n) } != 0;
    bien.then(|| PathBuf::from(String::from_utf16_lossy(&b[..n as usize])))
}

/// Carpeta de trabajo y orden con que se lanzó. Windows no lo ofrece de otra forma que leyendo el proceso,
/// así que solo se pide a programas de desarrollo. La orden puede llevar claves: no se muestra ni se guarda.
fn carpeta_y_orden(pid: u32) -> Option<(PathBuf, String)> {
    let p = abrir(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)?;
    unsafe fn leer<T: Copy>(p: &Asa, dir: u64, a: &mut [T]) -> Option<()> {
        let bytes = size_of_val(a);
        let mut n = 0;
        (ReadProcessMemory(p.0, dir as _, a.as_mut_ptr() as _, bytes, &mut n) != 0 && n == bytes).then_some(())
    }
    unsafe fn cadena(p: &Asa, dir: u64) -> Option<String> {
        let mut u = [0u64; 2]; // UNICODE_STRING: largo en bytes y dirección
        leer(p, dir, &mut u)?;
        let mut t = vec![0u16; (u[0] & 0xFFFF) as usize / 2];
        leer(p, u[1], &mut t)?;
        Some(String::from_utf16_lossy(&t))
    }
    unsafe {
        let mut b: PROCESS_BASIC_INFORMATION = std::mem::zeroed();
        let largo = size_of::<PROCESS_BASIC_INFORMATION>() as u32;
        if NtQueryInformationProcess(p.0, ProcessBasicInformation, &mut b as *mut _ as _, largo, null_mut()) != 0 {
            return None;
        }
        let mut params = [0u64];
        leer(&p, b.PebBaseAddress as u64 + 0x20, &mut params)?;
        Some((PathBuf::from(cadena(&p, params[0] + 0x38)?), cadena(&p, params[0] + 0x70).unwrap_or_default()))
    }
}

const RUNTIMES: [(&str, &str); 14] = [
    ("node", "Node"), ("bun", "Bun"), ("deno", "Deno"), ("python", "Python"), ("python3", "Python"), ("pythonw", "Python"),
    ("php", "PHP"), ("ruby", "Ruby"), ("java", "Java"), ("dotnet", ".NET"), ("nginx", "Nginx"), ("httpd", "Apache"),
    ("caddy", "Caddy"), ("hugo", "Hugo"),
];

/// Nombre reconocible a partir de la orden: «Vite» dice más que «Node».
fn herramienta(orden: &str) -> Option<&'static str> {
    let o = orden.to_lowercase().replace('\\', "/");
    const PISTAS: [(&str, &str); 17] = [
        ("/next/dist", "Next.js"), ("next-server", "Next.js"), ("/astro/", "Astro"), ("/nuxt", "Nuxt"), ("storybook", "Storybook"),
        ("/vite/", "Vite"), ("vite.js", "Vite"), ("webpack", "Webpack"), ("/expo/", "Expo"), ("wrangler", "Wrangler"),
        ("http.server", "Archivos"), ("uvicorn", "Uvicorn"), ("manage.py", "Django"), ("flask", "Flask"), ("artisan", "Laravel"),
        ("http-server", "Archivos"), ("live-server", "Archivos"),
    ];
    PISTAS.iter().find(|(p, _)| o.contains(p)).map(|x| x.1)
}

/// Raíz del proyecto: la carpeta con `.git` o, si no hay, la más cercana con un archivo de proyecto.
fn raiz(desde: &Path) -> Option<PathBuf> {
    let t = format!("{}\\", desde.to_string_lossy().to_lowercase());
    if ["\\appdata\\", "\\windows\\", "\\program files", "\\programdata\\"].iter().any(|x| t.contains(x)) {
        return None;
    }
    let casa = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let mut cerca = None;
    for d in desde.ancestors() {
        if d.parent().is_none() || Some(d) == casa.as_deref() {
            break;
        }
        if d.join(".git").exists() {
            return Some(d.to_owned());
        }
        const MARCAS: [&str; 9] = [
            "package.json", "Cargo.toml", "composer.json", "pyproject.toml", "requirements.txt", "go.mod", "compose.yaml",
            "docker-compose.yml", "index.html",
        ];
        if cerca.is_none() && MARCAS.iter().any(|m| d.join(m).exists()) {
            cerca = Some(d.to_owned());
        }
    }
    cerca
}

fn de_windows(puerto: u16, pid: u32) -> Servicio {
    let p = abrir(pid, PROCESS_QUERY_LIMITED_INFORMATION);
    let exe = p.as_ref().and_then(ejecutable);
    let nombre = exe.as_deref().and_then(Path::file_stem).map_or_else(
        || if pid == 4 { "Windows".into() } else { "Proceso protegido".to_owned() },
        |n| n.to_string_lossy().into_owned(),
    );
    let base = Servicio {
        proyecto: nombre.clone(),
        servicio: format!("proceso {pid}"),
        puerto: Some(puerto),
        interno: puerto,
        origen: Origen::Ajeno(pid),
        carpeta: None,
        web: es_web(puerto),
        mal: false,
        fallos: 0,
        clave: String::new(),
    };
    let runtime = RUNTIMES.iter().find(|r| r.0 == nombre.to_lowercase()).map(|r| r.1);
    let datos = runtime.and_then(|_| carpeta_y_orden(pid));
    let carpeta = match &datos {
        Some((d, _)) => raiz(d),
        None => exe.as_deref().and_then(Path::parent).and_then(raiz), // programa compilado dentro del proyecto
    };
    let (Some(carpeta), Some(creado)) = (carpeta, p.as_ref().and_then(creado)) else {
        return base.con_clave("");
    };
    let servicio = datos.as_ref().and_then(|(_, o)| herramienta(o)).or(runtime).map_or_else(|| bonito(&nombre), str::to_owned);
    Servicio {
        proyecto: bonito(&carpeta.file_name().unwrap_or_default().to_string_lossy()),
        servicio,
        origen: Origen::Proceso { pid, creado },
        carpeta: Some(carpeta),
        ..base
    }
    .con_clave(&nombre)
}

/// Junta contenedores y procesos en el orden en que se muestran.
pub fn reunir(docker: &[Servicio], tcp: &[(u16, u32)]) -> Vec<Servicio> {
    let publicados: HashSet<u16> = docker.iter().filter_map(|s| s.puerto).collect();
    let mut nombres: HashMap<u32, bool> = HashMap::new();
    let mut v = docker.to_vec();
    for &(puerto, pid) in tcp {
        // Windows atribuye los puertos de los contenedores a un proceso de Docker: ya están en la lista.
        let puente = *nombres.entry(pid).or_insert_with(|| {
            let exe = abrir(pid, PROCESS_QUERY_LIMITED_INFORMATION).as_ref().and_then(ejecutable);
            let n = exe.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().to_lowercase());
            matches!(n.as_deref(), Some("com.docker.backend.exe" | "wslrelay.exe"))
        });
        if !(puente && publicados.contains(&puerto)) {
            v.push(de_windows(puerto, pid));
        }
    }
    ordenar(&mut v);
    v
}

pub fn ordenar(v: &mut [Servicio]) {
    v.sort_by_cached_key(|s| {
        let grupo = match s.origen {
            Origen::Contenedor(_) | Origen::Proceso { .. } => 0,
            Origen::Grupo(..) => 1,
            Origen::Apagado(_) => 2,
            Origen::Ajeno(_) => 3,
        };
        (grupo, normalizar(&s.proyecto), s.puerto.is_none(), !s.web, s.puerto, s.servicio.clone())
    });
}

/// Cierra el proceso solo si sigue siendo el mismo y todavía tiene ese puerto.
pub fn terminar(pid: u32, nacido: u64, puerto: u16) -> Result<(), String> {
    let p = abrir(pid, PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION).ok_or("Windows no permitió detenerlo")?;
    if creado(&p) != Some(nacido) || !escuchando().contains(&(puerto, pid)) {
        return Err("Ese proceso ya no usa el puerto".into());
    }
    if unsafe { TerminateProcess(p.0, 1) } == 0 {
        return Err("Windows no permitió detenerlo".into());
    }
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if !escuchando().iter().any(|x| x.0 == puerto) {
            return Ok(());
        }
    }
    Err(format!("Otro proceso volvió a ocupar el {puerto}"))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    fn contenedor(nombre: &str, estado: &str, marcas: &[(&str, &str)], puertos: &[(u16, u16)]) -> Value {
        let m: serde_json::Map<String, Value> = marcas.iter().map(|(k, v)| (format!("com.docker.compose.{k}"), json!(v))).collect();
        let p: Vec<Value> = puertos
            .iter()
            .flat_map(|(a, b)| ["127.0.0.1", "::1"].map(|ip| json!({"IP": ip, "PublicPort": a, "PrivatePort": b, "Type": "tcp"})))
            .collect();
        json!({"Id": format!("id-{nombre}"), "Names": [format!("/{nombre}")], "State": estado, "Status": "", "Labels": m, "Ports": p})
    }

    fn compose<'a>(p: &'a str, s: &'a str) -> [(&'a str, &'a str); 4] {
        [("project", p), ("service", s), ("oneoff", "False"), ("project.working_dir", "C:\\p")]
    }

    #[test]
    fn agrupa_contenedores_por_proyecto() {
        let v = de_docker(&json!([
            contenedor("tienda-api-1", "running", &compose("tienda", "api"), &[(3341, 3341)]),
            contenedor("tienda-db-1", "exited", &compose("tienda", "db"), &[]),
            contenedor("tienda-web-1", "exited", &compose("tienda", "web"), &[]),
            contenedor("blog-app", "running", &compose("blog", "app"), &[(5173, 5173), (8787, 8787)]),
            contenedor("escuela-mariadb", "running", &compose("escuela", "mariadb"), &[(3306, 3306)]),
        ]));
        let api = v.iter().find(|s| s.puerto == Some(3341)).unwrap();
        assert_eq!((api.proyecto.as_str(), api.servicio.as_str(), api.web), ("Tienda", "API", true));
        assert_eq!(v.iter().filter(|s| s.proyecto == "Blog").count(), 2, "un puerto por fila, sin repetir IPv6");
        assert!(!v.iter().find(|s| s.puerto == Some(3306)).unwrap().web);
        let g = v.iter().find(|s| matches!(s.origen, Origen::Grupo(..))).unwrap();
        assert_eq!((g.servicio.as_str(), g.fallos), ("2 servicios", 0));
        assert!(g.clave.contains("db"));
    }

    #[test]
    fn marca_solo_los_que_fallaron() {
        let con = |n: &str, e: &str| {
            let mut c = contenedor(n, "exited", &compose("tienda", n), &[]);
            c["Status"] = json!(e);
            c
        };
        let v = de_docker(&json!([con("api", "Exited (0) 1 hour ago"), con("web", "Exited (1) 1 hour ago"), con("db", "Exited (255) 2 days ago"), con("mapas", "Exited (137) 1 hour ago")]));
        assert_eq!(v[0].fallos, 1);
        let Origen::Grupo(_, c) = &v[0].origen else { panic!() };
        assert_eq!(c.iter().map(|c| (c.nombre.as_str(), c.fallo)).next(), Some(("Web", true)), "el que falló va primero");
        assert!(!fallo("Up 2 hours") && !fallo("") && !fallo("Exited (x)"));
    }

    #[test]
    fn separa_lo_que_compose_no_maneja() {
        let v = de_docker(&json!([
            contenedor("blog-demo", "exited", &[("project", "blog"), ("service", "app")], &[]),
            contenedor("suelto", "exited", &[], &[]),
            contenedor("blog-run-1", "running", &[("project", "blog"), ("oneoff", "True")], &[]),
        ]));
        assert_eq!(v.len(), 2);
        assert!(v.iter().all(|s| matches!(s.origen, Origen::Apagado(_))));
        assert_eq!(v[0].nombre(), "Blog Demo");
    }

    #[test]
    fn no_falla_con_respuestas_raras() {
        for r in [json!(null), json!({"message": "error"}), json!([]), json!([{}, 3, {"Id": "x"}, {"Id": "x", "Names": ["/"]}])] {
            assert!(de_docker(&r).is_empty());
        }
    }

    #[test]
    fn reconoce_la_herramienta() {
        assert_eq!(herramienta(r"node C:\p\node_modules\vite\bin\vite.js --port 1"), Some("Vite"));
        assert_eq!(herramienta(r"node C:\p\node_modules\next\dist\bin\next dev"), Some("Next.js"));
        assert_eq!(herramienta("python3 -m http.server 8000"), Some("Archivos"));
        assert_eq!(herramienta("node servidor.mjs"), None);
    }

    #[test]
    fn encuentra_la_raiz_y_descarta_carpetas_del_sistema() {
        let aqui = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(raiz(&aqui.join("src")).as_deref(), Some(aqui));
        assert_eq!(raiz(Path::new(r"C:\Windows\System32")), None);
        assert_eq!(raiz(&PathBuf::from(std::env::var("LOCALAPPDATA").unwrap())), None);
    }

    /// Abre un puerto de verdad y comprueba que lo encuentra y lo asigna a este proyecto.
    #[test]
    fn ve_un_puerto_real_y_no_cierra_el_proceso_equivocado() {
        let s = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (puerto, pid) = (s.local_addr().unwrap().port(), std::process::id());
        assert!(escuchando().contains(&(puerto, pid)));
        let v = reunir(&[], &[(puerto, pid)]);
        let carpeta = Path::new(env!("CARGO_MANIFEST_DIR")).file_name().unwrap().to_string_lossy();
        assert_eq!(v[0].proyecto, bonito(&carpeta));
        let Origen::Proceso { creado, .. } = v[0].origen else { panic!("{:?}", v[0]) };
        // Si la fecha o el puerto no coinciden no debe cerrarlo; de fallar, esta prueba moriría aquí.
        assert!(terminar(pid, creado + 1, puerto).is_err());
        drop(s);
        assert!(terminar(pid, creado, puerto).is_err());
    }
}
