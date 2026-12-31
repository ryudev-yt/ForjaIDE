// Grupos plegables de C++. Siguen las llaves y no la sangría: en el estilo de Unreal, `public:` va en la
// misma columna que la clase, y por sangría la clase se cortaría en el primer `private:`.
export type Fold = { start: number; end: number; kind?: 'comment' | 'region' };
type Frame = { ch: string; line: number; label: number };

const TOKEN = /\/\/[^\n]*|\/\*[\s\S]*?(?:\*\/|$)|(?:u8|[LuU])?R"([^(\s"]*)\([\s\S]*?\)\1"|"(?:[^"\\\n]|\\[\s\S])*"?|[A-Za-z_]\w*|\d[\w.']*|'(?:[^'\\\n]|\\.)*'?|^[ \t]*#(?:\\\n|[^\n])*|[{}()[\]]|\n/gm;
const PAIR: Record<string, string> = { '}': '{', ')': '(', ']': '[' };

// Líneas desde 1. `text` debe usar saltos de línea LF.
export function folds(text: string): Fold[] {
  const out: Fold[] = [], sections: Fold[] = [], regions: Fold[] = [], open: number[] = [], branches: Frame[][] = [];
  let stack: Frame[] = [], line = 1;
  const add = (to: Fold[], start: number, end: number, kind?: Fold['kind']) => { if (end > start) to.push({ start, end, kind }); };
  const endLabel = (f: Frame) => { if (f.label) add(sections, f.label, line - 1); f.label = 0; };
  const copy = (s: Frame[]) => s.map(f => ({ ...f }));
  for (const m of text.matchAll(TOKEN)) {
    const t = m[0], from = line, c = t[0];
    if (t === '\n') { line++; continue; }
    if (t.length > 1) for (let i = t.indexOf('\n'); i >= 0; i = t.indexOf('\n', i + 1)) line++;
    const top = stack[stack.length - 1];
    if (t.startsWith('/*')) add(out, from, line, 'comment');
    else if ('{(['.includes(c)) stack.push({ ch: c, line, label: 0 });
    else if (PAIR[c]) {
      // Una llave de cierre también descarta paréntesis sin cerrar; un paréntesis suelto no cierra llaves.
      let i = stack.length - 1;
      if (c === '}') while (i >= 0 && stack[i].ch !== '{') i--;
      if (i < 0 || stack[i].ch !== PAIR[c]) continue;
      endLabel(stack[i]); add(out, stack[i].line, line - 1); stack.length = i;
    } else if (/^[ \t]*#/.test(t)) {
      const d = /#\s*(\w*)\s*(\w*)/.exec(t)!;
      if (d[1] === 'pragma' && d[2] === 'region') open.push(from);
      else if (d[1] === 'pragma' && d[2] === 'endregion') { if (open.length) add(regions, open.pop()!, line, 'region'); }
      // Las ramas de un #if pueden repetir la misma llave: cada una parte del estado previo al #if.
      else if (/^if/.test(d[1])) branches.push(copy(stack));
      else if (/^el/.test(d[1])) { if (branches.length) stack = copy(branches[branches.length - 1]); }
      else if (d[1] === 'endif') branches.pop();
      else add(out, from, line);
    } else if (top?.ch === '{' && (t === 'case' || /^(public|private|protected|default)$/.test(t) && /^\s*:(?!:)/.test(text.slice(m.index + t.length, m.index + t.length + 40)))) {
      endLabel(top); top.label = line;
    }
  }
  // Monaco descarta los grupos que se cruzan: si una sección se cruza con un #pragma region, se recorta la sección.
  for (const s of sections) {
    for (const r of regions) {
      if (r.start > s.start && r.start <= s.end && r.end > s.end) s.end = r.start - 1;
      else if (r.start < s.start && r.end >= s.start && r.end <= s.end) s.end = r.end - 1;
    }
    add(out, s.start, s.end);
  }
  return out.concat(regions);
}
