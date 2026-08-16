# KNOWLEDGE — conocimiento durable

Lo que sirve dentro de tres meses. No lleva narrativa (eso va a `docs/sessions/`),
ni el paso a paso de una tarea (eso va a su archivo en `sprints/`), ni la
arquitectura (esa vive en `CLAUDE.md` — acá se linkea, no se copia).

Cada entrada dice **cómo se midió**. Un número sin fuente es una opinión con
formato de dato.

---

## Toolchain

_Vacío. `TASK-0102` escribe acá la versión de ffmpeg y la lista de encoders NVENC._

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

## Gotchas

_Vacío. Acá van los que se cobren en el camino. Los que ya están escritos como
riesgo previsto viven en `CLAUDE.md`, sección "Known traps": VFR, seek por GOP,
color BT.709 vs BT.601, ffmpeg en Windows, licencias._

## Decisiones técnicas con su porqué

_Vacío. Cuando `D1`, `D2` o `D3` se respondan, la respuesta y su razón vienen acá,
con fecha y con quién la decidió._
