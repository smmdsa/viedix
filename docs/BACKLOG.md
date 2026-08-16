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
| `D1` | ¿Motor propio sobre `wgpu`, o GStreamer Editing Services (GES)? | EP-02 entera. GES da un NLE hecho y deps pesadas en Windows; el motor propio da control fino y cuesta el pipeline de decode |
| `D2` | VFR: ¿normalizar a CFR al importar, o guardar los PTS reales? | El diseño de seek y de export. `TASK-0201` mide primero, la decisión viene después |
| `D3` | ¿Encoder x264 por CLI, o NVENC? | `TASK-0302`. **Ya hay medición:** `h264_nvenc` y `hevc_nvenc` corren en WSL sobre la 3070 Ti, y el pipe de rawvideo cierra 30 frames de 30. Ver `docs/KNOWLEDGE.md` |
| `D4` | ¿Dónde corre la app: WSL con WSLg, Windows nativo, o las dos? | El loop de trabajo entero. **Medido el 2026-08-16:** WSLg abre ventana real, hay GPU en `/dev/dri`, NVENC anda, y el agente puede sacarse capturas solo. Windows nativo tiene cargo 1.96 con `x86_64-pc-windows-msvc` y es el target de envío. Recomendación del agente: **desarrollar en WSL y comprobar en Windows antes de que algo salga** |

## Fuera de sprint — todavía sin comprometer

- **Sprint 002 (previsto):** texto con `cosmic-text` + `glyphon`, keyframes con
  curvas, transiciones básicas, y el servidor MCP embebido.
- **Después:** NVENC in-process, proxies para preview, seek optimizado.
- **Sin fecha:** relink de medios movidos, waveform en la timeline, auto-reframe
  entre 16:9 y 9:16.

## Cola de QA suelta

Lo que espera tu ojo y **no** es una tarea de sprint. Hoy: vacía.

Lo que sí es tarea de sprint lo cuenta `node tools/sprint.mjs eye`. Una sola lista
por cola: estuvo repetida en tres lugares en otro proyecto y las tres divergieron.
