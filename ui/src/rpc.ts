// Puente con el motor en Rust. En desarrollo habla por HTTP con `devserver`.
type Handler = (data: any) => void;
const tauri = '__TAURI_INTERNALS__' in window;
const handlers = new Map<string, Handler[]>();
const fire = (n: string, d: any) => handlers.get(n)?.forEach(h => h(d));

export const on = (n: string, h: Handler) => { handlers.set(n, [...(handlers.get(n) ?? []), h]); };

export async function rpc<T = any>(method: string, params: object = {}): Promise<T> {
  if (tauri) {
    const { invoke } = await import('@tauri-apps/api/core');
    return JSON.parse(await invoke<string>('rpc', { method, params: JSON.stringify(params) }));
  }
  const r = await fetch('/rpc', { method: 'POST', body: JSON.stringify({ method, params }) });
  const j = await r.json();
  if (j.error) throw j.error;
  return j.ok;
}

export async function pick(kind: 'project' | 'engine'): Promise<string | null> {
  if (tauri) return (await import('@tauri-apps/api/core')).invoke('pick', { kind });
  return null;
}

export async function connect(beforeClose: () => Promise<boolean>) {
  if (tauri) {
    const { listen } = await import('@tauri-apps/api/event');
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await listen<string>('forja', e => { const [n, d] = JSON.parse(e.payload); fire(n, d); });
    await getCurrentWindow().onCloseRequested(async e => { if (!(await beforeClose())) e.preventDefault(); });
    return;
  }
  const es = new EventSource('/events');
  es.onmessage = e => { const [n, d] = JSON.parse(e.data); fire(n, d); };
  await new Promise(r => { es.onopen = r; });
}

export async function startArg(): Promise<string | null> {
  if (tauri) return (await import('@tauri-apps/api/core')).invoke('start_arg');
  return new URLSearchParams(location.search).get('open');
}
export async function shown(title?: string) {
  if (tauri) {
    const w = (await import('@tauri-apps/api/window')).getCurrentWindow();
    if (title) await w.setTitle(title);
    await w.show();
  } else if (title) document.title = title;
}
