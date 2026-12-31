<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.svg">
    <img src="docs/images/logo-light.svg" width="112" alt="Enchufe">
  </picture>
</p>
<h1 align="center">Enchufe <a href="https://visox.tech">by Visox</a></h1>
<p align="center">Mira qué proyectos tienes encendidos, en qué puerto, y ábrelos, detenlos o averigua por qué se cayeron.</p>
<p align="center"><a href="#inicio">Inicio rápido</a> · <a href="#galeria">Capturas</a> · <a href="#datos">Permisos y datos</a> · <a href="#desarrollo">Desarrollo</a> · <a href="https://github.com/visox-tech/enchufe/releases/latest">Descargar</a></p>

![Lista de proyectos encendidos con su servicio y su puerto](docs/images/portada.png)

<a id="inicio"></a>

## Inicio rápido

Necesitas Windows 11 de 64 bits. Docker es opcional: sin él, Enchufe muestra los puertos de Windows. Descarga `enchufe-v0.3.0-windows-x64.zip` de [Versiones](https://github.com/visox-tech/enchufe/releases/latest), descomprímelo y ejecuta en esa carpeta:

```powershell
powershell -ExecutionPolicy Bypass -File instalar.ps1
```

Lo copia a `%LOCALAPPDATA%\Programs\Enchufe`, lo agrega al menú Inicio, lo enciende y lo deja arrancando con Windows. No pide permisos de administrador. Pulsa **Win + Alt + Espacio**.

El programa no está firmado, así que Windows puede mostrar un aviso al abrirlo. Si prefieres no confiar en el archivo, [compílalo tú](#desarrollo). Para quitarlo: el mismo comando con `-Quitar`.

<a id="galeria"></a>

## En acción

### Saber por qué se cayó

![Registro de un servicio caído: la causa arriba y los errores agrupados debajo](docs/images/errores.png)

Dice qué pasó en una frase y muestra los errores, con los repetidos juntos y el más reciente primero. `Tab` alterna con el registro completo y `Enter` lo copia. Los servicios que terminaron con error aparecen como «falló» en la lista.

### Abrir, reiniciar o detener

![Acciones de un servicio: abrir, copiar enlace, ver errores, abrir carpeta, reiniciar y detener](docs/images/acciones.png)

`Enter` abre el servicio en el navegador. `→` o clic derecho muestra el resto. Reiniciar y detener piden un segundo `Enter`.

### Volver a una ruta concreta

![Al escribir «tie docs» aparece la ruta guardada de la API de Tienda](docs/images/buscar.png)

Escribe `tienda api/docs/` una vez y la recuerda por servicio, aunque cambie el puerto. Después basta con `tie docs`. También puedes buscar un número: si nadie usa el puerto, te dice que está libre.

### Encender Docker

![Con Docker apagado, el panel ofrece encenderlo](docs/images/docker.png)

Si Docker Desktop está apagado, aparece al final de la lista. `Enter` lo enciende y tus proyectos salen cuando responde. Puedes cerrar el panel mientras tanto.

### También desde Atajo

Si usas [Atajo](https://github.com/visox-tech/atajo) 0.2.0 o posterior, tus proyectos aparecen al escribir en su barra de **Win + Espacio**. Desde ahí se abren, se encienden o se pasa a este panel para el resto.

Las capturas son de la aplicación real con proyectos inventados.

<a id="datos"></a>

## Permisos y datos

- **Qué puede detener:** contenedores y procesos que pertenecen a un proyecto. Windows y las demás aplicaciones solo se muestran. Antes de cerrar un proceso comprueba que sigue siendo el mismo y que aún tiene ese puerto.
- **Docker:** habla con su canal local, con los permisos de tu usuario. Solo enciende Docker Desktop si se lo pides, y nunca lo apaga.
- **Procesos:** para saber de qué proyecto es un servidor de Node, Python, PHP y similares, lee su carpeta de trabajo y su orden de inicio. No lo hace con otros programas ni guarda esos datos.
- **Red:** no se conecta a tus puertos ni a internet.
- **Datos:** en `%LOCALAPPDATA%\VisoxKit\Enchufe` solo quedan las rutas que abriste. Si llevan `?` o `#` no se guardan, porque pueden incluir claves. Los registros no se guardan.
- **Atajo:** le cuenta el nombre, el puerto y el estado de tus proyectos, con mensajes de Windows dentro de tu sesión. Atajo puede pedir encender un proyecto o Docker, o mostrar; nunca detener ni reiniciar.
- **Capturas:** el panel no sale en capturas, grabaciones ni pantalla compartida.

### Límites conocidos

- Solo enciende Docker Desktop. Al terminar de arrancar, Docker abre su ventana encima; se desactiva en sus ajustes, en Settings → General.
- Los errores solo se ven en contenedores de Docker. Lo que lanzas en una terminal deja su salida solo ahí.
- Lee las últimas 500 líneas y reconoce los errores por sus palabras y por los códigos 5xx, así que alguno se le puede pasar.
- No se ha probado con proyectos dentro de WSL sin Docker ni con monitores de escalas distintas.

### Consumo

Medido en un portátil con i5-13420H, con Docker y otras aplicaciones abiertas.

| Medida | Resultado |
|---|---|
| Hasta verse en pantalla | 51 ms de mediana |
| Cerrado | 0 % de CPU, 3 a 4 MB de memoria privada |
| Abierto, con movimiento detrás | 5 % de CPU, 10 a 13 MB |

<a id="desarrollo"></a>

## Desarrollo

Rust y la API de Windows, sin navegador ni framework de interfaz. Con [Rust](https://rustup.rs) y las herramientas de C++ de Visual Studio:

```powershell
cargo test --release
cargo build --release
powershell -ExecutionPolicy Bypass -File instalar.ps1
```

| Archivo | Qué hace |
|---|---|
| [`src/servicios.rs`](src/servicios.rs) | Puertos, procesos y a qué proyecto pertenecen |
| [`src/docker.rs`](src/docker.rs) | Conversación con Docker |
| [`src/registro.rs`](src/registro.rs) | Causa de la caída y errores |
| [`src/rutas.rs`](src/rutas.rs) | Rutas recordadas |
| [`src/kit.rs`](src/kit.rs) | Mensajes entre Atajo y Enchufe, igual en los dos |
| [`src/main.rs`](src/main.rs) | Ventana, teclado y dibujo |

Los scripts de [`pruebas/`](pruebas) necesitan Python con `psutil` y `pillow`. `probar.py` y `errores.py` simulan teclas en tu escritorio y crean proyectos de Docker desechables a partir de una imagen de nginx que ya tengas. `capturas.py` rehace las imágenes de esta página.

`cristal.rs` y `buscar.rs` son versiones recortadas de las de [Atajo](https://github.com/visox-tech/atajo), el lanzador de aplicaciones de **Visox Kit**, nuestras utilidades de escritorio pequeñas y abiertas.

## Licencia y soporte

[MIT](LICENSE). El aspecto de cristal se inspira en el dock de [rustyfiles](https://github.com/gelenmedya/rustyfiles). Proyecto independiente, sin afiliación con Docker ni Microsoft.

Dudas, errores e ideas: [abre un issue](https://github.com/visox-tech/enchufe/issues) o escribe a [contacto@visox.tech](mailto:contacto@visox.tech). Oculta nombres de proyectos, rutas y claves antes de pegar un registro.
