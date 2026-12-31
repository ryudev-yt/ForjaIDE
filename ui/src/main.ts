import '@fontsource-variable/jetbrains-mono/wght.css';
import './style.css';
import { monaco } from './monaco';
import { langOf, registerLanguages } from './lang';
import { connect, on, pick, rpc, shown, startArg } from './rpc';
import { base, h, icon, type Kid } from './dom';
import { dispatcher, keysText, rejected, stroke, type Keys } from './keys';

type Pos = { path: string; line: number; col: number };
type Diag = { severity: 'error' | 'warning' | 'info'; path: string; line: number; col?: number; code: string; message: string; hint?: string; fix?: any; source: string; kind?: string };
type Edit = { path: string; line: number; insert?: string; replace?: string };
interface Doc { path: string; model: monaco.editor.ITextModel; saved: number; enc: string; readonly: boolean; module: string; include: string; view?: monaco.editor.ICodeEditorViewState | null }

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const docs = new Map<string, Doc>();      // todo lo cargado, incluidas las vistas previas de Peek
let tabs: string[] = [];
let active: string | null = null;
let project: any = null;
let settings: any = {};
let editor: monaco.editor.IStandaloneCodeEditor;
let building = false;
let buildDiags: Diag[] = [];
const lintDiags = new Map<string, Diag[]>();
const back: Pos[] = [], fwd: Pos[] = [];

// ---------- avisos breves ----------
function toast(msg: string, kind: 'info' | 'error' = 'info') {
  const t = h('div', { class: `toast ${kind}`, role: 'status' }, msg);
  $('#toasts').append(t);
  setTimeout(() => t.remove(), kind === 'error' ? 6500 : 3000);
}
const guard = (p: Promise<any>) => p.catch(e => { toast(String(e?.message ?? e), 'error'); });

function modal(title: string, body: Kid[], actions: { label: string; primary?: boolean; run: () => any }[]): () => void {
  const prev = document.activeElement as HTMLElement | null;
  const close = () => { w.remove(); prev?.focus?.(); };
  const w = h('div', { class: 'scrim', onmousedown: (e: Event) => { if (e.target === w) close(); }, onkeydown: (e: KeyboardEvent) => { if (e.key === 'Escape') close(); e.stopPropagation(); } },
    h('div', { class: 'modal', role: 'dialog', 'aria-label': title }, h('h2', {}, title), ...body,
      h('div', { class: 'actions' }, ...actions.map(a => h('button', { class: a.primary ? 'btn primary' : 'btn', onclick: async () => { if ((await a.run()) !== false) close(); } }, a.label)))));
  document.body.append(w);
  (w.querySelector('input,button.primary') as HTMLElement)?.focus();
  return close;
}

// ---------- documentos ----------
const uriPath = new Map<string, string>();
const pathOf = (m: monaco.editor.ITextModel) => uriPath.get(m.uri.toString()) ?? '';
async function ensure(path: string): Promise<Doc> {
  const d = docs.get(path);
  if (d) return d;
  const r = await rpc('read', { path });
  const again = docs.get(path);
  if (again) return again;
  const uri = monaco.Uri.file(path);
  const model = monaco.editor.getModel(uri) ?? monaco.editor.createModel(r.text, langOf(path), uri);
  uriPath.set(uri.toString(), path);
  const doc: Doc = { path, model, saved: model.getAlternativeVersionId(), enc: r.enc, readonly: r.readonly, module: r.module, include: r.include };
  docs.set(path, doc);
  model.onDidChangeContent(() => { renderTabs(); if (path === active) later('analyze', 350, () => analyze(path)); });
  return doc;
}
const dirty = (d: Doc) => !d.readonly && d.model.getAlternativeVersionId() !== d.saved;

const timers = new Map<string, number>();
function later(k: string, ms: number, f: () => void) { clearTimeout(timers.get(k)); timers.set(k, setTimeout(f, ms) as any); }

function here(): Pos | null {
  const p = editor?.getPosition();
  return active && p ? { path: active, line: p.lineNumber, col: p.column } : null;
}
async function open(path: string, line = 0, col = 1, opt: { history?: boolean; focus?: boolean } = {}) {
  const from = here();
  const d = await ensure(path);
  if (from && opt.history !== false && (from.path !== path || Math.abs(from.line - line) > 8)) { back.push(from); fwd.length = 0; if (back.length > 200) back.shift(); }
  if (active && docs.has(active)) docs.get(active)!.view = editor.saveViewState();
  if (!tabs.includes(path)) tabs.splice(active ? tabs.indexOf(active) + 1 : tabs.length, 0, path);
  const changed = active !== path;
  active = path;
  $('#empty').hidden = true;
  $('#editor').hidden = false;
  editor.setModel(d.model);
  editor.updateOptions({ readOnly: d.readonly, readOnlyMessage: { value: 'Código del motor: solo lectura.' } });
  if (line > 0) {
    editor.setPosition({ lineNumber: line, column: col || 1 });
    editor.revealLineInCenterIfOutsideViewport(line, 1);
  } else if (changed && d.view) editor.restoreViewState(d.view);
  if (opt.focus !== false) editor.focus();
  renderTabs(); crumbs(); markers(); selectInTree(path); persist();
  if (changed) analyze(path);
}
function persist() {
  if (project) localStorage.setItem('tabs:' + project.uproject, JSON.stringify({ tabs: tabs.slice(0, 30), active }));
}
async function closeTab(path: string, force = false): Promise<boolean> {
  const d = docs.get(path)!;
  if (!force && d && dirty(d)) {
    const r = await askSave([d]);
    if (!r) return false;
  }
  const i = tabs.indexOf(path);
  tabs = tabs.filter(t => t !== path);
  if (active === path) {
    active = null;
    const n = tabs[Math.min(i, tabs.length - 1)];
    if (n) await open(n, 0, 1, { history: false });
    else { editor.setModel(null); $('#editor').hidden = true; $('#empty').hidden = false; crumbs(); outline([]); }
  }
  if (d) { uriPath.delete(d.model.uri.toString()); d.model.dispose(); docs.delete(path); lintDiags.delete(path); }
  renderTabs(); renderProblems(); persist();
  return true;
}
/** Pregunta qué hacer con lo no guardado. false = cancelar. */
function askSave(list: Doc[]): Promise<boolean> {
  return new Promise(res => {
    let done = false;
    const end = (v: boolean) => { done = true; res(v); };
    modal('¿Guardar los cambios?', [h('p', {}, list.length === 1 ? `${base(list[0].path)} tiene cambios sin guardar.` : `${list.length} archivos tienen cambios sin guardar.`)], [
      { label: 'Cancelar', run: () => end(false) },
      { label: 'Descartar', run: () => end(true) },
      { label: 'Guardar', primary: true, run: async () => { for (const d of list) if (!(await save(d.path))) { end(false); return; } end(true); } },
    ]);
    const w = document.querySelector('.scrim:last-of-type')!;
    new MutationObserver((_, o) => { if (!w.isConnected) { o.disconnect(); if (!done) res(false); } }).observe(document.body, { childList: true });
  });
}
async function save(path = active, check = false): Promise<boolean> {
  const d = path && docs.get(path);
  if (!d || d.readonly) return false;
  const v = d.model.getAlternativeVersionId();
  try { await rpc('write', { path, text: d.model.getValue(), enc: d.enc }); } catch (e) { toast(String(e), 'error'); return false; }
  d.saved = v;
  renderTabs();
  if (check && settings.check_on_save !== false && project?.engine && /\.cpp$/.test(path!) && !building) guard(checkFile(path!));
  return true;
}
async function saveAll() {
  for (const d of docs.values()) if (dirty(d) && !(await save(d.path))) return false;
  return true;
}
async function applyEdits(edits: Edit[]) {
  const byFile = Map.groupBy(edits, e => e.path);
  for (const [p, es] of byFile) {
    const d = await ensure(p);
    if (d.readonly) throw 'Ese archivo es del motor y está en modo lectura';
    d.model.pushStackElement();
    d.model.pushEditOperations([], es.map(e => {
      const n = d.model.getLineCount();
      if (e.replace !== undefined) return { range: new monaco.Range(e.line, 1, e.line, d.model.getLineMaxColumn(e.line)), text: e.replace };
      const line = Math.min(e.line, n + 1);
      return line > n ? { range: new monaco.Range(n, d.model.getLineMaxColumn(n), n, d.model.getLineMaxColumn(n)), text: (d.model.getLineLength(n) ? '\n' : '') + e.insert } : { range: new monaco.Range(line, 1, line, 1), text: e.insert! };
    }), () => null);
    if (p !== active) await save(p);
  }
}

// ---------- pestañas, ruta y estructura ----------
function renderTabs() {
  $('#tabs').replaceChildren(...tabs.map(p => {
    const d = docs.get(p)!;
    const t = h('div', { class: `tab ${p === active ? 'on' : ''} ${d && dirty(d) ? 'dirty' : ''}`, role: 'tab', 'aria-selected': p === active, title: p, onmousedown: (e: MouseEvent) => { if (e.button === 1) { e.preventDefault(); closeTab(p); } else if (e.button === 0 && !(e.target as Element).closest('button')) open(p); } },
      d?.readonly && icon('lock', 'dim'), h('span', { class: extClass(p) }, base(p)), h('button', { class: 'x', 'aria-label': `Cerrar ${base(p)}`, onclick: () => closeTab(p) }, icon('close')));
    if (p === active) queueMicrotask(() => t.scrollIntoView({ block: 'nearest', inline: 'nearest' }));
    return t;
  }));
}
const extClass = (p: string) => /\.(h|hpp|inl)$/.test(p) ? 'hdr' : /\.(cpp|c|cc)$/.test(p) ? 'src' : 'other';

let syms: any[] = [];
function crumbs() {
  const d = active && docs.get(active);
  const el = $('#crumbs');
  if (!d) { el.replaceChildren(); return; }
  const line = editor.getPosition()?.lineNumber ?? 1;
  const inside = syms.filter(s => s.line <= line && line <= s.end && ['class', 'struct', 'enum', 'function', 'method'].includes(s.kind));
  const parts: Kid[] = [];
  const sep = () => icon('chevron', 'sep');
  if (d.module) parts.push(h('span', { class: 'mod', title: 'Módulo' }, d.module), sep());
  parts.push(h('span', { title: d.path }, d.include || base(d.path)));
  const s = inside.at(-1);
  if (s) parts.push(sep(), h('button', { onclick: () => open(d.path, s.line, s.col) }, s.cont && s.kind === 'method' ? `${s.cont}::${s.name}` : s.name));
  parts.push(h('span', { class: 'grow' }));
  if (d.readonly) parts.push(h('span', { class: 'ro' }, icon('lock'), 'Motor, solo lectura'));
  if (extClass(d.path) !== 'other') parts.push(h('button', { id: 'swap', title: keysText(keysOf('swap')), onclick: swap }, icon('swap'), extClass(d.path) === 'hdr' ? 'Ir al .cpp' : 'Ir al .h'));
  el.replaceChildren(...parts.filter(Boolean) as Node[]);
}
async function analyze(path: string) {
  const d = docs.get(path);
  if (!d || d.model.getLanguageId() !== 'uecpp') { syms = []; outline([]); crumbs(); return; }
  const text = d.model.getValue(), v = d.model.getVersionId();
  const [o, l] = await Promise.all([rpc('outline', { path, text }), d.readonly ? [] : rpc('lint', { path, text })]);
  if (d.model.isDisposed() || d.model.getVersionId() !== v) return;
  lintDiags.set(path, l);
  if (path === active) { syms = o; outline(o); crumbs(); }
  markers(); renderProblems();
}
function outline(list: any[]) {
  const el = $('#outline');
  const show = list.filter(s => !['macro', 'namespace'].includes(s.kind));
  if (!show.length) { el.replaceChildren(h('p', { class: 'hint' }, 'Aquí verás las clases, funciones y propiedades del archivo abierto.')); return; }
  const classes = new Set(show.filter(s => ['class', 'struct', 'enum'].includes(s.kind)).map(s => s.name));
  el.replaceChildren(...show.map(s => h('button', { class: `row sym ${s.cont && classes.has(s.cont) ? 'in' : ''}`, onclick: () => open(active!, s.line, s.col) }, kind(s.kind), h('span', { class: 'nm' }, s.cont && !classes.has(s.cont) && s.kind === 'method' ? `${s.cont}::${s.name}` : s.name), s.ue && h('span', { class: 'ue', title: 'Reflejado por Unreal' }, 'U'), h('span', { class: 'ty' }, ['class', 'struct'].includes(s.kind) ? s.ty.split('|')[0] : ['enum', 'enumerator', 'delegate'].includes(s.kind) ? '' : s.ty))));
}
const KN: Record<string, string> = { class: 'C', struct: 'S', enum: 'E', enumerator: 'e', function: 'ƒ', method: 'ƒ', field: 'p', variable: 'v', macro: '#', typedef: 'T', delegate: 'D', namespace: 'N', file: '' };
const kind = (k: string) => k === 'file' ? icon('file', 'k') : h('span', { class: `k k-${k}`, 'aria-hidden': 'true' }, KN[k] ?? '?');

// ---------- árbol ----------
type Node_ = { name: string; path: string; kids?: Map<string, Node_> };
const openDirs = new Set<string>();
let treeRoot: Node_;
async function loadTree() {
  const files: string[] = await rpc('tree');
  treeRoot = { name: project.name, path: project.dir, kids: new Map() };
  for (const f of files) {
    const seg = f.slice(project.dir.length + 1).split('/');
    let n = treeRoot;
    seg.forEach((s, i) => {
      if (!n.kids!.has(s)) n.kids!.set(s, { name: s, path: n.path + '/' + s, kids: i < seg.length - 1 ? new Map() : undefined });
      n = n.kids!.get(s)!;
    });
  }
  if (!openDirs.size) { openDirs.add(project.dir + '/Source'); openDirs.add(`${project.dir}/Source/${project.name}`); }
  renderTree();
}
function renderTree() {
  const rows: Node[] = [];
  const go = (n: Node_, depth: number) => {
    const kids = [...n.kids!.values()].sort((a, b) => +!!b.kids - +!!a.kids || a.name.localeCompare(b.name));
    for (const k of kids) {
      const pad = `padding-left:${10 + depth * 14}px`;
      if (k.kids) {
        // carpetas con un único hijo carpeta: una sola fila
        let label = k.name, t = k;
        while (t.kids!.size === 1 && [...t.kids!.values()][0].kids) { t = [...t.kids!.values()][0]; label += '/' + t.name; }
        const o = openDirs.has(t.path);
        rows.push(h('button', { class: `row dir ${o ? 'open' : ''}`, style: pad, 'aria-expanded': o, onclick: () => { o ? openDirs.delete(t.path) : openDirs.add(t.path); renderTree(); } }, icon('chevron', 'tw'), h('span', { class: 'nm' }, label)));
        if (o) go(t, depth + 1);
      } else rows.push(h('button', { class: `row file ${k.path === active ? 'on' : ''}`, style: pad, 'data-p': k.path, title: k.path, onclick: () => guard(open(k.path)) }, h('span', { class: `dot ${extClass(k.path)}` }), h('span', { class: 'nm' }, k.name)));
    }
  };
  go(treeRoot, 0);
  $('#tree').replaceChildren(...rows);
}
function selectInTree(p: string) {
  if (!treeRoot || !p.startsWith(project.dir + '/')) { document.querySelector('#tree .on')?.classList.remove('on'); return; }
  let d = p.slice(0, p.lastIndexOf('/')), add = false;
  while (d.length > project.dir.length) { if (!openDirs.has(d)) { openDirs.add(d); add = true; } d = d.slice(0, d.lastIndexOf('/')); }
  if (add) renderTree();
  document.querySelector('#tree .on')?.classList.remove('on');
  const r = document.querySelector(`#tree [data-p="${CSS.escape(p)}"]`);
  r?.classList.add('on');
  r?.scrollIntoView({ block: 'nearest' });
}

// ---------- paleta ----------
async function palette(mode: 'all' | 'symbols' = 'all', q = '') {
  document.querySelector('.scrim.pal')?.remove();
  let items: any[] = [], sel = 0, seq = 0;
  const input = h('input', { type: 'text', placeholder: mode === 'symbols' ? 'Clase, función o propiedad del proyecto y del motor' : 'Archivo, clase o función del proyecto y del motor', 'aria-label': 'Buscar', spellcheck: 'false', value: q });
  const list = h('div', { class: 'list', role: 'listbox' });
  const close = () => { w.remove(); editor.focus(); };
  const go = (i: any) => { close(); if (i) guard(open(i.path, i.line, i.col)); };
  const draw = () => {
    list.replaceChildren(...items.map((it, i) => h('div', { class: `row ${i === sel ? 'on' : ''}`, role: 'option', 'aria-selected': i === sel, onmousedown: (e: Event) => { e.preventDefault(); go(it); } }, kind(it.kind), h('span', { class: 'nm' }, it.cont && it.cont !== it.name ? h('span', { class: 'dim' }, it.cont + '::') : '', it.name), h('span', { class: 'ty' }, it.kind === 'file' ? it.path.replace(project.dir + '/', '').replace(project.engine + '/', '') : base(it.path)), h('span', { class: `tag ${it.engine ? '' : 'mine'}` }, it.engine ? 'Motor' : 'Proyecto'))));
    if (!items.length) list.append(h('p', { class: 'hint' }, input.value.trim().length < 2 ? 'Escribe al menos dos letras.' : 'Sin resultados.'));
    list.children[sel]?.scrollIntoView({ block: 'nearest' });
  };
  const run = async () => {
    const s = ++seq, v = input.value.trim();
    const r = v.length < 2 && mode === 'symbols' ? [] : v ? await rpc('search', { q: v, mode }) : tabs.map(p => ({ name: base(p), path: p, line: 0, kind: 'file', engine: docs.get(p)?.readonly }));
    if (s === seq) { items = r; sel = 0; draw(); }
  };
  input.addEventListener('input', run);
  input.addEventListener('keydown', e => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); sel = items.length ? (sel + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length : 0; draw(); }
    else if (e.key === 'Enter') { e.preventDefault(); go(items[sel]); }
    else if (e.key === 'Escape') close();
    if (!e.ctrlKey) e.stopPropagation();
  });
  const w = h('div', { class: 'scrim pal', onmousedown: (e: Event) => { if (e.target === w) close(); } }, h('div', { class: 'palette' }, h('div', { class: 'qi' }, icon('search'), input), list));
  document.body.append(w);
  input.focus(); input.select();
  run();
}

// ---------- buscar en archivos ----------
async function grep() {
  const q = $<HTMLInputElement>('#gq').value;
  const flag = (id: string) => $(id).classList.contains('on');
  const el = $('#gres');
  if (q.length < 2) { el.replaceChildren(); return; }
  el.replaceChildren(h('p', { class: 'hint' }, 'Buscando…'));
  const r = await rpc('grep', { q, case: flag('#gcase'), word: flag('#gword'), regex: flag('#gre'), engine: flag('#geng') });
  if (q === $<HTMLInputElement>('#gq').value) hits(el, r);
}
function hits(el: HTMLElement, r: { hits: any[]; more: boolean }) {
  const by = Map.groupBy(r.hits, x => x.path);
  const kids: Node[] = [h('p', { class: 'hint' }, r.hits.length ? `${r.hits.length}${r.more ? '+' : ''} resultados en ${by.size} archivos` : 'Sin resultados.')];
  for (const [p, hs] of [...by].slice(0, 400)) {
    kids.push(h('div', { class: 'gf', title: p }, h('span', { class: `dot ${extClass(p)}` }), base(p), h('span', { class: 'dim' }, p.replace(project.dir + '/', '').replace(project.engine + '/', '').split('/').slice(0, -1).join('/'))));
    for (const x of hs) {
      const t: string = x.text, i = x.col - 1, lead = t.length - t.trimStart().length, a = Math.max(lead, i - 60);
      kids.push(h('button', { class: 'row hit', onclick: () => guard(open(x.path, x.line, x.col)) }, h('span', { class: 'ln' }, String(x.line)), h('code', {}, (a > lead ? '…' : '') + t.slice(a, i), h('mark', {}, t.slice(i, i + x.len)), t.slice(i + x.len))));
    }
  }
  el.replaceChildren(...kids);
}
async function references(name?: string) {
  const w = name ?? (editor.getModel()?.getWordAtPosition(editor.getPosition()!)?.word);
  if (!w) return;
  panel('refs');
  $('#p-refs').replaceChildren(h('p', { class: 'hint' }, `Buscando ${w}…`));
  hits($('#p-refs'), await rpc('references', { name: w }));
}

// ---------- problemas ----------
const allDiags = () => [...buildDiags, ...[...lintDiags].filter(([p]) => tabs.includes(p)).flatMap(x => x[1])];
function markers() {
  const sev = { error: monaco.MarkerSeverity.Error, warning: monaco.MarkerSeverity.Warning, info: monaco.MarkerSeverity.Info };
  const by = Map.groupBy(allDiags(), d => d.path.toLowerCase());
  for (const d of docs.values()) {
    const list = by.get(d.path.toLowerCase()) ?? [];
    monaco.editor.setModelMarkers(d.model, 'forja', list.filter(x => x.line >= 1 && x.line <= d.model.getLineCount()).map(x => {
      const named = /['"‘“«](\w+)['"’”»]/.exec(x.message)?.[1], text = d.model.getLineContent(x.line);
      const at = named ? text.search(new RegExp(`\\b${named}\\b`)) : -1;
      const w = at >= 0 ? { startColumn: at + 1, endColumn: at + 1 + named!.length } : x.col ? d.model.getWordAtPosition({ lineNumber: x.line, column: Math.min(x.col, d.model.getLineMaxColumn(x.line)) }) : null;
      return { severity: sev[x.severity], message: x.message + (x.hint ? '\n' + x.hint : ''), source: x.source, code: x.code, startLineNumber: x.line, endLineNumber: x.line, startColumn: w?.startColumn ?? (d.model.getLineFirstNonWhitespaceColumn(x.line) || 1), endColumn: w?.endColumn ?? d.model.getLineMaxColumn(x.line) };
    }));
  }
}
async function applyFix(d: Diag) {
  const edits: Edit[] = d.fix.edits ?? await rpc('fix', { ...d.fix, text: docs.get(d.fix.path)?.model.getValue() });
  await applyEdits(edits);
  buildDiags = buildDiags.filter(x => x !== d);
  markers(); renderProblems();
  toast(edits.map(e => base(e.path)).filter((x, i, a) => a.indexOf(x) === i).join(' y ') + ' actualizado');
}
function renderProblems() {
  const order = { error: 0, warning: 1, info: 2 };
  const ds = allDiags().sort((a, b) => order[a.severity] - order[b.severity]);
  const e = ds.filter(d => d.severity === 'error').length, w = ds.filter(d => d.severity === 'warning').length;
  $('#n-prob').textContent = ds.length ? String(ds.length) : '';
  $('#n-prob').className = `n ${e ? 'bad' : w ? 'warn' : ''}`;
  $('#s-prob').replaceChildren(icon('error', e ? 'bad' : ''), String(e), icon('warning', w ? 'warn' : ''), String(w));
  $('#s-prob').title = `${e} errores, ${w} advertencias`;
  $('#p-prob').replaceChildren(...(ds.length ? ds.slice(0, 500).map(d => h('div', { class: `prob ${d.severity}`, tabindex: '0', role: 'button', onclick: () => d.path && guard(open(d.path, d.line, d.col || 1)), onkeydown: (ev: KeyboardEvent) => { if (ev.key === 'Enter' && ev.target === ev.currentTarget && d.path) guard(open(d.path, d.line, d.col || 1)); } },
    icon(d.severity),
    h('div', { class: 'txt' }, h('div', { class: 'msg' }, d.message), d.hint ? h('div', { class: 'why' }, d.hint) : ''),
    d.fix && h('button', { class: 'btn small', onclick: (ev: Event) => { ev.stopPropagation(); guard(applyFix(d)); } }, d.fix.title),
    h('div', { class: 'loc' }, d.path ? `${base(d.path)}:${d.line}` : 'Enlazado o configuración', h('span', { class: 'code' }, d.code)))) : [h('p', { class: 'hint' }, 'Sin problemas. Los errores aparecen aquí al compilar o al guardar un .cpp.')]));
}

// ---------- compilación ----------
function target() { return $<HTMLSelectElement>('#target').value; }
function config() { return $<HTMLSelectElement>('#config').value; }
async function build() {
  if (building) { await rpc('cancel'); return; }
  if (!(await saveAll())) return;
  $('#p-build').replaceChildren();
  buildDiags = [];
  await rpc('build', { target: target(), config: config() });
}
async function checkFile(path = active!) {
  if (building) return;
  await rpc('check', { path, target: target(), config: config() });
}
let lineBuf: any[] = [];
function setBuilding(b: boolean, label = '') {
  building = b;
  const btn = $('#build');
  btn.replaceChildren(icon(b ? 'stop' : 'hammer'), b ? 'Detener' : 'Compilar');
  btn.classList.toggle('busy', b);
  $('#s-build').textContent = label;
  $('#bar').hidden = !b;
  $('#bar').style.setProperty('--p', '0');
}
function events() {
  on('build/start', d => {
    setBuilding(true, d.kind === 'check' ? `Revisando ${base(d.path)}…` : 'Compilando…');
    if (d.kind === 'check') buildDiags = buildDiags.filter(x => x.path.toLowerCase() !== d.path.toLowerCase() && x.kind !== 'check');
    else panel('build');
    markers(); renderProblems();
  });
  on('build/progress', d => { $('#bar').style.setProperty('--p', String(d.done / d.total)); $('#s-build').textContent = `Compilando ${d.done} de ${d.total}`; });
  on('build/line', d => { lineBuf.push(d); if (lineBuf.length === 1) requestAnimationFrame(flushLines); });
  on('build/diag', d => { buildDiags.push(d); later('diag', 60, () => { markers(); renderProblems(); }); });
  on('build/end', d => {
    const t = d.ms < 60000 ? `${(d.ms / 1000).toFixed(1)} s` : `${Math.floor(d.ms / 60000)} min ${Math.round(d.ms % 60000 / 1000)} s`;
    setBuilding(false, d.cancelled ? 'Compilación detenida' : d.kind === 'check' ? (d.ok ? `${base(d.path)} sin errores (${t})` : `${base(d.path)}: ${d.errors} errores`) : d.ok ? `Compilado en ${t}` : `Falló: ${d.errors} errores (${t})`);
    $('#s-build').className = d.cancelled ? '' : d.ok ? 'ok' : 'bad';
    markers(); renderProblems();
    if (!d.ok && !d.cancelled && (d.errors || d.kind === 'build')) panel(d.errors ? 'prob' : 'build');
  });
  on('index/progress', d => { $('#s-index').className = 'busy'; $('#s-index').textContent = d.total ? `Leyendo el motor: ${d.done.toLocaleString('es')} de ${d.total.toLocaleString('es')} archivos` : 'Buscando archivos del motor…'; });
  on('index/ready', d => { indexReady(d.symbols); if (!d.cached) toast(`Motor listo: ${d.symbols.toLocaleString('es')} símbolos en ${(d.ms / 1000).toFixed(1)} s`); if (active) analyze(active); });
  on('log/reset', () => $('#p-log .lines').replaceChildren());
  on('log/lines', (ls: LogLine[]) => addLog(ls));
  on('fs/changed', d => {
    if (d.structure) later('tree', 200, () => guard(loadTree()));
    for (const p of d.paths as string[]) {
      const doc = docs.get(p);
      if (!doc) continue;
      rpc('read', { path: p }).then(r => {
        if (doc.model.isDisposed() || r.text.replace(/\r\n/g, '\n') === doc.model.getValue(monaco.editor.EndOfLinePreference.LF)) return;
        if (dirty(doc)) { toast(`${base(p)} cambió en el disco y tienes cambios sin guardar`, 'error'); return; }
        doc.model.pushEditOperations([], [{ range: doc.model.getFullModelRange(), text: r.text }], () => null);
        doc.saved = doc.model.getAlternativeVersionId();
        renderTabs();
      }).catch(() => {});
    }
  });
}
function indexReady(n: number) { if (!project) return; $('#s-index').className = ''; $('#s-index').textContent = `Motor ${project.engine_version}`; $('#s-index').title = `${n.toLocaleString('es')} símbolos del motor. Clic para cambiar de motor o volver a leerlo.`; }
function flushLines() {
  const el = $('#p-build');
  const stick = el.scrollTop + el.clientHeight > el.scrollHeight - 40;
  el.append(...lineBuf.map(d => h('div', { class: `ol ${d.sev ?? ''}` }, d.text)));
  lineBuf = [];
  while (el.childElementCount > 6000) el.firstChild!.remove();
  if (stick) el.scrollTop = el.scrollHeight;
}
type LogLine = { text: string; sev: 'error' | 'warning' | 'ok' | null };
function addLog(ls: LogLine[]) {
  const el = $('#p-log .lines');
  const stick = el.scrollTop + el.clientHeight > el.scrollHeight - 40;
  el.append(...ls.map(l => h('div', { class: `ol ${l.sev ?? ''}` }, l.text.replace(/^\[[^\]]*\]\[[^\]]*\]/, ''))));
  while (el.childElementCount > 5000) el.firstChild!.remove();
  if (stick) el.scrollTop = el.scrollHeight;
}
function panel(id: string, toggle = false) {
  const p = $('#panel');
  const cur = p.dataset.tab;
  if (toggle && !p.hidden && cur === id) { p.hidden = true; return; }
  p.hidden = false;
  p.dataset.tab = id;
  p.querySelectorAll('[data-t]').forEach(b => b.classList.toggle('on', (b as HTMLElement).dataset.t === id));
  p.querySelectorAll('.pane').forEach(b => ((b as HTMLElement).hidden = b.id !== 'p-' + id));
}
function side(id: string) {
  document.querySelectorAll('#side [data-s]').forEach(b => b.classList.toggle('on', (b as HTMLElement).dataset.s === id));
  for (const s of ['files', 'search', 'outline']) $(`#v-${s}`).hidden = s !== id;
  if (id === 'search') { const g = $<HTMLInputElement>('#gq'); const t = editor.getModel() && editor.getSelection() && editor.getModel()!.getValueInRange(editor.getSelection()!); if (t && !t.includes('\n')) { g.value = t; guard(grep()); } g.focus(); g.select(); }
}

// ---------- acciones ----------
async function swap() {
  if (!active) return;
  const word = editor.getModel()?.getWordAtPosition(editor.getPosition()!)?.word;
  const p = await rpc('counterpart', { path: active });
  if (!p) return toast('Este archivo no tiene pareja .h/.cpp');
  // si el cursor está en una función, ir a ella en el otro archivo
  const s = syms.filter(x => ['method', 'function'].includes(x.kind) && x.line <= editor.getPosition()!.lineNumber && editor.getPosition()!.lineNumber <= x.end).at(-1);
  await open(p);
  const t = docs.get(p)!;
  const o: any[] = await rpc('outline', { path: p, text: t.model.getValue() });
  const m = s && o.find(x => x.name === s.name && x.cont === s.cont) || word && o.find(x => x.name === word && x.kind === 'method');
  if (m) await open(p, m.line, m.col, { history: false });
}
async function implement() {
  if (!active) return;
  const p = editor.getPosition()!;
  const r = await rpc('implement', { path: active, text: editor.getValue(), line: p.lineNumber, col: p.column });
  if (r.edits.length) await applyEdits(r.edits);
  await open(r.path, r.line, 1);
  if (r.edits.length) toast('Implementación creada');
}
async function newClass() {
  if (!project) return;
  const tpl: any[] = await rpc('classTemplates');
  let b = tpl[0].base;
  const name = h('input', { type: 'text', placeholder: 'PlayerInventory', spellcheck: 'false', 'aria-label': 'Nombre' });
  const folder = h('input', { type: 'text', placeholder: 'opcional, por ejemplo Characters', spellcheck: 'false', 'aria-label': 'Carpeta' });
  const other = h('input', { type: 'text', placeholder: 'u otra clase base, por ejemplo UAbilitySystemComponent', spellcheck: 'false', 'aria-label': 'Otra clase base' });
  const mod = h('select', { 'aria-label': 'Módulo' }, ...project.modules.map((m: string) => h('option', { value: m, selected: m.endsWith(`/${project.name}.Build.cs`) }, base(m).replace('.Build.cs', ''))));
  const pre = h('span', { class: 'pre' });
  const grid = h('div', { class: 'tpls' });
  const err = h('p', { class: 'err', role: 'alert' });
  const draw = () => {
    const eff = other.value.trim() || b;
    pre.textContent = eff === 'UInterface' ? 'I' : eff[0] === 'A' ? 'A' : 'U';
    grid.replaceChildren(...tpl.map(t => h('button', { type: 'button', class: `tpl ${!other.value.trim() && t.base === b ? 'on' : ''}`, onclick: () => { b = t.base; other.value = ''; draw(); } }, h('b', {}, t.label), h('span', {}, t.desc))));
  };
  other.addEventListener('input', draw);
  draw();
  const create = async () => {
    try {
      const r = await rpc('newClass', { name: name.value, base: other.value.trim() || b, folder: folder.value, module: mod.value });
      await loadTree(); await open(r.source); await open(r.header);
      toast('Clase creada. Compila con el editor de Unreal cerrado para que aparezca.');
    } catch (e) { err.textContent = String(e); return false; }
  };
  name.addEventListener('keydown', e => { if (e.key === 'Enter') ($('.modal .primary') as HTMLButtonElement).click(); });
  modal('Nueva clase de C++', [h('label', {}, 'Nombre', h('div', { class: 'pref' }, pre, name)), h('div', { class: 'lab' }, 'Hereda de'), grid, other, h('div', { class: 'two' }, h('label', {}, 'Módulo', mod), h('label', {}, 'Carpeta', folder)), err], [{ label: 'Cancelar', run: () => {} }, { label: 'Crear clase', primary: true, run: create }]);
  name.focus();
}
async function chooseEngine() {
  const { engines } = await rpc('projects');
  const manual = h('input', { type: 'text', value: project.engine, spellcheck: 'false', 'aria-label': 'Carpeta del motor' });
  const set = async (p: string) => { try { apply(await rpc('setEngine', { path: p })); close(); } catch (e) { toast(String(e), 'error'); } };
  const close = modal('Motor de Unreal', [
    h('p', {}, project.engine ? `${project.name} usa el motor ${project.engine_version || project.association}.` : `No encontré el motor "${project.association}" que pide este proyecto. Elige dónde está instalado.`),
    ...engines.map((e: any) => h('button', { class: `eng ${e.path === project.engine ? 'on' : ''}`, onclick: () => set(e.path) }, h('b', {}, e.id.startsWith('{') ? 'Motor propio' : `Unreal ${e.id}`), h('span', {}, e.path))),
    h('label', {}, 'Carpeta del motor', manual),
  ], [
    { label: 'Buscar carpeta…', run: async () => { const p = await pick('engine'); if (p) manual.value = p; return false; } },
    { label: 'Volver a leer el motor', run: () => guard(rpc('reindex')) },
    { label: 'Usar esta carpeta', primary: true, run: async () => { await set(manual.value); return false; } },
  ]);
}
async function nav(from: Pos[], to: Pos[]) {
  const p = from.pop(), cur = here();
  if (!p) return;
  if (cur) to.push(cur);
  await open(p.path, p.line, p.col, { history: false });
}

// ---------- servicios del editor ----------
function providers() {
  const at = (m: monaco.editor.ITextModel, p: monaco.IPosition) => ({ path: pathOf(m), text: m.getValue(), line: p.lineNumber, col: p.column });
  const L = 'uecpp';
  const locate = (mode: string) => async (m: monaco.editor.ITextModel, p: monaco.Position) => {
    const r: any[] = await rpc('definition', { ...at(m, p), mode });
    const out: monaco.languages.LocationLink[] = [];
    for (const x of r) {
      try {
        const d = await ensure(x.path);  // Peek necesita el modelo cargado
        const len = x.name ? x.name.replace(/^~/, '').length : 1;
        out.push({ uri: d.model.uri, range: new monaco.Range(x.line, x.col, Math.min(Math.max(x.end, x.line), d.model.getLineCount()), 1), targetSelectionRange: new monaco.Range(x.line, x.col, x.line, x.col + len) });
      } catch { /* archivo borrado desde que se indexó */ }
    }
    return out;
  };
  monaco.languages.registerDefinitionProvider(L, { provideDefinition: locate('definition') });
  monaco.languages.registerDeclarationProvider(L, { provideDeclaration: locate('declaration') });
  monaco.languages.registerImplementationProvider(L, { provideImplementation: locate('all') });
  const code = (s: string) => '```uecpp\n' + s + '\n```';
  monaco.languages.registerHoverProvider(L, {
    async provideHover(m, p) {
      if (!m.getWordAtPosition(p) && !/^\s*#include/.test(m.getLineContent(p.lineNumber))) return null;
      const r = await rpc('hover', at(m, p));
      if (!r?.sig) return null;
      const c = [{ value: code((r.cont && r.kind === 'method' ? `// ${r.cont}\n` : '') + r.sig) }];
      if (r.doc) c.push({ value: r.doc.replace(/([<>*_`])/g, '\\$1').replace(/\n/g, '  \n') });
      if (r.module) c.push({ value: `Módulo **${r.module}**` + (r.include ? ` · \`${r.include}\`` : '') });
      return { contents: c };
    },
  });
  const K = monaco.languages.CompletionItemKind;
  const kinds: Record<string, number> = { class: K.Class, struct: K.Struct, enum: K.Enum, enumerator: K.EnumMember, function: K.Function, method: K.Method, field: K.Field, variable: K.Variable, local: K.Variable, macro: K.Constant, typedef: K.Interface, namespace: K.Module, delegate: K.Event, file: K.File, keyword: K.Keyword, snippet: K.Snippet, spec: K.Property };
  monaco.languages.registerCompletionItemProvider(L, {
    triggerCharacters: ['.', '>', ':', '"', '/', '(', '#'],
    async provideCompletionItems(m, p, ctx) {
      const before = m.getLineContent(p.lineNumber).slice(0, p.column - 1);
      const ch = ctx.triggerCharacter;
      if (ch === '>' && !before.endsWith('->') || ch === ':' && !before.endsWith('::') || (ch === '"' || ch === '/') && !/#\s*include/.test(before) || ch === '(' && !/(UPROPERTY|UFUNCTION|UCLASS|USTRUCT|UENUM|meta\s*=\s*)\($/.test(before)) return { suggestions: [] };
      const r = await rpc('complete', at(m, p));
      const w = m.getWordUntilPosition(p);
      let range = new monaco.Range(p.lineNumber, w.startColumn, p.lineNumber, p.column);
      if (r.items[0]?.path) { // rutas de include: reemplazar todo lo escrito tras las comillas
        const q = Math.max(before.lastIndexOf('"'), before.lastIndexOf('<')) + 2;
        const rest = m.getLineContent(p.lineNumber).slice(p.column - 1).search(/[">]/);
        range = new monaco.Range(p.lineNumber, q, p.lineNumber, p.column + Math.max(0, rest));
      }
      const paren = m.getLineContent(p.lineNumber)[p.column - 1] === '(';
      return {
        incomplete: r.incomplete,
        suggestions: r.items.map((i: any) => ({
          label: i.include ? { label: i.label, description: 'agrega #include' } : i.label, kind: kinds[i.kind] ?? K.Text, detail: i.detail, documentation: i.doc, sortText: i.sort, range, filterText: i.path ? i.label : undefined,
          insertText: i.fn && paren ? i.label : i.insert, insertTextRules: i.snippet ? monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet : 0, tags: i.dep ? [1] : undefined,
          additionalTextEdits: i.include ? [{ range: new monaco.Range(r.includeLine, 1, r.includeLine, 1), text: `#include "${i.include}"\n` }] : undefined,
          command: i.fn && i.snippet ? { id: 'editor.action.triggerParameterHints', title: '' } : undefined, at: i.at,
        })),
      };
    },
    async resolveCompletionItem(i: any) {
      if (!i.at) return i;
      const d = await rpc('describe', { path: i.at[0], line: i.at[1] });
      return { ...i, documentation: { value: code(d.sig) + (d.doc ? '\n' + d.doc.replace(/([<>*_`])/g, '\\$1') : '') } };
    },
  });
  monaco.languages.registerSignatureHelpProvider(L, {
    signatureHelpTriggerCharacters: ['(', ','],
    async provideSignatureHelp(m, p) {
      const r = await rpc('signature', at(m, p));
      if (!r?.sigs?.length) return null;
      const signatures = r.sigs.map((s: any) => {
        const o = s.sig.indexOf('('), parameters: any[] = [];
        let d = 0, a = o + 1;
        for (let i = o; i >= 0 && i < s.sig.length; i++) {
          const c = s.sig[i];
          if ('(<{'.includes(c)) d++;
          else if (')>}'.includes(c)) { d--; if (!d) { if (s.sig.slice(a, i).trim()) parameters.push({ label: [a, i] }); break; } }
          else if (c === ',' && d === 1) { parameters.push({ label: [a, i] }); a = i + 1; }
        }
        return { label: s.sig, documentation: s.doc, parameters };
      });
      const best = Math.max(0, signatures.findIndex((s: any) => s.parameters.length > r.active));
      return { value: { signatures, activeSignature: best, activeParameter: r.active }, dispose() {} };
    },
  });
  monaco.languages.registerCodeActionProvider(L, {
    provideCodeActions(m, range) {
      const p = pathOf(m);
      const actions = allDiags().filter(d => d.fix && d.path.toLowerCase() === p.toLowerCase() && d.line >= range.startLineNumber && d.line <= range.endLineNumber)
        .map(d => ({ title: d.fix.title, kind: 'quickfix', isPreferred: true, command: { id: 'forja.fix', title: '', arguments: [d] } }));
      return { actions, dispose() {} };
    },
  });
  monaco.editor.registerCommand('forja.fix', (_, d) => guard(applyFix(d)));
  monaco.editor.registerEditorOpener({
    openCodeEditor(_s, uri, sel) {
      const p = uriPath.get(uri.toString());
      if (!p) return false;
      const l = sel && ('startLineNumber' in sel ? [sel.startLineNumber, sel.startColumn] : [sel.lineNumber, sel.column]);
      guard(open(p, l?.[0] ?? 1, l?.[1] ?? 1));
      return true;
    },
  });
}
function editorActions() {
  const M = monaco.KeyMod, C = monaco.KeyCode;
  const add = (id: string, label: string, keys: number[], run: () => any, menu?: string) => editor.addAction({ id, label, keybindings: keys, contextMenuGroupId: menu, contextMenuOrder: 9, run: () => { guard(Promise.resolve(run())); } });
  add('forja.swap', 'Cambiar entre .h y .cpp', [], swap, 'navigation');
  add('forja.refs', 'Buscar usos en el proyecto', [M.Shift | C.F12], () => references(), 'navigation');
  add('forja.impl', 'Crear la implementación en el .cpp', [M.Alt | C.Enter], implement, '1_modification');
  add('forja.check', 'Revisar este archivo con el compilador', [M.CtrlCmd | C.F7], async () => { if (await save()) await checkFile(); }, '1_modification');
}
const KEYS: [string, (e: KeyboardEvent) => boolean, () => any][] = [
  ['Guardar', e => e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 's', () => save(active, true)],
  ['Guardar todo', e => e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 's', saveAll],
  ['Buscar todo', e => e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 'p', () => palette()],
  ['Buscar símbolos', e => e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === 't', () => palette('symbols')],
  ['Buscar en archivos', e => e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'f', () => side('search')],
  ['Compilar', e => e.key === 'F7' && !e.ctrlKey || e.ctrlKey && !e.altKey && e.key.toLowerCase() === 'b', build],
  ['Abrir Unreal', e => e.key === 'F5', launch],
  ['Cerrar pestaña', e => e.ctrlKey && e.key.toLowerCase() === 'w', () => active && closeTab(active)],
  ['Atrás', e => e.altKey && e.key === 'ArrowLeft', () => nav(back, fwd)],
  ['Adelante', e => e.altKey && e.key === 'ArrowRight', () => nav(fwd, back)],
  ['Panel', e => e.ctrlKey && e.key.toLowerCase() === 'j', () => { $('#panel').hidden = !$('#panel').hidden; }],
  ['Pestaña siguiente', e => e.ctrlKey && e.key === 'Tab', () => tabs.length > 1 && open(tabs[(tabs.indexOf(active!) + 1) % tabs.length])],
];
// ---------- atajos configurables ----------
// Para que otra acción se pueda configurar basta con añadirla aquí. El id es la clave en settings.json: no cambiarlo.
const COMMANDS: { id: string; label: string; def: Keys; run: () => any }[] = [
  { id: 'swap', label: 'Cambiar entre .h y .cpp', def: ['Ctrl+K', 'Ctrl+O'], run: swap },
];
const keysOf = (id: string): Keys => settings.keys?.[id] ?? COMMANDS.find(c => c.id === id)!.def;
const shortcuts = dispatcher(() => document.querySelector('.scrim,#welcome') ? [] : COMMANDS.map(c => ({ keys: keysOf(c.id), run: () => { guard(Promise.resolve(c.run())); } })));
let recording: ((e: KeyboardEvent) => void) | null = null; // mientras se graba un atajo recibe todas las teclas

function drawKeys() {
  document.querySelectorAll<HTMLElement>('[data-key]').forEach(e => (e.textContent = keysText(keysOf(e.dataset.key!))));
  document.querySelector('#swap')?.setAttribute('title', keysText(keysOf('swap')));
}
/** Guarda el atajo de una acción. null vuelve al de fábrica. */
async function setKeys(id: string, k: Keys | null) {
  const keys = { ...settings.keys };
  if (k) keys[id] = k; else delete keys[id];
  await rpc('settings', { keys });
  settings.keys = keys;
  drawKeys();
}
function keysModal() {
  const err = h('p', { class: 'err', role: 'alert' });
  const row = (c: typeof COMMANDS[number]) => {
    const txt = h('kbd', { 'data-key': c.id });
    let timer = 0;
    const stop = () => { clearTimeout(timer); recording = null; b.classList.remove('on'); drawKeys(); };
    const accept = (k: Keys) => { stop(); guard(setKeys(c.id, k)); };
    const record = () => {
      let first: string | null = null;
      err.textContent = '';
      b.classList.add('on');
      txt.textContent = 'Pulsa las teclas…';
      recording = e => {
        const s = stroke(e);
        if (!s || e.repeat) return;
        if (s === 'Escape') return stop();
        if (first) return accept([first, s]);
        const no = rejected(s, KEYS.find(k => k[1](e))?.[0]);
        err.textContent = no ?? '';
        if (no) return;
        first = s;
        txt.textContent = keysText([s]) + ', …';
        // sin segunda pulsación, el atajo es de una sola
        timer = window.setTimeout(() => accept([s]), 1500);
      };
    };
    const b = h('button', { class: 'rec', title: 'Cambiar el atajo', 'aria-label': `Cambiar el atajo de: ${c.label}`, onclick: record, onblur: () => { if (recording) stop(); } }, txt);
    return h('div', { class: 'krow' }, h('span', { class: 'grow' }, c.label), b,
      h('button', { class: 'btn small', onclick: () => guard(setKeys(c.id, [])) }, 'Quitar'),
      h('button', { class: 'btn small', title: keysText(c.def), onclick: () => guard(setKeys(c.id, null)) }, 'Restablecer'));
  };
  modal('Atajos de teclado', [h('p', {}, 'Haz clic en un atajo y pulsa las teclas nuevas. Puede tener una o dos pulsaciones seguidas. Escape cancela.'), ...COMMANDS.map(row), err], [{ label: 'Listo', primary: true, run: () => {} }]);
  drawKeys();
}
async function launch() { await rpc('launch'); toast('Abriendo Unreal Engine…'); }

// ---------- pantallas ----------
function shell() {
  const act = (id: string, ic: string, t: string) => h('button', { 'data-s': id, title: t, 'aria-label': t, onclick: () => side(id) }, icon(ic));
  const pt = (id: string, t: string, n?: Node) => h('button', { 'data-t': id, onclick: () => panel(id) }, t, n);
  const tog = (id: string, t: string, title: string) => { const b = h('button', { id, title, class: 'tg', onclick: () => { b.classList.toggle('on'); guard(grep()); } }, t); return b; };
  $('#app').replaceChildren(
    h('header', {},
      h('button', { id: 'home', title: 'Cambiar de proyecto', onclick: () => guard(welcome()) }, h('span', { class: 'mark', 'aria-hidden': 'true' }), h('b', { id: 'pname' }, '')),
      h('button', { id: 'find', onclick: () => palette() }, icon('search'), h('span', {}, 'Buscar archivo, clase o función'), h('kbd', {}, 'Ctrl P')),
      h('div', { class: 'run' }, h('select', { id: 'target', title: 'Objetivo', 'aria-label': 'Objetivo' }), h('select', { id: 'config', title: 'Configuración', 'aria-label': 'Configuración', onchange: () => rpc('settings', { config: config() }) }, ...['Development', 'DebugGame', 'Shipping'].map(c => h('option', {}, c))),
        h('button', { id: 'build', class: 'btn', title: 'Ctrl+B o F7', onclick: () => guard(build()) }, icon('hammer'), 'Compilar'), h('button', { class: 'btn primary', title: 'F5', onclick: () => guard(launch()) }, icon('play'), 'Abrir Unreal'))),
    h('div', { id: 'bar', hidden: true }),
    h('main', {},
      h('aside', { id: 'side' },
        h('nav', {}, act('files', 'folder', 'Archivos'), act('search', 'search', 'Buscar en archivos (Ctrl+Mayús+F)'), act('outline', 'outline', 'Estructura del archivo'), h('span', { class: 'grow' }), h('button', { title: 'Nueva clase de C++', 'aria-label': 'Nueva clase de C++', onclick: () => guard(newClass()) }, icon('plus'))),
        h('div', { id: 'v-files', class: 'view' }, h('div', { id: 'tree' })),
        h('div', { id: 'v-search', class: 'view', hidden: true }, h('div', { class: 'gbox' }, h('input', { id: 'gq', type: 'text', placeholder: 'Buscar en el proyecto', 'aria-label': 'Texto', spellcheck: 'false', oninput: () => later('grep', 220, () => guard(grep())) }), h('div', { class: 'tgs' }, tog('gcase', 'Aa', 'Distinguir mayúsculas'), tog('gword', 'ab|', 'Palabra completa'), tog('gre', '.*', 'Expresión regular'), tog('geng', 'Motor', 'Incluir el código del motor'))), h('div', { id: 'gres' })),
        h('div', { id: 'v-outline', class: 'view', hidden: true }, h('div', { id: 'outline' })),
        h('div', { class: 'grip v', onmousedown: (e: MouseEvent) => drag(e, 'x') })),
      h('section', { id: 'center' },
        h('div', { id: 'tabs', role: 'tablist', onwheel: (e: WheelEvent) => { (e.currentTarget as HTMLElement).scrollLeft += e.deltaY; } }), h('div', { id: 'crumbs' }),
        h('div', { id: 'stage' }, h('div', { id: 'editor', hidden: true }), h('div', { id: 'empty' }, h('dl', {}, ...([['Ctrl P', 'Buscar archivo, clase o función'], ['F12', 'Ir a la definición'], ['Alt F12', 'Ver la definición sin salir'], ['swap', 'Cambiar entre .h y .cpp'], ['Alt Intro', 'Crear la implementación en el .cpp'], ['Ctrl B', 'Compilar']] as const).flatMap(([k, t]) => [h('dt', {}, h('kbd', k === 'swap' ? { 'data-key': k } : {}, k)), h('dd', {}, t)])))),
        h('div', { id: 'panel', hidden: true },
          h('div', { class: 'grip h', onmousedown: (e: MouseEvent) => drag(e, 'y') }),
          h('div', { class: 'ptabs' }, pt('prob', 'Problemas', h('span', { id: 'n-prob', class: 'n' })), pt('build', 'Compilación'), pt('log', 'Log de Unreal'), pt('refs', 'Usos'), h('span', { class: 'grow' }), h('button', { class: 'x', title: 'Ctrl+J', 'aria-label': 'Cerrar panel', onclick: () => ($('#panel').hidden = true) }, icon('close'))),
          h('div', { id: 'p-prob', class: 'pane' }), h('div', { id: 'p-build', class: 'pane out' }),
          h('div', { id: 'p-log', class: 'pane out col' }, h('div', { class: 'lf' }, h('input', { type: 'text', placeholder: 'Filtrar, por ejemplo LogTemp', 'aria-label': 'Filtrar log', spellcheck: 'false', oninput: (e: Event) => filterLog((e.target as HTMLInputElement).value) }), h('button', { class: 'tg', title: 'Solo errores y advertencias', onclick: (e: Event) => { (e.currentTarget as HTMLElement).classList.toggle('on'); $('#p-log .lines').classList.toggle('only'); } }, 'Solo errores y advertencias'), h('button', { class: 'tg', onclick: () => $('#p-log .lines').replaceChildren() }, 'Limpiar')), h('div', { class: 'lines' }), h('style', { id: 'lfs' })),
          h('div', { id: 'p-refs', class: 'pane' })))),
    h('footer', {},
      h('button', { id: 's-prob', onclick: () => panel('prob', true) }), h('span', { id: 's-build', role: 'status' }), h('span', { class: 'grow' }),
      h('button', { id: 's-keys', title: 'Configurar los atajos de teclado', onclick: keysModal }, 'Atajos'), h('button', { id: 's-check', title: 'Compila cada .cpp al guardarlo para mostrar sus errores reales', onclick: () => { settings.check_on_save = settings.check_on_save === false; rpc('settings', { checkOnSave: settings.check_on_save }); drawCheck(); } }), h('span', { id: 's-pos' }), h('button', { id: 's-index', onclick: () => guard(chooseEngine()) })));
  drawCheck();
  drawKeys();
  side('files');
  panel('prob');
  $('#panel').hidden = true;
}
let logObs: MutationObserver | null = null;
function filterLog(q: string) {
  logObs?.disconnect();
  const el = $('#p-log .lines'), t = q.toLowerCase();
  const f = (n: Node) => { (n as HTMLElement).style.display = !t || n.textContent!.toLowerCase().includes(t) ? '' : 'none'; };
  el.childNodes.forEach(f);
  if (t) { logObs = new MutationObserver(ms => ms.forEach(m => m.addedNodes.forEach(f))); logObs.observe(el, { childList: true }); }
}
function drawCheck() { const o = settings.check_on_save !== false; $('#s-check').replaceChildren(o ? icon('check') : '', o ? 'Revisa al guardar' : 'No revisa al guardar'); }
function drag(e: MouseEvent, ax: 'x' | 'y') {
  e.preventDefault();
  const el = ax === 'x' ? $('#side') : $('#panel'), s = ax === 'x' ? e.clientX : e.clientY, z = ax === 'x' ? el.offsetWidth : el.offsetHeight;
  const mv = (m: MouseEvent) => { if (ax === 'x') el.style.width = Math.max(180, Math.min(600, z + m.clientX - s)) + 'px'; else el.style.height = Math.max(90, Math.min(innerHeight - 260, z - (m.clientY - s))) + 'px'; };
  const up = () => { removeEventListener('mousemove', mv); removeEventListener('mouseup', up); };
  addEventListener('mousemove', mv); addEventListener('mouseup', up);
}

async function welcome() {
  document.querySelector('#welcome')?.remove();
  const list = h('div', { class: 'plist' }, h('p', { class: 'hint' }, 'Buscando tus proyectos…'));
  const manual = h('input', { type: 'text', placeholder: 'Ruta del .uproject o de su carpeta', 'aria-label': 'Ruta del proyecto', spellcheck: 'false', onkeydown: (e: KeyboardEvent) => { if (e.key === 'Enter') guard(openProject(manual.value)); } });
  const w = h('div', { id: 'welcome' }, h('div', { class: 'wbox' },
    h('div', { class: 'whead' }, h('span', { class: 'mark big', 'aria-hidden': 'true' }), h('h1', {}, 'Forja'), h('p', {}, 'C++ para Unreal Engine')),
    list, h('div', { class: 'wopen' }, manual, h('button', { class: 'btn primary', onclick: async () => { const p = manual.value.trim() || await pick('project'); if (p) guard(openProject(p)); } }, 'Abrir proyecto…')),
    project && h('button', { class: 'btn', onclick: () => w.remove() }, `Volver a ${project.name}`)));
  document.body.append(w);
  await shown();
  const r = await rpc('projects');
  list.replaceChildren(...(r.projects.length ? r.projects.map((p: any) => h('button', { class: 'proj', onclick: () => guard(openProject(p.path)) }, h('b', {}, p.name), h('span', { class: 'path' }, p.path), h('span', { class: `tag ${p.cpp ? 'mine' : ''}` }, p.cpp ? 'C++' : 'Solo Blueprints'), h('span', { class: 'ver' }, p.engine))) : [h('p', { class: 'hint' }, 'No encontré proyectos de Unreal. Abre uno con el botón de abajo.')]));
}
async function openProject(path: string) {
  const d = [...docs.values()].filter(dirty);
  if (d.length && !(await askSave(d))) return;
  $('#p-log .lines').replaceChildren();
  const r = await rpc('open', { path });
  for (const t of [...tabs]) await closeTab(t, true);
  for (const x of docs.values()) x.model.dispose();
  docs.clear(); uriPath.clear(); buildDiags = []; lintDiags.clear(); openDirs.clear(); back.length = fwd.length = 0;
  apply(r);
  document.querySelector('#welcome')?.remove();
  const st = JSON.parse(localStorage.getItem('tabs:' + project.uproject) ?? 'null');
  await loadTree();
  if (st?.tabs?.length) {
    for (const t of st.tabs) await ensure(t).then(() => tabs.push(t)).catch(() => {});
    const a = tabs.includes(st.active) ? st.active : tabs[0];
    if (a) await open(a, 0, 1, { history: false });
  }
  await shown(`${project.name} · Forja`);
  if (!project.engine) guard(chooseEngine());
}
function apply(r: any) {
  project = r.project;
  $('#pname').textContent = project.name;
  $('#target').replaceChildren(...(project.targets.length ? project.targets : [project.name + 'Editor']).map((t: string) => h('option', {}, t)));
  if (settings.config) $<HTMLSelectElement>('#config').value = settings.config;
  if (r.engineReady) indexReady(0); else { $('#s-index').className = project.engine ? 'busy' : 'bad'; $('#s-index').textContent = project.engine ? 'Leyendo el motor…' : 'Motor no encontrado'; }
  // el índice pudo terminar antes de que llegara esta respuesta
  if (!r.engineReady && project.engine) rpc('stats').then(s => { if (s.ready) indexReady(s.engine.symbols); });
  renderProblems();
}

async function main() {
  registerLanguages();
  settings = (await rpc('init')).settings;
  shell();
  // El editor mide el ancho de letra al crearse: si la fuente aún no cargó, el cursor queda desfasado del texto.
  await document.fonts.load("14px 'JetBrains Mono Variable'").catch(() => {});
  editor = monaco.editor.create($('#editor'), {
    model: null, theme: 'forja', automaticLayout: true, fontFamily: "'JetBrains Mono Variable', 'Cascadia Code', Consolas, monospace", fontSize: settings.font_size ?? 14, lineHeight: 1.6, fontLigatures: false,
    minimap: { enabled: true, renderCharacters: false, maxColumn: 80 }, smoothScrolling: false, cursorBlinking: 'blink', renderWhitespace: 'none', scrollBeyondLastLine: false, padding: { top: 8 }, tabSize: 4, insertSpaces: false, detectIndentation: true,
    stickyScroll: { enabled: true }, bracketPairColorization: { enabled: true }, guides: { indentation: true, bracketPairs: 'active' }, occurrencesHighlight: 'singleFile', wordBasedSuggestions: 'off', suggest: { showWords: false, preview: false, localityBonus: true, showStatusBar: false }, quickSuggestions: { other: true, comments: false, strings: false },
    gotoLocation: { multipleDefinitions: 'goto', multipleDeclarations: 'goto' }, definitionLinkOpensInPeek: false, fixedOverflowWidgets: true, mouseWheelZoom: true, hover: { delay: 250 }, unicodeHighlight: { nonBasicASCII: false, ambiguousCharacters: false }, lightbulb: { enabled: 'on' as any },
  });
  providers(); editorActions(); events();
  editor.onDidChangeCursorPosition(e => { $('#s-pos').textContent = `Lín. ${e.position.lineNumber}, col. ${e.position.column}`; later('crumbs', 60, crumbs); });
  addEventListener('keydown', e => {
    if (shortcuts.replaying()) return;
    if (recording) { e.preventDefault(); e.stopPropagation(); recording(e); return; }
    if (shortcuts.handle(e)) { e.preventDefault(); e.stopPropagation(); return; }
    for (const [, m, run] of KEYS) if (m(e)) { e.preventDefault(); e.stopPropagation(); guard(Promise.resolve(run())); return; }
    if (e.ctrlKey && e.key === 'r' || e.key === 'F3' && !editor.hasTextFocus()) e.preventDefault();
  }, true);
  addEventListener('mouseup', e => { if (e.button === 3) { e.preventDefault(); nav(back, fwd); } if (e.button === 4) { e.preventDefault(); nav(fwd, back); } });
  addEventListener('contextmenu', e => { if (!(e.target as Element).closest('#editor,input')) e.preventDefault(); });
  await connect(async () => { const d = [...docs.values()].filter(dirty); return !d.length || askSave(d); });
  const a = await startArg();
  const last = a ?? settings.recent?.[0];
  if (last) { try { await openProject(last); return; } catch (e) { toast(String(e), 'error'); } }
  await welcome();
}
main().catch(async e => { document.body.append(h('pre', { class: 'fatal' }, 'Forja no pudo iniciar: ' + (e?.stack ?? e))); await shown(); });
