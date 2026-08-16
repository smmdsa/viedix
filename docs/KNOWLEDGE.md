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

_Vacío. Acá van: peor frame time durante un scrub (`TASK-0204`), duración de un
export de 10 s (`TASK-0302`), y el delta audio/video del mux (`TASK-0304`)._

## Gotchas

_Vacío. Acá van los que se cobren en el camino. Los que ya están escritos como
riesgo previsto viven en `CLAUDE.md`, sección "Known traps": VFR, seek por GOP,
color BT.709 vs BT.601, ffmpeg en Windows, licencias._

## Decisiones técnicas con su porqué

_Vacío. Cuando `D1`, `D2` o `D3` se respondan, la respuesta y su razón vienen acá,
con fecha y con quién la decidió._
