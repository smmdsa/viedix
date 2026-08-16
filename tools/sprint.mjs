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
 *   check            validate the tree; exit 1 on any error
 *
 * Flags: --json · --sprint <id> · --epic <id> · --state <name>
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

/* ---------- main ---------- */

const argv = process.argv.slice(2);
const opt = { json: argv.includes('--json') };
for (const k of ['sprint', 'epic', 'state']) {
  const i = argv.indexOf(`--${k}`);
  if (i >= 0) opt[k] = argv[i + 1];
}
const args = argv.filter((a, i) => !a.startsWith('--') && !argv[i - 1]?.startsWith('--'));
const cmd = args[0] || 'board';
const s = scan();

if (opt.json && !['start', 'done', 'back'].includes(cmd)) {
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
  case 'check': check(s); break;
  default:
    console.log(`unknown command: ${cmd}`);
    console.log('use: board | list | next | eye | show <id> | start <id> | done <id> | back <id> | check');
    process.exit(1);
}
