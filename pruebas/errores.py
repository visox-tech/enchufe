"""Comprueba el registro de errores con un proyecto Docker desechable que falla de varias maneras."""
import json
from probar import *
from acciones import sh, di, portapapeles, ajenos
P = "enchufe-fallos"
API = r"""echo 'Servidor iniciando en 3000'; echo '2026/12/30 [notice] usando epoll' >&2
for i in 1 2 3; do echo "Error: connect ECONNREFUSED 172.18.0.2:330$i" >&2; echo '    at TCPConnectWrap.afterConnect [as oncomplete] (node:net:1611:16)' >&2; done
printf '\033[31mTypeError\033[0m: Cannot read properties of undefined (reading "puerto") en la configuración del servidor de mapas\n    at iniciar (/app/src/servidor.js:42:18)\n' >&2; exit 1"""
WEB = r"""i=0; while true; do i=$((i+1)); echo "10.0.0.1 - - \"GET /pagina/$i HTTP/1.1\" 200 512"; [ $((i%5)) = 0 ] && echo "10.0.0.1 - - \"GET /api/pedidos HTTP/1.1\" 502 157"; sleep 1; done"""
imagen = next(i for i in sh("docker", "images", "--format", "{{.Repository}}:{{.Tag}}").stdout.split() if "nginx" in i and "<none>" not in i)
f = AQUI / "target/prueba-fallos"; f.mkdir(parents=True, exist_ok=True)
s = lambda t: {"image": imagen, "pull_policy": "never", "entrypoint": ["sh", "-c", t.replace("$", "$$")], "stop_grace_period": "1s"}
(f / "compose.yaml").write_text(json.dumps({"name": P, "services": {"api": s(API), "web": s(WEB) | {"ports": ["127.0.0.1:18475:80"]}, "tarea": s("echo listo"), "mudo": s("exit 3")}}), "utf8")
antes = ajenos()
try:
    r = sh("docker", "compose", "-f", str(f / "compose.yaml"), "up", "-d", "--no-build"); print("compose", r.returncode, r.stderr[-200:] if r.returncode else "")
    h, p = arranca(); time.sleep(4); quieto(); prev = u.GetForegroundWindow(); clip = portapapeles()
    abre(h); time.sleep(1.2); escribe(h, "enchufe fallos"); volcar(h, "20-lista.png")
    tap(h, ABAJO); tap(h, DER); volcar(h, "21-menu.png"); tap(h, ABAJO); tap(h, ABAJO); tap(h, ENTER); time.sleep(.8); volcar(h, "22-errores.png")
    if clip is not None:
        tap(h, ENTER); t = portapapeles() or ""; volcar(h, "23-copiado.png"); di("copia los errores completos", "TypeError: Cannot read" in t and "(3 " not in t and "servidor.js:42:18" in t and "\x1b" not in t); print("   ", t.splitlines()[0])
        subprocess.run(["powershell.exe", "-NoProfile", "-Command", "[Console]::InputEncoding=[Text.Encoding]::UTF8; Set-Clipboard -Value ([Console]::In.ReadToEnd())"], input=clip.encode("utf8"))
        if u.GetForegroundWindow() != h: abre(h)
    tap(h, 0x09); volcar(h, "24-todo.png"); tap(h, ESC); di("Esc vuelve al menú", vis()); tap(h, ABAJO); tap(h, ENTER); time.sleep(.8); volcar(h, "25-mudo.png"); tap(h, ESC); tap(h, ESC)
    tap(h, 0x26); tap(h, DER); tap(h, ABAJO); tap(h, ABAJO); tap(h, ENTER); time.sleep(.8); volcar(h, "26-web.png"); a = BIN.read_bytes()
    a = p.cpu_times(); time.sleep(8); b = p.cpu_times(); volcar(h, "27-web-despues.png"); print("CPU leyendo un registro en vivo: %.1f %%, memoria %.1f MB" % (100 * (b.user + b.system - a.user - a.system) / 8 / psutil.cpu_count(), mem(p)))
    tap(h, ESC); tap(h, ESC); cierra(h); di("cierra", not vis()); time.sleep(3); print("memoria cerrado", mem(p), "MB, hilos", p.num_threads())
finally:
    print("limpieza", sh("docker", "compose", "-p", P, "down", "-t", "1").returncode); shutil.rmtree(f, ignore_errors=True); print("contenedores ajenos con cambios:", (antes ^ ajenos()) or "ninguno")
