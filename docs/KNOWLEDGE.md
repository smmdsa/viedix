# KNOWLEDGE — conocimiento durable

Lo que sirve dentro de tres meses. No lleva narrativa (eso va a `docs/sessions/`),
ni el paso a paso de una tarea (eso va a su archivo en `sprints/`), ni la
arquitectura (esa vive en `CLAUDE.md` — acá se linkea, no se copia).

Cada entrada dice **cómo se midió**. Un número sin fuente es una opinión con
formato de dato.

---

## Toolchain

### El entorno de desarrollo es WSL2, y tiene GPU, NVENC y WSLg

**Medido el 2026-08-16.** Comandos en cada fila; todos corren desde `/mnt/e`.

| qué | valor | cómo se midió |
|---|---|---|
| ffmpeg | **4.4.2-0ubuntu0.22.04.1**, GPL, con x264 y x265 | `ffmpeg -version` |
| ffmpeg.exe del host | **no visible desde WSL** — el PATH de Windows no está expuesto | `which ffmpeg.exe` |
| encoders NVENC | `h264_nvenc` · `hevc_nvenc` | `ffmpeg -encoders \| grep nvenc` |
| hwaccels de decode | `cuda` · `vaapi` · `qsv` · `drm` · `opencl` · `vdpau` | `ffmpeg -hwaccels` |
| GPU en WSL | `/dev/dri/card0` y `renderD128` | `ls /dev/dri` |
| librerías NVIDIA | `libnvidia-encode.so` · `libnvcuvid.so` · `libd3d12.so` · `libcuda.so` | `ls /usr/lib/wsl/lib` |
| WSLg | activo. `DISPLAY=:0`, `WAYLAND_DISPLAY=wayland-0` | `echo $DISPLAY` |
| rust en WSL | 1.93.1, target `x86_64-unknown-linux-gnu` | `rustup target list --installed` |
| rust en Windows | **1.96.0**, target `x86_64-pc-windows-msvc` | `/mnt/c/Users/mrtia/.cargo/bin/cargo.exe --version` |
| captura de pantalla en WSL | **ninguna instalada** (`grim`, `import`, `scrot` ausentes) | `which grim import scrot` |

🔑 **WSLg cambia el costo del ojo del user.** Una app egui compilada en WSL abre una
ventana real en el escritorio de Windows. El user no necesita compilar nada para
mirar: corre `cargo run -p vedit-app` y ve.

⛔ **Lo que esto NO dice:** que el binario de Windows nativo se comporte igual. Son
dos builds distintas. Ver la decisión `D4` en `docs/BACKLOG.md`.

### NVENC corre de verdad, y el pipe de rawvideo también

**Medido el 2026-08-16, con dos encodes reales, no con una lista de features.**

```bash
# 1. NVENC sobre la 3070 Ti: 1920x1080, 30 fps, 2 s
ffmpeg -f lavfi -i testsrc=size=1920x1080:rate=30:duration=2 \
       -c:v h264_nvenc -pix_fmt yuv420p -y nvenc-probe.mp4
# → 107.856 bytes, h264, 1920x1080, 30/1

# 2. EL CAMINO DEL EXPORT DE EP-03: RGBA por stdin -> NVENC -> mp4
<generador de frames> | ffmpeg -f rawvideo -pixel_format rgba \
       -video_size 640x360 -framerate 30 -i - \
       -c:v h264_nvenc -pix_fmt yuv420p \
       -colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv \
       -y pipe-16x9.mp4
# → nb_frames=30 (30 entraron, 30 salieron), color_space=bt709, color_range=tv
```

🔑 **El seam completo de `TASK-0302` está medido antes de escribirlo:** la invocación,
el formato de píxel, el etiquetado de color explícito, y el conteo de frames que cierra.
Queda por medir en Rust: **el stride del readback de `wgpu`**, que alinea las filas a
256 bytes y corta la imagen si se copia de una.

⛔ **Lo que NO se midió:** ningún archivo real. Los dos son sintéticos (`testsrc` y un
generador de bytes). El color de una fuente real, con su matriz y su rango declarados,
lo mide `TASK-0202`.

### El driver NVIDIA de WSL NO se instala: lo proyecta Windows

**Comprobado el 2026-08-17.** `nvidia-smi` dentro de WSL reporta **exactamente la
misma versión que Windows**, porque `/usr/lib/wsl/lib/libcuda.so.1` y sus vecinas
las monta WSL desde el driver del host.

🔴 **Instalar un driver NVIDIA adentro de WSL es la forma documentada de romper el
paso de GPU.** No hay nada que actualizar de este lado: se actualiza el de Windows y
WSL lo ve solo.

Lo que sí hay instalado por apt, y está bien que esté: `nvidia-container-toolkit`,
`libnvidia-container` y herramientas de CUDA. **Ningún paquete de driver.**

📌 **Después de cambiar el driver de Windows hay que reiniciar WSL** (`wsl --shutdown`
desde Windows) para que la proyección se rehaga.

### ffmpeg 9.0.1 en WSL, igualado al de Windows

**Instalado el 2026-08-17** a pedido del user, para cerrar la brecha de cinco años
entre las dos mitades.

| qué | valor |
|---|---|
| origen | `BtbN/FFmpeg-Builds`, release `latest`, asset `ffmpeg-n9.0-latest-linux64-gpl` |
| versión | `n9.0.1-4-gb3ef323dd2-20260817`, estática, GPL |
| dónde | `~/.local/bin/{ffmpeg,ffprobe,ffplay}` — ya estaba en el PATH |
| qué gana | `~/.local/bin` antes que `/usr/bin`, comprobado con `which -a` |

El 4.4.2 de apt sigue en `/usr/bin` sin tocar. No hizo falta `sudo`.

### 🔴 Dos verdes falsos que descubrió el cambio de versión, uno detrás del otro

**El primero: `-vsync` no está obsoleto en 9.0, está ELIMINADO.**

```
Unrecognized option 'vsync'.
Error splitting the argument list: Option not found
```

Se escribe `-fps_mode vfr`, que existe desde 5.1. El fixture de VFR usaba `-vsync`.

**El segundo, y es peor: la suite entera pasó en verde contra 9.0 durante veinte
minutos.** Los fixtures viven en el temp con `if !path.exists()`, así que **no se
regeneraron**: los tests estaban midiendo archivos fabricados por el 4.4.2 con un
binario 9.0. El defecto sólo apareció al borrar el temp a mano.

**La cura estructural:** la carpeta de fixtures lleva la versión de ffmpeg en el
nombre — `/tmp/vedit-probe-n9-0-1-4-gb3ef323dd2-20260817`. Un binario nuevo fabrica
fixtures nuevos, y las banderas se prueban contra el ffmpeg que va a correr de
verdad. Vive en `crates/media/tests/common/mod.rs`.

🔑 **Un cache con clave incompleta no es un cache: es un verde que sobrevive a su
propia causa.**

### 🔴 NVENC anda en WSL y NO anda en Windows, en la misma máquina

**Medido el 2026-08-17**, con el ffmpeg que el user acaba de instalar.

| | WSL | Windows |
|---|---|---|
| ffmpeg | **4.4.2** (2021) | **9.0-full_build** (2026) |
| NVENC | **funciona** | **falla** |
| x264 | funciona | **funciona** |

El error exacto del lado Windows:

```
[h264_nvenc] Driver does not support the required nvenc API version.
             Required: 13.1  Found: 13.0
[h264_nvenc] The minimum required Nvidia driver for nvenc is 610.00 or newer
```

**Driver instalado: 596.49.** ffmpeg 9.0 pide 610 o más nuevo. El ffmpeg 4.4.2 de
WSL usa una API de nvenc vieja y por eso sí abre el encoder.

🔑 **Esta es la regla de los tres artefactos cobrándose de verdad.** Medí NVENC en
WSL, salió verde, y estuve a punto de construir el export encima. **El export corre
en Windows, donde ese verde no vale nada.**

**Qué se hace hoy:** cae a x264, que es exactamente el caso para el que existe el
respaldo de `D3`. Comprobado con el binario de Windows: 30 frames entraron, 30
salieron, 1080x1920, `color_space=bt709`, `color_range=tv`.

**Qué lo destrabaría:** actualizar el driver NVIDIA a 610 o más nuevo. Es del user,
y no bloquea el sprint.

⚠️ **Y queda una diferencia viva entre las dos mitades:** ffmpeg 4.4.2 contra 9.0 son
cinco años de banderas. `-vsync` está obsoleto en 9.0 a favor de `-fps_mode`, entre
otras. Los tests corren contra 4.4.2 y el producto contra 9.0. **Cualquier bandera
nueva se prueba en los dos.**

### Encoders del ffmpeg de Windows

**Medido el 2026-08-17.** `C:\Program Files\WinGet\Links\ffmpeg.exe`, symlink
estable que winget reapunta en cada upgrade.

| qué | valor |
|---|---|
| versión | `9.0-full_build-www.gyan.dev` |
| encoders nvenc listados | `av1_nvenc` · `h264_nvenc` · `hevc_nvenc` |
| ¿abren? | **no**, ver la entrada de arriba |
| hwaccels | `cuda` `vaapi` `dxva2` `qsv` `d3d11va` `opencl` `vulkan` `d3d12va` `amf` |

📌 `av1_nvenc` aparece en la lista y **la 3070 Ti es Ampere, que no encodea AV1**.
Una lista de encoders dice lo que el binario trae, no lo que el hardware puede.

## Medios de referencia

Los archivos con los que se mide. Una medición sin el archivo que la produjo no se
puede repetir.

| archivo | qué prueba | dónde vive |
|---|---|---|
| `cfr-29-97.mp4` | CFR 29.97 limpio, 320x180 | lo fabrica el test, en el temp |
| `vfr.mp4` | VFR **sintético**, header mentiroso | lo fabrica el test, en el temp |
| `with-audio.mp4` | video 25 fps + audio 48 kHz | lo fabrica el test, en el temp |
| `long.mp4` | 120 s, para medir que el probe no camina el archivo entero | lo fabrica el test |
| **`/mnt/e/snake-outbreak/mkt/test.mp4`** | **archivo REAL, vertical 368x666** | ya estaba en el disco |
| **`media/video.mp4`** | **archivo REAL del user, 510x460, con audio** | lo puso el user el 2026-08-16 |
| **`media/video-2.mp4`** | **archivo REAL del user, 1418x754, con audio** | lo puso el user el 2026-08-16 |
| _(falta)_ | **una captura con VFR de verdad** | `TASK-0208` sigue abierta |

Los tests fabrican sus propios archivos con ffmpeg y no se commitea ninguno.

### El archivo real vertical: el header no coincide y ES CFR igual

**Medido el 2026-08-16 con `cargo run -p vedit-media --example probe`.**

| campo | valor |
|---|---|
| tamaño | **368x666** — vertical, del lado 9:16 |
| duración | 803.727 ticks = 0:08.83727 |
| `r_frame_rate` declarado | **30/1** |
| `avg_frame_rate` | **2680000/89303 ≈ 30,0102** |
| hueco mediano entre frames | **3000 ticks exactos = 30,00 fps** |
| peor desviación | **0 ticks**, sobre 267 huecos |
| color | **sin declarar**: ni `color_space` ni `color_range` |

🔑 **La heurística ingenua habría marcado este archivo como VFR, y está mal.** El
método obvio es comparar `r_frame_rate` contra `avg_frame_rate`: acá difieren, y el
archivo es CFR perfecto. La diferencia sale de cómo el contenedor redondea la
duración total, no de los frames. **Por eso el probe mide los timestamps de los
paquetes y no lee el header.** Es exactamente lo que `TASK-0201` pedía y ahora hay un
archivo real que lo demuestra.

⚠️ **Y aparece un segundo hallazgo que se cobra más adelante:** este archivo real **no
declara ni matriz ni rango de color**. `TASK-0202` y `TASK-0302` tienen que decidir
qué asumir cuando no hay etiqueta, y esa decisión es el origen clásico del "se ve
lavado". No la puede contestar un test.

### El audio dura más que el video, y una importación ingenua lo corta

🔴 **Encontrado el 2026-08-16 contrastando el probe contra `ffprobe` a mano**, sobre
`media/video.mp4` que puso el user. Ese contraste manual es un paso del `Done when`
de `TASK-0201`, y es el paso que encontró el error.

```
stream 0  video  5.633300 s
stream 1  audio  5.653313 s
format           5.653313 s
```

El probe reportaba **la duración del stream de video**. Un clip importado con ese
número **pierde los últimos 20 ms de audio en silencio**, y nadie escucha lo que
falta hasta el final de una edición larga.

Ahora `MediaInfo` lleva dos campos: `duration` es el archivo entero (el contenedor,
que conoce el stream más largo) y `video_duration` es sólo la imagen. El renderer
necesita el segundo; la importación usa el primero.

### Los dos archivos reales que hay son CFR, y ninguno declara color

**Medido el 2026-08-16 con el contraste a mano.** En `media/video.mp4`, el comando
`ffprobe -show_entries packet=pts | sort -n | awk` sobre **todos** los paquetes
devuelve una sola fila:

```
    168 1000
```

**Un único valor de hueco, 168 veces.** Cero variación en el archivo entero. El probe
dijo exactamente lo mismo: 168 huecos, mediana 3000 ticks, desviación 0. La bandera
está bien.

| archivo real | tamaño | proporción | rate | VFR | color declarado | huecos |
|---|---|---|---|---|---|---|
| `snake-outbreak/mkt/test.mp4` | 368x666 | 0,55 (vertical) | 30,00 | no | **ninguno** | 267 |
| `media/video.mp4` | 510x460 | 1,11 | 30,00 | no | **ninguno** | `168 × 1000` |
| `media/video-2.mp4` | 1418x754 | 1,88 | 30,00 | no | **ninguno** | `296 × 1000` |

En los dos últimos, `ffprobe ... packet=pts | sort -n | awk | uniq -c` devuelve **una
sola fila**: un único valor de hueco, repetido en el archivo entero. Cero variación.

🔑 **Tres de tres archivos reales son CFR perfecto a 30,00 fps, con audio a 48 kHz, y
ninguno declara matriz ni rango de color.** No es un censo, pero ya es un patrón: el
material de este user **ya pasó por un export**, no sale crudo de una cámara.

🔑 **Y ninguno de los tres es 16:9.** Las proporciones son 0,55 · 1,11 · 1,88 contra
el 1,78 de 16:9. **El material real llega en tamaños arbitrarios**, así que `FitMode`
y el override por aspecto no son una comodidad: son el caso normal, no el borde.

⚠️ **Consecuencia para el orden del trabajo:** el riesgo que asumimos (VFR) no aparece
en el material real, y el que no habíamos priorizado (sin etiqueta de color) aparece
en el 100%.

⛔ **Lo que sigue sin medirse:** ningún archivo con VFR **real**. La bandera se probó
en verdadero sólo contra un sintético. `D2` no se decide hasta que haya uno.

## Números medidos

### La base 90000 NO representa 23.976 de forma exacta — y el round trip aguanta igual

**Medido el 2026-08-16, `TASK-0103`, en `crates/core/src/time.rs`.**

| fps | ticks por frame | exacto |
|---|---|---|
| 24 | 3750 | sí |
| 25 | 3600 | sí |
| 30 | 3000 | sí |
| **29.97** (30000/1001) | **3003** | **sí** |
| **23.976** (24000/1001) | **3753,75** | **NO** |

90000 divide exacto por 24, 25, 30, 50 y 60, y aguanta 29.97 sin resto. Con
23.976 sobra un cuarto de tick por frame.

🔑 **Por qué igual no hay drift:** los constructores redondean al tick más cercano,
así que el error queda bajo medio tick contra un frame de 3753 ticks. Al volver,
`ticks * fps.num / (90000 * fps.den)` cae dentro de ±0,00014 frames y redondea al
mismo número. `ticks_round_trip_at_23_976_over_100000_frames` lo mide sobre 100.000
frames, y `ticks_round_trip_at_29_97_over_100000_frames` mide además que a 29.97 el
valor es `frame * 3003` exacto, sin redondeo.

⛔ **Lo que esto NO dice:** nada sobre VFR. Un archivo con framerate variable no
tiene "un" fps que meter en estas cuentas. Eso lo mide `TASK-0201` y lo decide `D2`.

_Faltan: peor frame time durante un scrub (`TASK-0204`), duración de un export de
10 s (`TASK-0302`), y el delta audio/video del mux (`TASK-0304`)._

### wgpu bajo WSLg: Vulkan sí, OpenGL no

**Medido el 2026-08-16, `TASK-0203`.** Tres corridas del mismo binario:

| backend | resultado |
|---|---|
| automático (el default de wgpu) | `RequestDeviceError(Device(Lost))` |
| `WGPU_BACKEND=gl` | `RequestDeviceError(Device(Lost))` |
| **`WGPU_BACKEND=vulkan`** | **abre la ventana y renderiza** |

La app ahora elige los backends a mano en `crates/app/src/main.rs`:
`VULKAN | DX12 | METAL`. **OpenGL queda afuera a propósito**, y DX12 se queda en
la lista para que el build nativo de Windows elija el correcto allá.

⚠️ **Antes de eso hubo un error más chico y más traicionero:** pedir `eframe` con
`--no-default-features` deja a `wgpu` sin ningún backend compilado, y la app panica
con *"No wgpu backend feature that is implemented for the target platform was
enabled"*. La cura es declarar `wgpu` como dependencia directa **en la misma major
que la que usa eframe** (0.32 → wgpu 25). Con otra major, las features caen en una
segunda copia del crate y no pasa nada.

### El agente puede mirar la UI antes que vos

`cargo run -p vedit-app -- --screenshot <ruta.png> [--playhead <segundos>]` renderiza
la ventana real, guarda un PNG y sale.

🔑 **Existe para proteger el ojo del user, que es el cuello medido del proyecto.**
El agente mira el PNG, arregla lo obviamente roto, y recién ahí pide el vistazo.
En la primera corrida encontró dos cosas sin gastarte nada: el zoom inicial mostraba
11 segundos de un proyecto de 2:02, y el nombre de un clip se desbordaba fuera de su
rectángulo.

⛔ **No reemplaza el veredicto.** El agente mirando su propio PNG no es tu ojo. Y un
PNG no dice nada del *feel* de un scrub, que es lo que mide `TASK-0204`.

### La matriz de color mueve el 38% de la imagen

**Medido el 2026-08-16 sobre un frame de `media/video-2.mp4`**, decodificado dos
veces con lo único distinto siendo la matriz:

```bash
ffmpeg -ss 3 -i video-2.mp4 -frames:v 1 \
  -vf "scale=in_color_matrix=bt709:out_range=full" -f rawvideo -pix_fmt rgba - > f709.raw
# lo mismo con bt601
cmp -l f709.raw f601.raw | wc -l
# → 1.513.934 de 4.000.000 bytes = 38% de la imagen
```

🔑 **No es un matiz. Es más de un tercio de los píxeles.** Y como ninguno de los
tres archivos reales declara su matriz, alguien tiene que elegir.

**Lo que elige este build, y por qué se aparta de ffmpeg:** ante un archivo sin
etiqueta asume **BT.709, rango limitado**, y marca la respuesta como *adivinada*.
ffmpeg solo elige por la altura del frame: BT.601 abajo de 720 líneas, BT.709 de ahí
para arriba. Esa regla es de la era del DVD. Los tres archivos reales de esta máquina
tienen 460, 666 y 754 líneas y salieron de software que trabaja en BT.709 — **seguir
la regla de la altura leería dos de los tres con la matriz equivocada.**

✅ **RESUELTO el 2026-08-16 por el user, mirando las dos capturas:** *"709 es el
correcto"*. El default queda como está y ahora es una elección medida, no una
costumbre. Ningún test podía decidirlo; una persona mirando una imagen sí.

Las teclas `6` y `7` fuerzan la matriz en vivo y `0` vuelve a lo que diga el archivo.
Las dos capturas del mismo frame quedan como evidencia: `shots/colour-709.png` y
`shots/colour-601.png`.

📌 **El aviso está en la interfaz, no sólo en el código.** Cuando el color es
adivinado, la barra de arriba dice `colour guessed` en naranja y el pie del preview
dice `GUESSED` con las teclas para comprobarlo. Una suposición que se lee como un
hecho es exactamente cómo se termina exportando algo lavado.

### 🔴 El cwd del proceso hijo cuesta 9x — el hallazgo más grande hasta ahora

**Medido el 2026-08-16, tres corridas de cada combinación:**

| directorio de trabajo del hijo | archivo de entrada | un decode |
|---|---|---|
| `/tmp` | `/tmp` | **85 ms** |
| `/tmp` | `/mnt/e` | **93 ms** |
| `/mnt/e` | `/tmp` | 778 ms |
| `/mnt/e` | `/mnt/e` | 774 ms |

🔑 **El costo sigue al directorio de trabajo y le da igual dónde esté el archivo.**
Un proceso hijo que trabaja sobre el disco de Windows paga nueve veces, en cada
llamada. El proyecto vive en `E:`, así que sin esto cada probe y cada decode
arrastraban ese peaje.

La cura son dos líneas en `crates/media/src/probe.rs`: `child_working_directory()`
devuelve el temp de Linux, y `absolute()` hace absoluto el path de entrada porque el
hijo ya no está parado donde el que lo llama. **La suite de tests bajó de 5,14 s a
0,80 s sola**, sin tocar ningún test.

⚠️ **Casi diseño el cache sobre un número diez veces equivocado.** La primerísima
medición dio 853 ms para `ffmpeg -version` — sin tocar un archivo — porque era
**arranque en frío**: la primera invocación carga las bibliotecas de ffmpeg. En
caliente son 45 ms. **Una sola medición de un proceso frío no es una medición.**

### Cuánto cuesta un decode, ya con la cura

**Medido con `cargo run --release -p vedit-media --example bench`**, corriendo el
binario directo (no por `cargo run`, que agrega su propio proceso y falsea el número):

| qué | valor |
|---|---|
| un frame de 1418x754 | **105 ms** promedio, 132 ms el peor |
| un redibujado de ventana a 60 Hz | **16 ms** |

**Un decode no entra en un frame de interfaz ni por asomo.** De ahí sale el diseño de
`crates/media/src/cache.rs`: worker aparte, y pedidos de a **12 frames por llamada**,
porque el costo fijo es el proceso y no la imagen.

### 🔴 El readback de wgpu rellena las filas, y el relleno cae justo en el corte vertical

**Medido el 2026-08-17, `TASK-0301`.** `wgpu` copia una textura a un buffer con las
filas alineadas a **256 bytes**.

| lienzo | ancho | bytes por fila | ¿múltiplo de 256? |
|---|---|---|---|
| 16:9 | 1920 | 7680 | **sí** (7680 = 30 × 256) |
| **9:16** | **1080** | **4320** | **NO** — llegan rellenadas a 4352 |

🔑 **La trampa es invisible en el export horizontal y arruina el vertical.** Un
proyecto que probara un solo aspecto enviaría el otro roto, y el roto sería
justamente el de contenido corto. La cura es copiar **fila por fila** descartando
el relleno, nunca el buffer entero de una.

`CLAUDE.md` predijo esto antes de que existiera una línea de código. El test
`the_row_padding_does_not_shear_the_tall_canvas` lo mide buscando el borde entre dos
colores en veinte filas: un shear mueve ese borde un poco más en cada fila.

### El GPU de WSL se cuelga, y no falla

**Medido el 2026-08-17.** Ampliación de lo anotado el día anterior: no es sólo la
ventana. **El Vulkan headless también se cuelga.** Y no devuelve error: **se queda
esperando**, sin imprimir una línea, antes de que el harness de tests diga nada.

⚠️ **La causa NO está diagnosticada.** Escribí antes que pasaba "después de muchos
arranques" y eso era una hipótesis mía, nunca medida. El 2026-08-17, con el driver
del host a mitad de una actualización, `ffmpeg -c:v h264_nvenc` **segfaulteó** y
`nvidia-smi` dejó de reportar versión: el estado del driver puede haber estado sucio
todo el tiempo. **Hay que volver a medir después de reiniciar WSL con el driver nuevo.**

Consecuencia: `cargo test --workspace` en WSL no volvía nunca. Los cinco tests de GPU
llevan `#[ignore]` con el comando que los corre de verdad:

```bash
/mnt/c/Users/mrtia/.cargo/bin/cargo.exe test -p vedit-render \
    --target-dir target-windows -- --ignored
```

⚠️ **Un test con `#[ignore]` se pudre si nadie lo corre. Un test que se cuelga frena
a todos los demás del workspace**, que es peor. Se corren en Windows, que es donde
`D4` dice que se ejecuta, y ahí pasan los cinco sobre una RTX 3070 Ti.

### La ventana de WSLg se pone inestable después de muchos arranques

**Observado el 2026-08-16.** Tras abrir y matar unas diez ventanas en pocos minutos
—varias con SIGTERM en mitad de la inicialización— el build de Linux dejó de crear
ventana: se cuelga dentro de wgpu, antes de llegar a nuestro código. Tres intentos
seguidos, idénticos.

**El build de Windows siguió funcionando en la misma máquina y en el mismo momento.**

📌 **Consecuencia práctica:** para las capturas conviene usar el exe de Windows, que
además es el que mira el user (`D4`). El build de WSL sigue siendo el loop rápido
para tests, que no abren ventana.

⛔ **No está diagnosticado a fondo.** No sé si se recupera solo, ni si es el
compositor o el driver. Si vuelve a pasar y molesta, hay que medirlo de verdad.

### 🔴 `unstable_dt` de egui NO mide un tirón: incluye el tiempo dormido

**Medido el 2026-08-17, y lo encontró el user, no un test.** La barra de estado
reportaba *"peor redibujado 2000 ms"* mientras la ventana respondía perfecta.

La causa está en el código de egui, donde se declara el campo:

> `unstable_dt`: *"Time since last frame... This can be very unstable in reactive
> mode (when we don't paint each frame)"* · *"This can lead to large gaps of time
> (sleep)"*

`eframe` corre en **modo reactivo**: entre eventos la ventana **duerme**. Ese sueño
cae adentro del hueco entre frames. **El instrumento contaba el descanso como
trabajo, y hacía ver rota una ventana sana.**

**La cura:** tomar `Instant::now()` arriba de `update` y medir lo transcurrido al
final. Eso cubre exactamente lo que hizo esta ventana y nada del tiempo que esperó.
Con el arreglo marca **1,6 ms** en reposo.

📌 **Lo caro no fue el defecto: fue que el número tenía autoridad.** Estaba en
pantalla, en verde y rojo, con un umbral. Un número inventado que se muestra con
formato de medición cuesta más que no mostrar nada.

### Cuánto trabaja la ventana durante un scrub

**Medido por el user el 2026-08-17, sobre el build de Windows, arrastrando el
cabezal rápido y lento:** *"perfecto ahora es muy bajo no supera los 10ms"*.

| qué | valor |
|---|---|
| peor trabajo en un redibujado, durante un scrub | **< 10 ms** |
| lo que tiene un redibujado a 60 Hz | 16 ms |
| lo que cuesta un decode | 105 ms |

🔑 **El decode cuesta diez veces lo que dura un frame de interfaz, y la ventana no lo
siente.** Eso es exactamente lo que el worker y el cache existían para lograr.

⛔ **Lo que este número NO dice:** si la imagen alcanza a la mano. Mide que la ventana
no se traba, no que el frame correcto llegue a tiempo. Eso lo dijo el ojo del user
por separado: *"el cabezal responde con buena fluides"*.

### El único tirón real que había: la barra de color

Encontrado buscando el falso 2000 ms. `Preview` decodificaba la barra SMPTE **en el
hilo de la interfaz**, contra lo que decía la documentación del propio módulo. Es un
proceso ffmpeg, y el primero de una máquina es arranque en frío: entre 1 y 2
segundos. Ahora la decodifica un hilo propio y llega por un canal.

### Con shift apretado, la rueda del mouse cambia de eje

**Encontrado el 2026-08-17 por el user:** *"el movimiento panning en el time line no
existe"*. Y tenía razón: nunca existió, aunque la barra de herramientas decía
`shift+wheel pans` desde el primer día.

La causa: con shift apretado, la ventana reporta el scroll en el **eje horizontal**
(`raw_scroll_delta.x`). El código leía sólo el vertical, así que la rama del pan no
corría jamás.

**La cura:** leer los dos ejes, y agregar un gesto que ninguna plataforma pueda
cambiar de eje — arrastrar con el botón del medio.

🔴 **Lo grave no era la falta.** Una función que falta le cuesta al user un minuto.
**Un control que el producto dice tener le cuesta la confianza en todas las demás
etiquetas**, y ningún test de este repo puede atrapar una mentira escrita en un
string. La regla que sale de acá: *lo que la interfaz nombra, la app lo contesta.*

### El zoom contaba redibujados en vez de muescas

**Reportado el mismo día:** *"hacer un pequeño scroll hace un zoom in/out muy
pronunciado lo que genera que te pierdas"*.

El zoom daba un paso **en cada redibujado** donde el delta no era cero, y una ventana
reparte una sola muesca de rueda en varios redibujados. Una muesca daba entonces
varios pasos del 20% cada uno.

**La cura son dos cosas, no una:** acumular el movimiento y dar un paso al pasar un
umbral (`WHEEL_NOTCH`), y ablandar el paso de un quinto a un octavo. El test
`one_notch_spread_over_many_redraws_makes_one_step` **cuenta los pasos**, porque un
test que sólo comprobara "el zoom cambió" habría pasado con el defecto puesto.

## Gotchas

_Vacío. Acá van los que se cobren en el camino. Los que ya están escritos como
riesgo previsto viven en `CLAUDE.md`, sección "Known traps": VFR, seek por GOP,
color BT.709 vs BT.601, ffmpeg en Windows, licencias._

## Decisiones técnicas con su porqué

### `D1` — Motor propio: wgpu para componer, ffmpeg CLI para decode

**Decidida por el user el 2026-08-16.** GES queda descartado.

**Por qué, con lo medido ese mismo día:** el camino entero ya funciona. ffmpeg 4.4.2
decodifica, wgpu compone y abre ventana bajo WSLg y bajo Windows con DX12, y el pipe
de rawvideo hacia NVENC cierra 30 frames de 30. GES habría traído dependencias
pesadas en Windows para resolver algo que ya anda, y a cambio de menos control sobre
la composición — que es justo donde vive el requisito de 16:9 y 9:16.

**Lo que esta decisión nos deja como trabajo propio, y no es poco:** el seek por GOP
y el cache de frames (`TASK-0204`). Ahí es donde GES habría ayudado de verdad.

📌 `core` no se toca. Se diseñó para sobrevivir a las dos respuestas, y sobrevivió.

### `D3` — NVENC por CLI, con x264 de respaldo

**Decidida por el user el 2026-08-16.** El encoder queda como parámetro del export,
no como una constante: cambiarlo cuesta una línea, y una máquina sin GPU NVIDIA cae
a x264 sin tocar código.

### `D4` — Se desarrolla en WSL y se ejecuta en Windows

**Decidida por el user el 2026-08-16.** Sus palabras: *"desarrollamos en wsl
ejecutamos en windows"*.

**Cómo se compila cada lado, desde WSL, siempre desde `/mnt/e/video-editor`:**

```bash
# Linux, para el loop rápido del agente y para las capturas
cargo build -p vedit-app
./target/debug/vedit --screenshot shots/x.png --playhead 47

# Windows, el binario que mira el user
/mnt/c/Users/mrtia/.cargo/bin/cargo.exe build --release -p vedit-app \
  --target-dir target-windows
# sale en E:\video-editor\target-windows\release\vedit.exe
```

🔑 **Una carpeta de build distinta por toolchain no es opcional.** Los dos comparten
la carpeta del proyecto. Con un solo `target/` se pisan los artefactos y cada build
rehace el trabajo del otro.

🔴 **Usá el flag `--target-dir`, NUNCA la variable `CARGO_TARGET_DIR`.** Medido el
2026-08-16: una variable de entorno de WSL **no cruza a un proceso de Windows** salvo
que esté listada en `WSLENV`. El build salió con código 0 y dejó el exe en `target/`,
justo la mezcla que la regla existe para evitar. **Salió verde y no hizo lo que decía.**

🔴 **Son DOS BUILDS, y un verde en una no dice nada de la otra.** El agente mide en
WSL porque el loop es rápido; el user mira en Windows porque ese es el binario que
existe de verdad. La regla de los tres artefactos de `sprints/sprints.md` gana una
fila: **el archivo exportado se comprueba en el build de Windows.**

⛔ **Lo que todavía no se midió del lado Windows:** si hay `ffmpeg.exe` en el PATH,
qué encoders NVENC expone, y si wgpu elige DX12 sin ayuda. Lo primero es
`TASK-0102`.
