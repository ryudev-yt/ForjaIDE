// Atajos de teclado configurables. Un atajo es una lista de una o dos pulsaciones: ["Ctrl+K", "Ctrl+O"]. Vacía = sin atajo.
export type Keys = string[];

/** Nombre de la pulsación, por ejemplo "Ctrl+Shift+K". null si aún no hay tecla: solo modificadores o un acento a medias. */
export function stroke(e: KeyboardEvent): string | null {
  if (!e.key || ['Control', 'Shift', 'Alt', 'AltGraph', 'Meta', 'Dead', 'Process', 'Unidentified'].includes(e.key)) return null;
  const k = e.key === ' ' ? 'Space' : e.key.length === 1 ? e.key.toUpperCase() : e.key;
  return (e.ctrlKey ? 'Ctrl+' : '') + (e.altKey ? 'Alt+' : '') + (e.shiftKey ? 'Shift+' : '') + (e.metaKey ? 'Win+' : '') + k;
}

const NAMES: Record<string, string> = { Shift: 'Mayús', Space: 'Espacio', Enter: 'Intro', Delete: 'Supr', Backspace: 'Retroceso', Home: 'Inicio', End: 'Fin', PageUp: 'Re Pág', PageDown: 'Av Pág', ArrowLeft: 'Izquierda', ArrowRight: 'Derecha', ArrowUp: 'Arriba', ArrowDown: 'Abajo' };
export const keysText = (k: Keys) => k.map(s => s.replace(/[A-Za-z]{2,}/g, w => NAMES[w] ?? w)).join(', ') || 'Sin atajo';

// Atajos de Monaco que no conviene tapar: sin ellos se pierden funciones básicas del editor.
const EDITOR: Record<string, string> = {
  'Ctrl+A': 'Seleccionar todo', 'Ctrl+C': 'Copiar', 'Ctrl+X': 'Cortar', 'Ctrl+V': 'Pegar', 'Ctrl+Z': 'Deshacer', 'Ctrl+Y': 'Rehacer', 'Ctrl+Shift+Z': 'Rehacer',
  'Ctrl+F': 'Buscar en el archivo', 'Ctrl+H': 'Reemplazar', 'Ctrl+Space': 'Autocompletar', 'F12': 'Ir a la definición', 'Alt+F12': 'Ver la definición sin salir',
  'Shift+F12': 'Buscar usos', 'Alt+Enter': 'Crear la implementación', 'Ctrl+F7': 'Revisar este archivo',
};
/** Por qué un atajo no puede empezar con esta pulsación, o null si puede. */
export function rejected(s: string, fixed?: string): string | null {
  if (!/^(Ctrl|Alt)\+/.test(s) && !/^(Shift\+)?F\d+$/.test(s)) return 'Empieza con Ctrl, Alt o una tecla de función.';
  const used = fixed ?? EDITOR[s];
  return used ? `${keysText([s])} ya se usa para: ${used}.` : null;
}

/** Ejecuta los atajos configurables. `handle` devuelve true si se quedó con la tecla. */
export function dispatcher(list: () => { keys: Keys; run: () => void }[]) {
  let first: { s: string; e: KeyboardEvent; target: EventTarget | null; timer: number } | null = null;
  let replaying = false;
  // Monaco tiene sus propios atajos con Ctrl+K (Ctrl+K Ctrl+C comenta): si la segunda tecla no es nuestra, le devolvemos la primera.
  const replay = (e: KeyboardEvent, target: EventTarget | null) => {
    replaying = true;
    try { target?.dispatchEvent(new KeyboardEvent('keydown', { key: e.key, code: e.code, keyCode: e.keyCode, ctrlKey: e.ctrlKey, altKey: e.altKey, shiftKey: e.shiftKey, metaKey: e.metaKey, bubbles: true, cancelable: true, composed: true })); }
    finally { replaying = false; }
  };
  return {
    replaying: () => replaying,
    handle(e: KeyboardEvent): boolean {
      const s = stroke(e);
      if (!s) return false;
      if (first && e.repeat) return true;
      const prev = first;
      if (prev) clearTimeout(prev.timer);
      first = null;
      const all = list(), seq = prev ? [prev.s, s] : [s];
      const hit = all.find(c => c.keys.length === seq.length && c.keys.every((k, i) => k === seq[i]));
      if (hit) { hit.run(); return true; }
      if (!prev && all.some(c => c.keys.length > 1 && c.keys[0] === s)) {
        first = { s, e, target: e.target, timer: window.setTimeout(() => (first = null), 5000) };
        return true;
      }
      if (prev) replay(prev.e, prev.target);
      return false;
    },
  };
}
