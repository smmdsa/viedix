# BACKLOG — el PUNTERO, no el tablero

> 🔴 **El trabajo comprometido NO vive acá.** Vive en `sprints/`, y ese árbol es la
> única autoridad. Este archivo lleva lo que está AFUERA del sprint.
>
> ```bash
> node tools/sprint.mjs board    # el trabajo comprometido
> node tools/sprint.mjs eye      # lo construido que nadie miró
> ```
>
> **Tope: ~200 líneas.** Un backlog que no entra en una lectura se ve completo y no
> lo está. `close-session` lo poda.

## ▶ Punteros

| qué | dónde |
|---|---|
| El trabajo comprometido | `sprints/` · reglas en `sprints/sprints.md` |
| Los sprints activos | `sprint-001` (2 tareas del user) y `sprint-002` — corren en paralelo a propósito |
| El sprint planeado | `sprint-003` — `EP-08` Proxies está comprometida; texto y MCP son PRONÓSTICO, no están planeados |
| La arquitectura | `CLAUDE.md` |
| Conocimiento durable | `docs/KNOWLEDGE.md` |
| Historia de sesiones | `docs/session-log.md` |

## Decisiones abiertas del user

El agente **no las decide**. Las tareas que dependen de una llevan `needs-decision`
y `sprint next` las saltea diciendo cuál las traba.

| id | pregunta | qué destraba |
|---|---|---|
| `D5` | ¿Un clip dura lo que su CONTENEDOR o lo que su IMAGEN? | Hoy dura lo que el contenedor, y eso salva la cola de audio a costa de un parpadeo negro al final. Medido el 2026-08-17 en `media/video-4.mp4`: el contenedor dura 10,033 s y la imagen 9,919 s, o sea **3 frames negros al final**. La tercera salida sería que el render sostenga el último frame. **No traba ninguna tarea hoy** |

**Respondidas.** El detalle y el porqué de cada una viven en `docs/KNOWLEDGE.md`,
sección "Decisiones técnicas con su porqué".

| id | respuesta |
|---|---|
| ✅ `D1` | Motor propio: `wgpu` para componer, ffmpeg CLI para decode. GES descartado |
| ✅ `D3` | NVENC por CLI, con x264 de respaldo. El encoder es un parámetro |
| ✅ `D4` | *"desarrollamos en wsl ejecutamos en windows"* |
| ✅ `D2` | **Normalizar al LEER, contra la grilla del render.** No se toca el archivo importado. La tasa de export es configurable. El timebase del proyecto sigue a la fuente más rápida. **Ningún sitio vuelve a preguntar `declared_frame_rate`** |

## 🔴 Dos pedidos del user que tocan LAS BASES, no la interfaz

**Anotados el 2026-08-17.** El user los trajo como "para tenerlo en cuenta desde las
bases", y tiene razón: los dos piden campos en el EDL, y un campo del documento es
lo más barato de agregar temprano y lo más caro de agregar tarde.

### A — El layout vertical de dos cámaras

Cómo se arma hoy un 9:16 de contenido en vivo: **una misma fuente entra dos veces**.

| capa | qué muestra | dónde |
|---|---|---|
| 1 | una región vertical de la fuente | ocupa el 9:16 entero |
| 2 | otra región de la MISMA fuente, más chica, con el aspect de la fuente | encima, sobre la cara del relator |

🔴 **Esto NO se puede hacer con el EDL de hoy, y el motivo es un campo que falta.**
`Transform` mueve, escala y gira **el frame entero** de la fuente. `FitMode::Cover`
recorta, pero recorta lo que sobra del encuadre, no una región elegida. Para sacar
la cara de un frame de 1418x754 y ponerla como inset hace falta **un rectángulo de
recorte en el clip**, en espacio normalizado de la fuente (0.0 a 1.0), y con
override por aspecto igual que `Transform`.

Con ese campo, "dos cámaras" deja de ser una feature: son **dos clips de la misma
fuente en dos pistas, mismo rango de tiempo, distinto recorte y distinta ubicación**.
El bus de comandos ya sabe hacer todo lo demás.

📌 Y una consecuencia que conviene ver ahora: **el recorte es lo que hace posible el
auto-reframe** que ya estaba en esta lista. Son la misma pieza.

### B — La herramienta de animación por path

Lo que el user quiere: poner keyframes en la timeline sobre un punto del clip, y que
la interpolación entre puntos sea **bezier o recta**, moviendo el clip entero
alrededor de un ancla configurable.

**Qué hay ya, y no es poco:** `Keyframe { prop, at, value, ease }` vive en el EDL,
`SetKeyframe` y `ClearKeyframe` son variantes del `Cmd`, y el proyecto los guarda y
los carga. `Prop` cubre `X`, `Y`, `Scale`, `Rotation` y `Opacity`.

**Qué falta, medido con `grep` el 2026-08-17:**

| falta | detalle |
|---|---|
| la interpolación | **no existe una sola línea.** Los keyframes se guardan y nadie los lee |
| que el render los mire | `layers_at` llama a `transform_for(aspect)`, que es estático. Necesita un `transform_at(aspect, t)` |
| bezier de verdad | `Ease` hoy son cuatro curvas con nombre (`Linear`, `In`, `Out`, `InOut`). Un path pide una variante con puntos de control |
| el ancla | `Transform.x/y` **son el centro del clip, y está fijo**. Para "el punto que se mantiene en posición" hace falta un ancla en espacio del clip |

🔑 **Los dos pedidos caen en el mismo lugar: `vedit-core`.** Es el crate sin GPU y sin
códecs, con 42 tests que corren en cualquier máquina. Cambiar el documento ahí es
barato hoy y caro cuando haya UI, MCP y render leyéndolo.

✅ **Los dos ENTRARON al sprint 002 el 2026-08-17.** Ya no viven acá: el pedido A es
`EP-05` y el pedido B es `EP-06`. Este archivo guarda el porqué; el trabajo
comprometido vive en `sprints/`.

## Fuera de sprint — todavía sin comprometer

- **`sprint-003` ya existe y está `planned`.** Su única épica comprometida es
  `EP-08` Proxies. Texto con `cosmic-text` + `glyphon` y el servidor MCP siguen
  siendo PRONÓSTICO: están nombrados en su ficha y no planeados. **El MCP va último
  a propósito:** expone una herramienta por variante de `Cmd`, y el sprint 002
  agrega una y cambia otras.
- **Después:** NVENC in-process, seek optimizado, transiciones.
- **Sin fecha:** relink de medios movidos, waveform en la timeline, una tecla que
  encaje todo el proyecto en la timeline (`TimelineView::fit` existe y nadie la
  llama después del primer frame). El auto-reframe entre 16:9 y 9:16 dejó de estar
  acá: es la misma pieza que el pedido A. **Su pieza que faltaba ya existe**: el
  recorte por fuente aterrizó el 2026-08-19 con `TASK-0501` y `TASK-0502`.

## Cola de QA suelta

Lo que espera tu ojo y **no** es una tarea de sprint. Hoy: vacía.

Lo que sí es tarea de sprint lo cuenta `node tools/sprint.mjs eye`. Una sola lista
por cola: estuvo repetida en tres lugares en otro proyecto y las tres divergieron.
