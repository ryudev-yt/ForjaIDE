import { monaco } from './monaco';
import { folds } from './fold';

// Resaltado de C++ con vocabulario de Unreal. Se basa en convenciones de nombres, así que es instantáneo.
export function registerLanguages() {
  monaco.languages.register({ id: 'uecpp', extensions: ['.h', '.cpp', '.inl', '.hpp', '.c', '.cc'] });
  monaco.languages.setLanguageConfiguration('uecpp', {
    comments: { lineComment: '//', blockComment: ['/*', '*/'] },
    brackets: [['{', '}'], ['[', ']'], ['(', ')']],
    autoClosingPairs: [{ open: '{', close: '}' }, { open: '[', close: ']' }, { open: '(', close: ')' }, { open: '"', close: '"', notIn: ['string', 'comment'] }, { open: "'", close: "'", notIn: ['string', 'comment'] }],
    surroundingPairs: [{ open: '{', close: '}' }, { open: '[', close: ']' }, { open: '(', close: ')' }, { open: '"', close: '"' }],
    indentationRules: { increaseIndentPattern: /^.*\{[^}"']*$/, decreaseIndentPattern: /^\s*(\}|public:|private:|protected:)/ },
    onEnterRules: [{ beforeText: /^\s*\/\*\*(?!\/)([^*]|\*(?!\/))*$/, afterText: /^\s*\*\/$/, action: { indentAction: monaco.languages.IndentAction.IndentOutdent, appendText: ' * ' } }],
  });
  monaco.languages.registerFoldingRangeProvider('uecpp', {
    provideFoldingRanges: m => folds(m.getValue(monaco.editor.EndOfLinePreference.LF)).map(f => ({ start: f.start, end: f.end, kind: f.kind && new monaco.languages.FoldingRangeKind(f.kind) })),
  });
  monaco.languages.setMonarchTokensProvider('uecpp', {
    keywords: 'alignas auto break case catch class const constexpr const_cast continue decltype default delete do dynamic_cast else enum explicit extern final for friend goto if inline mutable namespace new noexcept operator override private protected public register reinterpret_cast return sizeof static static_assert static_cast struct switch template this throw try typedef typename union using virtual volatile while'.split(' '),
    prim: 'bool char double float int long short signed unsigned void wchar_t int8 int16 int32 int64 uint8 uint16 uint32 uint64 TCHAR ANSICHAR SIZE_T'.split(' '),
    consts: ['true', 'false', 'nullptr', 'NULL', 'INDEX_NONE', 'NAME_None'],
    reflect: 'UCLASS USTRUCT UENUM UINTERFACE UFUNCTION UPROPERTY UPARAM UMETA UDELEGATE GENERATED_BODY GENERATED_UCLASS_BODY GENERATED_USTRUCT_BODY'.split(' '),
    tokenizer: {
      root: [
        [/^(\s*#\s*include\s*)(["<][^">]*[">]?)/, ['preproc', 'string']],
        [/^\s*#\s*\w+/, 'preproc'],
        [/[a-zA-Z_]\w*(?=\s*(<[\w\s:*&,<>]*>)?\()/, { cases: { '@keywords': 'keyword', '@prim': 'keyword.type', '@reflect': 'reflect', '[A-Z][A-Z0-9_]{2,}.*': { cases: { '@reflect': 'reflect', '[A-Z0-9_]+(_\\w+)?': 'macro', '@default': 'function' } }, '@default': 'function' } }],
        [/[a-zA-Z_]\w*/, { cases: { Super: 'keyword', '@keywords': 'keyword', '@prim': 'keyword.type', '@consts': 'constant', '@reflect': 'reflect', '[A-Z][A-Z0-9_]*_API': 'macro.dim', '[UAFTSIE][A-Z][a-zA-Z0-9_]*[a-z][a-zA-Z0-9_]*': 'type', '[A-Z][A-Z0-9_]{2,}': 'macro', '@default': 'identifier' } }],
        [/\/\*/, 'comment', '@comment'],
        [/\/\/.*$/, 'comment'],
        [/R"([^(\s]*)\(/, { token: 'string', next: '@raw.$1' }],
        [/"([^"\\]|\\.)*$/, 'string'],
        [/"/, 'string', '@string'],
        [/'(\\.|[^'\\])*'/, 'string'],
        [/0[xX][0-9a-fA-F']+[uUlL]*/, 'number'],
        [/\d[\d']*(\.\d*)?([eE][-+]?\d+)?[fFuUlL]*/, 'number'],
        [/[{}()[\]]/, '@brackets'],
        [/[;,.:<>=+\-*/&|!?~^%]/, 'delimiter'],
      ],
      comment: [[/[^*/]+/, 'comment'], [/\*\//, 'comment', '@pop'], [/[*/]/, 'comment']],
      string: [[/[^\\"]+/, 'string'], [/\\./, 'string.escape'], [/"/, 'string', '@pop']],
      raw: [[/[^)]+/, 'string'], [/\)([^"\s]*)"/, { cases: { '$1==$S2': { token: 'string', next: '@pop' }, '@default': 'string' } }], [/\)/, 'string']],
    },
  } as any);

  monaco.languages.register({ id: 'json' });
  monaco.languages.setMonarchTokensProvider('json', { tokenizer: { root: [[/"[^"]*"(?=\s*:)/, 'type'], [/"[^"]*"/, 'string'], [/-?\d[\d.eE+-]*/, 'number'], [/true|false|null/, 'constant']] } });

  const c = {
    bg: '#14161b', line: '#1b1e25', fg: '#d6d9e0', dim: '#6d7482', kw: '#c59bf0', type: '#6cc7cf', fn: '#ecd08a', str: '#9ccb85', num: '#e8a27c', ue: '#ff8f57', mac: '#d99a6c',
  };
  const r = (token: string, foreground: string, fontStyle = '') => ({ token, foreground: foreground.slice(1), fontStyle });
  monaco.editor.defineTheme('forja', {
    base: 'vs-dark', inherit: true,
    rules: [r('', c.fg), r('identifier', c.fg), r('keyword', c.kw), r('keyword.type', c.kw), r('type', c.type), r('function', c.fn), r('string', c.str), r('string.escape', c.num), r('number', c.num), r('constant', c.num), r('comment', c.dim, 'italic'), r('preproc', c.kw), r('reflect', c.ue), r('macro', c.mac), r('macro.dim', c.dim), r('delimiter', '#9aa1ae')],
    colors: {
      'editor.background': c.bg, 'editor.foreground': c.fg, 'editorLineNumber.foreground': '#444a57', 'editorLineNumber.activeForeground': '#a9afbb', 'editor.lineHighlightBackground': c.line, 'editor.lineHighlightBorder': '#00000000',
      'editor.selectionBackground': '#33415c', 'editor.wordHighlightBackground': '#2c3342', 'editor.wordHighlightStrongBackground': '#3a3340', 'editorCursor.foreground': '#ff8f57', 'editorIndentGuide.background1': '#22262f', 'editorIndentGuide.activeBackground1': '#3a4150',
      'editorWidget.background': '#1c2028', 'editorWidget.border': '#2e3440', 'editorSuggestWidget.background': '#1c2028', 'editorSuggestWidget.selectedBackground': '#2d3546', 'editorSuggestWidget.highlightForeground': '#ff8f57', 'editorHoverWidget.background': '#1c2028', 'editorHoverWidget.border': '#2e3440',
      'peekView.border': '#ff8f57', 'peekViewEditor.background': '#171a21', 'peekViewEditorGutter.background': '#171a21', 'peekViewResult.background': '#1c2028', 'peekViewTitle.background': '#1c2028', 'peekViewEditor.matchHighlightBackground': '#ff8f5733', 'peekViewResult.matchHighlightBackground': '#ff8f5733', 'peekViewResult.selectionBackground': '#2d3546',
      'editorError.foreground': '#ff6b6b', 'editorWarning.foreground': '#e9b949', 'editorInfo.foreground': '#6aa7f8', 'editorStickyScroll.background': '#171a21', 'editorStickyScrollHover.background': '#1c2028',
      'scrollbarSlider.background': '#3a415066', 'scrollbarSlider.hoverBackground': '#4a5366aa', 'scrollbar.shadow': '#00000000', 'focusBorder': '#ff8f57', 'list.hoverBackground': '#232833', 'list.activeSelectionBackground': '#2d3546', 'list.focusBackground': '#2d3546', 'input.background': '#14161b', 'input.border': '#2e3440', 'menu.background': '#1c2028', 'menu.selectionBackground': '#2d3546', 'widget.shadow': '#00000066',
      'editorBracketHighlight.foreground1': '#9aa1ae', 'editorBracketHighlight.foreground2': '#b9a3d0', 'editorBracketHighlight.foreground3': '#8fb8bd', 'minimap.background': c.bg,
    },
  });
}
export const langOf = (p: string) => /\.(h|cpp|inl|hpp|c|cc|ipp|usf|ush)$/i.test(p) ? 'uecpp' : p.endsWith('.cs') ? 'csharp' : p.endsWith('.ini') ? 'ini' : /\.(uproject|uplugin|json)$/.test(p) ? 'json' : 'plaintext';
