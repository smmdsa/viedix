#!/usr/bin/env node
/* SPRINT BOARD — the state is the FOLDER TREE, never a stored number.
 *
 * A task file lives in exactly one state folder. The folder IS the state.
 * This tool computes the board on every run. It stores nothing.
 * A stored number rots in silence, and then it reads as a measurement.
 *
 * Layout:
 *   sprints/sprints.md                                   the global board
 *   sprints/sprint-NNN/sprint-NNN.md                     scope and objectives
 *   sprints/sprint-NNN/epic-NN-slug/epic-NN-slug.md      epic sheet
 *   sprints/sprint-NNN/epic-NN-slug/{todo,in-progress,done}/TASK-NNNN-slug.md
 *
 * Commands:
 *   board            the whole picture (default)
 *   list [filters]   one line per task
 *   next             the first task you can start now
 *   eye              the QA queue: what waits on the user, and when the user last looked
 *   show <id>        print one task file
 *   start <id>       move todo -> in-progress
 *   done <id>        move in-progress -> done
 *   back <id>        move in-progress -> todo
 *   new <kind>       scaffold a sprint, an epic, or a task
 *   check            validate the tree; exit 1 on any error
 *   help             print the usage
 *
 * Flags: --json · --sprint <id> · --epic <id> · --state <name>
 *        --title <text> · --slug <text> · --work <size> · --eye <level>
 *        --owner <who> · --after <ids> · --decision <id> · --goal <text>
 *
 * The `new` command and its two rules:
 *
 *   1. THE ID IS COMPUTED, NEVER TYPED. A task takes the next free number in
 *      its epic block: EP-07 owns TASK-0701 to TASK-0799. Two people who both
 *      type TASK-0704 build a tree that `check` fails, and neither of them
 *      learns about it until the next scan.
 *   2. A SCAFFOLD IS NOT A TASK. Every section lands with a TEMPLATE marker.
 *      `check` warns while a marker is still there, so an empty task cannot
 *      read as a written one.
 */

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const SPRINTS = path.join(ROOT, 'sprints');
const SYSTEM = path.join(ROOT, '.system');
const STATES = ['todo', 'in-progress', 'done'];
const WORK = ['XS', 'S', 'M', 'L', 'XL'];
/* who CLOSES the task. NONE = a test closes it. GLANCE = one frame closes it.
 * RUN = the user must scrub, play, or watch the exported file. */
const EYE = ['NONE', 'GLANCE', 'RUN'];
/* who DOES the work. `eye` and `owner` answer two different questions.
 * A GPU driver install needs no eye, and the agent still cannot do it. */
const OWNER = ['agent', 'user'];

const C = process.stdout.isTTY
  ? { d: '\x1b[2m', b: '\x1b[1m', g: '\x1b[32m', y: '\x1b[33m', r: '\x1b[31m', c: '\x1b[36m', x: '\x1b[0m' }
  : { d: '', b: '', g: '', y: '', r: '', c: '', x: '' };

/* ---------- read ---------- */

function frontMatter(file) {
  const txt = fs.readFileSync(file, 'utf8');
  const m = txt.match(/^---\r?\n([\s\S]*?)\r?\n---/);
  if (!m) return { _raw: txt, _body: txt };
  const fm = { _raw: txt, _body: txt.slice(m[0].length).trim() };
  let key = null;
  for (const line of m[1].split(/\r?\n/)) {
    const item = line.match(/^\s*-\s+(.*)$/);
    if (item && key) { (fm[key] = Array.isArray(fm[key]) ? fm[key] : []).push(item[1].trim()); continue; }
    const kv = line.match(/^([a-zA-Z0-9_-]+):\s*(.*)$/);
    if (!kv) continue;
    key = kv[1];
    const v = kv[2].trim();
    fm[key] = v === '' ? [] : v;
  }
  return fm;
}

function dirs(p) {
  if (!fs.existsSync(p)) return [];
  return fs.readdirSync(p, { withFileTypes: true }).filter(d => d.isDirectory()).map(d => d.name).sort();
}

function scan() {
  const sprints = [];
  for (const sd of dirs(SPRINTS).filter(d => /^sprint-\d+$/.test(d))) {
    const sdir = path.join(SPRINTS, sd);
    const sfile = path.join(sdir, `${sd}.md`);
    const sfm = fs.existsSync(sfile) ? frontMatter(sfile) : {};
    const epics = [];
    for (const ed of dirs(sdir).filter(d => /^epic-/.test(d))) {
      const edir = path.join(sdir, ed);
      const efile = path.join(edir, `${ed}.md`);
      const efm = fs.existsSync(efile) ? frontMatter(efile) : {};
      const tasks = [];
      for (const st of STATES) {
        for (const f of (fs.existsSync(path.join(edir, st))
          ? fs.readdirSync(path.join(edir, st)).filter(f => f.endsWith('.md')).sort() : [])) {
          const file = path.join(edir, st, f);
          const fm = frontMatter(file);
          tasks.push({
            id: fm.id || path.basename(f, '.md'),
            title: fm.title || '(no title)',
            work: (fm.work || '?').toUpperCase(),
            eye: (fm.eye || 'NONE').toUpperCase(),
            owner: (fm.owner || 'agent').toLowerCase(),
            due: fm.due || '',
            blockedBy: [].concat(fm['blocked-by'] || []).filter(Boolean),
            decision: fm['needs-decision'] || '',
            state: st, file, dir: edir, epic: efm.id || ed, epicDir: ed,
          });
        }
      }
      epics.push({ id: efm.id || ed, dir: ed, title: efm.title || ed, path: edir, file: efile, tasks });
    }
    sprints.push({ id: sfm.id || sd, dir: sd, title: sfm.title || sd, status: sfm.status || 'unknown',
                   path: sdir, file: sfile, epics });
  }
  return sprints;
}

const all = s => s.flatMap(x => x.epics).flatMap(e => e.tasks);
const find = (s, id) => all(s).find(t => t.id.toLowerCase() === String(id).toLowerCase());

function filtered(s, o) {
  let list = s;
  if (o.sprint) list = list.filter(x => x.id === o.sprint || x.dir === o.sprint);
  let t = list.flatMap(x => x.epics).filter(e => !o.epic || e.id === o.epic || e.dir === o.epic).flatMap(e => e.tasks);
  if (o.state) t = t.filter(x => x.state === o.state);
  return t;
}

/* a task is ready when every blocker is done and no user decision is open */
function ready(t, s) {
  if (t.state !== 'todo') return false;
  if (t.decision) return false;
  return t.blockedBy.every(b => { const d = find(s, b); return d && d.state === 'done'; });
}

/* ---------- print ---------- */

const pad = (v, n) => String(v).padEnd(n);
const tag = t => `${t.work}/${t.eye}`;

function line(t, s) {
  const mark = t.state === 'done' ? `${C.g}[x]${C.x}`
    : t.state === 'in-progress' ? `${C.y}[~]${C.x}`
    : ready(t, s) ? `${C.c}[ ]${C.x}` : `${C.d}[-]${C.x}`;
  let why = '';
  if (t.decision) why = ` ${C.r}waits ${t.decision}${C.x}`;
  else if (t.state === 'todo' && !ready(t, s)) why = ` ${C.d}after ${t.blockedBy.join(', ')}${C.x}`;
  const who = t.owner === 'user' ? ` ${C.y}@you${C.x}` : '';
  const due = t.due ? ` ${C.r}due ${t.due}${C.x}` : '';
  return `  ${mark} ${pad(t.id, 12)} ${C.d}${pad(tag(t), 9)}${C.x} ${t.title}${who}${due}${why}`;
}

function board(s) {
  console.log(`\n  ${C.b}SPRINT BOARD${C.x} ${C.d}— computed from the folder tree, never stored${C.x}`);
  for (const sp of s) {
    const t = sp.epics.flatMap(e => e.tasks);
    const done = t.filter(x => x.state === 'done').length;
    const wip = t.filter(x => x.state === 'in-progress').length;
    const eyes = t.filter(x => x.eye !== 'NONE' && x.state === 'in-progress').length;
    const eyesPlanned = t.filter(x => x.eye !== 'NONE' && x.state === 'todo').length;
    const stuck = t.filter(x => x.decision && x.state !== 'done').length;
    const mine = t.filter(x => x.owner === 'user' && x.state !== 'done').length;
    const due = t.filter(x => x.due && x.state !== 'done');
    console.log(`\n  ${C.b}${sp.id}${C.x} — ${sp.title}   ${C.d}[${sp.status}]${C.x}`);
    console.log(`  ${C.d}${done}/${t.length} done · ${wip} in progress · ${eyes} wait your eye NOW (${eyesPlanned} planned) · ${stuck} wait a decision${C.x}`);
    if (mine || due.length)
      console.log(`  ${C.y}${mine} task(s) only YOU can do${C.x}` +
        (due.length ? ` · ${C.r}${due.length} with a deadline: ${[...new Set(due.map(d => d.due))].sort().join(', ')}${C.x}` : ''));
    for (const e of sp.epics) {
      const d = e.tasks.filter(x => x.state === 'done').length;
      console.log(`\n  ${C.b}${e.id}${C.x} ${e.title} ${C.d}(${d}/${e.tasks.length})${C.x}`);
      for (const t of e.tasks) console.log(line(t, s));
    }
  }
  const n = all(s).filter(t => ready(t, s) && t.owner === 'agent');
  console.log(`\n  ${C.b}NEXT${C.x} ${n.length ? `${n[0].id} — ${n[0].title}` : `${C.d}nothing ready${C.x}`}\n`);
}

/* ---------- the eye queue ---------- */

/* The board above counts what the agent PRODUCED. This counts the only thing that
 * says the work landed: what the user looked at. The source is the journal, and it
 * is append-only. If the journal is empty, this prints that fact and nothing else. */
function eyeQueue(s) {
  /* WAITING is the queue: it is built and it sits in in-progress with no verdict.
   * PLANNED is the budget: it is eye work that nobody started, so it cannot wait on
   * anybody yet. The cap applies to WAITING only. A cap that counts todo work fires
   * on the day you write the plan, and then it means nothing. */
  const waiting = all(s).filter(t => t.eye !== 'NONE' && t.state === 'in-progress');
  const planned = all(s).filter(t => t.eye !== 'NONE' && t.state === 'todo');
  let cap = null;
  const dfile = path.join(SYSTEM, 'desired.json');
  if (fs.existsSync(dfile)) {
    try { cap = JSON.parse(fs.readFileSync(dfile, 'utf8'))?.stocks?.cola_qa ?? null; } catch { cap = null; }
  }
  const jfile = path.join(SYSTEM, 'journal.jsonl');
  const rows = fs.existsSync(jfile)
    ? fs.readFileSync(jfile, 'utf8').split(/\r?\n/).filter(Boolean).map(l => { try { return JSON.parse(l); } catch { return null; } }).filter(Boolean)
    : [];
  const closed = rows.flatMap(r => (r.qa_cerrado || []).map(q => ({ ...q, ts: r.ts, session: r.session })));
  const last = closed.map(q => q.ts).sort().pop() || null;
  const days = last ? Math.floor((Date.now() - Date.parse(last)) / 86400000) : null;

  console.log(`\n  ${C.b}THE EYE QUEUE${C.x} ${C.d}— built and not seen by a human${C.x}`);
  console.log(`  ${C.b}${waiting.length} waiting on you now${C.x}${cap !== null ? ` · cap ${cap}` : ''}` +
    (cap !== null && waiting.length > cap ? `  ${C.r}OVER THE CAP — drain before you open a new front${C.x}` : ''));
  for (const t of waiting) console.log(`    ${C.d}${pad(t.eye, 6)}${C.x} ${t.id} — ${t.title}`);
  console.log(`  ${C.d}${planned.length} more planned, not started — the eye budget of the sprint, not a queue${C.x}`);
  console.log(`  last verdict: ${last ? `${last} ${C.d}(${days} day(s) ago)${C.x}` : `${C.y}never — the journal has no verdict${C.x}`}`);
  const sessionsNoDrain = rows.filter(r => !(r.qa_cerrado || []).length).length;
  if (sessionsNoDrain) console.log(`  ${C.d}${sessionsNoDrain} closed session(s) drained nothing${C.x}`);
  console.log(`\n  ${C.d}out of scope: this counts verdicts. It never says a verdict was right,`);
  console.log(`  and it never says a green test proves a frame.${C.x}\n`);
}

/* ---------- move ---------- */

function move(s, id, to) {
  const t = find(s, id);
  if (!t) { console.error(`error: no task with id ${id}. Run "sprint list" to see the ids.`); process.exit(1); }
  if (t.state === to) { console.error(`error: ${t.id} is already in ${to}.`); process.exit(1); }
  const dst = path.join(t.dir, to);
  fs.mkdirSync(dst, { recursive: true });
  const target = path.join(dst, path.basename(t.file));
  try { execFileSync('git', ['mv', t.file, target], { cwd: ROOT, stdio: 'pipe' }); }
  catch { fs.renameSync(t.file, target); }
  console.log(`${t.id}: ${t.state} -> ${to}`);
  if (to === 'in-progress' && t.eye !== 'NONE')
    console.log(`  note: this task needs your eye (${t.eye}). It cannot close without a human verdict.`);
  if (to === 'in-progress' && t.owner === 'user')
    console.log(`  note: only you can do this task. The agent must not close it.`);
}

/* ---------- create ---------- */

/* The marker every scaffolded section carries.
 * `check` warns while it is still there. A task file that reads as written and
 * says nothing is worse than a missing one: the board counts it either way. */
const TEMPLATE_MARK = '<!-- TEMPLATE: replace this section -->';

/* A file name from a title.
 * It is a PATH, not the title: it drops the small words and keeps at most six,
 * because a person reads it in a terminal. `--slug` overrides it. */
function slugOf(title, max = 6) {
  const small = new Set(['a', 'an', 'and', 'the', 'to', 'of', 'for', 'from', 'in',
    'on', 'it', 'its', 'with', 'that', 'into', 'at', 'by', 'is', 'as']);
  const words = String(title).toLowerCase()
    .normalize('NFD').replace(/[̀-ͯ]/g, '')
    .replace(/[^a-z0-9\s-]/g, ' ')
    .split(/[\s-]+/).filter(Boolean);
  const kept = words.filter(w => !small.has(w));
  return (kept.length ? kept : words).slice(0, max).join('-') || 'untitled';
}

const numOf = id => Number(String(id).replace(/\D/g, ''));

/* The next free task number inside the block its epic owns.
 * EP-07 owns 0701 to 0799. The block keeps a task id readable: the number says
 * which epic it belongs to, with no lookup. */
function nextTaskId(s, epic) {
  const block = numOf(epic.id) * 100;
  const used = new Set(all(s).map(t => numOf(t.id)));
  for (let n = block + 1; n <= block + 99; n += 1)
    if (!used.has(n)) return `TASK-${String(n).padStart(4, '0')}`;
  return null;
}

function nextFree(used, width) {
  for (let n = 1; n <= 999; n += 1)
    if (!used.has(n)) return String(n).padStart(width, '0');
  return null;
}

/* Refuse a value the board cannot read. It reuses the lists `check` reads, so
 * the tool that writes a file and the tool that judges it never disagree. */
function oneOf(name, value, list, fallback) {
  const v = String(value ?? fallback).toUpperCase();
  const hit = list.find(x => x.toUpperCase() === v);
  if (hit) return hit;
  console.error(`error: ${name} is "${value}". Use one of ${list.join(', ')}.`);
  process.exit(1);
}

/* Put the new row in the epic sheet, under its `## Tasks` table.
 * 🔴 The board computes from the tree, so this table is DOCUMENTATION. A tool
 * that adds a task and leaves the sheet behind makes the sheet lie on day one.
 * Returns a reason when it could not, and never throws. */
function addTaskRow(epicFile, t) {
  if (!fs.existsSync(epicFile)) return 'the epic sheet is missing';
  const txt = fs.readFileSync(epicFile, 'utf8');
  if (txt.includes(`| \`${t.id}\` |`)) return null;
  const lines = txt.split('\n');
  const head = lines.findIndex(l => /^##\s+Tasks\s*$/.test(l.trim()));
  if (head < 0) return 'the sheet has no "## Tasks" section';
  let last = -1;
  for (let i = head + 1; i < lines.length; i += 1) {
    if (/^##\s/.test(lines[i])) break;
    if (/^\s*\|/.test(lines[i])) last = i;
  }
  if (last < 0) return 'the "## Tasks" section holds no table';
  lines.splice(last + 1, 0, `| \`${t.id}\` | ${t.title} | ${t.work} | ${t.eye} | ${t.owner} |`);
  fs.writeFileSync(epicFile, lines.join('\n'));
  return null;
}

/* What closes this task, written from its `eye`.
 * 🔑 The rule lives in `sprints/sprints.md`, and the scaffold states it here so
 * nobody has to remember it: a task with an eye never closes on a green test. */
function doneWhenFor(eye) {
  const machine = '- `cargo test --workspace` is green, and clippy reports nothing.';
  if (eye === 'NONE') return [machine, '- Name the test that goes RED without this task.'].join('\n');
  const artifact = eye === 'GLANCE'
    ? '- **Artifact checked: one frame.** Name which frame, and where it is written.'
    : '- **Artifact checked: the running window, or an exported file.** Name which.';
  return [
    artifact,
    '- The user looks at it and writes a verdict. Copy their words, never invent them.',
    machine,
  ].join('\n');
}

function newTask(s, opt) {
  if (!opt.title) { console.error('error: a task needs a title. Use --title "..."'); process.exit(1); }
  if (!opt.epic) { console.error('error: a task needs an epic. Use --epic EP-NN'); process.exit(1); }
  const epic = s.flatMap(x => x.epics).find(e => e.id === opt.epic || e.dir === opt.epic);
  if (!epic) { console.error(`error: no epic with id ${opt.epic}. Run "sprint board" to see them.`); process.exit(1); }

  const work = oneOf('work', opt.work, WORK, 'M');
  const eye = oneOf('eye', opt.eye, EYE, 'NONE');
  const owner = oneOf('owner', opt.owner, OWNER, 'agent').toLowerCase();
  const id = nextTaskId(s, epic);
  if (!id) { console.error(`error: the block of ${epic.id} is full. Open a new epic.`); process.exit(1); }

  const after = String(opt.after || '').split(',').map(x => x.trim()).filter(Boolean);
  for (const b of after)
    if (!find(s, b)) { console.error(`error: --after names ${b}, and no task has that id.`); process.exit(1); }

  const slug = opt.slug ? slugOf(opt.slug, 8) : slugOf(opt.title);
  const dir = path.join(epic.path, 'todo');
  for (const st of STATES) fs.mkdirSync(path.join(epic.path, st), { recursive: true });
  const file = path.join(dir, `${id}-${slug}.md`);
  if (fs.existsSync(file)) { console.error(`error: ${file} already exists.`); process.exit(1); }

  const fm = [
    '---',
    `id: ${id}`,
    `title: ${opt.title}`,
    `epic: ${epic.id}`,
    `work: ${work}`,
    `eye: ${eye}`,
    `owner: ${owner}`,
    ...(after.length ? ['blocked-by:', ...after.map(b => `  - ${b}`)] : []),
    ...(opt.decision ? [`needs-decision: ${opt.decision}`] : []),
    '---',
  ].join('\n');

  const body = `
# ${id} — ${opt.title}

## Why

${TEMPLATE_MARK}
State the gap or the defect in one paragraph. Give the number or the date that
proves it. Do not write what to build here.

## What to do

${TEMPLATE_MARK}
1. One step per line. Name the file each step touches.

## Done when

${TEMPLATE_MARK}
${doneWhenFor(eye)}

## Not covered

${TEMPLATE_MARK}
- Name what this task does NOT do, and which task or decision owns it.
`;
  fs.writeFileSync(file, `${fm}\n${body}`);
  try { execFileSync('git', ['add', file], { cwd: ROOT, stdio: 'pipe' }); } catch { /* not a repo */ }

  const why = addTaskRow(epic.file, { id, title: opt.title, work, eye, owner });
  console.log(`\n  ${C.g}${id}${C.x} — ${opt.title}`);
  console.log(`  ${C.d}${epic.id} · work ${work} · eye ${eye} · owner ${owner}${C.x}`);
  if (after.length) console.log(`  ${C.d}after ${after.join(', ')}${C.x}`);
  if (opt.decision) console.log(`  ${C.y}waits decision ${opt.decision}${C.x}`);
  console.log(`  ${C.d}${path.relative(ROOT, file)}${C.x}`);
  console.log(`  ${why ? `${C.y}the epic sheet was not updated: ${why}${C.x}` : `${C.d}the epic sheet took its row${C.x}`}`);
  if (eye !== 'NONE') console.log(`  ${C.y}note: eye ${eye}. It cannot close without a human verdict.${C.x}`);
  console.log(`\n  ${C.b}It is a SCAFFOLD, not a task.${C.x} Four sections still carry a TEMPLATE marker,`);
  console.log(`  and ${C.b}check${C.x} warns until you replace them.\n`);
}

function newEpic(s, opt) {
  if (!opt.title) { console.error('error: an epic needs a title. Use --title "..."'); process.exit(1); }
  const sprint = opt.sprint
    ? s.find(x => x.id === opt.sprint || x.dir === opt.sprint)
    : s.find(x => x.status === 'active') || s[s.length - 1];
  if (!sprint) { console.error(`error: no sprint ${opt.sprint || 'is active'}. Run "sprint new sprint" first.`); process.exit(1); }

  const work = oneOf('work', opt.work, WORK, 'M');
  const eye = oneOf('eye', opt.eye, EYE, 'RUN');
  const used = new Set(s.flatMap(x => x.epics).map(e => numOf(e.id)));
  const n = nextFree(used, 2);
  if (!n) { console.error('error: every epic number is taken.'); process.exit(1); }
  const id = `EP-${n}`;
  const dir = path.join(sprint.path, `epic-${n}-${slugOf(opt.title)}`);
  if (fs.existsSync(dir)) { console.error(`error: ${dir} already exists.`); process.exit(1); }
  for (const st of STATES) fs.mkdirSync(path.join(dir, st), { recursive: true });

  const file = path.join(dir, `${path.basename(dir)}.md`);
  fs.writeFileSync(file, `---
id: ${id}
title: ${opt.title}
sprint: ${sprint.dir}
work: ${work}
eye: ${eye}
---

# ${id} — ${String(opt.title).toUpperCase()}

> ${TEMPLATE_MARK} One line that says what changes for the user.

## Goal

${TEMPLATE_MARK}
State the outcome, not the steps.

## Technical sheet

| item | value |
|---|---|
| crates touched | ${TEMPLATE_MARK} |
| already exists | |
| missing | |

## Tasks

| id | title | work | eye | owner |
|---|---|---|---|---|

## Board

Run \`node tools/sprint.mjs list --epic ${id}\`.

## Verdicts

The user speaks. The agent copies the words and never invents them.

## Out of scope

${TEMPLATE_MARK}
- Name what this epic does NOT do.
`);
  try { execFileSync('git', ['add', file], { cwd: ROOT, stdio: 'pipe' }); } catch { /* not a repo */ }
  console.log(`\n  ${C.g}${id}${C.x} — ${opt.title}`);
  console.log(`  ${C.d}${sprint.id} · work ${work} · eye ${eye}${C.x}`);
  console.log(`  ${C.d}${path.relative(ROOT, file)}${C.x}`);
  console.log(`  ${C.d}todo/, in-progress/ and done/ are ready${C.x}`);
  console.log(`\n  Add its first task: node tools/sprint.mjs new task --epic ${id} --title "..."\n`);
}

function newSprint(s, opt) {
  if (!opt.title) { console.error('error: a sprint needs a title. Use --title "..."'); process.exit(1); }
  const used = new Set(s.map(x => numOf(x.dir)));
  const n = nextFree(used, 3);
  if (!n) { console.error('error: every sprint number is taken.'); process.exit(1); }
  const dir = path.join(SPRINTS, `sprint-${n}`);
  if (fs.existsSync(dir)) { console.error(`error: ${dir} already exists.`); process.exit(1); }
  fs.mkdirSync(dir, { recursive: true });
  const file = path.join(dir, `sprint-${n}.md`);
  fs.writeFileSync(file, `---
id: sprint-${n}
title: ${opt.title}
status: planned
---

# sprint-${n} — ${String(opt.title).toUpperCase()}

## Objective

${opt.goal ? opt.goal : `${TEMPLATE_MARK}\nOne sentence. Name the artifact the user holds at the end.`}

## Why these and not others

${TEMPLATE_MARK}

## Epics

${TEMPLATE_MARK}
| id | title | work | eye |
|---|---|---|---|

## Out of scope

${TEMPLATE_MARK}
- Name what waits for a later sprint, and why.
`);
  try { execFileSync('git', ['add', file], { cwd: ROOT, stdio: 'pipe' }); } catch { /* not a repo */ }
  console.log(`\n  ${C.g}sprint-${n}${C.x} — ${opt.title} ${C.d}[planned]${C.x}`);
  console.log(`  ${C.d}${path.relative(ROOT, file)}${C.x}`);
  console.log(`\n  ${C.y}It is PLANNED, not active.${C.x} Set "status: active" when work starts.`);
  console.log(`  Add its first epic: node tools/sprint.mjs new epic --sprint sprint-${n} --title "..."\n`);
}

function create(s, kind, opt) {
  switch (kind) {
    case 'task': newTask(s, opt); break;
    case 'epic': newEpic(s, opt); break;
    case 'sprint': newSprint(s, opt); break;
    default:
      console.error(`error: "new ${kind || ''}" is not a kind. Use task, epic or sprint.`);
      console.error('  node tools/sprint.mjs new task --epic EP-07 --title "Close the window fast"');
      process.exit(1);
  }
}

/* ---------- check ---------- */

function check(s) {
  const errs = [], warns = [];
  const seen = new Map();
  if (!s.length) errs.push('no sprint folder found under sprints/');
  for (const sp of s) {
    if (!fs.existsSync(sp.file)) errs.push(`${sp.dir}: the sprint sheet ${sp.dir}.md is missing`);
    if (!sp.epics.length) warns.push(`${sp.dir}: the sprint has no epic`);
    for (const e of sp.epics) {
      if (!fs.existsSync(e.file)) errs.push(`${e.dir}: the epic sheet ${e.dir}.md is missing`);
      for (const st of STATES)
        if (!fs.existsSync(path.join(e.path, st))) warns.push(`${e.dir}: the folder ${st}/ is missing`);
      for (const t of e.tasks) {
        if (seen.has(t.id)) errs.push(`${t.id}: the id is used twice (${seen.get(t.id)} and ${t.file})`);
        seen.set(t.id, t.file);
        if (!WORK.includes(t.work)) errs.push(`${t.id}: work is "${t.work}". Use one of ${WORK.join(', ')}.`);
        if (!EYE.includes(t.eye)) errs.push(`${t.id}: eye is "${t.eye}". Use one of ${EYE.join(', ')}.`);
        if (!OWNER.includes(t.owner)) errs.push(`${t.id}: owner is "${t.owner}". Use one of ${OWNER.join(', ')}.`);
        if (!/^TASK-\d{4}$/.test(t.id)) errs.push(`${t.id}: the id must match TASK-NNNN.`);
        if (!path.basename(t.file).startsWith(`${t.id}-`))
          warns.push(`${t.id}: the file name does not start with the id`);
        const body = fs.readFileSync(t.file, 'utf8');
        for (const sec of ['## Why', '## What to do', '## Done when', '## Not covered'])
          if (!body.includes(sec)) errs.push(`${t.id}: the section "${sec}" is missing`);
        /* 🔴 A scaffold has all four sections and says nothing. The board counts
         * it like any other task, so it must not read as a written one. */
        const marks = body.split(TEMPLATE_MARK).length - 1;
        if (marks) warns.push(`${t.id}: ${marks} section(s) still carry the TEMPLATE marker. It is a scaffold, not a task.`);
      }
    }
  }
  for (const t of all(s))
    for (const b of t.blockedBy) {
      if (!find(s, b)) errs.push(`${t.id}: blocked-by names ${b}, and no task has that id`);
      else if (t.state === 'done' && find(s, b).state !== 'done')
        errs.push(`${t.id} is done, and its blocker ${b} is not`);
    }
  const wip = all(s).filter(t => t.state === 'in-progress');
  if (wip.length > 3) warns.push(`${wip.length} tasks are in progress at once. Finish work before you start more.`);
  for (const w of warns) console.log(`  ${C.y}warn${C.x}  ${w}`);
  for (const e of errs) console.log(`  ${C.r}error${C.x} ${e}`);
  if (errs.length) { console.log(`\n  ${C.r}RED${C.x} — ${errs.length} error(s), ${warns.length} warning(s)\n`); process.exit(1); }
  console.log(`\n  ${C.g}GREEN${C.x} — ${all(s).length} tasks, 0 errors, ${warns.length} warning(s)`);
  console.log(`  ${C.d}out of scope: this checks the SHAPE of the tree. It never checks that a task is correct,`);
  console.log(`  that a size is honest, or that a done task works. A human closes a task, not this tool.${C.x}\n`);
}

/* ---------- usage ---------- */

function usage(code) {
  console.log(`
  ${C.b}SPRINT BOARD${C.x} ${C.d}— the state is the folder tree. This tool stores nothing.${C.x}

  ${C.b}read${C.x}
    board                     the whole picture (default)
    list [--epic EP-NN]       one line per task
    next                      the first task you can start now
    eye                       what waits on your eye, and when you last looked
    show <id>                 print one task file
    check                     validate the tree; exit 1 on any error

  ${C.b}move${C.x} ${C.d}— never rename a task file by hand${C.x}
    start <id>                todo -> in-progress
    done <id>                 in-progress -> done
    back <id>                 in-progress -> todo

  ${C.b}create${C.x} ${C.d}— the id is computed, never typed${C.x}
    new task   --epic EP-NN --title "..." [--work M] [--eye NONE]
               [--owner agent] [--after TASK-NNNN,...] [--decision D5] [--slug ...]
    new epic   [--sprint sprint-NNN] --title "..." [--work M] [--eye RUN]
    new sprint --title "..." [--goal "..."]

  ${C.b}sizes${C.x}
    work   ${WORK.join(', ')}          what the agent spends
    eye    ${EYE.join(', ')}     what YOU spend. NONE means a test can close it
    owner  ${OWNER.join(', ')}            who does the work

  ${C.b}flags${C.x}
    --json                    machine readable, on every read command

  ${C.d}A scaffold lands with a TEMPLATE marker in every section, and check warns
  until you replace them. An empty task that reads as written is worse than
  no task at all: the board counts it either way.${C.x}
`);
  process.exit(code);
}

/* ---------- main ---------- */

const argv = process.argv.slice(2);
const opt = { json: argv.includes('--json') };
/* Every flag takes a value, so the filter below can drop the pair. `--json` is
 * the only bare one, and it is read above. */
const FLAGS = ['sprint', 'epic', 'state', 'title', 'slug', 'work', 'eye', 'owner',
  'after', 'decision', 'goal'];
for (const k of FLAGS) {
  const i = argv.indexOf(`--${k}`);
  if (i >= 0) opt[k] = argv[i + 1];
}
const args = argv.filter((a, i) => !a.startsWith('--') && !argv[i - 1]?.startsWith('--'));
const cmd = args[0] || 'board';
const s = scan();

if (opt.json && !['start', 'done', 'back', 'new'].includes(cmd)) {
  const out = cmd === 'next' ? (all(s).filter(t => ready(t, s) && t.owner === 'agent')[0] || null)
    : cmd === 'show' ? find(s, args[1])
    : cmd === 'list' ? filtered(s, opt)
    : cmd === 'eye' ? {
        waiting: all(s).filter(t => t.eye !== 'NONE' && t.state === 'in-progress'),
        planned: all(s).filter(t => t.eye !== 'NONE' && t.state === 'todo'),
      }
    : s.map(sp => ({ ...sp, epics: sp.epics.map(e => ({ ...e })) }));
  console.log(JSON.stringify(out, (k, v) => (k === '_raw' || k === '_body' ? undefined : v), 2));
  process.exit(0);
}

switch (cmd) {
  case 'board': board(s); break;
  case 'list': {
    const t = filtered(s, opt);
    if (!t.length) { console.log('  no task matches the filter'); break; }
    console.log('');
    for (const x of t) console.log(line(x, s));
    console.log('');
    break;
  }
  case 'next': {
    /* a deadline outranks the epic order, and a task the agent cannot do is not "next" */
    const rank = t => (t.due ? 0 : 1);
    const n = all(s).filter(t => ready(t, s) && t.owner === 'agent').sort((a, b) => rank(a) - rank(b));
    const yours = all(s).filter(t => ready(t, s) && t.owner === 'user');
    if (yours.length) {
      console.log(`\n  ${C.y}${yours.length} task(s) wait on YOU, and nobody else can do them:${C.x}`);
      for (const t of yours) console.log(`    ${t.id} — ${t.title}${t.due ? ` ${C.r}(due ${t.due})${C.x}` : ''}`);
    }
    if (!n.length) {
      console.log(`\n  ${C.y}Nothing is ready.${C.x}`);
      const w = all(s).filter(t => t.decision && t.state !== 'done');
      if (w.length) console.log(`  ${w.length} task(s) wait a decision: ${[...new Set(w.map(t => t.decision))].join(', ')}\n`);
      break;
    }
    const t = n[0];
    console.log(`\n  ${C.b}${t.id}${C.x} — ${t.title}`);
    console.log(`  ${C.d}${t.epic} · work ${t.work} · eye ${t.eye}${C.x}`);
    console.log(`  ${C.d}${path.relative(ROOT, t.file)}${C.x}`);
    console.log(`\n  To start it, run: node tools/sprint.mjs start ${t.id}\n`);
    break;
  }
  case 'eye': eyeQueue(s); break;
  case 'show': {
    const t = find(s, args[1]);
    if (!t) { console.error(`error: no task with id ${args[1]}.`); process.exit(1); }
    console.log(`\n${t._raw ?? fs.readFileSync(t.file, 'utf8')}`);
    break;
  }
  case 'start': move(s, args[1], 'in-progress'); break;
  case 'done': move(s, args[1], 'done'); break;
  case 'back': move(s, args[1], 'todo'); break;
  case 'new': create(s, args[1], opt); break;
  case 'check': check(s); break;
  case 'help': usage(0); break;
  default:
    console.log(`unknown command: ${cmd}`);
    usage(1);
}
