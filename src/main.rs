//! Enchufe: Win + Alt + Espacio para ver qué proyectos están encendidos, en qué puerto, y abrirlos.
#![windows_subsystem = "windows"]

mod buscar;
mod cristal;
mod docker;
mod kit;
mod lienzo;
mod registro;
mod rutas;
mod servicios;

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use cristal::{Caja, Imagen};
use lienzo::{escribir, flecha, fuente, lupa, paso, wide, Lienzo};
use registro::Registro;
use rutas::Rutas;
use servicios::{Origen, Servicio};

// Medidas a 96 ppp, las mismas de Atajo.
const ANCHO: f32 = 440.0;
const CAMPO: f32 = 46.0;
const FILA: f32 = 38.0;
const PIE: f32 = 7.0;
const FILAS: usize = 6;
/// Alto del panel, en filas, al leer un registro.
const FILAS_REGISTRO: usize = 9;
const RENGLON: f32 = 16.5;
/// Renglones que caben entre el resumen y la ayuda.
const RENGLONES: usize = 17;
const MARGEN: f32 = 28.0;
const RADIO: f32 = 20.0;
const ICONO: f32 = 22.0;

const TEXTO: u32 = 0xF3F0FA;
const SUAVE: u32 = 0xD9D3E6;
const MORADO: u32 = 0x9B6CF0;
const ROJO: u32 = 0xE5484D;
const VERDE: u32 = 0x86EFBC;
const AMBAR: u32 = 0xF7C978;
/// Texto de los errores.
const ROSA: u32 = 0xFFC4C7;
const APAGADO: u32 = 0x5B5568;
/// Fondo del mosaico de cada proyecto. La letra blanca se lee sobre todos.
const MOSAICOS: [u32; 8] = [0x7C4DDB, 0x2563C9, 0x0B7A75, 0xB4325F, 0xA84B12, 0x4B5BD6, 0x2F7D32, 0x9A3BB0];

const WM_FONDO: u32 = WM_APP + 2;
const WM_VOLCAR: u32 = WM_APP + 3; // solo con --medir
const WM_DATOS: u32 = WM_APP + 4;
const WM_HECHO: u32 = WM_APP + 5;
const WM_MOSTRAR: u32 = WM_APP + 6;
const WM_REGISTRO: u32 = WM_APP + 7;
/// Pausa entre fotos del fondo: con movimiento y cuando lleva un rato quieto.
const CUADRO: [Duration; 2] = [Duration::from_millis(33), Duration::from_millis(66)];
/// Con el panel abierto la lista se renueva cada tanto. Cerrado no se consulta nada.
const RENOVAR: Duration = Duration::from_secs(3);
/// Lo que se espera a Docker Desktop. En frío y con el equipo ocupado tarda más de un minuto.
const ARRANQUE: Duration = Duration::from_secs(240);
/// Docker entre lo que se está encendiendo. Compose no admite paréntesis en un nombre: no choca con ningún proyecto.
const DOCKER_PROPIO: &str = "(docker)";

static ANTERIOR: AtomicIsize = AtomicIsize::new(0);
static MEDIR: AtomicBool = AtomicBool::new(false);
/// Con --demo: datos de ejemplo, al doble de tamaño y sin teclas globales. Para capturas y pruebas.
static DEMO: AtomicBool = AtomicBool::new(false);
static LEYENDO: AtomicBool = AtomicBool::new(false);
/// Cambia al abrir y al cerrar: los hilos de una apertura terminan cuando ya no es la suya.
static APERTURA: AtomicUsize = AtomicUsize::new(0);
static FILAS_VISTAS: AtomicUsize = AtomicUsize::new(FILAS);
static FONDO: Mutex<Option<Fondo>> = Mutex::new(None);
static DATOS: Mutex<Option<Datos>> = Mutex::new(None);
/// Última respuesta de Docker, para no mostrar la lista a medias mientras contesta otra vez.
static DOCKER: Mutex<Vec<Servicio>> = Mutex::new(Vec::new());
static LEYENDO_REGISTRO: AtomicBool = AtomicBool::new(false);
static REGISTRO: Mutex<Option<(String, Result<Registro, String>)>> = Mutex::new(None);
/// Ventana de Atajo que pidió la lista, si está esperando respuesta y el menú que pidió abrir.
static ATAJO: AtomicIsize = AtomicIsize::new(0);
static ESPERA: AtomicBool = AtomicBool::new(false);
/// Docker está arrancando: mientras tanto solo le pregunta el hilo que lo encendió.
static ARRANCANDO: AtomicBool = AtomicBool::new(false);
static MENU: Mutex<Option<(String, String, isize)>> = Mutex::new(None);
static HECHOS: Mutex<Vec<Hecho>> = Mutex::new(Vec::new());
static CUADROS: AtomicUsize = AtomicUsize::new(0);
static CUADROS_US: AtomicI64 = AtomicI64::new(0);

thread_local!(static ESTADO: RefCell<Estado> = RefCell::new(Estado::default()));

struct Datos {
    lista: Vec<Servicio>,
    puertos: Vec<u16>,
    /// `None` si todavía no se sabe.
    docker: Option<bool>,
    /// Docker ya contestó en esta lectura.
    completa: bool,
}

struct Hecho {
    ids: Vec<String>,
    texto: String,
    bien: bool,
}

struct Fondo {
    apertura: usize,
    foto: Imagen,
    borrosa: Imagen,
    tinte: f32,
    px: Vec<u32>,
}

fn medidas(e: f32, filas: usize, tope: usize) -> (usize, Caja) {
    let h = CAMPO + filas as f32 * FILA + PIE;
    let alto = (((h + 2.0 * MARGEN) * e) as usize).min(tope);
    (alto, Caja { x: MARGEN * e, y: MARGEN * e, w: ANCHO * e, h: h * e, r: RADIO * e })
}

fn radio(e: f32) -> usize {
    (2.6 * e).round() as usize
}

unsafe fn fotografiar(l: &Lienzo, x: i32, y: i32) {
    let pantalla = GetDC(null_mut());
    BitBlt(l.dc, 0, 0, l.w as i32, l.h as i32, pantalla, x, y, SRCCOPY);
    ReleaseDC(null_mut(), pantalla);
}

/// Mientras el panel está abierto, rehace el cristal cuando cambia lo que hay detrás.
/// El panel no sale en las fotos porque está excluido de las capturas de pantalla.
unsafe fn seguir_fondo(h: HWND, apertura: usize, (x, y): (i32, i32), e: f32, mut antes: Vec<u32>, mut tinte: f32) {
    let w = ((ANCHO + 2.0 * MARGEN) * e) as usize;
    let Some(mut l) = Lienzo::nuevo(w, antes.len() / w) else { return };
    let mut quieto = 0;
    while APERTURA.load(Relaxed) == apertura {
        let t = Instant::now();
        fotografiar(&l, x, y);
        let igual = l.px() == &antes[..];
        let (alto, panel) = medidas(e, FILAS_VISTAS.load(Relaxed), l.h);
        if !igual || quieto < 12 {
            antes.copy_from_slice(l.px());
            let foto = Imagen { w, h: l.h, px: antes.clone() };
            let borrosa = foto.hasta(alto).borrosa(radio(e));
            // El tinte sube rápido, para no perder la lectura, y baja despacio, para no parpadear.
            let meta = cristal::tinte_para(&borrosa, panel);
            tinte += (meta - tinte) * if meta > tinte { 0.6 } else { 0.2 };
            let mut px = vec![0; w * alto];
            cristal::cristal(&mut px, w, &foto, &borrosa, panel, e, tinte);
            if let Ok(mut f) = FONDO.lock() {
                *f = Some(Fondo { apertura, foto, borrosa, tinte, px });
            }
            PostMessageW(h, WM_FONDO, 0, 0);
        }
        quieto = if igual { quieto + 1 } else { 0 };
        if MEDIR.load(Relaxed) && !igual {
            CUADROS.fetch_add(1, Relaxed);
            CUADROS_US.fetch_add(t.elapsed().as_micros() as i64, Relaxed);
        }
        std::thread::sleep(CUADRO[(quieto > 30) as usize].saturating_sub(t.elapsed()).max(Duration::from_millis(4)));
    }
}

/// Lee puertos y contenedores en otro hilo. Los puertos llegan enseguida; Docker, cuando contesta.
fn leer(h: HWND) {
    if LEYENDO.swap(true, Relaxed) {
        return;
    }
    let h = h as isize;
    std::thread::spawn(move || {
        let entregar = |docker: Option<bool>, completa: bool| {
            let tcp = if DEMO.load(Relaxed) { Vec::new() } else { servicios::escuchando() };
            let lista = servicios::reunir(&DOCKER.lock().map(|d| d.clone()).unwrap_or_default(), &tcp);
            if let Ok(mut d) = DATOS.lock() {
                *d = Some(Datos { lista, puertos: tcp.iter().map(|x| x.0).collect(), docker, completa });
            }
            unsafe { PostMessageW(h as HWND, WM_DATOS, 0, 0) };
        };
        if ARRANCANDO.load(Relaxed) {
            LEYENDO.store(false, Relaxed);
            return entregar(None, true);
        }
        entregar(None, false);
        let lista = docker::lista();
        if let Ok(mut d) = DOCKER.lock() {
            *d = lista.as_ref().map(servicios::de_docker).unwrap_or_default();
        }
        LEYENDO.store(false, Relaxed);
        entregar(Some(lista.is_some()), true);
    });
}

fn segundos() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn leer_registro(h: HWND, id: String) {
    if LEYENDO_REGISTRO.swap(true, Relaxed) {
        return;
    }
    let h = h as isize;
    std::thread::spawn(move || {
        let r = docker::registro(&id).map(|(estado, b)| registro::armar(&estado, &b, segundos()));
        if let Ok(mut d) = REGISTRO.lock() {
            *d = Some((id, r));
        }
        LEYENDO_REGISTRO.store(false, Relaxed);
        unsafe { PostMessageW(h as HWND, WM_REGISTRO, 0, 0) };
    });
}

/// Registro que se está leyendo.
struct Lectura {
    id: String,
    nombre: String,
    datos: Option<Result<Registro, String>>,
    todo: bool,
    renglones: Vec<Renglon>,
    desde: usize,
    copiado: bool,
}

struct Renglon {
    edad: String,
    texto: String,
    color: u32,
}

impl Lectura {
    /// Recibe una lectura nueva sin mover lo que se está leyendo.
    fn recibir(&mut self, r: Result<Registro, String>, columnas: usize) {
        let primera = self.datos.is_none();
        let al_final = self.desde + RENGLONES >= self.renglones.len();
        if let Ok(r) = &r {
            self.todo = if primera { r.errores.is_empty() } else { self.todo || r.errores.is_empty() };
        }
        self.datos = Some(r);
        self.armar(columnas);
        if self.todo && al_final {
            self.desde = self.tope();
        }
    }

    fn tope(&self) -> usize {
        self.renglones.len().saturating_sub(RENGLONES)
    }

    fn mover(&mut self, pasos: isize) {
        self.desde = self.desde.saturating_add_signed(pasos).min(self.tope());
    }

    fn alternar(&mut self, columnas: usize) {
        if matches!(&self.datos, Some(Ok(r)) if !r.errores.is_empty()) {
            self.todo = !self.todo;
            self.armar(columnas);
            self.desde = if self.todo { self.tope() } else { 0 };
        }
    }

    fn armar(&mut self, columnas: usize) {
        self.renglones.clear();
        let Some(Ok(r)) = &self.datos else { return };
        let ahora = segundos();
        let edad = |t: Option<i64>| t.map(|t| registro::corto(ahora - t)).unwrap_or_default();
        let mut poner = |mut edad: String, t: &str, color, tope| {
            for texto in registro::partir(t, columnas, tope) {
                self.renglones.push(Renglon { edad: std::mem::take(&mut edad), texto, color });
            }
        };
        if self.todo {
            for (t, l, error) in &r.todo {
                poner(edad(*t), l, if *error { ROSA } else { SUAVE }, 4);
            }
        } else {
            for e in &r.errores {
                let veces = if e.veces > 1 { format!("({} veces) ", e.veces) } else { String::new() };
                poner(edad(e.cuando), &format!("{veces}{}", e.lineas[0]), ROSA, 8);
                e.lineas[1..].iter().for_each(|l| poner(String::new(), l, SUAVE, 2));
            }
        }
        self.desde = self.desde.min(self.tope());
    }

    /// Lo que se copia: el texto completo, sin cortar renglones.
    fn texto(&self) -> String {
        let Some(Ok(r)) = &self.datos else { return String::new() };
        let mut t = format!("{}: {}\r\n", self.nombre, r.resumen);
        if self.todo {
            r.todo.iter().for_each(|l| t += &format!("{}\r\n", l.1));
        } else {
            for e in &r.errores {
                t += &format!("\r\n{}\r\n", e.lineas.join("\r\n"));
            }
        }
        t
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Accion {
    Abrir,
    Copiar,
    /// Registro del contenedor; en un proyecto apagado, el del servicio en ese lugar.
    Errores(usize),
    Carpeta,
    Encender,
    Reiniciar,
    Detener,
    DetenerTodo,
    Olvidar,
}

impl Accion {
    fn delicada(self) -> bool {
        matches!(self, Accion::Reiniciar | Accion::Detener | Accion::DetenerTodo)
    }
}

/// Qué se puede hacer con un servicio. La primera acción es la más habitual.
fn acciones(s: &Servicio, con_ruta: bool, encendidos: usize) -> Vec<Accion> {
    let mut v = Vec::new();
    if s.puerto.is_some() {
        v.extend(if s.web { [Accion::Abrir, Accion::Copiar] } else { [Accion::Copiar, Accion::Abrir] });
        if !s.web {
            v.pop();
        }
    }
    if con_ruta {
        v.push(Accion::Olvidar);
        return v;
    }
    if matches!(s.origen, Origen::Grupo(..) | Origen::Apagado(_)) {
        v.push(Accion::Encender);
    }
    if matches!(s.origen, Origen::Contenedor(_) | Origen::Apagado(_)) {
        v.push(Accion::Errores(0));
    }
    if s.carpeta.is_some() {
        v.push(Accion::Carpeta);
    }
    match s.origen {
        Origen::Contenedor(_) => v.extend([Accion::Reiniciar, Accion::Detener]),
        Origen::Grupo(_, ref c) => v.extend((0..c.len()).map(Accion::Errores)),
        Origen::Proceso { .. } => v.push(Accion::Detener),
        _ => {}
    }
    if encendidos > 1 {
        v.push(Accion::DetenerTodo);
    }
    v
}

#[derive(Clone)]
enum Fila {
    Servicio(Box<Servicio>, Option<String>),
    Libre(u16),
    Accion(Accion),
    /// Docker está apagado y se puede encender.
    Docker,
    Salir,
}

impl Fila {
    fn id(&self) -> String {
        match self {
            Fila::Servicio(s, r) => format!("{}/{}", s.id(), r.as_deref().unwrap_or_default()),
            Fila::Libre(p) => format!("libre{p}"),
            Fila::Accion(a) => format!("{a:?}"),
            Fila::Docker => "docker".into(),
            Fila::Salir => "salir".into(),
        }
    }

    fn proyecto(&self) -> Option<&str> {
        match self {
            Fila::Servicio(s, _) => Some(&s.proyecto),
            _ => None,
        }
    }
}

/// Lo que solo existe mientras el panel está abierto.
struct Vista {
    x: i32,
    y: i32,
    esc: f32,
    foto: Imagen,
    borrosa: Imagen,
    tinte: f32,
    fondo: Vec<u32>,
    lienzo: Lienzo,
    trazo: Lienzo,
    /// Campo, filas, puertos, letra del mosaico y registro.
    fuentes: [HFONT; 5],
    /// Caracteres del registro que caben en un renglón.
    columnas: usize,
    raton: (i32, i32),
}

impl Drop for Vista {
    fn drop(&mut self) {
        self.fuentes.iter().for_each(|f| unsafe {
            DeleteObject(*f);
        });
    }
}

#[derive(Default)]
struct Estado {
    lista: Vec<Servicio>,
    puertos: Vec<u16>,
    docker: bool,
    /// Docker Desktop está instalado.
    encendible: bool,
    leido: bool,
    rutas: Rutas,
    texto: String,
    filas: Vec<Fila>,
    sel: usize,
    desde: usize,
    /// Servicio cuyas acciones se están viendo.
    menu: Option<(Servicio, Option<String>)>,
    lectura: Option<Lectura>,
    /// La acción elegida espera un segundo Enter.
    confirmar: bool,
    /// Servicios con una acción en curso y qué se les está haciendo.
    ocupados: HashMap<String, &'static str>,
    aviso: Option<(String, bool, Instant)>,
    /// Por qué no se pudo encender o apagar cada servicio.
    problemas: HashMap<String, (String, Instant)>,
    vista: Option<Vista>,
}

/// Lista para Atajo, con el formato descrito en `kit::LISTA`. Lo de Windows y otras aplicaciones no se manda.
fn para_atajo(e: &Estado) -> String {
    let limpio = |t: &str| t.replace(['\t', '\r', '\n'], " ");
    let nota = |id: &str| e.problemas.get(id).filter(|p| p.1.elapsed() < Duration::from_secs(60)).map(|p| p.0.as_str()).unwrap_or_default();
    let motor = format!("g{DOCKER_PROPIO}");
    let mut t = match (e.docker, e.ocupados.contains_key(&motor), e.encendible) {
        (true, ..) => format!("{}\t1\n", kit::VERSION),
        (_, true, _) => format!("{}\t3\n", kit::VERSION),
        (.., false) => format!("{}\t0\n", kit::VERSION),
        _ => format!("{}\t2\t{}\n", kit::VERSION, limpio(nota(&motor))),
    };
    for s in &e.lista {
        if matches!(s.origen, Origen::Ajeno(_)) || (s.encendido() && s.puerto.is_none()) {
            continue;
        }
        let id = s.id();
        let otros = match &s.origen {
            Origen::Grupo(_, c) => c.iter().map(|c| c.nombre.as_str()).collect::<Vec<_>>().join(" "),
            _ => String::new(),
        };
        let marcas: String = [(s.encendido(), 'e'), (s.web, 'w'), (s.mal, 'm')].iter().filter(|x| x.0).map(|x| x.1).collect();
        let avance = e.ocupados.get(&id).copied().unwrap_or_default();
        let rutas = e.rutas.de(s).filter(|_| s.encendido() && s.web);
        for ruta in std::iter::once("").chain(rutas) {
            let campos = [&id, ruta, &s.proyecto, &s.servicio, &s.puerto.unwrap_or(0).to_string(), &marcas, avance, &s.fallos.to_string(), nota(&id), &otros];
            t += &(campos.map(|c| limpio(c)).join("\t") + "\n");
        }
    }
    t
}

/// Cuenta a Atajo cómo están los proyectos.
unsafe fn avisar(h: HWND) {
    let atajo = ATAJO.load(Relaxed) as HWND;
    if IsWindow(atajo) != 0 {
        let t = ESTADO.with_borrow(para_atajo);
        kit::enviar(atajo, h, kit::LISTA, &t);
    }
}

/// Atiende a Atajo. Solo puede pedir la lista, encender un proyecto o Docker, o ver las acciones: detener se confirma en el panel.
unsafe fn atender(h: HWND, de: HWND, que: usize, t: &str) -> bool {
    match que {
        kit::PEDIR_LISTA => {
            ATAJO.store(de as isize, Relaxed);
            ESPERA.store(true, Relaxed);
            leer(h);
            true
        }
        kit::ENCENDER => {
            let s = ESTADO.with_borrow(|e| {
                let apagado = |s: &&Servicio| matches!(s.origen, Origen::Grupo(..) | Origen::Apagado(_));
                e.lista.iter().filter(apagado).find(|s| s.id() == t && !e.ocupados.contains_key(t)).cloned()
            });
            let hay = s.is_some();
            if let Some(s) = s {
                en_segundo_plano(h, Accion::Encender, s);
                avisar(h);
            }
            hay
        }
        kit::ENCENDER_DOCKER => {
            let puede = ESTADO.with_borrow(|e| e.encendible);
            if puede {
                encender_docker(h);
                avisar(h);
            }
            puede
        }
        kit::MOSTRAR => {
            let mut c = t.split('\t');
            let (Some(id), Some(ruta), Some(antes)) = (c.next(), c.next(), c.next().and_then(|a| a.parse().ok())) else { return false };
            if !ESTADO.with_borrow(|e| e.lista.iter().any(|s| s.id() == id)) {
                return false;
            }
            if let Ok(mut m) = MENU.lock() {
                *m = Some((id.into(), ruta.into(), antes));
            }
            PostMessageW(h, WM_MOSTRAR, 0, 0);
            true
        }
        _ => false,
    }
}

/// Filas para lo escrito. Función aparte para poder probarla sin ventana.
fn filtrar(lista: &[Servicio], puertos: &[u16], rutas: &Rutas, texto: &str) -> Vec<Fila> {
    // «tienda api/admin/» abre esa ruta del servicio que coincida.
    let (base, ruta) = match texto.split_once('/') {
        Some((b, r)) if !b.trim().is_empty() => (b, Some(rutas::limpiar(r))),
        _ => (texto, None),
    };
    let b = buscar::normalizar(base.trim());
    if let Some(r) = ruta {
        let mut v: Vec<_> = lista.iter().filter(|s| s.web && s.encendido()).filter_map(|s| Some((puntos(s, "", &b)?, s))).collect();
        v.sort_by_key(|x| -x.0);
        return v.into_iter().map(|(_, s)| Fila::Servicio(Box::new(s.clone()), (!r.is_empty()).then(|| r.clone()))).collect();
    }
    let mut v: Vec<(i32, Fila)> = Vec::new();
    for s in lista {
        let ajeno = matches!(s.origen, Origen::Ajeno(_));
        let oculto = ajeno || (s.encendido() && s.puerto.is_none());
        if b.is_empty() && oculto {
            continue;
        }
        let resta = if ajeno { 450 } else if !s.encendido() { 150 } else { 0 };
        if let Some(p) = puntos(s, "", &b) {
            v.push((p - resta, Fila::Servicio(Box::new(s.clone()), None)));
        }
        if s.encendido() && s.puerto.is_some() {
            for r in rutas.de(s) {
                if let Some(p) = puntos(s, r, &b) {
                    v.push((p - 1, Fila::Servicio(Box::new(s.clone()), Some(r.to_owned()))));
                }
            }
        }
    }
    if !b.is_empty() {
        v.sort_by_key(|x| -x.0); // conserva el orden de la lista en los empates
    }
    let mut v: Vec<Fila> = v.into_iter().map(|x| x.1).collect();
    match b.parse::<u16>() {
        Ok(p) if p > 0 && !puertos.contains(&p) => v.insert(0, Fila::Libre(p)),
        _ => {}
    }
    if b.len() > 2 && "salir de enchufe".starts_with(&b) {
        v.push(Fila::Salir);
    }
    v
}

fn puntos(s: &Servicio, ruta: &str, b: &str) -> Option<i32> {
    if b.is_empty() {
        return Some(0);
    }
    if b.bytes().all(|c| c.is_ascii_digit()) {
        let p = s.puerto?.to_string();
        return p.starts_with(b).then_some(if p == b { 1000 } else { 700 });
    }
    if ruta.is_empty() {
        return buscar::puntos(&s.clave, b);
    }
    buscar::puntos(&format!("{} {}", s.clave, buscar::normalizar(ruta)), b)
}

impl Estado {
    /// Docker como si fuera un proyecto apagado, para dibujarlo igual.
    fn motor(&self) -> Servicio {
        let id = format!("g{DOCKER_PROPIO}");
        let detalle = match self.problemas.get(&id) {
            _ if self.ocupados.contains_key(&id) => "puede tardar un minuto",
            Some((t, _)) => t.as_str(),
            None => "Encender para ver tus proyectos",
        };
        Servicio {
            proyecto: "Docker".into(), servicio: detalle.into(), puerto: None, interno: 0, origen: Origen::Grupo(DOCKER_PROPIO.into(), vec![]),
            carpeta: None, web: false, mal: false, fallos: 0, clave: String::new(),
        }
    }

    /// Añade Docker al final si está apagado y viene al caso: sin escribir, sin resultados o si lo buscas.
    fn con_docker(&self, mut v: Vec<Fila>) -> Vec<Fila> {
        let b = buscar::normalizar(self.texto.trim());
        let viene = v.is_empty() || b.is_empty() || buscar::puntos("encender docker", &b).is_some_and(|p| p >= 300);
        if self.leido && !self.docker && self.encendible && viene {
            v.push(Fila::Docker);
        }
        v
    }

    fn filtrar(&mut self) {
        self.confirmar = false;
        self.filas = match &self.menu {
            Some((s, r)) => {
                let grupo = |x: &&Servicio| matches!(x.origen, Origen::Contenedor(_)) && x.proyecto == s.proyecto;
                let mut ids: Vec<_> = self.lista.iter().filter(grupo).map(|x| &x.origen).map(|o| format!("{o:?}")).collect();
                ids.dedup();
                let n = if matches!(s.origen, Origen::Contenedor(_)) { ids.len() } else { 0 };
                acciones(s, r.is_some(), n).into_iter().map(Fila::Accion).collect()
            }
            None => self.con_docker(filtrar(&self.lista, &self.puertos, &self.rutas, &self.texto)),
        };
        self.sel = 0;
        self.desde = 0;
    }

    /// Recibe la lista nueva. Un contenedor que se está reiniciando desaparece un momento: su fila se queda.
    fn recibir(&mut self, nueva: Vec<Servicio>) {
        let vieja = std::mem::replace(&mut self.lista, nueva);
        for s in vieja {
            if self.ocupados.contains_key(&s.id()) && !self.lista.iter().any(|x| x.id() == s.id()) {
                self.lista.push(s);
            }
        }
        servicios::ordenar(&mut self.lista);
        self.renovar();
    }

    /// Rehace las filas sin mover la selección del usuario.
    fn renovar(&mut self) {
        if self.menu.is_some() {
            return;
        }
        let (id, desde) = (self.filas.get(self.sel).map(Fila::id), self.desde);
        let proyecto = self.filas.get(self.sel).and_then(Fila::proyecto).map(str::to_owned);
        self.filtrar();
        let mismo = |f: &Fila| proyecto.is_some() && f.proyecto().map(str::to_owned) == proyecto;
        let lugar = self.filas.iter().position(|f| Some(f.id()) == id).or_else(|| self.filas.iter().position(mismo));
        if let Some(i) = lugar {
            self.sel = i;
            self.desde = desde.min(i).max((i + 1).saturating_sub(FILAS)).min(self.filas.len().saturating_sub(FILAS));
        }
    }

    fn mover(&mut self, pasos: isize, dar_vuelta: bool) {
        let n = self.filas.len() as isize;
        if n == 0 {
            return;
        }
        self.confirmar = false;
        let s = self.sel as isize + pasos;
        self.sel = if dar_vuelta { s.rem_euclid(n) } else { s.clamp(0, n - 1) } as usize;
        if self.sel < self.desde {
            self.desde = self.sel;
        } else if self.sel >= self.desde + FILAS {
            self.desde = self.sel + 1 - FILAS;
        }
    }

    fn entrar(&mut self) {
        if let Some(Fila::Servicio(s, r)) = self.filas.get(self.sel) {
            if !self.ocupados.contains_key(&s.id()) {
                self.menu = Some(((**s).clone(), r.clone()));
                self.filtrar();
            }
        }
    }

    fn volver(&mut self) {
        if self.lectura.take().is_some() {
            return;
        }
        if let Some((s, r)) = self.menu.take() {
            let id = Fila::Servicio(Box::new(s), r).id();
            self.filtrar();
            if let Some(i) = self.filas.iter().position(|f| f.id() == id) {
                self.mover(i as isize, false);
            }
        }
    }

    /// Fila bajo el ratón y si está sobre la flecha de acciones.
    fn fila_en(&self, x: i32, y: i32) -> Option<(usize, bool)> {
        let v = self.vista.as_ref().filter(|_| self.lectura.is_none())?;
        let (x, y) = (x as f32 / v.esc - MARGEN, y as f32 / v.esc - MARGEN - CAMPO);
        if !(0.0..ANCHO).contains(&x) || y < 0.0 {
            return None;
        }
        let f = (y / FILA) as usize;
        (f < FILAS && self.desde + f < self.filas.len()).then_some((self.desde + f, x > ANCHO - 38.0))
    }

    /// Dibuja todo y devuelve el alto de la ventana en píxeles.
    unsafe fn componer(&mut self) -> usize {
        let motor = self.motor();
        let Some(v) = self.vista.as_mut() else { return 0 };
        let e = v.esc;
        let filas = if self.lectura.is_some() { FILAS_REGISTRO } else { self.filas.len().min(FILAS).max(1) };
        let w = v.lienzo.w;
        let (alto, panel) = medidas(e, filas, v.lienzo.h);
        FILAS_VISTAS.store(filas, Relaxed);
        if v.fondo.len() != w * alto {
            v.fondo = vec![0; w * alto];
            if v.borrosa.h < alto / 2 {
                v.borrosa = v.foto.hasta(alto).borrosa(radio(e));
            }
            cristal::cristal(&mut v.fondo, w, &v.foto, &v.borrosa, panel, e, v.tinte);
        }
        v.lienzo.px()[..w * alto].copy_from_slice(&v.fondo);

        let x0 = panel.x + 18.0 * e;
        let xt = x0 + 32.0 * e;
        let derecha = panel.x + panel.w - 20.0 * e;
        let medio = panel.y + CAMPO * e / 2.0;
        let caja = (xt, panel.y, derecha - xt, CAMPO * e);
        if let Some(l) = &self.lectura {
            flecha(v.lienzo.px(), w, (x0 + 9.0 * e, medio), e, -1.0, SUAVE);
            escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[0], &l.nombre, caja, TEXTO, DT_LEFT);
        } else if let Some((s, r)) = &self.menu {
            flecha(v.lienzo.px(), w, (x0 + 9.0 * e, medio), e, -1.0, SUAVE);
            let t = s.nombre() + &r.as_ref().map(|r| format!(" /{r}")).unwrap_or_default();
            let ancho = escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[0], &t, caja, TEXTO, DT_LEFT);
            if let Some(p) = s.puerto {
                let x = xt + ancho + 9.0 * e;
                escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[2], &p.to_string(), (x, panel.y + e, derecha - x, CAMPO * e), SUAVE, DT_LEFT);
            }
        } else {
            lupa(v.lienzo.px(), w, (x0 + 9.0 * e, medio - 1.5 * e), e, SUAVE);
            let (t, c) = match (&self.aviso, self.texto.is_empty()) {
                (_, false) => (self.texto.as_str(), TEXTO),
                (Some((a, bien, _)), true) => (a.as_str(), if *bien { VERDE } else { AMBAR }),
                (None, true) => ("Buscar proyecto o puerto", SUAVE),
            };
            let ancho = escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[0], t, caja, c, DT_LEFT);
            let xc = if self.texto.is_empty() { xt - 3.0 * e } else { xt + ancho + 1.5 * e };
            let cursor = Caja { x: xc, y: medio - 9.0 * e, w: 1.6 * e, h: 18.0 * e, r: 0.8 * e };
            cristal::relleno(v.lienzo.px(), w, cursor, 0xC9AEFF, 1.0);
        }
        let linea = Caja { x: panel.x + 14.0 * e, y: (panel.y + CAMPO * e - 1.0).round(), w: panel.w - 28.0 * e, h: 1.0, r: 0.0 };
        cristal::relleno(v.lienzo.px(), w, linea, 0xFFFFFF, 0.10);

        if let Some(l) = &self.lectura {
            let (t, c) = match &l.datos {
                None => ("Leyendo el registro…".to_owned(), SUAVE),
                Some(Err(m)) => (m.clone(), AMBAR),
                Some(Ok(r)) => (r.resumen.clone(), if r.mal { ROSA } else { TEXTO }),
            };
            let y = panel.y + (CAMPO + 4.0) * e;
            escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[1], &t, (x0, y, derecha - x0, 24.0 * e), c, DT_LEFT);
            let y = y + 28.0 * e;
            for (i, r) in l.renglones.iter().skip(l.desde).take(RENGLONES).enumerate() {
                let y = y + (i as f32 * RENGLON * e).round();
                escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[4], &r.edad, (x0 - 4.0 * e, y, 30.0 * e, RENGLON * e), SUAVE, DT_LEFT);
                escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[4], &r.texto, (xt, y, panel.x + panel.w - 10.0 * e - xt, RENGLON * e), r.color, DT_LEFT);
            }
            let ayuda = match &l.datos {
                Some(Ok(_)) if l.copiado => "Copiado".to_owned(),
                Some(Ok(r)) if r.todo.is_empty() && r.errores.is_empty() => "No escribió nada en su registro".to_owned(),
                Some(Ok(r)) if r.errores.is_empty() => format!("Sin errores reconocidos en {} líneas  ·  Enter copia", r.todo.len()),
                Some(Ok(_)) if l.todo => "Tab: solo errores  ·  Enter copia".to_owned(),
                Some(Ok(_)) => "Tab: ver todo  ·  Enter copia".to_owned(),
                _ => String::new(),
            };
            let y = panel.y + panel.h - 27.0 * e;
            escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[2], &ayuda, (x0, y, derecha - x0, 22.0 * e), SUAVE, DT_LEFT);
            if l.renglones.len() > RENGLONES {
                let (total, n) = (RENGLONES as f32 * RENGLON * e, l.renglones.len() as f32);
                let h = (total * RENGLONES as f32 / n).max(18.0 * e);
                let y = panel.y + (CAMPO + 32.0) * e + (total - h) * l.desde as f32 / (n - RENGLONES as f32);
                cristal::relleno(v.lienzo.px(), w, Caja { x: panel.x + panel.w - 5.0 * e, y, w: 2.0 * e, h, r: e }, 0xFFFFFF, 0.28);
            }
            return alto;
        }

        let y_fila = |f: usize| panel.y + (CAMPO + f as f32 * FILA) * e;
        if self.filas.is_empty() {
            let t = match (self.leido, self.texto.is_empty(), self.docker) {
                (false, ..) => "Mirando qué está encendido…",
                (_, true, true) => "No hay proyectos encendidos",
                (_, true, false) => "No hay proyectos encendidos. Docker está apagado",
                (_, false, true) => "Sin resultados",
                (_, false, false) => "Sin resultados. Docker está apagado",
            };
            escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[1], t, (xt, y_fila(0) + 3.0 * e, derecha - xt, FILA * e), SUAVE, DT_LEFT);
            return alto;
        }
        for f in 0..filas {
            let n = self.desde + f;
            let Some(fila) = self.filas.get(n) else { break };
            let y = y_fila(f) + 3.0 * e;
            let elegida = n == self.sel;
            let confirmar = elegida && self.confirmar;
            if elegida {
                let s = Caja { x: panel.x + 7.0 * e, y: y + e, w: panel.w - 14.0 * e, h: (FILA - 2.0) * e, r: 12.0 * e };
                let (c, a) = if confirmar { (ROJO, 0.42) } else { (MORADO, 0.30) };
                cristal::relleno(v.lienzo.px(), w, s, c, a);
            }
            let caja = |x: f32, hasta: f32| (x, y, hasta - x, FILA * e);
            let lado = (ICONO * e).round();
            let icono = Caja { x: x0.round(), y: (y + (FILA * e - lado) / 2.0).round(), w: lado, h: lado, r: 7.0 * e };
            let servicio = match fila {
                Fila::Servicio(s, ruta) => Some((&**s, ruta)),
                Fila::Docker => Some((&motor, &None)),
                _ => None,
            };
            match servicio {
                Some((s, ruta)) => {
                    let ocupado = self.ocupados.get(&s.id()).copied();
                    let vivo = !matches!(s.origen, Origen::Grupo(..) | Origen::Apagado(_));
                    let color = match s.origen {
                        Origen::Ajeno(_) => APAGADO,
                        _ => MOSAICOS[s.proyecto.bytes().fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % MOSAICOS.len()],
                    };
                    cristal::relleno(v.lienzo.px(), w, icono, if vivo { color } else { APAGADO }, if vivo { 0.95 } else { 0.55 });
                    let letra = s.proyecto.chars().next().unwrap_or('?').to_string();
                    escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[3], &letra, (icono.x, icono.y, lado, lado), 0xFFFFFF, DT_CENTER);
                    let punto = match (ocupado, s.mal, s.encendido()) {
                        (Some(_), ..) | (_, true, true) => Some(AMBAR),
                        (_, _, true) => Some(VERDE),
                        _ => None,
                    };
                    if let Some(c) = punto {
                        let d = |r: f32| Caja { x: icono.x + lado - 1.5 * e - r, y: icono.y + lado - 1.5 * e - r, w: 2.0 * r, h: 2.0 * r, r };
                        cristal::relleno(v.lienzo.px(), w, d(5.0 * e), 0x17131F, 1.0);
                        cristal::relleno(v.lienzo.px(), w, d(3.4 * e), c, 1.0);
                    }
                    let estado = match (ocupado, s.puerto) {
                        (Some(t), _) => t.to_owned(),
                        (_, Some(p)) => p.to_string(),
                        _ if s.encendido() => "interno".into(),
                        _ if s.fallos == 1 => "falló".into(),
                        _ if s.fallos > 1 => format!("{} fallaron", s.fallos),
                        _ => "apagado".into(),
                    };
                    let fin = derecha - 8.0 * e;
                    let c = if ocupado.is_some() { AMBAR } else if s.fallos > 0 { ROSA } else { SUAVE };
                    let ancho = escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[2], &estado, caja(fin - 120.0 * e, fin), c, DT_RIGHT);
                    if elegida && !matches!(fila, Fila::Docker) {
                        flecha(v.lienzo.px(), w, (derecha + 3.0 * e, y + FILA * e / 2.0), e, 1.0, SUAVE);
                    }
                    let tope = fin - ancho - 12.0 * e;
                    let a = escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[1], &s.proyecto, caja(xt, tope), TEXTO, DT_LEFT);
                    let detalle = match ruta {
                        Some(r) => format!("{} /{r}", s.servicio),
                        None => s.servicio.clone(),
                    };
                    escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[1], &detalle, caja(xt + a + 8.0 * e, tope), SUAVE, DT_LEFT);
                }
                None => {
                    let t = match fila {
                        Fila::Libre(p) => format!("El puerto {p} está libre"),
                        Fila::Accion(a) => {
                            let t = rotulo(*a, self.menu.as_ref().map(|m| &m.0));
                            if confirmar { format!("Enter otra vez: {}", t.to_lowercase()) } else { t }
                        }
                        _ => "Salir de Enchufe".into(),
                    };
                    escribir(&mut v.lienzo, &mut v.trazo, v.fuentes[1], &t, caja(xt, derecha), TEXTO, DT_LEFT);
                }
            }
        }
        if self.filas.len() > FILAS {
            let total = FILAS as f32 * FILA * e - 8.0 * e;
            let n = self.filas.len() as f32;
            let h = (total * FILAS as f32 / n).max(18.0 * e);
            let y = y_fila(0) + 7.0 * e + (total - h) * self.desde as f32 / (n - FILAS as f32);
            cristal::relleno(v.lienzo.px(), w, Caja { x: panel.x + panel.w - 5.0 * e, y, w: 2.0 * e, h, r: e }, 0xFFFFFF, 0.28);
        }
        alto
    }
}

fn rotulo(a: Accion, s: Option<&Servicio>) -> String {
    match a {
        Accion::Abrir => "Abrir en el navegador".into(),
        Accion::Copiar if s.is_some_and(|s| s.web) => "Copiar enlace".into(),
        Accion::Copiar => "Copiar dirección".into(),
        Accion::Errores(i) => match s.map(|s| &s.origen) {
            Some(Origen::Grupo(_, c)) if i < c.len() => format!("Ver errores: {}{}", c[i].nombre, if c[i].fallo { " (falló)" } else { "" }),
            _ => "Ver errores".into(),
        },
        Accion::Carpeta => "Abrir carpeta".into(),
        Accion::Encender => match s.map(|s| &s.origen) {
            Some(Origen::Grupo(_, c)) if c.len() > 1 => format!("Encender {} servicios", c.len()),
            _ => "Encender".into(),
        },
        Accion::Reiniciar => "Reiniciar".into(),
        Accion::Detener => "Detener".into(),
        Accion::DetenerTodo => "Detener todo el proyecto".into(),
        Accion::Olvidar => "Olvidar esta ruta".into(),
    }
}

/// Prepara el panel en la pantalla donde está el ratón.
unsafe fn preparar() -> Option<Vista> {
    let mut p = POINT { x: 0, y: 0 };
    GetCursorPos(&mut p);
    let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
    let mut m: MONITORINFO = std::mem::zeroed();
    m.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(mon, &mut m);
    let (mut dx, mut dy) = (96, 96);
    GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let demo = DEMO.load(Relaxed);
    let e = if demo { 2.0 } else { dx as f32 / 96.0 };
    let w = ((ANCHO + 2.0 * MARGEN) * e) as usize;
    let h = ((CAMPO + FILAS_REGISTRO as f32 * FILA + PIE + 2.0 * MARGEN) * e) as usize + 1;
    let r = m.rcWork;
    let x = r.left + (r.right - r.left - w as i32) / 2;
    let y = r.top + if demo { 130 } else { (r.bottom - r.top) * 24 / 100 - (MARGEN * e) as i32 };

    let mut lienzo = Lienzo::nuevo(w, h)?;
    fotografiar(&lienzo, x, y);
    let foto = Imagen { w, h, px: lienzo.px().to_vec() };
    let (alto, panel) = medidas(e, FILAS, h);
    let borrosa = foto.hasta(alto).borrosa(radio(e));
    let tinte = cristal::tinte_para(&borrosa, panel);
    let trazo = Lienzo::nuevo(w, (CAMPO * e) as usize + 1)?;
    const LETRA: &str = "Segoe UI Variable Text";
    let fija = fuente(12.0 * e, FW_NORMAL, "Consolas");
    Some(Vista {
        x,
        y,
        esc: e,
        borrosa,
        foto,
        tinte,
        fondo: Vec::new(),
        lienzo,
        columnas: ((ANCHO - 60.0) * e / paso(&trazo, fija)) as usize,
        trazo,
        fuentes: [
            fuente(16.5 * e, FW_NORMAL, LETRA),
            fuente(14.0 * e, FW_NORMAL, LETRA),
            fuente(13.0 * e, FW_NORMAL, LETRA),
            fuente(12.5 * e, FW_SEMIBOLD, LETRA),
            fija,
        ],
        raton: (p.x, p.y),
    })
}

unsafe fn redibujar(h: HWND) {
    ESTADO.with_borrow_mut(|s| {
        let alto = s.componer();
        let Some(v) = &s.vista else { return };
        let pos = POINT { x: v.x, y: v.y };
        let tam = SIZE { cx: v.lienzo.w as i32, cy: alto as i32 };
        let origen = POINT { x: 0, y: 0 };
        let mezcla = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        GdiFlush();
        UpdateLayeredWindow(h, null_mut(), &pos, &tam, v.lienzo.dc, &origen, 0, &mezcla, ULW_ALPHA);
    });
}

unsafe fn mostrar(h: HWND) {
    let t0 = Instant::now();
    ANTERIOR.store(GetForegroundWindow() as isize, Relaxed);
    let Some(vista) = preparar() else { return };
    ESTADO.with_borrow_mut(|s| {
        s.vista = Some(vista);
        s.texto.clear();
        s.menu = None;
        s.lectura = None;
        s.aviso.take_if(|a| a.2.elapsed() > Duration::from_secs(60));
        s.filtrar();
    });
    redibujar(h);
    let dibujada = t0.elapsed();
    let demo = DEMO.load(Relaxed);
    SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | if demo { SWP_NOACTIVATE } else { 0 });
    if !demo {
        SetForegroundWindow(h);
    }
    if MEDIR.load(Relaxed) {
        DwmFlush();
        let foco = (GetForegroundWindow() == h) as u8;
        let _ = std::fs::create_dir_all(rutas::carpeta());
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(rutas::carpeta().join("mediciones.tsv")) {
            let _ = writeln!(f, "{}\t{}\t{foco}", dibujada.as_micros(), t0.elapsed().as_micros());
        }
    }
    let apertura = APERTURA.fetch_add(1, Relaxed) + 1;
    let partida = ESTADO.with_borrow(|s| s.vista.as_ref().map(|v| ((v.x, v.y), v.esc, v.foto.px.clone(), v.tinte)));
    let mut afinidad = 0;
    GetWindowDisplayAffinity(h, &mut afinidad);
    let asa = h as isize;
    // Si Windows no pudo excluir el panel de las capturas, se vería a sí mismo: queda la primera foto.
    if let (Some((pos, e, px, tinte)), WDA_EXCLUDEFROMCAPTURE) = (partida, afinidad) {
        std::thread::spawn(move || seguir_fondo(asa as HWND, apertura, pos, e, px, tinte));
    }
    std::thread::spawn(move || {
        while APERTURA.load(Relaxed) == apertura {
            leer(asa as HWND);
            let t = Instant::now();
            while t.elapsed() < RENOVAR && APERTURA.load(Relaxed) == apertura {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
}

unsafe fn ocultar(h: HWND, devolver_foco: bool) {
    if IsWindowVisible(h) == 0 {
        return;
    }
    APERTURA.fetch_add(1, Relaxed);
    let antes = ANTERIOR.swap(0, Relaxed) as HWND;
    if devolver_foco && IsWindowVisible(antes) != 0 {
        SetForegroundWindow(antes);
    }
    ShowWindow(h, SW_HIDE);
    ESTADO.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            s.vista = None;
            s.menu = None;
            s.lectura = None;
        }
    });
}

/// Abre un enlace o carpeta desde un proceso que termina enseguida: las librerías del shell no quedan cargadas aquí.
unsafe fn lanzar(h: HWND, destino: &str) {
    AllowSetForegroundWindow(ASFW_ANY); // para que el navegador salga delante
    if let Ok(yo) = std::env::current_exe() {
        let _ = Command::new(yo).args(["--abrir", destino]).spawn();
    }
    ocultar(h, false);
}

unsafe fn abrir(destino: &str) -> bool {
    CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
    let destino = wide(destino);
    let mut e: SHELLEXECUTEINFOW = std::mem::zeroed();
    e.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    e.fMask = SEE_MASK_NOASYNC;
    e.lpFile = destino.as_ptr();
    e.nShow = SW_SHOWNORMAL;
    ShellExecuteExW(&mut e) != 0
}

unsafe fn copiar(h: HWND, t: &str) {
    const TEXTO_UNICODE: u32 = 13;
    let t = wide(t);
    if OpenClipboard(h) == 0 {
        return;
    }
    EmptyClipboard();
    let m = GlobalAlloc(GMEM_MOVEABLE, t.len() * 2);
    let p = if m.is_null() { null_mut() } else { GlobalLock(m) as *mut u16 };
    if !p.is_null() {
        std::ptr::copy_nonoverlapping(t.as_ptr(), p, t.len());
        GlobalUnlock(m);
        if SetClipboardData(TEXTO_UNICODE, m as _).is_null() {
            GlobalFree(m);
        }
    }
    CloseClipboard();
}

fn direccion(s: &Servicio, ruta: Option<&str>) -> String {
    let p = s.puerto.unwrap_or_default();
    if s.web { format!("http://localhost:{p}/{}", ruta.unwrap_or_default()) } else { format!("localhost:{p}") }
}

/// Enter o clic sobre la fila elegida.
unsafe fn elegir(h: HWND) {
    let Some(fila) = ESTADO.with_borrow(|s| s.filas.get(s.sel).cloned()) else { return };
    match fila {
        Fila::Salir => {
            ocultar(h, true);
            DestroyWindow(h);
        }
        Fila::Libre(p) => {
            copiar(h, &p.to_string());
            ocultar(h, true);
        }
        Fila::Servicio(s, r) if s.web && s.encendido() => hacer(h, Accion::Abrir, &s, r.as_deref()),
        Fila::Servicio(..) => {
            ESTADO.with_borrow_mut(Estado::entrar);
            redibujar(h);
        }
        Fila::Docker => encender_docker(h),
        Fila::Accion(a) => {
            let listo = ESTADO.with_borrow_mut(|s| {
                if a.delicada() && !s.confirmar {
                    s.confirmar = true;
                    return None;
                }
                s.menu.clone()
            });
            match listo {
                Some((s, r)) => hacer(h, a, &s, r.as_deref()),
                None => redibujar(h),
            }
        }
    }
}

unsafe fn hacer(h: HWND, a: Accion, s: &Servicio, ruta: Option<&str>) {
    match a {
        Accion::Abrir => {
            if let Some(r) = ruta {
                ESTADO.with_borrow_mut(|e| e.rutas.recordar(s, r));
            }
            lanzar(h, &direccion(s, ruta));
        }
        Accion::Errores(i) => {
            let (id, nombre) = match &s.origen {
                Origen::Grupo(_, c) => match c.get(i) {
                    Some(c) => (c.id.clone(), format!("{} {}", s.proyecto, c.nombre)),
                    None => return,
                },
                Origen::Contenedor(id) | Origen::Apagado(id) => (id.clone(), s.nombre()),
                _ => return,
            };
            leer_registro(h, id.clone());
            ESTADO.with_borrow_mut(|e| {
                e.lectura = Some(Lectura { id, nombre, datos: None, todo: false, renglones: Vec::new(), desde: 0, copiado: false });
            });
            redibujar(h);
        }
        Accion::Copiar => {
            copiar(h, &direccion(s, ruta));
            ocultar(h, true);
        }
        Accion::Carpeta => {
            if let Some(c) = s.carpeta.as_ref().filter(|c| c.is_dir()) {
                lanzar(h, &c.to_string_lossy());
            } else {
                ESTADO.with_borrow_mut(|e| {
                    e.aviso = Some(("Esa carpeta ya no existe".into(), false, Instant::now()));
                    e.texto.clear();
                    e.volver();
                });
                redibujar(h);
            }
        }
        Accion::Olvidar => {
            ESTADO.with_borrow_mut(|e| {
                e.rutas.olvidar(s, ruta.unwrap_or_default());
                e.menu = None;
                e.filtrar();
            });
            redibujar(h);
        }
        Accion::Encender | Accion::Reiniciar | Accion::Detener | Accion::DetenerTodo => en_segundo_plano(h, a, s.clone()),
    }
}

/// Encender y apagar puede tardar: la fila muestra el avance y el panel sigue respondiendo.
unsafe fn en_segundo_plano(h: HWND, a: Accion, s: Servicio) {
    let (gerundio, participio) = match a {
        Accion::Encender => ("encendiendo…", "encendido"),
        Accion::Reiniciar => ("reiniciando…", "reiniciado"),
        _ => ("deteniendo…", "detenido"),
    };
    let ids = ESTADO.with_borrow_mut(|e| {
        // Un contenedor puede ocupar varias filas, una por puerto.
        let toca = |x: &&Servicio| match a {
            Accion::DetenerTodo => x.proyecto == s.proyecto && matches!(x.origen, Origen::Contenedor(_)),
            _ => x.origen == s.origen,
        };
        let ids: Vec<String> = e.lista.iter().filter(toca).map(Servicio::id).collect();
        e.ocupados.extend(ids.iter().map(|i| (i.clone(), gerundio)));
        e.problemas.retain(|i, _| !ids.contains(i));
        e.aviso = None;
        e.texto.clear();
        e.volver();
        ids
    });
    redibujar(h);
    let asa = h as isize;
    std::thread::spawn(move || {
        let r = match (&s.origen, a) {
            (Origen::Grupo(g, _), _) => docker::proyecto(g, "start"),
            (Origen::Apagado(id), _) => docker::contenedor(id, "start"),
            (Origen::Contenedor(id), Accion::Reiniciar) => docker::contenedor(id, "restart"),
            (Origen::Contenedor(id), Accion::Detener) => docker::contenedor(id, "stop"),
            (Origen::Contenedor(_), _) => detener_todo(&s.proyecto),
            (Origen::Proceso { pid, creado }, _) => servicios::terminar(*pid, *creado, s.interno),
            (Origen::Ajeno(_), _) => Err("Ese proceso no es de un proyecto".into()),
        };
        let bien = r.is_ok();
        let quien = if a == Accion::DetenerTodo || matches!(s.origen, Origen::Grupo(..)) { s.proyecto.clone() } else { s.nombre() };
        let texto = r.err().unwrap_or_else(|| format!("{quien}: {participio}"));
        // Lee antes de avisar, para que la fila no vuelva un instante a su estado anterior.
        let lista = docker::lista();
        if let (Some(l), Ok(mut d)) = (lista, DOCKER.lock()) {
            *d = servicios::de_docker(&l);
        }
        if let Ok(mut v) = HECHOS.lock() {
            v.push(Hecho { ids, texto, bien });
        }
        unsafe { PostMessageW(asa as HWND, WM_HECHO, 0, 0) };
    });
}

/// Enciende Docker Desktop y espera a que conteste. El panel puede cerrarse mientras tanto.
unsafe fn encender_docker(h: HWND) {
    if ARRANCANDO.swap(true, Relaxed) {
        return;
    }
    let id = format!("g{DOCKER_PROPIO}");
    ESTADO.with_borrow_mut(|e| {
        e.ocupados.insert(id.clone(), "encendiendo…");
        e.problemas.remove(&id);
        e.aviso = None;
    });
    redibujar(h);
    let asa = h as isize;
    std::thread::spawn(move || {
        // Pudo encenderse por otro lado desde la última lectura.
        let r = docker::esperar(Duration::ZERO).map(Ok).unwrap_or_else(|| {
            docker::encender()?;
            docker::esperar(ARRANQUE).ok_or_else(|| "Docker no respondió. Ábrelo para ver qué pasa".to_owned())
        });
        let bien = r.is_ok();
        let texto = match r {
            Ok(l) => {
                if let Ok(mut d) = DOCKER.lock() {
                    *d = servicios::de_docker(&l);
                }
                "Docker: encendido".into()
            }
            Err(e) => e,
        };
        if let Ok(mut v) = HECHOS.lock() {
            v.push(Hecho { ids: vec![id], texto, bien });
        }
        ARRANCANDO.store(false, Relaxed);
        unsafe { PostMessageW(asa as HWND, WM_HECHO, 0, 0) };
        // Los contenedores que se encienden solos aparecen unos segundos después.
        for s in if bien { &[3, 6, 12][..] } else { &[] } {
            std::thread::sleep(Duration::from_secs(*s));
            ESPERA.store(true, Relaxed);
            leer(asa as HWND);
        }
    });
}

/// Detiene los contenedores encendidos del proyecto, también los creados a mano.
fn detener_todo(proyecto: &str) -> Result<(), String> {
    let lista = docker::lista().ok_or("Docker está apagado")?;
    let mut ids: Vec<String> = servicios::de_docker(&lista)
        .into_iter()
        .filter(|s| s.proyecto == proyecto)
        .filter_map(|s| match s.origen {
            Origen::Contenedor(id) => Some(id),
            _ => None,
        })
        .collect();
    ids.dedup();
    let fallos: Vec<String> = ids.iter().filter_map(|id| docker::contenedor(id, "stop").err()).collect();
    fallos.into_iter().next().map_or(Ok(()), Err)
}

fn pulsada(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (mx, my) = ((l & 0xFFFF) as i16 as i32, (l >> 16 & 0xFFFF) as i16 as i32);
    match msg {
        WM_HOTKEY if IsWindowVisible(h) != 0 => ocultar(h, true),
        WM_HOTKEY => mostrar(h),
        WM_MOSTRAR => {
            let menu = MENU.lock().ok().and_then(|mut m| m.take());
            if IsWindowVisible(h) == 0 {
                mostrar(h);
                // Si lo pidió un programa en segundo plano, Windows no cede el foco: visible no respondería a Esc.
                if GetForegroundWindow() != h && !DEMO.load(Relaxed) {
                    ocultar(h, false);
                    return 0;
                }
            }
            if let Some((id, ruta, antes)) = menu {
                ANTERIOR.store(antes, Relaxed); // al cerrar se vuelve a donde estaba antes de Atajo
                ESTADO.with_borrow_mut(|e| {
                    e.lectura = None;
                    if let Some(s) = e.lista.iter().find(|s| s.id() == id).cloned() {
                        e.menu = Some((s, (!ruta.is_empty()).then_some(ruta)));
                        e.filtrar();
                    }
                });
                redibujar(h);
            }
        }
        WM_ACTIVATE if (w & 0xFFFF) as u32 == WA_INACTIVE && !DEMO.load(Relaxed) => ocultar(h, false),
        WM_DATOS => {
            let Some(d) = DATOS.lock().ok().and_then(|mut d| d.take()) else { return 0 };
            let id = ESTADO.with_borrow_mut(|s| {
                // Hasta la primera respuesta no se dice que está apagado; después vale lo último que se supo.
                s.docker = d.docker.unwrap_or(s.docker || !s.leido);
                (s.puertos, s.leido, s.encendible) = (d.puertos, true, docker::programa().is_some());
                s.recibir(d.lista);
                s.lectura.as_ref().map(|l| l.id.clone())
            });
            if let Some(id) = id.filter(|_| d.completa) {
                leer_registro(h, id);
            }
            redibujar(h);
            if d.completa && ESPERA.swap(false, Relaxed) {
                avisar(h);
            }
        }
        WM_COPYDATA => return kit::recibir(l).is_some_and(|(que, t)| atender(h, w as HWND, que, &t)) as LRESULT,
        WM_REGISTRO => {
            let nuevo = REGISTRO.lock().ok().and_then(|mut r| r.take());
            let otro = ESTADO.with_borrow_mut(|s| {
                let columnas = s.vista.as_ref().map_or(50, |v| v.columnas);
                let l = s.lectura.as_mut()?;
                match nuevo {
                    Some((id, r)) if id == l.id => l.recibir(r, columnas),
                    _ if l.datos.is_none() => return Some(l.id.clone()), // llegó el de otro servicio
                    _ => {}
                }
                None
            });
            if let Some(id) = otro {
                leer_registro(h, id);
            }
            redibujar(h);
        }
        WM_HECHO => {
            let hechos = HECHOS.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
            ESTADO.with_borrow_mut(|s| {
                for x in hechos {
                    s.ocupados.retain(|i, _| !x.ids.contains(i));
                    s.docker |= x.bien && x.ids.iter().any(|i| i[1..] == *DOCKER_PROPIO);
                    if !x.bien {
                        s.problemas.extend(x.ids.iter().map(|i| (i.clone(), (x.texto.clone(), Instant::now()))));
                    }
                    s.aviso = Some((x.texto, x.bien, Instant::now()));
                }
                let d = DOCKER.lock().map(|d| d.clone()).unwrap_or_default();
                let tcp = if DEMO.load(Relaxed) { Vec::new() } else { servicios::escuchando() };
                s.puertos = tcp.iter().map(|x| x.0).collect();
                s.recibir(servicios::reunir(&d, &tcp));
            });
            redibujar(h);
            avisar(h);
        }
        WM_FONDO => {
            let nuevo = FONDO.lock().ok().and_then(|mut f| f.take());
            let cambio = ESTADO.with_borrow_mut(|s| match (nuevo, &mut s.vista) {
                (Some(f), Some(v)) if f.apertura == APERTURA.load(Relaxed) => {
                    (v.foto, v.borrosa, v.tinte, v.fondo) = (f.foto, f.borrosa, f.tinte, f.px);
                    true
                }
                _ => false,
            });
            if cambio {
                redibujar(h);
            }
        }
        // Las capturas de pantalla no ven el panel: para probarlo se guarda lo que dibuja.
        WM_VOLCAR if MEDIR.load(Relaxed) => ESTADO.with_borrow_mut(|s| {
            let Some(v) = &mut s.vista else { return };
            let (ancho, alto) = (v.lienzo.w, v.fondo.len() / v.lienzo.w);
            let mut b: Vec<u8> = Vec::with_capacity(24 + ancho * alto * 4);
            for n in [ancho as i32, alto as i32, v.x, v.y, CUADROS.load(Relaxed) as i32, CUADROS_US.load(Relaxed) as i32] {
                b.extend(n.to_le_bytes());
            }
            v.lienzo.px()[..ancho * alto].iter().for_each(|p| b.extend(p.to_le_bytes()));
            let _ = std::fs::write(rutas::carpeta().join("cuadro.bin"), b);
        }),
        WM_KEYDOWN if ESTADO.with_borrow(|s| s.lectura.is_some()) => {
            let repetida = l >> 30 & 1 == 1;
            let texto = ESTADO.with_borrow_mut(|s| {
                let columnas = s.vista.as_ref().map_or(50, |v| v.columnas);
                let l = s.lectura.as_mut()?;
                l.copiado = false;
                match w as u16 {
                    VK_ESCAPE | VK_LEFT | VK_BACK => s.volver(),
                    VK_DOWN => l.mover(1),
                    VK_UP => l.mover(-1),
                    VK_NEXT => l.mover(RENGLONES as isize - 1),
                    VK_PRIOR => l.mover(1 - RENGLONES as isize),
                    VK_HOME => l.desde = 0,
                    VK_END => l.desde = l.tope(),
                    VK_TAB => l.alternar(columnas),
                    VK_RETURN if !repetida && matches!(l.datos, Some(Ok(_))) => {
                        l.copiado = true;
                        return Some(l.texto());
                    }
                    _ => {}
                }
                None
            });
            if let Some(t) = texto {
                copiar(h, &t);
            }
            redibujar(h);
        }
        WM_KEYDOWN => {
            let en_menu = ESTADO.with_borrow(|s| s.menu.is_some());
            let mover = |n, vuelta| ESTADO.with_borrow_mut(|s| s.mover(n, vuelta));
            match w as u16 {
                VK_ESCAPE if !en_menu => return { ocultar(h, true); 0 },
                VK_RETURN if l >> 30 & 1 == 1 => return 0, // Enter mantenido no debe confirmar solo
                VK_RETURN => return { elegir(h); 0 },
                VK_ESCAPE | VK_LEFT | VK_BACK if en_menu => ESTADO.with_borrow_mut(Estado::volver),
                VK_RIGHT if !en_menu => ESTADO.with_borrow_mut(Estado::entrar),
                VK_DOWN => mover(1, true),
                VK_UP => mover(-1, true),
                VK_TAB => mover(if pulsada(VK_SHIFT) { -1 } else { 1 }, true),
                VK_NEXT => mover(FILAS as isize, false),
                VK_PRIOR => mover(-(FILAS as isize), false),
                _ => return 0,
            }
            // El carácter de Esc o Retroceso que cerró el menú no debe borrar lo escrito.
            if en_menu {
                let mut m: MSG = std::mem::zeroed();
                PeekMessageW(&mut m, h, WM_CHAR, WM_CHAR, PM_REMOVE);
            }
            redibujar(h);
        }
        WM_CHAR => {
            let cambio = ESTADO.with_borrow_mut(|s| {
                if s.menu.is_some() {
                    return false;
                }
                match char::from_u32(w as u32) {
                    Some('\u{8}') => drop(s.texto.pop()),
                    Some('\u{7f}') => s.texto.clear(), // Ctrl + Retroceso
                    Some(c) if !c.is_control() && s.texto.chars().count() < 200 => s.texto.push(c),
                    _ => return false,
                }
                s.aviso = None;
                s.filtrar();
                true
            });
            if cambio {
                redibujar(h);
            }
        }
        WM_MOUSEMOVE => {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            let cambio = ESTADO.with_borrow_mut(|s| {
                let Some(v) = &mut s.vista else { return false };
                if std::mem::replace(&mut v.raton, (p.x, p.y)) == (p.x, p.y) {
                    return false; // la ventana apareció bajo un ratón quieto
                }
                match s.fila_en(mx, my) {
                    Some((f, _)) if f != s.sel => {
                        (s.sel, s.confirmar) = (f, false);
                        true
                    }
                    _ => false,
                }
            });
            if cambio {
                redibujar(h);
            }
        }
        // Leyendo un registro, solo el título responde al clic: vuelve.
        WM_LBUTTONUP | WM_RBUTTONUP if ESTADO.with_borrow(|s| s.lectura.is_some() && s.vista.as_ref().is_some_and(|v| my as f32 / v.esc > MARGEN + CAMPO)) => {}
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let toca = ESTADO.with_borrow_mut(|s| {
                let (f, en_flecha) = s.fila_en(mx, my)?;
                if s.sel != f {
                    (s.sel, s.confirmar) = (f, false);
                }
                Some(s.menu.is_none() && (en_flecha || msg == WM_RBUTTONUP))
            });
            match toca {
                Some(true) => {
                    ESTADO.with_borrow_mut(Estado::entrar);
                    redibujar(h);
                }
                Some(false) if msg == WM_LBUTTONUP => elegir(h),
                // Clic en el título del menú: volver.
                None => {
                    ESTADO.with_borrow_mut(Estado::volver);
                    redibujar(h);
                }
                _ => {}
            }
        }
        WM_MOUSEWHEEL => {
            let pasos = if (w >> 16) as i16 > 0 { -1 } else { 1 };
            ESTADO.with_borrow_mut(|s| match &mut s.lectura {
                Some(l) => l.mover(pasos * 3),
                None => s.mover(pasos, false),
            });
            redibujar(h);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let tiene = |x: &str| args.iter().any(|a| a == x);
    if tiene("--abrir") {
        let bien = args.get(1).is_some_and(|d| unsafe { abrir(d) });
        std::process::exit(!bien as i32)
    }
    let demo = tiene("--demo");
    DEMO.store(demo, Relaxed);
    MEDIR.store(demo || tiene("--medir"), Relaxed);
    unsafe {
        let clase = wide(if demo { "VisoxKit.Enchufe.Demo" } else { "VisoxKit.Enchufe" });
        let abierto = FindWindowW(clase.as_ptr(), null());
        if tiene("--salir") {
            if !abierto.is_null() {
                PostMessageW(abierto, WM_CLOSE, 0, 0);
            }
            return;
        }
        if !abierto.is_null() {
            // Ya está en marcha: abrirlo otra vez, por ejemplo desde Atajo, muestra el panel.
            let mut pid = 0;
            GetWindowThreadProcessId(abierto, &mut pid);
            AllowSetForegroundWindow(pid);
            PostMessageW(abierto, WM_MOSTRAR, 0, 0);
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: clase.as_ptr(),
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED, clase.as_ptr(), wide("Enchufe").as_ptr(), WS_POPUP,
            0, 0, 1, 1, null_mut(), null_mut(), inst, null(),
        );
        if h.is_null() {
            std::process::exit(1);
        }
        SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
        if !demo && RegisterHotKey(h, 1, MOD_WIN | MOD_ALT | MOD_NOREPEAT, VK_SPACE as u32) == 0 {
            std::process::exit(3); // otra aplicación ya usa Win + Alt + Espacio
        }
        ESTADO.with_borrow_mut(|s| s.rutas = Rutas::leer());
        if !tiene("--inicio") {
            leer(h);
            if demo || !MEDIR.load(Relaxed) {
                PostMessageW(h, WM_MOSTRAR, 0, 0);
            }
        }
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use servicios::Caido;

    fn s(proyecto: &str, servicio: &str, puerto: Option<u16>, origen: Origen) -> Servicio {
        let p = puerto.map(|p| p.to_string()).unwrap_or_default();
        Servicio {
            proyecto: proyecto.into(), servicio: servicio.into(), puerto, interno: puerto.unwrap_or(0), origen, carpeta: None,
            web: puerto.is_some_and(|p| p != 3306), mal: false, fallos: 0, clave: buscar::normalizar(&format!("{proyecto} {servicio} {p}")),
        }
    }

    fn lista() -> Vec<Servicio> {
        let c = |x: &str| Origen::Contenedor(x.into());
        vec![
            s("Blog", "App", Some(5173), c("a")),
            s("Tienda", "API", Some(3341), c("b")),
            s("Tienda", "Base de datos", None, c("c")),
            s("Tienda web", "Web", Some(3343), c("d")),
            s("Escuela", "8 servicios", None, Origen::Grupo("escuela".into(), vec![Caido { id: "z".into(), nombre: "OMR".into(), fallo: true }])),
            s("svchost", "proceso 9", Some(135), Origen::Ajeno(9)),
        ]
    }

    fn ve(texto: &str) -> Vec<String> {
        let l = lista();
        let puertos: Vec<u16> = l.iter().filter_map(|s| s.puerto).collect();
        filtrar(&l, &puertos, &Rutas::default(), texto)
            .iter()
            .map(|f| match f {
                Fila::Servicio(s, r) => format!("{}{}", s.nombre(), r.as_ref().map(|r| format!(" /{r}")).unwrap_or_default()),
                f => f.id(),
            })
            .collect()
    }

    #[test]
    fn sin_escribir_solo_muestra_proyectos() {
        assert_eq!(ve(""), ["Blog App", "Tienda API", "Tienda web Web", "Escuela 8 servicios"]);
    }

    #[test]
    fn busca_por_proyecto_servicio_y_puerto() {
        assert_eq!(ve("tie api")[0], "Tienda API");
        assert_eq!(ve("tienda").len(), 3);
        assert_eq!(ve("3343"), ["Tienda web Web"]);
        assert_eq!(ve("svc")[0], "svchost proceso 9");
        assert_eq!(ve("base")[0], "Tienda Base de datos");
    }

    #[test]
    fn dice_si_un_puerto_esta_libre() {
        assert_eq!(ve("3000"), ["libre3000"]);
        assert_eq!(ve("334"), ["libre334", "Tienda API", "Tienda web Web"]);
        assert!(ve("99999").is_empty());
        assert!(ve("0").is_empty());
    }

    #[test]
    fn abre_rutas_solo_de_servicios_web_encendidos() {
        assert_eq!(ve("tienda api/admin/"), ["Tienda API /admin/"]);
        assert!(ve("escuela/x").is_empty());
        assert_eq!(direccion(&lista()[1], Some("admin/")), "http://localhost:3341/admin/");
    }

    #[test]
    fn solo_ofrece_detener_en_proyectos() {
        for s in lista() {
            let a = acciones(&s, false, 0);
            assert!(!a.is_empty(), "{}", s.nombre());
            assert_eq!(a.contains(&Accion::Detener), s.encendido(), "{}", s.nombre());
            assert!(s.puerto.is_none() || !a[0].delicada());
        }
        assert!(!acciones(&lista()[5], false, 0).iter().any(|a| a.delicada()));
    }

    /// La misma muestra está en las pruebas de Atajo: si cambia el formato, fallan las dos.
    #[test]
    fn cuenta_los_proyectos_a_atajo() {
        let muestra = "1\t1\n\
            cweb:3000\t\tTienda\tWeb\t3000\tew\t\t0\t\t\n\
            capi:4000\t\tTienda\tAPI\t4000\tewm\t\t0\t\t\n\
            capi:4000\tadmin/\tTienda\tAPI\t4000\tewm\t\t0\t\t\n\
            cdb:5432\t\tTienda\tBase de datos\t5432\te\t\t0\t\t\n\
            greservas\t\tReservas\t2 servicios\t0\t\tencendiendo…\t1\tSu puerto está ocupado\tAPI Web\n";
        let c = |x: &str| Origen::Contenedor(x.into());
        let caido = |n: &str| Caido { id: n.into(), nombre: n.into(), fallo: false };
        let mut e = Estado { docker: true, ..Default::default() };
        e.lista = vec![
            s("Tienda", "Web", Some(3000), c("web")),
            Servicio { mal: true, ..s("Tienda", "API", Some(4000), c("api")) },
            Servicio { web: false, ..s("Tienda", "Base de datos", Some(5432), c("db")) },
            s("Tienda", "Cola", None, c("cola")),
            Servicio { fallos: 1, ..s("Reservas", "2 servicios", None, Origen::Grupo("reservas".into(), vec![caido("API"), caido("Web")])) },
            s("svchost", "proceso 9", Some(135), Origen::Ajeno(9)),
        ];
        let api = e.lista[1].clone();
        e.rutas.recordar(&api, "admin/");
        e.ocupados.insert("greservas".into(), "encendiendo…");
        e.problemas.insert("greservas".into(), ("Su puerto\testá ocupado".into(), Instant::now()));
        assert_eq!(para_atajo(&e), muestra);
    }

    #[test]
    fn ofrece_encender_docker_solo_si_viene_al_caso() {
        let mut e = Estado { leido: true, encendible: true, ..Default::default() };
        e.lista = vec![s("Blog", "App", Some(5173), Origen::Proceso { pid: 1, creado: 1 })];
        let ve = |e: &mut Estado, t: &str| {
            e.texto = t.into();
            e.filtrar();
            e.filas.iter().map(Fila::id).collect::<Vec<_>>()
        };
        assert_eq!(ve(&mut e, ""), ["p1:5173/", "docker"], "al final, sin ocupar el lugar de lo encendido");
        assert_eq!(ve(&mut e, "blog"), ["p1:5173/"]);
        assert_eq!(ve(&mut e, "tienda"), ["docker"]);
        assert_eq!(ve(&mut e, "docker"), ["docker"]);
        assert_eq!(e.motor().id(), format!("g{DOCKER_PROPIO}"));
        e.docker = true;
        assert!(ve(&mut e, "tienda").is_empty());
        (e.docker, e.encendible) = (false, false);
        assert_eq!(ve(&mut e, ""), ["p1:5173/"], "sin Docker Desktop no se ofrece");
    }

    /// Los mismos textos están en las pruebas de Atajo.
    #[test]
    fn cuenta_a_atajo_como_esta_docker() {
        let mut e = Estado::default();
        assert_eq!(para_atajo(&e), "1\t0\n");
        e.encendible = true;
        assert_eq!(para_atajo(&e), "1\t2\t\n");
        e.problemas.insert(e.motor().id(), ("No\tpudo".into(), Instant::now()));
        assert_eq!(para_atajo(&e), "1\t2\tNo pudo\n");
        e.ocupados.insert(e.motor().id(), "encendiendo…");
        assert_eq!(para_atajo(&e), "1\t3\n");
        e.docker = true;
        assert_eq!(para_atajo(&e), "1\t1\n");
    }

    #[test]
    fn ofrece_los_errores_de_cada_contenedor() {
        let l = lista();
        assert!(acciones(&l[0], false, 0).contains(&Accion::Errores(0)));
        assert_eq!(rotulo(acciones(&l[4], false, 0)[1], Some(&l[4])), "Ver errores: OMR (falló)");
        assert!(!acciones(&l[5], false, 0).contains(&Accion::Errores(0)));
    }

    #[test]
    fn el_registro_sigue_el_final_solo_si_estabas_ahi() {
        let r = |n: usize| Ok(Registro { resumen: String::new(), mal: false, errores: vec![], todo: (0..n).map(|i| (None, format!("l{i}"), false)).collect() });
        let mut l = Lectura { id: String::new(), nombre: String::new(), datos: None, todo: false, renglones: vec![], desde: 0, copiado: false };
        l.recibir(r(40), 50);
        assert_eq!((l.todo, l.desde), (true, 40 - RENGLONES));
        l.recibir(r(60), 50);
        assert_eq!(l.desde, 60 - RENGLONES);
        l.mover(-10);
        l.recibir(r(80), 50);
        assert_eq!(l.desde, 50 - RENGLONES);
        l.recibir(r(3), 50);
        assert_eq!(l.desde, 0);
    }

    #[test]
    fn conserva_la_seleccion_al_renovar() {
        let mut e = Estado { lista: lista(), ..Default::default() };
        e.filtrar();
        e.mover(2, false);
        let antes = e.filas[e.sel].id();
        e.lista.remove(0);
        e.renovar();
        assert_eq!(e.filas[e.sel].id(), antes);
    }

    #[test]
    fn la_fila_se_queda_mientras_reinicia() {
        let mut e = Estado { lista: lista(), ..Default::default() };
        e.filtrar();
        e.mover(1, false);
        let id = e.lista[1].id();
        e.ocupados.insert(id.clone(), "reiniciando…");
        let sin = || lista().into_iter().filter(|s| s.puerto != Some(3341)).collect::<Vec<_>>();
        e.recibir(sin());
        assert_eq!(e.filas[e.sel].id(), format!("{id}/"));
        e.ocupados.clear();
        e.recibir(sin());
        assert!(!e.lista.iter().any(|s| s.id() == id), "al terminar ya no se conserva");
    }
}
