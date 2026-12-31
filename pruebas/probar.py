"""Prueba Enchufe en el escritorio real con teclas simuladas. Espera a que no haya actividad.
Las acciones de encender y detener solo tocan contenedores y procesos creados por esta prueba.
uso: python pruebas/probar.py ver | medir [n] | acciones"""
import sys, struct, os, time, subprocess, socket, shutil, statistics as st, ctypes as c
from pathlib import Path
import psutil
from PIL import Image, ImageGrab
AQUI = Path(__file__).parent.parent
u = c.WinDLL("user32", use_last_error=True); k = c.windll.kernel32
u.SetProcessDpiAwarenessContext(c.c_void_p(-4))
for f in ("GetForegroundWindow", "FindWindowW", "GetClipboardData"): getattr(u, f).restype = c.c_void_p
EXE = AQUI / "target/release/enchufe.exe"; DATOS = Path(os.environ["LOCALAPPDATA"]) / "VisoxKit/Enchufe"
SAL = AQUI / "capturas"; SAL.mkdir(exist_ok=True); BIN = DATOS / "cuadro.bin"; TSV = DATOS / "mediciones.tsv"
ENTER, ESC, DER, IZQ, ABAJO = 0x0D, 0x1B, 0x27, 0x25, 0x28

class KI(c.Structure): _fields_ = [("vk", c.c_ushort), ("sc", c.c_ushort), ("fl", c.c_uint), ("t", c.c_uint), ("ex", c.c_size_t)]
class U(c.Union): _fields_ = [("ki", KI), ("pad", c.c_byte * 32)]
class I(c.Structure): _fields_ = [("type", c.c_uint), ("u", U)]
def key(vk, up=False, uni=0):
    i = I(1, U(ki=KI(vk, uni, (2 if up else 0) | (4 if uni else 0), 0, 0))); assert u.SendInput(1, c.byref(i), 40) == 1
def combo():
    key(0x5B); key(0x12); key(0x20); time.sleep(.03); key(0x20, True); key(0x12, True); key(0x5B, True)
def idle():
    a = (c.c_uint * 2)(8, 0); u.GetLastInputInfo(a); return ((k.GetTickCount() - a[1]) & 0xffffffff) / 1000
def quieto(s=12, tope=300):
    t = time.time()
    while idle() < s:
        if time.time() - t > tope: sys.exit("usuario activo; no se enviaron teclas")
        time.sleep(1)
def panel(): return u.FindWindowW("VisoxKit.Enchufe", None)
def vis(): return bool(u.IsWindowVisible(c.c_void_p(panel())))
def tap(h, vk):
    assert u.GetForegroundWindow() == h, "el panel no tiene el foco; no envío teclas a otra ventana"
    key(vk); key(vk, True); time.sleep(.12)
def escribe(h, t):
    for ch in t:
        assert u.GetForegroundWindow() == h, "el panel no tiene el foco"
        key(0, uni=ord(ch)); key(0, True, ord(ch))
    time.sleep(.15)
def abre(h):
    if not vis(): combo(); time.sleep(.4)
    assert u.GetForegroundWindow() == h, "no abrió con foco"
def cierra(h):
    for _ in range(3):
        if vis() and u.GetForegroundWindow() == h: tap(h, ESC)
def volcar(h, nombre):
    BIN.unlink(missing_ok=True); u.SendMessageW(c.c_void_p(h), 0x8003, 0, 0)
    b = BIN.read_bytes(); w, a, x, y, _, _ = struct.unpack_from("<6i", b)
    im = Image.frombuffer("RGBa", (w, a), b[24:], "raw", "BGRa", 0, 1).convert("RGBA")
    f = ImageGrab.grab(bbox=(x, y, x + w, y + a), all_screens=True).convert("RGBA"); f.alpha_composite(im); f.convert("RGB").save(SAL / nombre)
def arranca():
    subprocess.run([str(EXE), "--salir"]); time.sleep(.8)
    subprocess.Popen([str(EXE), "--medir"], cwd=str(Path.home())); time.sleep(2)
    h = panel(); assert h, "no arrancó"
    pid = c.c_uint(); u.GetWindowThreadProcessId(c.c_void_p(h), c.byref(pid)); return h, psutil.Process(pid.value)
def mem(p): return round(p.memory_full_info().uss / 2**20, 1)

def ver():
    h, p = arranca(); quieto(); prev = u.GetForegroundWindow()
    try:
        abre(h); time.sleep(1.2); volcar(h, "1-lista.png")
        for i, t in enumerate(("web", "3000", "3306", "zar", "zzqq", "orca")): escribe(h, t); volcar(h, f"2-{t}.png"); [tap(h, 8) for _ in t]
        escribe(h, "web"); tap(h, DER); volcar(h, "3-menu.png"); tap(h, IZQ); volcar(h, "4-vuelve.png")
    finally:
        cierra(h); u.SetForegroundWindow(c.c_void_p(prev))

def medir(n):
    TSV.unlink(missing_ok=True); h, p = arranca(); print("memoria al arrancar", mem(p), "MB"); quieto()
    prev = u.GetForegroundWindow(); ok = dict(abre=0, foco=0, cierra=0, vuelve=0)
    for _ in range(n):
        combo(); time.sleep(.3); fg = u.GetForegroundWindow(); ok["abre"] += vis(); ok["foco"] += fg == h
        if vis(): tap(h, ESC) if fg == h else combo()
        time.sleep(.2); ok["cierra"] += not vis(); ok["vuelve"] += u.GetForegroundWindow() == prev
    print("de", n, ok); R = [tuple(map(int, x.split("\t"))) for x in TSV.read_text().splitlines()]
    v = sorted(r[1] / 1000 for r in R); print(f"en pantalla: mediana {st.median(v):.1f} p95 {v[int(.95*(len(v)-1))]:.1f} max {v[-1]:.1f} ms")
    cpu = lambda a, b, s: 100 * (b.user + b.system - a.user - a.system) / s / psutil.cpu_count()
    abre(h); time.sleep(2); a = p.cpu_times(); time.sleep(10); b = p.cpu_times(); print(f"abierto: CPU {cpu(a,b,10):.2f} %, memoria {mem(p)} MB"); cierra(h)
    time.sleep(3); a = p.cpu_times(); time.sleep(30); b = p.cpu_times(); print(f"cerrado: CPU {cpu(a,b,30):.4f} %, memoria {mem(p)} MB, hilos {p.num_threads()}")

if __name__ == "__main__":
    q = sys.argv[1] if len(sys.argv) > 1 else "ver"
    if q == "medir": medir(int(sys.argv[2]) if len(sys.argv) > 2 else 40)
    elif q == "ver": ver()
    else:
        import acciones; acciones.correr()
