import 'monaco-editor/nls/lang/es.js';
import * as monaco from 'monaco-editor/editor.js';
import 'monaco-editor/features/register.all.js';
import 'monaco-editor/languages/definitions/csharp/register.js';
import 'monaco-editor/languages/definitions/ini/register.js';
(self as any).MonacoEnvironment = { getWorker: () => new Worker('worker.js') };
export { monaco };
