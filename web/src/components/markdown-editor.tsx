import { defaultKeymap, history, historyKeymap } from '@codemirror/commands';
import {
  defaultHighlightStyle,
  syntaxHighlighting,
} from '@codemirror/language';
import { search, searchKeymap } from '@codemirror/search';
import {
  Annotation,
  Compartment,
  EditorState,
  StateEffect,
  StateField,
  type Extension,
  type Text,
} from '@codemirror/state';
import {
  Decoration,
  EditorView,
  drawSelection,
  highlightActiveLine,
  highlightActiveLineGutter,
  highlightSpecialChars,
  keymap,
  lineNumbers,
  placeholder as editorPlaceholder,
  WidgetType,
  type DecorationSet,
} from '@codemirror/view';
import {
  memo,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type Ref,
} from 'react';
import type { OutlineEntry } from '@/lib/assignment-outline';
import type { LineHint } from '@/lib/markdown-hints';
import { cn } from '@/lib/utils';
import { uploadQuestionImage } from '@/api/question-images';
import { errorMessage } from '@/lib/error-message';
import { pictureFiles, pictureInsertion } from '@/lib/picture-markdown';

export type MarkdownEditorNavigation = {
  focusLine: (line: number) => void;
};

const externalDocument = Annotation.define<boolean>();

const editorTheme = EditorView.theme({
  '&': {
    height: '100%',
    minHeight: '0',
    backgroundColor: 'var(--background)',
    color: 'var(--foreground)',
    fontSize: '1rem',
  },
  '&.cm-focused': {
    outline: 'none',
  },
  '.cm-scroller': {
    overflow: 'auto',
    overscrollBehavior: 'contain',
    fontFamily:
      'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace',
    lineHeight: '1.625',
  },
  '.cm-content': {
    minHeight: '100%',
    padding: '0',
    caretColor: 'var(--foreground)',
  },
  '.cm-line': { padding: '0 1rem 0 0.75rem' },
  '.cm-gutters': {
    backgroundColor: 'color-mix(in oklab, var(--muted) 45%, transparent)',
    color: 'var(--muted-foreground)',
    borderRight: '1px solid var(--border)',
  },
  '.cm-activeLine, .cm-activeLineGutter': {
    backgroundColor: 'color-mix(in oklab, var(--accent) 65%, transparent)',
  },
  '&:has(.cm-placeholder) .cm-activeLine, &:has(.cm-placeholder) .cm-activeLineGutter':
    { backgroundColor: 'transparent' },
  '.cm-selectionBackground, &.cm-focused .cm-selectionBackground': {
    backgroundColor: 'color-mix(in oklab, var(--primary) 25%, transparent)',
  },
  '.cm-validation-line': {
    backgroundColor: 'color-mix(in oklab, var(--destructive) 14%, transparent)',
    boxShadow: 'inset 3px 0 var(--destructive)',
  },
  '.cm-placeholder': { color: 'var(--muted-foreground)' },
  '.cm-line-hint': {
    marginInlineStart: '2ch',
    color: 'var(--muted-foreground)',
    fontFamily: 'var(--font-sans)',
    fontSize: '0.8125rem',
    userSelect: 'none',
    pointerEvents: 'none',
  },
  '.cm-line-hint-error': { color: 'var(--destructive)' },
  '.cm-line-hint-warning': {
    color:
      'color-mix(in oklab, var(--destructive) 75%, var(--muted-foreground))',
  },
});

class LineHintWidget extends WidgetType {
  readonly hint: LineHint;

  constructor(hint: LineHint) {
    super();
    this.hint = hint;
  }

  eq(other: LineHintWidget) {
    return (
      other.hint.text === this.hint.text && other.hint.tone === this.hint.tone
    );
  }

  toDOM() {
    const element = document.createElement('span');
    element.className = `cm-line-hint cm-line-hint-${this.hint.tone}`;
    element.textContent = this.hint.text;
    return element;
  }
}

const setLineHints = StateEffect.define<LineHint[]>();

function lineHintDecorations(doc: Text, hints: LineHint[]) {
  return Decoration.set(
    hints
      .filter((hint) => hint.line >= 1 && hint.line <= doc.lines)
      .map((hint) =>
        Decoration.widget({
          widget: new LineHintWidget(hint),
          side: 1,
        }).range(doc.line(hint.line).to)
      ),
    true
  );
}

const lineHintField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(decorations, transaction) {
    let next = decorations.map(transaction.changes);
    for (const effect of transaction.effects)
      if (effect.is(setLineHints))
        next = lineHintDecorations(transaction.state.doc, effect.value);
    return next;
  },
  provide: (field) => EditorView.decorations.from(field),
});

function errorLineExtension(line: number | null): Extension {
  if (line === null) return [];
  return EditorView.decorations.of((view): DecorationSet => {
    if (line > view.state.doc.lines) return Decoration.none;
    return Decoration.set([
      Decoration.line({ class: 'cm-validation-line' }).range(
        view.state.doc.line(line).from
      ),
    ]);
  });
}

function entryAtLine(entries: OutlineEntry[], line: number) {
  let low = 0;
  let high = entries.length;
  while (low < high) {
    const middle = Math.floor((low + high) / 2);
    if ((entries[middle].line ?? Number.POSITIVE_INFINITY) <= line)
      low = middle + 1;
    else high = middle;
  }
  return entries[Math.max(0, low - 1)];
}

export const MarkdownEditor = memo(function MarkdownEditor({
  ref,
  id,
  value,
  readOnly,
  disabled,
  invalid,
  describedBy,
  errorLine,
  outlineEntries,
  lineHints,
  active,
  navigation,
  className,
  placeholder,
  onChange,
  onActiveChange,
  onPictureError,
}: {
  ref?: Ref<MarkdownEditorNavigation>;
  id: string;
  value: string;
  readOnly: boolean;
  disabled: boolean;
  invalid: boolean;
  describedBy?: string;
  errorLine: number | null;
  outlineEntries: OutlineEntry[];
  lineHints: LineHint[] | null;
  active: boolean;
  navigation?: { line: number };
  className?: string;
  placeholder: string;
  onChange: (value: string) => void;
  onActiveChange: (key: string | null) => void;
  /** Pasting or dropping a picture uploads it; this hears when that fails. */
  onPictureError?: (message: string) => void;
}) {
  const mountRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView>(null);
  const callbacks = useRef({ onChange, onActiveChange, onPictureError });
  const entries = useRef(outlineEntries);
  const isActive = useRef(active);
  const lastActiveKey = useRef<string | null>(null);
  const writable = useRef(!readOnly && !disabled);
  const sortedEntries = useMemo(
    () =>
      outlineEntries
        .filter((entry) => entry.line !== null)
        .toSorted((a, b) => (a.line ?? 0) - (b.line ?? 0)),
    [outlineEntries]
  );
  // The editor's own handlers (typing, pasting, moving the cursor) are set up
  // once and read these refs to see the latest props. They are updated in a
  // layout effect, not while rendering, because React may render and then
  // throw the result away. Layout effects run in order before the ordinary
  // effects below, so those always see the new values.
  useLayoutEffect(() => {
    callbacks.current = { onChange, onActiveChange, onPictureError };
    writable.current = !readOnly && !disabled;
    entries.current = sortedEntries;
    isActive.current = active;
  });

  const [editable] = useState(() => new Compartment());
  const [attributes] = useState(() => new Compartment());
  const [validationLine] = useState(() => new Compartment());

  async function addPictures(view: EditorView, files: File[], at: number) {
    for (const file of files) {
      try {
        const { src } = await uploadQuestionImage(file);
        const position = Math.min(at, view.state.doc.length);
        const line = view.state.doc.lineAt(position);
        const { picture, atLineEnd } = pictureInsertion(
          line.text,
          src,
          file.name
        );
        const from = atLineEnd ? line.to : position;
        view.dispatch({
          changes: { from, insert: picture },
          selection: { anchor: from + picture.length },
        });
        at = from + picture.length;
      } catch (cause) {
        callbacks.current.onPictureError?.(
          errorMessage(cause, `Could not add ${file.name || 'the picture'}.`)
        );
      }
    }
  }

  function publishActive(view: EditorView, fromCursor: boolean) {
    if (!isActive.current || !entries.current.length) return;
    const position = fromCursor
      ? view.state.selection.main.head
      : view.lineBlockAtHeight(
          view.scrollDOM.scrollTop + view.scrollDOM.clientHeight / 3
        ).from;
    const { scrollTop, clientHeight, scrollHeight } = view.scrollDOM;
    const atBottom =
      !fromCursor &&
      scrollTop > 0 &&
      scrollTop + clientHeight >= scrollHeight - 1;
    const entry = atBottom
      ? entries.current.at(-1)
      : entryAtLine(entries.current, view.state.doc.lineAt(position).number);
    const key = entry?.key ?? null;
    if (key !== lastActiveKey.current) {
      lastActiveKey.current = key;
      callbacks.current.onActiveChange(key);
    }
  }

  useEffect(() => {
    const parent = mountRef.current;
    if (!parent) return;
    const view = new EditorView({
      parent,
      doc: value,
      extensions: [
        highlightSpecialChars(),
        history(),
        drawSelection(),
        syntaxHighlighting(defaultHighlightStyle, { fallback: true }),
        search({ top: true }),
        keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeymap]),
        lineNumbers(),
        highlightActiveLine(),
        highlightActiveLineGutter(),
        EditorView.lineWrapping,
        editorTheme,
        editorPlaceholder(placeholder),
        editable.of([
          EditorState.readOnly.of(readOnly || disabled),
          EditorView.editable.of(!readOnly && !disabled),
        ]),
        attributes.of(
          EditorView.contentAttributes.of({
            'aria-label': 'QA markdown',
            'aria-multiline': 'true',
            'aria-invalid': String(invalid),
            ...(describedBy ? { 'aria-describedby': describedBy } : {}),
            ...(disabled ? { 'aria-disabled': 'true' } : {}),
            spellcheck: 'false',
          })
        ),
        validationLine.of(errorLineExtension(errorLine)),
        lineHintField,
        EditorView.updateListener.of((update) => {
          if (
            update.docChanged &&
            !update.transactions.some((transaction) =>
              transaction.annotation(externalDocument)
            )
          )
            callbacks.current.onChange(update.state.doc.toString());
          if (update.selectionSet || update.viewportChanged)
            publishActive(update.view, update.selectionSet);
        }),
        EditorView.domEventHandlers({
          paste: (event, view) => {
            const files = pictureFiles(event.clipboardData);
            if (!writable.current || !files.length) return false;
            event.preventDefault();
            void addPictures(view, files, view.state.selection.main.head);
            return true;
          },
          drop: (event, view) => {
            const files = pictureFiles(event.dataTransfer);
            if (!writable.current || !files.length) return false;
            event.preventDefault();
            const at =
              view.posAtCoords({ x: event.clientX, y: event.clientY }) ??
              view.state.selection.main.head;
            void addPictures(view, files, at);
            return true;
          },
          scroll: (_event, view) => {
            publishActive(view, false);
            return false;
          },
          focus: (_event, view) => {
            requestAnimationFrame(() => publishActive(view, true));
            return false;
          },
        }),
      ],
    });
    viewRef.current = view;
    requestAnimationFrame(() => publishActive(view, false));
    return () => {
      viewRef.current = null;
      view.destroy();
    };
    // The editor instance is intentionally stable. Compartments and refs update it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const view = viewRef.current;
    if (!view || view.state.doc.toString() === value) return;
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: value },
      annotations: externalDocument.of(true),
    });
  }, [value]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    view.dispatch({
      effects: editable.reconfigure([
        EditorState.readOnly.of(readOnly || disabled),
        EditorView.editable.of(!readOnly && !disabled),
      ]),
    });
  }, [readOnly, disabled, editable]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    view.dispatch({
      effects: attributes.reconfigure(
        EditorView.contentAttributes.of({
          'aria-label': 'QA markdown',
          'aria-multiline': 'true',
          'aria-invalid': String(invalid),
          ...(describedBy ? { 'aria-describedby': describedBy } : {}),
          ...(disabled ? { 'aria-disabled': 'true' } : {}),
          spellcheck: 'false',
        })
      ),
    });
  }, [invalid, describedBy, disabled, attributes]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    view.dispatch({
      effects: validationLine.reconfigure(errorLineExtension(errorLine)),
    });
  }, [errorLine, validationLine, value]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view || lineHints === null) return;
    view.dispatch({ effects: setLineHints.of(lineHints) });
  }, [lineHints]);

  useEffect(() => {
    const view = viewRef.current;
    if (!active) {
      lastActiveKey.current = null;
      return;
    }
    if (view) requestAnimationFrame(() => publishActive(view, false));
  }, [active, outlineEntries]);

  function focusLine(line: number) {
    const view = viewRef.current;
    if (!view) return;
    const boundedLine = Math.min(Math.max(1, line), view.state.doc.lines);
    const position = view.state.doc.line(boundedLine).from;
    view.dispatch({
      selection: { anchor: position },
      effects: EditorView.scrollIntoView(position, {
        y: 'start',
        yMargin: Math.floor(view.scrollDOM.clientHeight / 3),
      }),
    });
    view.focus();
  }

  useImperativeHandle(ref, () => ({ focusLine }), []);

  useEffect(() => {
    if (navigation) focusLine(navigation.line);
  }, [navigation]);

  return (
    <div
      className={cn(
        'flex min-h-48 flex-col overflow-hidden rounded-md border border-input bg-background has-[.cm-content:focus-visible]:border-transparent has-[.cm-content:focus-visible]:outline-2 has-[.cm-content:focus-visible]:-outline-offset-2 has-[.cm-content:focus-visible]:outline-ring',
        invalid && 'border-destructive',
        disabled && 'opacity-50',
        className
      )}
    >
      <div id={id} ref={mountRef} className="min-h-0 flex-1 overflow-hidden" />
    </div>
  );
});
