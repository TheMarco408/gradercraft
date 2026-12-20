import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Bold, ImagePlus, Italic, Palette, Underline } from 'lucide-react';
import {
  RICH_COLORS,
  RICH_COLOR_CSS,
  domToMarkup,
  markupToDom,
  type RichColor,
} from '@/lib/rich-text';
import { Button } from './ui/button';

/**
 * A small editor for one paragraph of formatted question text. It reads and
 * writes only the question markup (`**bold**`, `*italic*`,
 * `[text]{.underline color=red}`); what the browser puts in the page is
 * read back through `domToMarkup`, so nothing else can leak out. Kept
 * behind `value` and `onChange` so another editor can replace it.
 */
export function RichTextEditor({
  value,
  onChange,
  label,
  onSubmit,
  onCancel,
  onAddPicture,
  pictureBusy = false,
  disabled = false,
  autoFocus = false,
}: {
  value: string;
  onChange: (markup: string) => void;
  label: string;
  /** Ctrl/Cmd+Enter. */
  onSubmit?: () => void;
  /** Escape. */
  onCancel?: () => void;
  onAddPicture?: () => void;
  pictureBusy?: boolean;
  disabled?: boolean;
  autoFocus?: boolean;
}) {
  const field = useRef<HTMLDivElement>(null);
  const shown = useRef<string | null>(null);
  const [colorsOpen, setColorsOpen] = useState(false);

  // Show `value` unless it is what the editor itself just wrote: rewriting
  // the DOM would move the caret.
  useLayoutEffect(() => {
    const element = field.current;
    if (!element || shown.current === value) return;
    markupToDom(value, element);
    shown.current = value;
  }, [value]);

  useEffect(() => {
    if (!autoFocus) return;
    const element = field.current;
    if (!element) return;
    element.focus();
    const range = document.createRange();
    range.selectNodeContents(element);
    range.collapse(false);
    const selection = window.getSelection();
    selection?.removeAllRanges();
    selection?.addRange(range);
  }, [autoFocus]);

  function emit() {
    const element = field.current;
    if (!element) return;
    const markup = domToMarkup(element);
    shown.current = markup;
    onChange(markup);
  }

  function command(name: 'bold' | 'italic' | 'underline') {
    field.current?.focus();
    document.execCommand(name);
    emit();
  }

  function applyColor(color: RichColor | null) {
    const element = field.current;
    const selection = window.getSelection();
    if (!element || !selection?.rangeCount) return;
    const range = selection.getRangeAt(0);
    if (range.collapsed || !element.contains(range.commonAncestorContainer))
      return;
    const content = range.extractContents();
    content.querySelectorAll('[data-color]').forEach((inner) => {
      inner.replaceWith(...Array.from(inner.childNodes));
    });
    const wrapper = document.createElement('span');
    if (color) {
      wrapper.setAttribute('data-color', color);
      wrapper.style.color = RICH_COLOR_CSS[color];
    }
    wrapper.appendChild(content);
    range.insertNode(wrapper);
    selection.removeAllRanges();
    const after = document.createRange();
    after.selectNodeContents(wrapper);
    selection.addRange(after);
    setColorsOpen(false);
    emit();
  }

  function insertText(text: string) {
    const clean = text.replace(/\s*[\r\n]+\s*/g, ' ');
    if (document.execCommand('insertText', false, clean)) return;
    const selection = window.getSelection();
    if (!selection?.rangeCount) return;
    const range = selection.getRangeAt(0);
    range.deleteContents();
    const node = document.createTextNode(clean);
    range.insertNode(node);
    range.setStartAfter(node);
    range.collapse(true);
    selection.removeAllRanges();
    selection.addRange(range);
  }

  const keepSelection = (event: React.MouseEvent) => event.preventDefault();

  return (
    <div className="space-y-1">
      <div
        role="toolbar"
        aria-label="Text formatting"
        className="flex flex-wrap items-center gap-1"
      >
        {(
          [
            ['Bold', Bold, 'bold'],
            ['Italic', Italic, 'italic'],
            ['Underline', Underline, 'underline'],
          ] as const
        ).map(([name, Icon, action]) => (
          <Button
            key={name}
            type="button"
            variant="ghost"
            size="icon"
            aria-label={name}
            title={name}
            disabled={disabled}
            onMouseDown={keepSelection}
            onClick={() => command(action)}
          >
            <Icon aria-hidden="true" />
          </Button>
        ))}
        <div className="relative">
          <Button
            type="button"
            variant="ghost"
            size="icon"
            aria-label="Text color"
            title="Text color"
            aria-expanded={colorsOpen}
            disabled={disabled}
            onMouseDown={keepSelection}
            onClick={() => setColorsOpen((open) => !open)}
          >
            <Palette aria-hidden="true" />
          </Button>
          {colorsOpen && (
            <div
              role="menu"
              aria-label="Text colors"
              className="absolute start-0 top-full z-10 mt-1 flex gap-1 border bg-popover p-1 shadow-md"
            >
              {RICH_COLORS.map((color) => (
                <button
                  key={color}
                  type="button"
                  role="menuitem"
                  aria-label={`Color ${color}`}
                  title={color}
                  className="size-6 border"
                  style={{ backgroundColor: RICH_COLOR_CSS[color] }}
                  onMouseDown={keepSelection}
                  onClick={() => applyColor(color)}
                />
              ))}
              <button
                type="button"
                role="menuitem"
                aria-label="Remove color"
                title="Remove color"
                className="h-6 px-1 text-xs"
                onMouseDown={keepSelection}
                onClick={() => applyColor(null)}
              >
                None
              </button>
            </div>
          )}
        </div>
        {onAddPicture && (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            disabled={disabled || pictureBusy}
            onClick={onAddPicture}
          >
            <ImagePlus aria-hidden="true" />
            {pictureBusy ? 'Adding picture…' : 'Add picture'}
          </Button>
        )}
      </div>
      <div
        ref={field}
        role="textbox"
        aria-multiline="false"
        aria-label={label}
        contentEditable={!disabled}
        suppressContentEditableWarning
        className="min-h-20 border bg-background p-2 text-sm leading-relaxed focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none [&_u]:underline"
        onInput={emit}
        onBlur={emit}
        onKeyDown={(event) => {
          const modifier = event.ctrlKey || event.metaKey;
          const key = event.key.toLowerCase();
          if (event.key === 'Enter') {
            event.preventDefault();
            if (modifier) onSubmit?.();
          } else if (event.key === 'Escape') {
            event.preventDefault();
            event.stopPropagation();
            onCancel?.();
          } else if (modifier && !event.altKey && 'biu'.includes(key) && key) {
            event.preventDefault();
            command(
              key === 'b' ? 'bold' : key === 'i' ? 'italic' : 'underline'
            );
          }
        }}
        onPaste={(event) => {
          event.preventDefault();
          insertText(event.clipboardData.getData('text/plain'));
          emit();
        }}
        onDrop={(event) => event.preventDefault()}
      />
    </div>
  );
}
