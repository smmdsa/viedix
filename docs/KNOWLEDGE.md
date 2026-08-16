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

## Medios de referencia

Los archivos con los que se mide. Una medición sin el archivo que la produjo no se
puede repetir.

| archivo | qué prueba | dónde vive |
|---|---|---|
| _(pendiente)_ | CFR limpio | `TASK-0201` lo nombra |
| _(pendiente)_ | captura de OBS, VFR | `TASK-0201` lo nombra |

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

## Gotchas

_Vacío. Acá van los que se cobren en el camino. Los que ya están escritos como
riesgo previsto viven en `CLAUDE.md`, sección "Known traps": VFR, seek por GOP,
color BT.709 vs BT.601, ffmpeg en Windows, licencias._

## Decisiones técnicas con su porqué

_Vacío. Cuando `D1`, `D2` o `D3` se respondan, la respuesta y su razón vienen acá,
con fecha y con quién la decidió._
