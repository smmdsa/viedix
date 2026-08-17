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
| El sprint activo | `sprint-001` — Cut one clip and export it twice |
| La arquitectura | `CLAUDE.md` |
| Conocimiento durable | `docs/KNOWLEDGE.md` |
| Historia de sesiones | `docs/session-log.md` |

## Decisiones abiertas del user

El agente **no las decide**. Las tareas que dependen de una llevan `needs-decision`
y `sprint next` las saltea diciendo cuál las traba.

| id | pregunta | qué destraba |
|---|---|---|
| `D2` | VFR: ¿normalizar a CFR al importar, o guardar los PTS reales? | El diseño de seek y de export. **Ya hay evidencia parcial:** los tres archivos reales son CFR perfecto y ninguno declara color, así que el riesgo que asumimos no aparece en tu material. Falta una captura con VFR real (`TASK-0208`). Es la única abierta |

**Respondidas el 2026-08-16.** El detalle y el porqué de cada una viven en
`docs/KNOWLEDGE.md`, sección "Decisiones técnicas con su porqué".

| id | respuesta |
|---|---|
| ✅ `D1` | Motor propio: `wgpu` para componer, ffmpeg CLI para decode. GES descartado |
| ✅ `D3` | NVENC por CLI, con x264 de respaldo. El encoder es un parámetro |
| ✅ `D4` | *"desarrollamos en wsl ejecutamos en windows"* |

## Fuera de sprint — todavía sin comprometer

- **Sprint 002 (previsto):** texto con `cosmic-text` + `glyphon`, keyframes con
  curvas, transiciones básicas, y el servidor MCP embebido.
- **Después:** NVENC in-process, proxies para preview, seek optimizado.
- **Sin fecha:** relink de medios movidos, waveform en la timeline, auto-reframe
  entre 16:9 y 9:16, una tecla que encaje todo el proyecto en la timeline
  (`TimelineView::fit` existe y nadie la llama después del primer frame).

## Cola de QA suelta

Lo que espera tu ojo y **no** es una tarea de sprint. Hoy: vacía.

Lo que sí es tarea de sprint lo cuenta `node tools/sprint.mjs eye`. Una sola lista
por cola: estuvo repetida en tres lugares en otro proyecto y las tres divergieron.
