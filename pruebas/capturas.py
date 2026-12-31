"""Hace las capturas del README con la app real y proyectos inventados.
No usa Docker, no envía teclas y no toca el Enchufe que esté encendido."""
import ctypes as c, json, os, struct, subprocess, tempfile, threading, time, tkinter as tk
from ctypes import wintypes as w
from datetime import datetime, timedelta, timezone
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageGrab, ImageTk

RAIZ = Path(__file__).parent.parent; EXE = RAIZ / "target/release/enchufe.exe"; SAL = RAIZ / "docs/images"
u = c.WinDLL("user32"); k = c.WinDLL("kernel32", use_last_error=True); u.SetProcessDpiAwarenessContext(c.c_void_p(-4))
u.FindWindowW.restype = c.c_void_p; u.SendMessageW.argtypes = [c.c_void_p, c.c_uint, c.c_size_t, c.c_ssize_t]
k.CreateNamedPipeW.restype = c.c_void_p; k.CreateNamedPipeW.argtypes = [w.LPCWSTR] + [w.DWORD] * 6 + [c.c_void_p]
for f in ("ConnectNamedPipe", "FlushFileBuffers", "CloseHandle"): getattr(k, f).argtypes = [c.c_void_p] + ([c.c_void_p] if f == "ConnectNamedPipe" else [])
for f in ("ReadFile", "WriteFile"): getattr(k, f).argtypes = [c.c_void_p, c.c_void_p, w.DWORD, c.POINTER(w.DWORD), c.c_void_p]

# ---- proyectos de ejemplo
hace = lambda **t: (datetime.now(timezone.utc) - timedelta(**t)).strftime("%Y-%m-%dT%H:%M:%S.000000000Z")
def cont(p, s, puertos=(), estado="running", detalle="Up 2 hours"):
    m = {f"com.docker.compose.{a}": b for a, b in dict(project=p, service=s, oneoff="False").items()} | {"com.docker.compose.project.working_dir": "C:\\proyectos\\" + p}
    return {"Id": f"{p}{s}", "Names": [f"/{p}-{s}-1"], "State": estado, "Status": detalle, "Labels": m, "Ports": [{"IP": "127.0.0.1", "PublicPort": a, "PrivatePort": b, "Type": "tcp"} for a, b in puertos]}
LISTA = [cont("blog", "web", [(8080, 80)]), cont("recetas", "web", [(5173, 5173)]), cont("recetas", "api", [(8000, 8000)]),
         cont("tienda", "web", [(3000, 3000)]), cont("tienda", "api", [(4000, 4000)]), cont("tienda", "db", [(5432, 5432)]),
         cont("reservas", "api", (), "exited", "Exited (1) 4 minutes ago"), cont("reservas", "web", (), "exited", "Exited (0) 4 minutes ago"), cont("reservas", "db", (), "exited", "Exited (0) 4 minutes ago")]
REG = [(260, "Servidor de reservas iniciando en el puerto 4100"), (259, "Conectando con la base de datos en db:5432")]
for i in range(3): REG += [(258 - i * 4, f"Error: connect ECONNREFUSED 172.20.0.{i + 2}:5432"), (258 - i * 4, "    at TCPConnectWrap.afterConnect [as oncomplete] (node:net:1611:16)")]
REG += [(244, 'TypeError: Cannot read properties of undefined (reading "horarios")'), (244, "    at cargarHorarios (/app/src/horarios.js:42:18)"), (244, "    at iniciar (/app/src/servidor.js:17:9)")]
PEDIDOS = []  # lo que se le pidió cambiar a este Docker de ejemplo
def responder(metodo, ruta):
    if metodo == "POST":
        PEDIDOS.append(ruta); time.sleep(1.5); p = ruta.split("/")[2]; n = 4100
        for x in LISTA:
            m = x["Labels"]
            if m["com.docker.compose.project"] == p:
                s = m["com.docker.compose.service"]; x.update(cont(p, s, [(n, 5432 if s == "db" else n)])); n += 1
        return None
    if ruta.startswith("/containers/json"): return json.dumps(LISTA).encode()
    if "/logs" in ruta: return b"".join(bytes([2, 0, 0, 0]) + struct.pack(">I", len(b)) + b for b in (f"{hace(seconds=s)} {t}\n".encode() for s, t in REG))
    return json.dumps({"Config": {"Tty": False}, "RestartCount": 0, "State": {"Status": "exited", "ExitCode": 1, "FinishedAt": hace(seconds=244)}}).encode()
def servir():
    while True:
        h = k.CreateNamedPipeW("\\\\.\\pipe\\enchufe_demo", 3, 0, 255, 1 << 20, 1 << 16, 0, None)
        k.ConnectNamedPipe(h, None); b = c.create_string_buffer(4096); n = w.DWORD(); k.ReadFile(h, b, 4096, c.byref(n), None)
        r = responder(*b.raw[:n.value].decode().split(" ")[:2]); r = b"HTTP/1.0 204 No Content\r\n\r\n" if r is None else b"HTTP/1.0 200 OK\r\n\r\n" + r; k.WriteFile(h, r, len(r), c.byref(n), None)
        k.FlushFileBuffers(h); k.CloseHandle(h)  # así corta Docker

def fondo(an, al):
    im = Image.new("RGB", (an, al), (14, 11, 26)); d = ImageDraw.Draw(im)
    for x, y, r, col in ((.2, .15, .3, (92, 52, 170)), (.8, .3, .26, (28, 92, 150)), (.52, .85, .34, (150, 48, 120)), (.95, .95, .2, (60, 40, 150))):
        d.ellipse((an * x - an * r, al * y - an * r, an * x + an * r, al * y + an * r), fill=col)
    im = im.filter(ImageFilter.GaussianBlur(110)); d = ImageDraw.Draw(im, "RGBA")
    for i in range(-al, an, 74): d.line((i, al, i + al, 0), fill=(255, 255, 255, 20), width=3)
    return im

def correr():
    (RAIZ / "capturas").mkdir(exist_ok=True)
    datos = Path(tempfile.mkdtemp()); (datos / "VisoxKit/Enchufe").mkdir(parents=True); (datos / "VisoxKit/Enchufe/rutas.tsv").write_text("Tienda/API/4000\tdocs/\n", "utf8")
    t = tk.Tk(); t.overrideredirect(True); an, al = t.winfo_screenwidth(), t.winfo_screenheight(); t.geometry(f"{an}x{al}+0+0"); t.attributes("-topmost", True)
    im = ImageTk.PhotoImage(fondo(an, al)); tk.Label(t, image=im, bd=0).pack()
    def espera(s):
        f = time.time() + s
        while time.time() < f: t.update(); time.sleep(.01)
    pt = w.POINT(); u.GetCursorPos(c.byref(pt)); u.SetCursorPos(an - 5, 5); espera(.5)
    p = subprocess.Popen([str(EXE), "--demo"], env=os.environ | {"LOCALAPPDATA": str(datos)})
    try:
        for _ in range(50):
            espera(.1); h = u.FindWindowW("VisoxKit.Enchufe.Demo", None)
            if h and u.IsWindowVisible(c.c_void_p(h)): break
        env = lambda m, a: (u.SendMessageW(h, m, a, 0), espera(.05))
        escribe = lambda s: [env(0x102, ord(x)) for x in s]; tecla = lambda v: env(0x100, v); borra = lambda s: escribe("\b" * len(s))
        def foto(nombre):
            espera(.6); u.SendMessageW(h, 0x8003, 0, 0); b = (datos / "VisoxKit/Enchufe/cuadro.bin").read_bytes(); a, alto, x, y, _, _ = struct.unpack_from("<6i", b)
            capa = Image.frombuffer("RGBa", (a, alto), b[24:], "raw", "BGRa", 0, 1).convert("RGBA"); m = 40
            f = ImageGrab.grab(bbox=(x - m, y - m, x + a + m, y + alto + m)).convert("RGBA"); f.alpha_composite(capa, (m, m)); f.convert("RGB").save(SAL / nombre, optimize=True)
        espera(1.2); foto("docker.png"); tecla(0x0D); foto("../../capturas/encendiendo.png")  # Docker empieza apagado
        threading.Thread(target=servir, daemon=True).start(); espera(3); foto("../../capturas/encendido.png"); escribe("x"); borra("x")
        foto("portada.png")
        escribe("tienda"); tecla(0x27); foto("acciones.png"); tecla(0x25); borra("tienda")
        escribe("tie docs"); foto("buscar.png"); borra("tie docs")
        escribe("reservas"); tecla(0x0D); tecla(0x28); tecla(0x28); tecla(0x0D); espera(.6); foto("errores.png")
    finally:
        p.terminate(); t.destroy(); u.SetCursorPos(pt.x, pt.y)

if __name__ == "__main__": correr()
