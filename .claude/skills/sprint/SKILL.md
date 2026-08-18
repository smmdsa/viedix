---
name: sprint
description: Opera el tablero SCRUM de carpetas del editor de video (sprints/). Lista tareas, muestra una tarea, dice cuál es la siguiente, mueve una tarea entre todo/in-progress/done, crea sprints, épicas y tareas nuevas, y valida el árbol. Usar cuando el usuario dice "listá las tareas", "qué sigue", "próxima tarea", "empezá TASK-XXXX", "cerrá la tarea", "cómo va el sprint", "tablero", "nueva épica", "nueva tarea", o cuando hay que crear o mover trabajo del sprint activo.
user-invocable: true
allowed-tools: Read Write Edit Glob Grep Bash(node tools/*) Bash(cargo *) Bash(ls *) Bash(git *) Bash(date *) Bash(wc *)
---

# SPRINT — el tablero es una carpeta

Base: `sprints/`. Las reglas del sistema viven en `sprints/sprints.md` y **no se
duplican acá**: si esta skill y ese archivo dijeran lo mismo con otras palabras,
divergirían. Ese es el modo de falla que el sistema entero está armado para evitar.

🔑 **La verdad es el ÁRBOL DE CARPETAS.** Una tarea vive en exactamente una carpeta
de estado y esa carpeta ES su estado. Ningún archivo guarda un porcentaje, un
contador ni un estado. **El tablero se computa en cada corrida, nunca se almacena.**

## El instrumento

```bash
node tools/sprint.mjs board              # el cuadro completo (default)
node tools/sprint.mjs next               # la primera tarea que se puede arrancar HOY
node tools/sprint.mjs eye                # lo construido que ningún humano miró
node tools/sprint.mjs list --epic EP-02  # una línea por tarea · --state · --sprint
node tools/sprint.mjs show TASK-0104     # el archivo entero de una tarea
node tools/sprint.mjs start TASK-0104    # todo -> in-progress (git mv)
node tools/sprint.mjs done  TASK-0104    # in-progress -> done (git mv)
node tools/sprint.mjs back  TASK-0104    # in-progress -> todo (git mv)
node tools/sprint.mjs check              # valida el árbol · exit 1 en rojo
node tools/sprint.mjs help               # todos los comandos y todas las flags

# Crear trabajo. NUNCA se escribe un .md de tarea a mano: el id lo COMPUTA la
# herramienta, y el andamio queda marcado con TEMPLATE hasta que alguien lo escriba.
node tools/sprint.mjs new task --epic EP-07 --title "..." --work S --eye RUN \
     --after TASK-0702 --owner agent
node tools/sprint.mjs new epic --sprint sprint-002 --title "..."
node tools/sprint.mjs new sprint --title "..." 
```

Todos aceptan `--json` menos los tres que mueven.

## Qué hacer según lo que pide el usuario

| pide | hacer |
|---|---|
| *"qué sigue"*, *"próxima tarea"* | `next`. Si no hay nada listo, el comando dice qué decisión lo traba — **decírselo, no elegir por él** |
| *"listá"*, *"tablero"*, *"cómo va"* | `board`, o `list` con filtro si nombró una épica |
| *"mostrame TASK-XXXX"* | `show`, y después leer el archivo entero antes de opinar |
| *"arrancá TASK-XXXX"* | `start`, **después** leer el archivo, **después** trabajar |
| *"cerrá"*, *"terminé"* | ⚠️ ver las reglas de abajo antes de `done` |
| *"nueva tarea/épica/sprint"* | crear el archivo a mano con el molde de abajo, y correr `check` |

## 🔴 Las cinco reglas que esta skill hace cumplir

1. **`done` NO se corre sin cumplir el `Done when` del archivo.** Se lee la sección,
   se comprueba cada línea, y se dice cuál se comprobó y cómo. Un `git mv` no es una
   comprobación.

2. **Una tarea con `eye: RUN` o `eye: GLANCE` NO la cierra el agente.** La cierra un
   veredicto humano. El agente puede dejarla en `in-progress` y **avisar que espera
   ojo**; el veredicto se escribe en la sección `Verdicts` de la ficha de la épica.
   *Compilar verde no es funciona, y en este proyecto `cargo test` verde no es una
   imagen.*

3. **Una tarea con `needs-decision` no se arranca.** Si el usuario la pide igual,
   decir qué decisión falta y qué cambia según la respuesta. Las tres decisiones
   abiertas viven en `docs/BACKLOG.md` (`D1` motor, `D2` VFR, `D3` encoder).

4. **Una tarea con `owner: user` no la hace el agente, y `next` la reporta ARRIBA de
   todo.** No es que "pide ojo": es que el agente **no tiene la llave** (instalar un
   binario en el host Windows, mirar la GPU, subir a una plataforma). Nunca la marca
   `done` el agente.

5. 🔴 **Si la tarea toca `render` o `media`, su `Done when` NOMBRA CUÁL DE LOS TRES
   ARTEFACTOS se comprobó.** Son **TRES**, y el preview no habla por los otros dos:

   | artefacto | cómo se obtiene | quién lo ve |
   |---|---|---|
   | frame de preview | scrub en la app, o `preview.frame_at` por MCP | el agente, y el user |
   | archivo exportado 16:9 | `render.export` → readback → `ffmpeg.exe` | el user, en monitor |
   | **archivo exportado 9:16** | lo mismo, con el canvas vertical | **el user, en el teléfono** |

   El preview y el export comparten el composite y se separan en el readback. Ahí
   viven cuatro fallas que el preview no muestra: **rango y matriz de color**
   (BT.709 vs BT.601, full vs limited), **el fit del aspecto** (lo que llena 16:9
   se recorta en 9:16), **el timing de frames** (un frame perdido está bien en un
   preview y mal en un archivo) y **el drift de audio** (aparece recién al final de
   un export largo).

   📌 **El 9:16 no es una variante del 16:9. Es un segundo artefacto.** Un
   `Done when` que nombra uno solo deja el otro sin probar por diseño.

## Moldes

Toda ficha y toda tarea se redacta en **inglés ASD-STE100**: una instrucción por
oración, máximo 20 palabras, voz activa, tiempos simples, sin *should/would/may*.

### Tarea — `sprint-NNN/epic-NN-slug/todo/TASK-NNNN-slug.md`

```markdown
---
id: TASK-0104
title: Trim the clip from the timeline handle
epic: EP-01
work: S            # XS S M L XL — el costo del agente
eye: NONE          # NONE GLANCE RUN — quién CIERRA la tarea
owner: agent       # agent (default) | user — quién la HACE. No es lo mismo que eye:
                   # instalar ffmpeg en el host no pide ojo y el agente igual no puede
due: 2026-08-30    # opcional. Una fecha externa. Gana sobre el orden de épicas en `next`
blocked-by:        # opcional, ids de tarea
  - TASK-0103
needs-decision: D1 # opcional, una decisión abierta del usuario
refs:
  - core/src/edl.rs:42
---

# TASK-0104 — <title>

## Why          <- la evidencia: qué se midió, con file:line
## What to do   <- pasos numerados
## Done when    <- condiciones comprobables, una por línea.
                   Si toca render o media: NOMBRA EL ARTEFACTO (regla 5)
## Not covered  <- obligatorio: qué eje NO toca esta tarea
```

`TASK-NNNN`: los dos primeros dígitos son la épica, los dos últimos el orden.
`check` falla si falta cualquiera de las cuatro secciones.

### Épica — `epic-NN-slug/epic-NN-slug.md`

Front matter `id: EP-NN`, `title`, `sprint`, `work`, `eye`. Secciones: `Goal` ·
`Why this epic runs Nth` · `Technical sheet` (tabla) · `Tasks` (tabla con work, eye
y owner) · `Board` (apunta al comando, **no lleva progreso**) · `Verdicts` (lo
escribe el usuario) · `Out of scope`.

### Sprint — `sprint-NNN/sprint-NNN.md`

Front matter `id`, `title`, `status`, `started`, `epics`. Secciones: la frase única ·
`Scope` · `Objectives` con su chequeo · por qué ese alcance · decisiones abiertas ·
`Definition of done` · qué NO hace · fuente.

## Los dos ejes de tamaño

`work` mide el costo del agente: `XS` minutos · `S` menos de una hora · `M` una
sesión · `L` más de una sesión · `XL` no está dimensionada, hay que partirla.

`eye` mide el costo del usuario:

- `NONE` — lo cierra `cargo test` o `cargo clippy`. **Todo lo que vive en `core` es
  `NONE` por construcción: ese crate no tiene píxeles.**
- `GLANCE` — lo cierra un frame. Un PNG de `preview.frame_at`, o un still exportado.
- `RUN` — el usuario tiene que scrubear, reproducir, o mirar el archivo entero.
  Sincro de audio, feel del scrub y drift viven acá y en ningún otro lado.

🔑 **El segundo eje existe porque un editor de video no se puede probar con tests.**
Un test verde dice que la aritmética del EDL cierra. No dice nada del drift, de la
sincro, del feel del scrub ni de un color lavado. Al planificar un sprint se
presupuestan **los dos ejes**.

⚙️ **Y ojo con el atajo:** el agente puede pedir un frame con `preview.frame_at` para
no mandarle basura al usuario. **Eso baja el desperdicio, no reemplaza el veredicto.**
El agente mirando su propio PNG no es el ojo del usuario.

## Fuera de alcance de esta skill

- **No decide qué entra a un sprint.** Eso sale del plan y lo aprueba el usuario.
- **No cierra tareas de ojo.** Ver la regla 2.
- `check` mide la FORMA del árbol: ids únicos, tamaños válidos, secciones presentes,
  bloqueos que existen. **Nunca mide si una tarea es correcta, si un tamaño es
  honesto, ni si lo que dice `done` funciona.**
- `eye` cuenta veredictos. **Nunca dice si un veredicto fue acertado.**
