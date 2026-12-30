"""Enciende, reinicia y detiene de verdad, solo sobre un proyecto Docker y un servidor creados aquí."""
import json, urllib.request
from probar import *
P = "enchufe-prueba"; PW, PS = 18473, 18474
REINICIAR, DETENER = 4, 5  # lugar en el menú de un contenedor web
D = AQUI / "target/prueba-servidor"
def sh(*a): return subprocess.run(a, capture_output=True, text=True, encoding="utf8", errors="replace")
def estado():
    r = sh("docker", "ps", "-a", "--filter", f"label=com.docker.compose.project={P}", "--format", "{{.Label \"com.docker.compose.service\"}}={{.State}}").stdout.split(); return dict(sorted(x.split("=") for x in r))
def ajenos():
    r = sh("docker", "ps", "-a", "--format", "{{.Names}}={{.State}}").stdout.split(); return {x for x in r if P not in x}
def abierto(p):
    with socket.socket() as s: s.settimeout(.5); return s.connect_ex(("127.0.0.1", p)) == 0
def espera(f, s=25):
    t = time.time()
    while time.time() - t < s:
        if f(): return round(time.time() - t, 1)
        time.sleep(.2)
    return None
def titulo():
    b = c.create_unicode_buffer(300); u.GetWindowTextW(c.c_void_p(u.GetForegroundWindow()), b, 300); return b.value
def portapapeles():
    k.GlobalLock.restype = c.c_void_p; k.GlobalLock.argtypes = [c.c_void_p]; k.GlobalUnlock.argtypes = [c.c_void_p]
    if not u.OpenClipboard(None): return None
    try:
        h = u.GetClipboardData(13); t = c.wstring_at(k.GlobalLock(h)) if h else None
        if h: k.GlobalUnlock(h)
        return t
    finally: u.CloseClipboard()
def di(que, bien): print(("BIEN " if bien else "FALLA"), que)

def correr():
    imagen = next((i for i in ("nginx:alpine", "nginx:1.27-alpine", *sh("docker", "images", "--format", "{{.Repository}}:{{.Tag}}").stdout.split()) if "nginx" in i and sh("docker", "image", "inspect", i).returncode == 0), None)
    assert imagen, "no hay una imagen de nginx local; no descargo nada"
    f = AQUI / "target/prueba-compose"; f.mkdir(parents=True, exist_ok=True)
    s = lambda extra: {"image": imagen, "pull_policy": "never", "entrypoint": ["sh", "-c", extra], "stop_grace_period": "1s"}
    (f / "compose.yaml").write_text(json.dumps({"name": P, "services": {"web": s("nginx -g 'daemon off;'") | {"ports": [f"127.0.0.1:{PW}:80"], "depends_on": ["cola"]}, "cola": s("sleep 9999")}}))
    antes = ajenos(); rutas = DATOS / "rutas.tsv"; copia = rutas.read_bytes() if rutas.exists() else None; srv = None
    try:
        r = sh("docker", "compose", "-f", str(f / "compose.yaml"), "up", "-d", "--no-build"); assert r.returncode == 0, r.stderr
        D.mkdir(exist_ok=True); (D / "admin").mkdir(exist_ok=True); [(x / "index.html").write_text("<title>Prueba de Enchufe</title>ok", "utf8") for x in (D, D / "admin")]
        log = open(AQUI / "target/prueba.log", "w+"); srv = subprocess.Popen([sys.executable, "-u", "-m", "http.server", str(PS), "--bind", "127.0.0.1"], cwd=D, stdout=log, stderr=log)
        h, p = arranca(); quieto(); print("inicio", estado())

        abre(h); time.sleep(1); escribe(h, "enchufe prueba web"); tap(h, DER); volcar(h, "5-prueba-menu.png")
        for _ in range(DETENER): tap(h, ABAJO)
        tap(h, ENTER); volcar(h, "6-confirmar.png"); di("un solo Enter no detiene", estado()["web"] == "running" and not espera(lambda: not abierto(PW), 2))
        tap(h, ABAJO); tap(h, 0x26); tap(h, IZQ); di("salir del menú cancela", estado()["web"] == "running")
        tap(h, DER); [tap(h, ABAJO) for _ in range(DETENER)]; tap(h, ENTER); tap(h, ENTER); volcar(h, "7-deteniendo.png")
        t = espera(lambda: estado()["web"] == "exited"); time.sleep(4); di(f"detener un servicio ({t} s) y sigue detenido; el otro continúa", bool(t) and estado() == {"cola": "running", "web": "exited"} and not abierto(PW))
        volcar(h, "8-detenido.png")

        escribe(h, "enchufe prueba apagado"); tap(h, ENTER); volcar(h, "9-encender.png"); tap(h, ENTER)
        t = espera(lambda: estado()["web"] == "running" and abierto(PW)); di(f"encender ({t} s)", bool(t)); time.sleep(1.5)

        ini = lambda: sh("docker", "inspect", "-f", "{{.State.StartedAt}}", f"{P}-web-1").stdout; a = ini()
        escribe(h, "enchufe prueba web"); tap(h, DER); [tap(h, ABAJO) for _ in range(REINICIAR)]; tap(h, ENTER); tap(h, ENTER); time.sleep(.6); volcar(h, "10-reiniciando.png")
        time.sleep(1); t = espera(lambda: ini() != a and estado()["web"] == "running"); di(f"reiniciar ({t} s)", bool(t)); time.sleep(2)

        escribe(h, "enchufe prueba web"); tap(h, DER); tap(h, 0x26); volcar(h, "11-todo.png"); tap(h, ENTER); tap(h, ENTER)
        t = espera(lambda: set(estado().values()) == {"exited"}); di(f"detener todo el proyecto ({t} s)", bool(t)); time.sleep(1.5)

        # Encender con el puerto ocupado por otro: debe decirlo.
        with socket.socket() as oc:
            oc.bind(("127.0.0.1", PW)); oc.listen(); time.sleep(3.5)
            escribe(h, "enchufe prueba apagado"); tap(h, ENTER); tap(h, ENTER); time.sleep(9); volcar(h, "12-puerto-ocupado.png"); print("     con el puerto ocupado:", estado())

        prev = portapapeles()
        if prev is not None:
            escribe(h, str(PS)); tap(h, DER); tap(h, ABAJO); tap(h, ENTER); time.sleep(.3); di("copiar enlace: " + str(portapapeles()), portapapeles() == f"http://localhost:{PS}/" and not vis())
            sp = subprocess.run(["clip.exe"], input=prev.encode("utf-16")); abre(h); time.sleep(.5)
        else: print("     copiar: sin probar, el portapapeles tenía algo que no es texto")

        escribe(h, "prueba servidor/admin/"); volcar(h, "13-ruta.png"); tap(h, ENTER)
        leido = lambda: open(AQUI / "target/prueba.log").read()
        t = espera(lambda: "GET /admin/" in leido()); di(f"abre /admin/ en el navegador ({t} s)", bool(t)); time.sleep(1.5); tt = titulo(); di("el navegador queda delante: " + tt[:40], "Prueba de Enchufe" in tt)
        if "Prueba de Enchufe" in tt: key(0x11); key(0x57); key(0x57, True); key(0x11, True); time.sleep(.5)
        abre(h); time.sleep(1); escribe(h, "prueba admin"); volcar(h, "14-ruta-guardada.png"); di("recuerda la ruta", "admin/" in rutas.read_text("utf8"))
        tap(h, DER); [tap(h, ABAJO) for _ in range(2)]; tap(h, ENTER); di("olvida la ruta", "Prueba servidor" not in rutas.read_text("utf8")); [tap(h, 8) for _ in "prueba admin"]

        escribe(h, str(PS)); tap(h, DER); tap(h, 0x26); volcar(h, "15-proceso.png"); tap(h, ENTER); tap(h, ENTER)
        t = espera(lambda: srv.poll() is not None and not abierto(PS)); di(f"detener un proceso de Windows ({t} s)", bool(t)); time.sleep(1); volcar(h, "16-proceso-detenido.png")
        cierra(h); print("memoria tras las acciones", mem(p), "MB")
    finally:
        if vis() and u.GetForegroundWindow() == panel(): cierra(panel())
        if srv and srv.poll() is None: srv.kill()
        print("limpieza", sh("docker", "compose", "-p", P, "down", "-t", "1").returncode, estado()); shutil.rmtree(D, ignore_errors=True); shutil.rmtree(f, ignore_errors=True)
        if copia is not None: rutas.write_bytes(copia)
        else: rutas.unlink(missing_ok=True)
        d = antes ^ ajenos(); print("contenedores ajenos con cambios:", d or "ninguno")
