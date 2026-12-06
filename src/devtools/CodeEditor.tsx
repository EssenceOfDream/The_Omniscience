import { useEffect, useRef } from 'react';
import { basicSetup, EditorView } from 'codemirror';
import { acceptCompletion } from '@codemirror/autocomplete';
import { EditorState, Prec, type Extension } from '@codemirror/state';
import { css } from '@codemirror/lang-css';
import { html } from '@codemirror/lang-html';
import { javascript } from '@codemirror/lang-javascript';
import { json } from '@codemirror/lang-json';
import { keymap } from '@codemirror/view';

export type CodeLanguage = 'css' | 'html' | 'javascript' | 'json' | 'text';

type Props = {
  value: string;
  language?: CodeLanguage;
  className?: string;
  ariaLabel: string;
  readOnly?: boolean;
  submitOnEnter?: boolean;
  onChange?: (value: string) => void;
  onSubmit?: (value: string) => void;
};

const languageExtensions: Record<CodeLanguage, () => Extension> = {
  css,
  html,
  javascript,
  json,
  text: () => [],
};

export function CodeEditor({
  value,
  language = 'javascript',
  className,
  ariaLabel,
  readOnly = false,
  submitOnEnter = false,
  onChange,
  onSubmit,
}: Props) {
  const parentRef = useRef<HTMLDivElement>(null);
  const editorRef = useRef<EditorView | null>(null);
  const callbacksRef = useRef({ onChange, onSubmit });
  callbacksRef.current = { onChange, onSubmit };

  useEffect(() => {
    if (!parentRef.current) return;
    const languageExtension = languageExtensions[language]();
    const submitKeymap: Extension = submitOnEnter
      ? Prec.highest(keymap.of([{
        key: 'Enter',
        run(view) {
          if (view.composing || view.compositionStarted) return false;
          if (acceptCompletion(view)) return true;
          const submit = callbacksRef.current.onSubmit;
          if (!submit) return false;
          submit(view.state.doc.toString());
          return true;
        },
      }]))
      : [];
    const editor = new EditorView({
      state: EditorState.create({
        doc: value,
        extensions: [
          submitKeymap,
          basicSetup,
          languageExtension,
          EditorView.editable.of(!readOnly),
          EditorState.readOnly.of(readOnly),
          EditorView.theme({
            '&': { height: submitOnEnter ? '64px' : '100%', backgroundColor: 'transparent' },
            '.cm-scroller': {
              overflow: 'auto',
              fontFamily: 'Consolas, "Cascadia Code", monospace',
              fontSize: '11px',
              lineHeight: '1.5',
            },
            '.cm-gutters': { backgroundColor: 'rgba(9, 10, 16, 0.3)', border: 'none' },
            '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'rgba(149, 115, 218, 0.1)' },
            '&.cm-focused': { outline: 'none' },
          }),
          EditorView.contentAttributes.of({ 'aria-label': ariaLabel, spellcheck: 'false' }),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) callbacksRef.current.onChange?.(update.state.doc.toString());
          }),
        ],
      }),
      parent: parentRef.current,
    });
    editorRef.current = editor;
    return () => {
      editor.destroy();
      editorRef.current = null;
    };
  }, [ariaLabel, language, readOnly, submitOnEnter]);

  useEffect(() => {
    const editor = editorRef.current;
    if (!editor || editor.state.doc.toString() === value) return;
    editor.dispatch({
      changes: { from: 0, to: editor.state.doc.length, insert: value },
    });
  }, [value]);

  return <div className={className ? `code-editor ${className}` : 'code-editor'} ref={parentRef} />;
}
