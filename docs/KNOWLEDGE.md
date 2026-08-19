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

### ✅ NVENC ya anda en los dos lados — el driver lo destrabó

**Medido el 2026-08-17 a las 13:27, después de que terminara de instalarse el driver.**

| | WSL | Windows |
|---|---|---|
| driver NVIDIA | **610.88** | **610.88** (es el mismo, ver la entrada de abajo) |
| NVENC | **funciona** | **funciona** |
| x264 | funciona | funciona |

El export real de `TASK-0302` corre con `h264_nvenc` en Windows: 300 frames de
1920x1080 en 6,7 s, contra 8,0 s con x264. **La entrada de abajo queda como estaba
porque explica el error, no porque siga pasando.**

### 🔴 (histórico, 2026-08-17 a la mañana) NVENC andaba en WSL y no en Windows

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

### ✅ En Windows corre ffmpeg 9.0. El 8.1 ya no está en el PATH

**Corregido el 2026-08-17.** Esta sección decía que el PATH elegía el viejo y que la
instalación de máquina no estaba en el PATH. **Lo segundo era falso.**

| instalación | versión | dónde está registrada | ¿alcanzable hoy? |
|---|---|---|---|
| `C:\Program Files\WinGet\Links\ffmpeg.exe` → `...\ffmpeg-9.0-full_build\bin` | **9.0** | PATH de máquina (`HKLM`), posición 35 | **sí, y es la única** |
| `C:\Users\mrtia\AppData\Local\Microsoft\WinGet\Packages\...\ffmpeg-8.1-full_build\bin` | 8.1 | PATH de usuario (`HKCU`) — **entrada eliminada** | no |

**La causa real era un entorno heredado viejo, no el orden del PATH.** `C:\Program
Files\WinGet\Links` sí estaba en el PATH de máquina, pero winget lo añadió al
instalar el 9.0, ese mismo día. Todo proceso que ya estaba vivo — la terminal, el
shell de WSL, el `cmd.exe` que corrió `where ffmpeg` — arrastraba el bloque de
entorno de antes de esa instalación. Por eso `where ffmpeg` devolvía una sola línea,
la del 8.1.

Windows compone el PATH de un proceso nuevo como PATH-de-máquina + PATH-de-usuario.
Con las dos entradas presentes, `Links` (35) ganaba a la de AppData (58): **un
proceso nuevo ya resolvía 9.0.** Los procesos viejos, no.

**Lo cerrado:** se quitó la entrada del 8.1 del PATH de usuario (`HKCU\Environment`).
Ahora hay un solo `ffmpeg.exe` alcanzable, y `ffprobe`/`ffplay` también son 9.0. El
paquete 8.1 sigue en el disco, sin ninguna ruta del PATH que lo alcance.

```powershell
# qué corre de verdad: recorrer PATH-de-maquina + PATH-de-usuario, no el disco
$m = (Get-Item 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment').GetValue('Path','',1)
$u = (Get-Item 'HKCU:\Environment').GetValue('Path','',1)
foreach($p in ($m.TrimEnd(';')+';'+$u) -split ';' | Where-Object {$_}) {
  $exe = Join-Path ([Environment]::ExpandEnvironmentVariables($p)) 'ffmpeg.exe'
  if (Test-Path $exe) { "$exe" }
}
# → C:\Program Files\WinGet\Links\ffmpeg.exe   (9.0-full_build, única)
```

🔑 **Dos lecciones, no una.** La primera sigue en pie: medir un binario por ruta
completa no dice qué binario corre el producto; se le pregunta al PATH. La segunda
es nueva: **el PATH de un proceso vivo no es el PATH del registro.** Después de
instalar algo que toca el PATH, hay que abrir una terminal nueva antes de medir.

🔴 **Y en WSL "una terminal nueva" no alcanza: hay que correr `wsl --shutdown`.**
Comprobado el 2026-08-17 a las 15:50, con el PATH ya arreglado en el registro: la
sesión de WSL abierta seguía resolviendo el 8.1, y todo binario de Windows que se
lanza desde ella hereda ese PATH viejo. **Todo lo medido hoy del lado Windows corrió
contra 8.1**, incluidos los tests de `export_a_file`. Vuelven a correr contra 9.0 en
la próxima sesión, y ahí se comprueban de nuevo.

✅ **La brecha entre las dos mitades está casi cerrada:** WSL corre `9.0.1` y Windows
`9.0`. Es la misma línea de release. Aun así, cualquier bandera nueva se prueba en
los dos lados.

| qué | valor, **medido con el binario 8.1** |
|---|---|
| encoders nvenc listados | `av1_nvenc` · `h264_nvenc` · `hevc_nvenc` |
| ¿abren? | **sí**, desde el driver 610.88 |
| hwaccels | `cuda` `vaapi` `dxva2` `qsv` `d3d11va` `opencl` `vulkan` `d3d12va` `amf` |

⚠️ Esta tabla se midió con el 8.1, que ya no corre. **Re-medirla contra 9.0 antes de
apoyarse en ella.**

📌 `av1_nvenc` aparece en la lista y **la 3070 Ti es Ampere, que no encodea AV1**.
Una lista de encoders dice lo que el binario trae, no lo que el hardware puede.

### 🔴 `-color_primaries` y `-color_trc` NO llegan al archivo. `setparams` sí

**Medido el 2026-08-17, `TASK-0302`, en los dos ffmpeg y con los dos encoders.**

```bash
ffmpeg -f lavfi -i testsrc=size=320x180:rate=30:duration=1 \
  -c:v libx264 -pix_fmt yuv420p \
  -colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv out.mp4
# → color_space=bt709 · color_range=tv
# → color_primaries=UNKNOWN · color_transfer=UNKNOWN
```

Dos de las cuatro banderas se pierden en silencio. El comando sale con código 0.

**La receta que sí escribe las cuatro** agrega un filtro y no toca un solo píxel:

```bash
-vf setparams=color_primaries=bt709:color_trc=bt709
```

| comprobación | resultado |
|---|---|
| las cuatro etiquetas en el archivo | **sí**, en 9.0 (WSL) y en 8.1 (Windows, binario ya retirado del PATH) |
| con `libx264` y con `h264_nvenc` | **sí**, las dos |
| ¿cambia la imagen? | **no**. `ffmpeg -lavfi psnr` entre el archivo con filtro y el de antes: `y:inf u:inf v:inf`. Idénticos bit a bit |

🔑 **`setparams` etiqueta y no convierte.** La matriz y el rango los siguen manejando
`-colorspace` y `-color_range`, que sí llegan. Por eso el filtro nombra dos campos y
no cuatro: tocar `colorspace=` o `range=` ahí movería la conversión.

⛔ **Lo que esto NO dice:** nada sobre si BT.709 es la etiqueta correcta para el
material del user. Eso lo dijo el user mirando, el 2026-08-16.

### 🔴 Un probe de encoder más chico que el trabajo real mide el probe

**Medido el 2026-08-17, `TASK-0302`.** `Encoder::works()` abría NVENC con un frame
de 64x64 para preguntarle si anda:

```bash
ffmpeg -f lavfi -i color=black:size=64x64:rate=1:duration=1 \
       -frames:v 1 -c:v h264_nvenc -f null -
# → Invalid argument (-22). Código 234

ffmpeg -f lavfi -i color=black:size=256x256:rate=1:duration=1 \
       -frames:v 1 -c:v h264_nvenc -f null -
# → 0. La misma máquina, el mismo segundo
```

NVENC rechaza el frame chico y toma el grande. **El export cayó a x264 sin decir una
palabra**, porque la caída a x264 es exactamente lo que `D3` pide cuando NVENC no
abre. Un respaldo que funciona esconde el error que lo disparó.

🔑 **El probe ahora usa 256x256.** La regla general: un probe que no se parece al
trabajo real contesta sobre el probe.

### El export de EP-03, medido punta a punta

**Medido el 2026-08-17 con el binario de Windows, sobre los dos archivos de
`media/`.**

| qué | valor |
|---|---|
| GPU que compone | `NVIDIA GeForce RTX 3070 Ti` |
| 10 s a 1920x1080 con `h264_nvenc` | **6,7 s** · 300 frames · 0 negros |
| lo mismo con `libx264` | 8,0 s |
| frames del archivo contra frames del timeline | 300 y 300 |
| etiquetas | `bt709` en las cuatro · `tv` · `yuv420p` |

📌 **El composite headless también corre en WSL, sobre `llvmpipe`.** Un export de
3 s tardó 3,5 s ahí. No es la GPU: es el rasterizador por software de Mesa. Sirve
para comprobar el camino, no para medir velocidad ni para juzgar una imagen.

### Los dos aspectos del sprint, de un solo proyecto

**Medido el 2026-08-17, `TASK-0303`, con el binario de Windows.**

| qué | valor |
|---|---|
| 15 s a 1920x1080 con `h264_nvenc` | 467 frames · 0 negros · **9,2 s** |
| lo mismo a 1080x1920 | 467 frames · 0 negros · **9,6 s** |
| etiquetas de los dos | `bt709` en las cuatro · `tv` |
| ediciones entre los dos exports | **ninguna**. El loop toma `&Document`, no `&mut` |

🔴 **El corte cae en el MISMO frame en los dos archivos, y eso está medido, no
supuesto.** `the_cut_lands_on_the_same_frame_in_both_aspects` arma un proyecto de
rojo un segundo y verde un segundo, exporta a los dos aspectos, decodifica los dos
archivos y busca el primer frame donde el verde le gana al rojo. Los dos contestan
30. Un build que releyera el documento por aspecto pasaría todo lo demás y fallaría
acá por uno o dos frames — el error que nadie ve hasta que los dos archivos están
uno al lado del otro.

### Lo que el 9:16 le hace al material del user, en números

**Medido el 2026-08-17 con la tabla de pre-vuelo del panel de export.**

| fuente | fit | 16:9 | 9:16 |
|---|---|---|---|
| `video-2.mp4` (1418x754) | `Cover` | recorta 5% | **recorta 70%** |
| `video.mp4` | `Cover` | recorta 38% | **recorta 49%** |

🔑 **El 9:16 se come la mayor parte del cuadro, y eso no es un defecto del export:
es lo que `Cover` promete.** Es también la razón exacta por la que el user pidió el
layout de dos cámaras (ver `docs/BACKLOG.md`): con un solo clip a pantalla completa,
el 70% de la imagen se va, y no hay forma de elegir QUÉ 70% sin un rectángulo de
recorte en el clip.

📌 **La tabla se calcula con `place`, la misma función que usa el export.** Un panel
que hiciera su propia cuenta acertaría hasta el día que no, y erraría justo donde
nadie mira.

### El audio va por ffmpeg CLI, y `TASK-0304` pedía `symphonia`

**Decidido el 2026-08-17 al escribir `crates/media/src/audio.rs`.**

El archivo de la tarea nombra `symphonia` para decodificar y `rubato` para
resamplear. **Se usó ninguno de los dos, y el motivo es `D1`:** motor propio,
`wgpu` para componer y **la línea de comandos de ffmpeg para decodificar**. Todo
el resto del build ya va por ahí.

| lo que da ffmpeg | lo que dos crates nuevos tendrían que devolver |
|---|---|
| lee todos los códecs que traen los archivos del user | `symphonia` lee una lista |
| `aresample` resamplea y `aformat` acomoda canales | habría que armarlo |
| el mux es ffmpeg igual | el proceso ya está pagado |
| cero dependencias nuevas | dos, en un crate que hoy tiene cuatro |

⛔ **Cuándo se paga la deuda:** `symphonia` decodifica en proceso, que es lo que
va a necesitar la REPRODUCCIÓN de audio en la ventana. `TASK-0304` la deja afuera
explícitamente — *"the user hears the exported file, not the preview"* — así que
el costo todavía no vence. La tarea que traiga el transporte con sonido es la que
trae `symphonia`.

### El audio se cuenta en SAMPLES, nunca en segundos flotantes

**Escrito el 2026-08-17.** Un segundo flotante es cómo empieza el drift. Cada
largo y cada ubicación del timeline de audio es un número entero de samples.

```
[i:a]aresample=48000,aformat=...,apad,atrim=end_sample=LARGO,
     asetpts=PTS-STARTPTS,adelay=OFFSET S:all=1[ai]
```

🔑 **`apad` antes de `atrim` no es redundante.** Sin el pad, una fuente que se
acaba antes acorta la mezcla entera y **cada clip posterior se corre hacia
adelante**. Con el pad, el largo es exacto aunque la fuente se quede corta.

🔴 **`amix` lleva `normalize=0`.** El default divide por la cantidad de entradas:
un timeline de dos clips sonaría a la mitad de volumen y nadie sabría por qué.

📌 **La tasa de export es fija en 48 kHz.** Los archivos del user ya son 48 kHz
estéreo. Una tasa que siguiera al primer archivo importado resamplearía el
segundo, y toda mezcla posterior heredaría esa elección.

### El largo del contenedor y el largo del audio: 33 ms que NO son drift

**Medido el 2026-08-17 sobre un export de 2:20.**

| stream | duración |
|---|---|
| video | 140,366667 s (4211 frames a 30) |
| audio AAC | 140,400000 s |

La diferencia es **exactamente un frame**, y no es una desincronización: AAC
codifica en bloques de 1024 samples y **rellena el último bloque con silencio**.
El relleno está al final, no al principio.

🔑 **Lo que sí importa del arranque está comprobado:** los dos streams reportan
`start_time=0.000000`. El priming delay de AAC lo declara el muxer en la edit
list, así que el sonido arranca con la imagen.

📌 **El chequeo de sincro corre ANTES del mux**, entre el WAV exacto y el video,
y rechaza una diferencia mayor a un frame. Compara los dos números y los reporta
en el error. Después del mux, los 33 ms del padding de AAC son inevitables.

### El audio de un clip sale de su fuente, esté en la pista que esté

**Escrito el 2026-08-17.** `audio_spans` toma todo clip con una fuente de archivo,
sin mirar el `TrackKind`.

🔴 **Una regla que sólo leyera `TrackKind::Audio` exportaría la imagen de un clip
y tiraría su voz**, y el archivo se reproduciría sin una sola advertencia. El user
suelta un archivo en la pista de video y espera oírlo.

📌 **La duración del clip es la del CONTENEDOR, no la del video**, y eso es lo que
salva los 20 ms de sonido que la pista de video no cubre. Ver la advertencia en
`MediaInfo::duration`.

### Una segunda GPU adentro del proceso de la ventana anda

**Medido el 2026-08-17 en Windows.** El panel de export arranca un worker que abre
su propio `Compositor` headless, al lado del device que ya tiene `eframe`. Dos
devices de wgpu en un proceso: dos archivos escritos, 0 frames negros, sin cuelgue.

🔴 **La razón de que sea un worker y no el hilo de la interfaz:** un export de 10 s
tarda 7 s, y una ventana congelada 7 segundos se lee como un cuelgue. El user la
mata antes de que termine.

### La Herramienta de Recortes de Windows graba CFR, no VFR

**Medido el 2026-08-17, `TASK-0208`, sobre `media/video-3.mp4`.**

| qué | valor |
|---|---|
| origen | Herramienta de Recortes de Windows, 12,3 s de pantalla con movimiento |
| tamaño | 994x658, `yuv420p`, declara 30/1 |
| huecos entre frames | **367 de 367 miden exactamente 1000 unidades** a `1/30000` |
| desviación peor | **0,00 ms** |

```bash
./target/debug/vedit --probe media/video-3.mp4
# → VFR: no · median gap 33.33 ms · worst deviation 0.00 ms (0.0%)
```

Nuestro probe coincide con el análisis crudo de los timestamps, hecho aparte con
`ffprobe -show_entries packet=pts`. **Las dos cuentas dan lo mismo.**

⛔ **Lo que esto NO cierra:** `TASK-0208` sigue abierta. El grabador de Windows
normaliza a CFR, así que este archivo **no puede disparar la bandera**. La bandera
sigue sin haberse activado nunca contra material real. Falta un video de teléfono.

🔴 **Y este intento destapó un límite del probe: mide sólo los primeros 10
segundos** (`VFR_SAMPLE_SECONDS` en `crates/media/src/probe.rs`). Por eso reportó
299 huecos de los 367 que tiene el archivo. **Un archivo constante los primeros 10
segundos y variable después se lee como CFR**, y una captura larga de OBS pierde
frames justo cuando sube la carga, que suele ser minutos adentro. Esto entra a la
decisión `D2`.

### 🔴 La bandera VFR se disparó por primera vez contra material real

**Medido el 2026-08-17, `TASK-0208`, sobre `media/video-4.mp4`: un video del
teléfono del user, 9,85 s, 1920x1080.**

```bash
./target/debug/vedit --probe media/video-4.mp4
# → VFR: YES · median gap 33.33 ms · worst deviation 166.59 ms (499.8%)
```

**El header miente, y miente fuerte:**

| campo | lo que dice | lo que es |
|---|---|---|
| `r_frame_rate` | **90000/1** — noventa mil fps | absurdo. Es como el contenedor dice "no tengo tasa fija" |
| `avg_frame_rate` | 15930000/892747 | 17,84 fps de promedio real |
| hueco típico | — | 33,33 ms, o sea 30 fps instantáneos |
| hueco peor | — | **199,92 ms, o sea 5 fps instantáneos** |

El histograma de los 176 huecos, que es la forma de un teléfono bajando la tasa
cuando le falta luz:

| hueco | fps instantáneos | cuántos |
|---|---|---|
| 33,3 ms | 30 | 92 |
| 66,6 ms | 15 | 49 |
| 100 ms | 10 | 13 |
| 133,3 ms | 7,5 | 8 |
| 166,6 ms | 6 | 2 |
| 199,9 ms | 5 | 1 |

📌 **Dato afortunado: el `time_base` del archivo es `1/90000`**, la misma base que
nuestro `Ticks`. Los timestamps entran sin conversión.

📌 **Y es el PRIMER archivo del proyecto que declara su color**: `smpte170m` con
rango `pc` y `pix_fmt=yuvj420p`. `interpret_colour` ya mapea `smpte170m` a BT.601,
así que se lee sin adivinar. Los otros tres no declaran nada.

### 🔴 Lo que un archivo VFR le hace al build de hoy: 20x más lento y frames negros

**Medido el 2026-08-17, exportando `video-4.mp4` solo, con el binario de Windows.**

| timeline | frames | negros | tiempo | frames/s |
|---|---|---|---|---|
| 3 archivos CFR (15 s) | 467 | **0** | 9,2 s | 51 |
| **el VFR solo (10 s)** | 301 | **5** | **121,7 s** | **2,5** |
| los cuatro juntos (37 s) | 1138 | 6 | 137,2 s | 8,3 |

**La causa está identificada, y son tres líneas que confían en un número que
miente.** `declared_frame_rate` vale `90000/1` en este archivo:

| dónde | qué calcula | qué sale |
|---|---|---|
| `crates/media/src/decode.rs:311` | `step` entre frames de un run | **1 tick** en vez de 3000 |
| `crates/render/src/export.rs:599` | la tolerancia del cache de runs | **1 tick**, así que casi nada matchea |
| `crates/media/src/cache.rs:88` | `index_of` y `tick_of` del scrub | un frame por tick |

El export termina pidiendo **un proceso de ffmpeg por frame** — unos 400 ms cada
uno a 1920x1080 — y aun así falla 5 veces y dibuja negro.

🔑 **`decode_run` no está roto: está creyendo.** El probe ya mide el hueco típico
real (`vfr.median_gap` = 3000 ticks) y nadie lo usa. **La medición correcta ya está
en la casa; el código pide la equivocada.**

### ✅ `D2` aplicada: el mismo archivo, 8x más rápido y sin negros por VFR

**Medido el 2026-08-17, el mismo export del mismo archivo, antes y después.**

| | antes | después |
|---|---|---|
| tiempo | 121,7 s | **14,6 s** |
| frames/s | 2,5 | **20,6** |
| frames negros | 5 | **3, y ninguno es del VFR** |

**Lo que cambió, en una línea por sitio:**

| dónde | antes | ahora |
|---|---|---|
| `decode.rs` `decode_run` | pedía frames y los estampaba con el rate declarado | pide `-vf fps=<grilla>` y **ffmpeg entrega grilla constante**. El estampado es exacto por construcción |
| `export.rs` `SourceReader` | tolerancia = medio frame del ARCHIVO | medio frame **de la grilla del export** |
| `cache.rs` `FrameCache` | indexaba por el rate declarado | indexa por la grilla que le pasa el llamador |

Y una función nueva, `MediaInfo::frame_step`, que devuelve **el hueco medido y
nunca el declarado**, con un piso de cordura: un rate declarado por encima de
1000 fps no es un rate y se descarta.

```bash
./target/debug/vedit --probe media/video-4.mp4
# → declared 90000/1 · average 15930000/892747 · MEASURED 30/1
```

🔴 **La alineación a la grilla es lo que evita el desfase que `D2` anticipó.**
`-ss` corre la salida a cero, así que el filtro `fps` arma su grilla desde donde
cayó la búsqueda. `align_to_grid` redondea la posición hacia abajo ANTES de buscar,
y por eso dos runs del mismo clip coinciden en dónde está cada frame.

⛔ **Los 3 negros que quedan NO son del VFR.** `blackdetect` los ubica entre
9,933 s y 10,0 s, o sea el final exacto del archivo. La causa es la conocida: el
clip dura lo que dura el CONTENEDOR (10,033 s, que lo marca el audio) y la imagen
dura 9,919 s. **Son 0,114 s en los que el sonido sigue y la imagen ya terminó.**
Está cubierto por `a_clip_longer_than_its_source_writes_black_and_says_so`.

📌 **Queda una pregunta abierta que no es `D2`:** si un clip debe durar lo que el
contenedor o lo que la imagen. Hoy dura lo que el contenedor, y eso salva la cola
de audio a costa de un parpadeo negro al final de un clip de teléfono.

### 🔴 La matriz de rotación: una corrupción que NINGÚN chequeo de tamaño ve

**Encontrada por el user el 2026-08-17**, mirando la ventana. El clip del teléfono
se dibujaba como rayas horizontales de colores.

| qué | valor |
|---|---|
| lo que reporta `ffprobe` | `width=1920 height=1080` |
| lo que decodifica `ffmpeg` | **1080x1920** |
| por qué | el archivo trae `side_data_type=Display Matrix` con `rotation=-90` |
| bytes RGBA de cada forma | `1920*1080*4 = 8.294.400` y `1080*1920*4 = 8.294.400` |

🔴 **Las dos formas pesan exactamente lo mismo.** Por eso:

- `DecodeError::WrongSize` no salta: los bytes que llegan son los esperados.
- `ComposeError::BrokenFrame` no salta: `width*height*4` da el número correcto.
- El export reportó **0 frames negros**, y era verdad: los frames tenían datos.

**Y la imagen se leía con el stride equivocado**, que es la diagonal de rayas.

🔑 **La regla que sale de acá: `MediaInfo.width/height` es lo que un DECODE
devuelve, no lo que el contenedor codifica.** El decodificador aplica la matriz
solo, así que el probe tiene que reportar la forma de después del giro.
`MediaInfo.rotation` guarda el giro **para informarlo, nunca para aplicarlo de
nuevo**.

```bash
./target/debug/vedit --probe media/video-4.mp4
# → 1080x1920 · ... · TURNED 270 deg (the size above is after the turn)
```

⛔ **Lo que este defecto enseña sobre el método, y me lo cobré yo:** reporté "0
frames negros" de ese archivo **sin haber mirado un frame**. El contador de negros
mide que haya datos, no que los datos sean una imagen. **Un número verde no es un
frame**, que es la regla que este proyecto tiene escrita desde el primer día.

### El reloj del transporte se mide desde el arranque, nunca se acumula

**Escrito el 2026-08-17, `TASK-0701`.**

🔴 **Un transporte que sumara un delta por redibujado trunca en cada uno.** A 60
redibujados por segundo, durante un minuto, son 3600 redondeos. Cada uno pierde
menos de un tick, y juntos pierden más de un frame.

El transporte guarda **dónde** empezó a reproducir y **cuándo**, y cada redibujado
hace la misma pregunta desde cero: cuánto tiempo de reloj pasó desde entonces. Una
sola resta, una sola división, error bajo un tick para siempre.

```rust
// lo que hace
played(from, started.elapsed(), duration)
// lo que NO hace
playhead += ticks_of(desde_el_ultimo_redibujado)
```

`splitting_the_span_into_redraws_changes_nothing` fija la diferencia: parte un
minuto en 3600 pasos y comprueba que una suma sólo puede perder tiempo, nunca
ganarlo.

📌 **Y ningún float toca una posición.** `Duration` cuenta nanosegundos enteros, y
90000 ticks por segundo divide entre ellos con aritmética entera.

**Medido con una captura el 2026-08-17:** el cabezal llegó a 0:01, el estado leyó
`playing`, y el peor trabajo en un redibujado fue **3,4 ms** con 4 fuentes en el
cache. El tope para no tartamudear es 33 ms.

### La barra de herramientas se desbordó dos veces, y las dos las vio una captura

**2026-08-17.** Primero al agregar el botón de Export, después al agregar el
transporte. En las dos, egui **dibujó una etiqueta encima de otra** en vez de
recortar: se leía `undo de|colour guessed`.

🔑 **Ningún test puede ver eso.** Las dos aparecieron mirando el PNG de
`--screenshot`, que es exactamente para lo que existe esa bandera.

📌 La cura la segunda vez fue acortar los diagnósticos, no mover más widgets:
`left edge 0:00` pasó a `<0:00`, `3070 ticks per pixel` a `3070 t/px` y
`undo depth 0` a `undo 0`. La regla ya la muestra el borde izquierdo, así que la
forma larga no pagaba nada.

### `vedit --probe` — preguntarle al build qué es un archivo

**Agregado el 2026-08-17 para `TASK-0208`.** Imprime tamaño, tasas, duraciones,
color y **la bandera VFR con su evidencia**: hueco típico, peor desvío y cuántos
huecos midió.

```bash
./target/debug/vedit --probe              # todo lo que hay en media/
./target/debug/vedit --probe take.mp4     # un archivo
```

🔑 **Una bandera que nadie puede correr contra su propio archivo es una bandera que
nadie puede comprobar.**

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

### 🔴 El cache tiene que saber que un archivo SE TERMINA

**Medido el 2026-08-18.** `FrameCache` no tenía noción de fin de archivo. Con el
cabezal pasado la última imagen de una fuente: falla, pide, vuelve un run **vacío**,
se limpia `in_flight`, y el redraw siguiente vuelve a pedir. `preview.rs` pedía un
redraw 16 ms después de cada fallo, así que la ventana lo convertía en **unos 60
procesos ffmpeg por segundo**.

```text
20 pedidos a una posición pasada el fin  ->  20 decodes
con `ended_at`                            ->  1
```

🔴 **El cabezal cae ahí solo, en cada reproducción.** La reproducción para en
`document.duration()`, que es el fin del CONTENEDOR. Con `media/video-4.mp4` el
contenedor dura 10,033 s y la imagen 9,919 s: **3 frames negros**. Así que la app
entraba en el loop al final de cada play y no salía más.

El export nunca lo tuvo: `SourceReader` en `crates/render/src/export.rs` ya llevaba
`ended_at` desde `TASK-0302`. **Dos implementaciones del mismo problema, y solo una
había aprendido.**

### 🔴 El preview muestra el frame MÁS CERCANO; el export, el exacto

**Medido el 2026-08-18 contra `media/video-4.mp4`**, recorriendo 300 frames a 30 fps:

| búsqueda | frames mostrados | peor racha en blanco |
|---|---|---|
| exacta (`frame_at`) | **16** | 31 |
| más cercana (`frame_near`) | **291** | 9 |

`sprints/sprints.md` ya lo decía: *"The preview drops frames and stays usable. The
export must not."* Una búsqueda exacta no entrecorta, **mata**: el cabezal se le
escapa a los frames en memoria, ese número no vuelve a estar, y nada reemplaza la
última textura.

🔑 **Se prefiere un frame ANTERIOR a la posición.** El video corre para adelante: una
imagen del pasado llega tarde, una del futuro está mal y adelanta un corte.

⛔ **Por qué ese archivo es lento, y por qué un proxy tiene que ser un archivo
aparte.** Un run de 12 frames cuesta **341 ms** y cubre **400 ms** de video. El mismo
run escalado a 540x960 dentro de ffmpeg cuesta **312 ms**. El costo es decodificar
H.264 a 1080x1920, no el escalado ni la transferencia. Escalar al decodificar compra
29 ms de 341.

### El crop es el rango `uv` del quad, y no cuesta un pase

**Medido el 2026-08-19 sobre una RTX 3070 Ti**, fuente 1418x754 a un lienzo
1080x1920:

| | dibujado |
|---|---|
| sin crop, `Cover` | **3611x1920** — el 70% del ancho se cae por los costados |
| crop 50% x 100% | **1080x1920** — exacto, y la columna la eligió una persona |

Un quad siempre muestreó de 0.0 a 1.0 de su textura, así que leer un sub-rectángulo
es el mismo trabajo con las esquinas más juntas: sin pase nuevo, sin shader nuevo,
sin segunda textura.

🔴 **`place` mide la región recortada, nunca el archivo.** Una región de 754x754 de
una fuente 1418x754 es un cuadrado. Un `Cover` que midiera el archivo la escalaría
como si midiera 1,88 de ancho y **la recortaría una segunda vez**.

### 🔴 `D4` en la práctica: tres veredictos pedidos sobre un binario viejo

**Pasó el 2026-08-18.** El user reportó tres defectos sobre `vedit.exe` y yo iteré
tres rondas de diagnóstico. **El exe era de la sesión anterior**, sin ninguno de los
arreglos. Lo detectó él preguntando *"¿estamos iterando sobre target-windows/release?"*.

`D4` ya lo decía —*"son DOS BUILDS, y un verde en una no dice nada de la otra"*— y no
alcanzó, porque nada obliga a recompilar antes de pedir un veredicto.

**La regla operativa que falta y que este caso paga:** antes de pedir un veredicto
que se mira en Windows, **recompilar Windows y decir la hora del binario**.

```bash
/mnt/c/Users/mrtia/.cargo/bin/cargo.exe build --release -p vedit-app \
  --target-dir target-windows
ls -l --time-style=long-iso target-windows/release/vedit.exe
```

⛔ **`cargo build --release` a secas no sirve**: desde WSL deja un binario de Linux,
y desde Windows sin `--target-dir` pisa `target/`.

### 🔴 Pedir Vulkan en Windows cuesta 6 segundos AL SALIR, no al entrar

**Medido el 2026-08-18, build release de Windows, tres corridas de cada una:**

```text
VULKAN | DX12 | METAL   7,44 s · 8,52 s · 7,17 s   (proceso completo)
DX12 solo               1,85 s · 1,49 s · 1,40 s
```

El `Instance` de wgpu nombraba los tres backends, así que en Windows cargaba el
loader de Vulkan con todos los ICD y capas instalados en la máquina. Descargarlos
en `DLL_PROCESS_DETACH` costaba los seis segundos. **No se paga al abrir: se paga
al cerrar**, que es donde nadie mira.

La lista existía porque WSLg necesita Vulkan, y nunca se separó por sistema
operativo. Ahora es uno por sistema: DX12 en Windows, Metal en macOS, Vulkan en el
resto.

⚠️ **`std::process::exit` NO lo arregla, y se probó.** La demora está en el runtime
de C descargando DLLs, y `exit` también hace eso.

⛔ **Lo que NO era, y cada uno se midió en vez de suponerse:** el puente WSL a
Windows (0,03 s con un programa que no hace nada), las probes (1,1 s por cuatro
archivos) y los workers de decode — la demora es la misma sin ningún media.

### 🔴 Una traza propia no puede medir lo que pasa después de `main`

**El caso del 2026-08-18.** El user reportó 7 a 8 segundos para cerrar. La traza de
`crates/app/src/trace.rs` decía que el cierre entero tardaba **74 ms**, y su última
línea, `main returns`, caía en 1531 ms. El proceso vivía 7440 ms.

**Las dos cosas eran ciertas.** Todo lo que este repo puede instrumentar ya había
ocurrido; el hueco estaba *después* de que `main` retornara.

🔑 **La lección operativa: cuando la instrumentación propia dice "rápido" y el user
dice "lento", los dos tienen razón y falta un reloj afuera del proceso.**
`/usr/bin/time` sobre el ejecutable fue lo que lo encontró, en una medición.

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

### `D2` — Normalizar al LEER, contra la grilla del render

**Decidida por el user el 2026-08-17**, después de que su video de teléfono
disparara la bandera VFR y de medir lo que le cuesta al build.

**La regla, en cuatro líneas:**

1. **El archivo importado no se toca.** Nada de transcode al agregar un medio.
2. **El decode entrega una grilla constante**, la del render que pide los frames.
   ffmpeg hace la conversión al vuelo, por run.
3. **La tasa de export es un parámetro configurable**, como el aspecto. 30 para un
   corte, 60 para YouTube, del mismo proyecto y sin reeditar.
4. **El timebase del proyecto sigue a la fuente más rápida**, redondeado a una tasa
   estándar. Es la grilla donde caen los cortes, y no es la tasa de export.

**Por qué al leer y no al importar**, con los números del 2026-08-17:

| | normalizar al importar | **normalizar al leer** |
|---|---|---|
| espera al agregar un archivo | minutos en una captura de OBS de una hora | ninguna |
| disco | una segunda copia de todo el material | nada |
| cambiar el export de 30 a 60 después | el archivo ya quedó cocido | se reconvierte solo |
| el original | alterado o duplicado | intacto |
| material CFR (el gameplay del user) | paga el transcode igual | **paga cero** |

🔑 **Ninguna de las dos recupera información que no está.** Un tramo grabado a 5 fps
salta igual con las dos. Normalizar al importar no compra calidad: compra
simplicidad, y la paga en espera y en disco.

📌 **La base 90000 lo permite sin drift.** Divide exacto por 24, 25, 30, 50, 60 y
120. Un frame a 60 fps son 1500 ticks justos. La familia 1001 (23.976, 29.97, 59.94)
redondea a menos de medio tick, ya medido en la sección de números.

⚠️ **El riesgo asumido, dicho antes de que aparezca:** `-ss` más el filtro `fps`
pueden dejar un desfase de fase entre runs. Se controla alineando la posición de
lectura a la grilla antes de buscar, y **se mide**.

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
