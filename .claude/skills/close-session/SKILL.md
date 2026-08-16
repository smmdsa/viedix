---
name: close-session
description: >
  Cierra la sesion actual del editor de video generando documentacion
  estructurada: archivo de sesion con timestamp, narrativa y caveats; actualiza
  el indice docs/session-log.md, EL TABLERO DE SPRINT (sprints/, mueve las
  tareas terminadas y escribe los veredictos), la cola de ojo
  (.system/journal.jsonl), el backlog puntero (docs/BACKLOG.md), la base de
  conocimiento (docs/KNOWLEDGE.md) y la auto-memoria; declara el trabajo que
  queda sin commitear. Usar al terminar una sesion o cuando el usuario dice
  "done", "cerramos", "guardar progreso".
user-invocable: true
allowed-tools: Read Write Edit Glob Grep Bash(date *) Bash(ls *) Bash(git *) Bash(node *) Bash(cargo *) Bash(wc *)
---

# Session Close — editor de video

Genera el cierre formal: snapshot + narrativa + apertura para la proxima sesion.
Sin este registro la proxima sesion arranca a ciegas; con el, lee UN archivo y
arranca informada.

**Siete artefactos, siete propositos.** Cada uno contesta UNA pregunta; si dos
dicen lo mismo, uno esta de mas y los dos empiezan a divergir.

| Artefacto | Contesta |
|---|---|
| `docs/sessions/{slug}.md` | *Que paso* — HISTORIA de esta sesion |
| `docs/session-log.md` | *Que sesiones hubo* — indice de una linea por sesion |
| **`sprints/`** | *Que se comprometio y en que estado esta* — **la UNICA autoridad del trabajo activo**. El arbol de carpetas ES el estado (paso 8) |
| `.system/journal.jsonl` | *Que se CERRO mirando* — el drenaje del ojo, solo-anadir (paso 9) |
| `docs/BACKLOG.md` | *Que hay fuera del sprint* — decisiones abiertas, lo no comprometido. **Puntero, no tablero. TOPE ~200 lineas** (paso 10) |
| `docs/KNOWLEDGE.md` | *Que aprendimos que sirve para siempre* — con su medicion |
| Auto-memoria del proyecto | *Que trasciende al proyecto-doc* — convenciones y preferencias del user |

**Contrato con `start-session`:** esa skill lee exactamente estos artefactos, en ese
orden. Lo que no quede escrito aca, la proxima sesion no lo sabe.

Correr los pasos **en orden**; cada uno alimenta al siguiente.

## Pasos

### Paso 1 — Timestamp y slug

```bash
date '+%Y-%m-%d %H:%M:%S %z' && date '+%Y-%m-%d-%H%M'
```

La primera linea va en el doc; la segunda es el slug del archivo.

### Paso 2 — Snapshot del proyecto

```bash
git status --short && git log --oneline -10
```

Este snapshot es lo que `start-session` va a comparar la proxima vez, asi que tiene
que ser fiel.

**Obligatorio: declarar el trabajo SIN COMMITEAR.** Por cada archivo modificado o
sin trackear, decir a QUE tarea pertenece y por que no se commiteo (espera ojo del
user / quedo a medias / no es del proyecto). Un `git status` pelado no sirve: dentro
de tres dias nadie se acuerda si esos tres archivos eran una tarea lista o basura.
Si algo arrastra desde una sesion anterior, decir **desde cuando**.

### Paso 3 — Leer la sesion previa (si existe)

Glob `docs/sessions/*.md`, tomar la mas reciente. Identificar caveats que esta
sesion RESOLVIO — se anotan en el archivo previo (paso 6).

### Paso 4 — Componer la narrativa

**No mecanizar este paso.** Escribir desde el contexto de la conversacion:

1. **TL;DR** — una frase.
2. **Lo que se hizo** — bullets con referencia (`archivo:linea`, tarea, comando).
3. **Decisiones clave (no obvias)** — por que X sobre Y; que se descarto. Citas
   literales del user si fueron decisivas.
4. **Caveats abiertos** — con contexto suficiente para no adivinar.
5. **Como retomar** — 3 a 5 pasos concretos.

### Paso 5 — Escribir `docs/sessions/{slug}.md`

```markdown
# Sesion {YYYY-MM-DD HH:MM}

> **Cerrada:** {timestamp completo}
> **Snapshot:** {git log refs o "sin git — ver listado"}

## TL;DR
{una frase}

## Lo que se hizo
- {bullet con referencia}

## Decisiones clave
{narrativa breve}

## Estado del proyecto al cierre
```text
{git status --short + HEAD}
```
{Por cada archivo modificado: a que tarea pertenece y por que no se commiteo.}

## Caveats abiertos
- {bullet}

## Como retomar la proxima sesion
1. {paso}
```

### Paso 6 — `docs/session-log.md` y el archivo previo

Agregar una fila al INICIO de la tabla del indice:

```markdown
| {YYYY-MM-DD HH:MM} | [{slug}](sessions/{slug}.md) | {TL;DR de una linea} |
```

Si esta sesion resolvio caveats de la sesion previa, agregar al final de su seccion
`Caveats abiertos`:

```markdown
> **Update {fecha}**: caveat resuelto en sesion `{slug-actual}`.
```

NO borrar el caveat original — es historico.

### Paso 7 — La verificacion, antes de declarar nada COMPLETO

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

⛔ **Y lo que declara fuera de alcance va al caveat del cierre, no se omite.** Verde
aca no dice nada de: el color de un frame, el fit del aspecto, el timing, la sincro
de audio, ni el feel del scrub. **`cargo test` verde no es un frame, y un frame de
preview no es el archivo exportado** (regla de los tres artefactos,
`sprints/sprints.md`).

### Paso 8 — EL TABLERO DE SPRINT (obligatorio) 🔴

```bash
node tools/sprint.mjs board
node tools/sprint.mjs check     # exit 1 en rojo — se corre SIEMPRE al cerrar
```

Lo que hace este paso, en orden:

1. **Mover lo que se termino.** Toda tarea cuyo `Done when` se cumplio va a `done`
   con `node tools/sprint.mjs done TASK-NNNN`. **Nunca a mano**: el `git mv` deja el
   rastro de cuando se movio y que commit la movio.
2. ⛔ **Una tarea con `eye: RUN` o `eye: GLANCE` NO la cierra el agente.** La cierra
   un veredicto humano. Si el user no se pronuncio, la tarea **queda en
   `in-progress`** y su espera se declara en los caveats del cierre.
3. ⛔ **Una tarea con `owner: user` no la cierra el agente nunca**, ni aunque parezca
   hecha. El agente no tiene la llave para comprobarla.
4. **Escribir los veredictos** que el user SI dio, en la seccion `Verdicts` de la
   ficha de la epica. Verbatim, con la fecha. **Prohibido inferir un veredicto.**
5. **Tarea nueva que aparecio en la sesion:** se crea con el molde de la skill
   `sprint`, en `todo/`, con sus dos tamanos (`work` y `eye`), su `owner` y su
   `Not covered`. ⚠️ **Trabajo que aparece y no se anota se pierde.**
6. **Correr `check`.** Si sale rojo, se arregla antes de cerrar. Tiene exit code
   justamente para que no dependa de que alguien se acuerde.

📌 **La ficha de la epica NO lleva progreso.** El progreso se computa del arbol. Si
alguien escribe "3/8 hechas" en un `.md`, esa linea empieza a envejecer sola.

### Paso 9 — EL DRENAJE: registrar que se CERRO MIRANDO 🔴

Todo lo de arriba mide lo que el agente PRODUJO. Este paso mide lo unico que decide
si eso sirvio: **que vio el user con sus ojos.** Sin el, la cola de ojo se ve crecer
y nunca drenar.

**Una linea, solo-anadir, a `.system/journal.jsonl`:**

```json
{"ts":"ISO-8601","session":"{slug}","qa_cerrado":[{"que":"scrub de 1080p con cache","veredicto":"ok|mal|a-medias","como":"mirado|frame|archivo-exportado","artefacto":"preview|export-16:9|export-9:16"}],"qa_abierto":["..."],"commits":0,"sorpresas":["..."],"fallo":["..."]}
```

Reglas, y son la mitad del valor del paso:

- **`qa_cerrado` solo lleva lo que el user VIO.** Un `cargo test` verde no cierra un
  item: mide otro eje.
- **El campo `artefacto` es obligatorio** cuando el item toca `render` o `media`.
  "El user lo vio" no dice si lo vio en el preview o en el archivo exportado, y esa
  es exactamente la diferencia que este proyecto tiene que medir.
- **`veredicto: "mal"` es un cierre igual que `"ok"`.** El item sale de la cola y
  entra como trabajo. Lo que no puede pasar es que quede colgado sin veredicto.
- **Si la sesion no cerro ninguno, se escribe `"qa_cerrado":[]`.** Esa linea vacia
  **es el dato**: dice que se produjo sin validar, y dos seguidas son un patron.
- **Prohibido inferir un veredicto.** Si el user no se pronuncio, va a `qa_abierto`.

Despues de escribir la linea:

```bash
node tools/sprint.mjs eye
```

`eye` cuenta **lo que espera ahora**: tareas en `in-progress` con `eye` distinto de
`NONE`. Las de `todo` salen aparte como presupuesto del sprint, y no cuentan contra
el tope: nadie las empezo, asi que no esperan a nadie.

🔴 **Si la cola pasa el tope de `.system/desired.json`, el cierre lo dice en el
reporte y `Como retomar` arranca por drenar, no por construir.** No es una
prohibicion de trabajar: es que la sesion siguiente no puede abrir un frente NUEVO
ofreciendolo como si la cola estuviera vacia.

**El tope lo elige el user, nunca el agente.** Hoy `.system/desired.json` dice 5 y
declara que el agente lo propuso y el user todavia no lo confirmo. Si el user lo
confirma o lo cambia, actualizar la `procedencia` en ese archivo.

### Paso 10 — `docs/BACKLOG.md`: mantenerlo PUNTERO, no tablero

El backlog **no lleva el trabajo comprometido**. Lleva el puntero a `sprints/`, las
decisiones abiertas del user (`D1`, `D2`, `D3`), lo que todavia no entro a ningun
sprint, y la cola de QA que no es de una tarea de sprint.

```bash
wc -l docs/BACKLOG.md
```

🔴 **TOPE ~200 LINEAS.** Que se poda, en orden: la narrativa (→ session-doc) · el
paso a paso (→ su tarea) · el porque durable (→ KNOWLEDGE) · lo cerrado hace mas de
un par de sesiones. Lo historico verbatim va a `docs/archivo/` congelado y con fecha
en el nombre.

📌 **Si esta sesion RESPONDIO una decision (`D1`, `D2`, `D3`), hay dos escrituras y
ninguna es opcional:** sacarla de la tabla del backlog, y escribir la respuesta con
su porque y su fecha en `docs/KNOWLEDGE.md`. Una decision respondida que sigue
figurando como abierta traba tareas que ya no estan trabadas.

### Paso 11 — KNOWLEDGE (si aplica)

Agregar entradas solo por conocimiento DURABLE, y **cada una con su medicion**: el
archivo con el que se midio, el numero, y el comando. Un numero sin fuente es una
opinion con formato de dato.

Candidatos tipicos de este proyecto: peor frame time durante un scrub · duracion de
un export · delta audio/video del mux · matriz y rango de color de un archivo de
referencia · version de ffmpeg y encoders disponibles.

NO duplicar lo que ya esta en `CLAUDE.md` — linkear.

### Paso 12 — Auto-memoria (si aplica)

Solo para senales de largo plazo (convenciones que el user pidio, preferencias de
trabajo, decisiones que afectan meses) + actualizar `MEMORY.md`. Si la sesion fue
100% tactica, saltar este paso.

**El directorio de memoria es el que el system prompt inyecta al arrancar** — usar
ESE, no una ruta escrita aca. Una ruta stale rompe el paso en silencio.

### Paso 13 — Reportar al user

```
Sesion cerrada.
- Archivo: docs/sessions/{slug}.md
- Indice: docs/session-log.md actualizado
- Tablero: {X movidas a done, Y nuevas, Z esperando tu ojo}
- Backlog: {decisiones tocadas, o "sin cambios"} · {N} lineas / tope 200
- Knowledge: {entradas nuevas o "sin cambios"}
- Memoria: {actualizada o "sin cambios"}
- Sin commitear: {nada / que tarea queda en vuelo}
- 👁 Cola de ojo: {N} esperan tu ojo AHORA / tope {T} — cerrados esta sesion: {M}
- {caveats clave si los hay}
```

🔴 **La linea de la cola de ojo va SIEMPRE, aunque sea `0 cerrados`.** Un cierre que
reporta produccion y calla el drenaje es el que deja crecer la cola sin que nadie lo
vea.

## Notas operativas

- **No commitear automaticamente.**
- Si la sesion fue solo exploratoria, igual generar el archivo con TL;DR honesto
  ("conversacion exploratoria, ningun cambio") — ayuda al historico.
- Un cambio en `render` o `media` sin archivo exportado mirado se registra como
  caveat "pendiente de mirar en el export", y nombra cual de los dos aspectos falta.
