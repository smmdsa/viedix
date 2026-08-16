---
name: start-session
description: >
  Abre una sesion de trabajo del editor de video cargando el contexto de la
  sesion anterior. Lee el ultimo archivo de docs/sessions/, COMPUTA EL TABLERO
  DE SPRINT (node tools/sprint.mjs board — la unica autoridad del trabajo
  activo) y LA COLA DE OJO (sprint.mjs eye), lee el backlog puntero
  (docs/BACKLOG.md) y la base de conocimiento (docs/KNOWLEDGE.md); detecta
  cambios externos y trabajo sin commitear, comprueba la salud de la fuente, y
  brief-ea al usuario con que se hizo, que quedo pendiente y por donde retomar.
  Usar al inicio de cada sesion o cuando el usuario dice "start", "empecemos",
  "retomemos".
user-invocable: true
allowed-tools: Read Glob Grep Bash(date *) Bash(ls *) Bash(git *) Bash(node *) Bash(cargo *) Bash(wc *)
---

# Session Start — editor de video

Carga el contexto de la sesion anterior y prepara la actual. Pareja de la skill
`close-session`: lo que aquella escribio, esta lo lee.

**Fuentes de verdad, en orden de lectura:**

1. `docs/sessions/{slug}.md` mas reciente — la HISTORIA (que paso).
2. **EL TABLERO DE SPRINT — `node tools/sprint.mjs board`.** El trabajo comprometido
   vive en `sprints/` y ese arbol es **la unica autoridad**. No se lee un `.md` de
   estado: **se computa**. Del board salen las tres cosas que abren la sesion: que
   quedo en curso, cual es la siguiente tarea lista (`next`) y cuantas tareas
   abiertas piden ojo del user.
   🔴 **Si `next` no devuelve nada, no se elige un frente por cuenta propia:** el
   comando dice que DECISION lo traba, y eso va al brief. Las reglas del sistema
   viven en `sprints/sprints.md`; la operacion, en la skill `sprint`.
3. **LA COLA DE OJO — `node tools/sprint.mjs eye`.** Es lo construido que nadie
   miro. En este proyecto casi nada se cierra con un test: un editor de video se
   valida mirando.
4. `docs/BACKLOG.md` — **no es el tablero**: es el PUNTERO. Lleva las decisiones
   abiertas del user (`D1` motor, `D2` VFR, `D3` encoder), lo que todavia no entro a
   un sprint, y la cola de QA suelta.
   🔴 **Se lee ENTERO, y si no entra en una lectura eso ES el primer hallazgo de la
   sesion.** Tope declarado: ~200 lineas (`wc -l docs/BACKLOG.md`). Un backlog que
   no se puede leer entero no es un mapa incompleto: es un mapa falso, porque se ve
   completo.
5. `docs/KNOWLEDGE.md` — conocimiento durable. **Solo el indice de titulos**, no se
   relee entero; sirve para saber que conocimiento existe y citarlo cuando aplique.
6. `CLAUDE.md` — la arquitectura y los comandos. Se consulta, no se resume en el
   brief.

## Pasos

### Paso 1 — Timestamp actual

```bash
date '+%Y-%m-%d %H:%M:%S %z' && date '+%s'
```

La primera linea para reportes; el epoch para calcular el delta contra la sesion
previa.

### Paso 2 — Localizar la sesion previa

Glob: `docs/sessions/*.md`. Los slugs `YYYY-MM-DD-HHMM` ordenan cronologicamente;
tomar el ULTIMO.

Si no hay archivos: reportar que es la primera sesion registrada, sugerir correr
`/close-session` al final, y saltar al paso 5 con contexto minimo (board + backlog).

### Paso 3 — Leer y parsear

- **Sesion previa:** timestamp de cierre, TL;DR, caveats abiertos, "como retomar" y
  el snapshot al cierre.
- **`docs/BACKLOG.md`:** las decisiones abiertas y lo que espera afuera del sprint.
- **`docs/KNOWLEDGE.md`:** solo el indice de titulos.

Calcular el delta de tiempo y reportarlo legible. Si pasaron mas de 30 dias, marcar
la sesion previa como stale.

### Paso 4 — Cambios externos y trabajo sin commitear

```bash
git status --short && git log --oneline -5
```

Comparar contra el snapshot del cierre previo:

- **Commits nuevos que el session-doc no menciona** = trabajo hecho fuera de estas
  sesiones → mencionarlo.
- **Archivos modificados** = dos casos MUY distintos:
  - los que el cierre previo YA declaro sin commitear → **trabajo en vuelo**;
    recordar de que tarea son y que le falta.
  - los que NO figuran en el cierre previo → **cambios externos**; aparte.

Si el trabajo en vuelo arrastra mas de una sesion, decirlo con su antiguedad.

🔴 **Pero el riesgo simetrico es peor y no lo muestra `git status`: codigo
commiteado que ningun humano vio.** Un arbol limpio se lee como "todo en orden" y no
dice nada de eso. Lo mide el paso 4c.

### Paso 4b — Salud de la fuente (barato, no necesita correr la app)

```bash
cargo check --workspace 2>&1 | tail -20
cargo clippy --workspace --all-targets -- -D warnings 2>&1 | tail -20
```

Si sale rojo, va en el brief **antes** de la sugerencia: retomar una epica sobre una
fuente rota es empezar debiendo.

⛔ **Y lo que este paso NO contesta, va dicho:** verde no dice nada de una imagen, de
un color, de la sincro ni del feel del scrub. **`cargo test` verde no es un frame.**

### Paso 4c — EL TABLERO Y LA COLA DE OJO: computar, no leer

```bash
node tools/sprint.mjs board
node tools/sprint.mjs eye
node tools/sprint.mjs check     # si sale ROJO, va al brief ANTES de la sugerencia
```

De aca salen cuatro datos del brief:

1. **Que quedo en `in-progress`.** Una tarea que arrastra sin cerrarse es el
   equivalente al trabajo sin commitear: decir de que es y que le falta.
2. **`next`** — la siguiente tarea lista. Es la sugerencia del paso 5.
3. **Cuantas tareas ESPERAN TU OJO AHORA**, y contra que tope
   (`.system/desired.json`). Son las que estan en `in-progress` con `eye` distinto de
   `NONE`: construidas y sin veredicto. Si pasan el tope, **la sugerencia arranca por
   drenar**.
   ⚠️ **No confundir con el numero "planned".** Ese es el presupuesto de ojo del
   sprint, no una cola: nadie las empezo, asi que no esperan a nadie todavia.
4. **Hace cuantos dias que el user no dio un veredicto.** Si el ultimo veredicto es
   viejo y hubo commits despues, lo de la sesion pasada **no lo vio nadie**.

⚠️ **Un `check` rojo se reporta antes de proponer trabajo.**

### Paso 5 — Brief al user

```
## Sesion previa: {slug}
**Cerrada:** {timestamp} ({delta legible})
**TL;DR:** {tl;dr}

## Estado del proyecto
- Cambios externos desde el cierre: {ninguno / lista}
- Sin commitear: {nada / que tarea, cuantas sesiones arrastrando}
- Fuente: {cargo check + clippy verde / rojo con que error}
- 👁 Cola de ojo: {N} esperan tu ojo AHORA / tope {T} · {P} mas planeadas · ultimo veredicto hace {D} dias

## Sprint {id} — {titulo} [{status}]
{N}/{total} hechas · {W} en curso · **{E} piden tu ojo** · {D} esperan una decision
{una linea por epica: EP-NN titulo (hechas/total)}

**▶ SIGUIENTE:** {TASK-NNNN — titulo · work X / eye Y}
{si no hay ninguna lista: **NADA LISTO** — lo traba {decision}}

## Tareas que solo podes hacer vos
{owner: user, una linea cada una, o "ninguna"}

## Decisiones que te esperan
{una linea por decision abierta, con que desbloquea cada una}

## Caveats abiertos
{bullets}

## Sugerencia
{UNA recomendacion concreta basada en lo anterior}
```

🔴 **La sugerencia sale de `sprint.mjs next`, no de una idea propia.** Si el board
tiene una tarea lista, esa es la sugerencia. Si no la tiene, la sugerencia es la
DECISION que la destraba — nunca abrir un frente nuevo por afuera del sprint.

🔴 **Si la cola de ojo pasa el tope, la sugerencia es DRENAR.** No se ofrece un
frente nuevo como si la cola estuviera vacia. El user puede decir que no — decide
el, siempre — pero tiene que ver el numero antes de decidir.

⛔ **Lo que el board NO contesta, y va dicho:** si la tarea siguiente es la tarea
correcta, y si un `done` de ayer funciona de verdad. El arbol mide FORMA. El ojo del
user mide el video.

### Paso 6 — Esperar input del user

NO empezar a trabajar inmediatamente. La sugerencia puede no coincidir con lo que el
user quiere hacer hoy. Esperar confirmacion o redireccion.

## Notas operativas

- **Los caveats abiertos NO son un to-do automatico.** Son un menu; el user decide.
- **Si el archivo previo esta malformado** (cierre abrupto), reportarlo y caer al
  comportamiento minimo (board + backlog).
- **Si el repo todavia no es un repo git**, decirlo una vez: el tablero mueve tareas
  con `git mv` y sin git pierde el rastro de cuando se movio cada una.
