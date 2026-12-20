import { useId, useRef, type ReactNode } from 'react';
import { DragDropProvider } from '@dnd-kit/react';
import { isSortable, useSortable } from '@dnd-kit/react/sortable';
import { ArrowDown, ArrowUp, GripVertical, Plus, Trash2 } from 'lucide-react';
import { cn } from 'cn';
import type {
  BuiltHeader,
  FontFamily,
  HeaderRow,
  PageFooter,
} from '@/api/assignment-styles';
import {
  HEADER_COLORS,
  HEADER_SIZES,
  HEADER_TOKENS,
  insertText,
  wrapSelection,
  type Format,
} from '@/lib/header-markup';
import { Button } from './ui/button';
import { Input } from './ui/input';
import { Label } from './ui/label';
import { Switch } from './ui/switch';

const MAX_HEADER_ROWS = 16;

const FONT_OPTIONS: { value: FontFamily; label: string }[] = [
  { value: 'serif', label: 'Computer Modern (default)' },
  { value: 'times', label: 'Times' },
  { value: 'helvetica', label: 'Helvetica' },
  { value: 'courier', label: 'Courier' },
];

const NUMBER_OPTIONS: { value: PageFooter['numbers']; label: string }[] = [
  { value: 'number', label: '2' },
  { value: 'page', label: 'Page 2' },
  { value: 'page_of', label: 'Page 2 of 5' },
];

const POSITION_OPTIONS: { value: PageFooter['position']; label: string }[] = [
  { value: 'left', label: 'Left' },
  { value: 'center', label: 'Center' },
  { value: 'right', label: 'Right' },
];

type Slot = 'left' | 'center' | 'right';
const SLOTS: { key: Slot; label: string }[] = [
  { key: 'left', label: 'Left' },
  { key: 'center', label: 'Center' },
  { key: 'right', label: 'Right' },
];

type Focus = { row: number; slot: Slot };

const selectClass =
  'h-8 min-w-0 border border-input bg-transparent px-2 text-xs outline-none focus-visible:border-ring focus-visible:ring-1 focus-visible:ring-ring/50 disabled:opacity-50 dark:bg-input/30';

const baseRow: HeaderRow = {
  kind: 'text',
  left: '',
  center: '',
  right: '',
  size: 11,
  layout: 'stacked',
  name_label: 'Name',
  id_label: 'Student ID',
  student_id: true,
};

const rowTitles: Record<HeaderRow['kind'], string> = {
  text: 'Text',
  name_id: 'Name and ID',
  line: 'Line',
  space: 'Space',
};

/** Rows, font and footer of a header the teacher builds. */
export function HeaderBuilder({
  value,
  font,
  disabled = false,
  onChange,
  onFontChange,
}: {
  value: BuiltHeader;
  font: FontFamily;
  disabled?: boolean;
  onChange: (next: BuiltHeader) => void;
  onFontChange: (next: FontFamily) => void;
}) {
  const group = useId();
  const root = useRef<HTMLDivElement>(null);
  const focus = useRef<Focus | null>(null);
  const { rows } = value;
  const hasName = rows.some((row) => row.kind === 'name_id');
  const full = rows.length >= MAX_HEADER_ROWS;

  function setRows(next: HeaderRow[]) {
    onChange({ ...value, rows: next });
  }

  function update(index: number, change: Partial<HeaderRow>) {
    setRows(rows.map((row, i) => (i === index ? { ...row, ...change } : row)));
  }

  function move(from: number, to: number) {
    if (to < 0 || to >= rows.length || from === to) return;
    const next = [...rows];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    setRows(next);
  }

  function add(row: HeaderRow) {
    setRows([...rows, row]);
  }

  function slotInput(index: number, slot: Slot) {
    return root.current?.querySelector<HTMLInputElement>(
      `[data-slot-input="${index}-${slot}"]`
    );
  }

  /** Edit the slot last used in this row, then put the cursor back in it. */
  function edit(
    index: number,
    change: (
      value: string,
      start: number,
      end: number
    ) => { value: string; start: number; end: number }
  ) {
    const slot = focus.current?.row === index ? focus.current.slot : 'left';
    const row = rows[index];
    const input = slotInput(index, slot);
    const text = row[slot];
    const start = input?.selectionStart ?? text.length;
    const end = input?.selectionEnd ?? text.length;
    const edit = change(text, start, end);
    update(index, { [slot]: edit.value });
    requestAnimationFrame(() => {
      const next = slotInput(index, slot);
      next?.focus();
      next?.setSelectionRange(edit.start, edit.end);
    });
  }

  return (
    <div ref={root} className="grid gap-5">
      <div className="grid gap-2">
        <h3 className="text-sm font-medium">Header rows</h3>
        <DragDropProvider
          onDragEnd={(event) => {
            const source = event.operation.source;
            if (event.canceled || disabled || !isSortable(source)) return;
            move(source.initialIndex, source.index);
          }}
        >
          <ul className="grid gap-3">
            {rows.map((row, index) => (
              <SortableRow
                key={index}
                index={index}
                group={group}
                count={rows.length}
                disabled={disabled}
                title={rowTitles[row.kind]}
                onMove={(to) => move(index, to)}
                onRemove={() => setRows(rows.filter((_, i) => i !== index))}
              >
                {row.kind === 'text' && (
                  <TextRow
                    row={row}
                    index={index}
                    disabled={disabled}
                    onFocusSlot={(slot) =>
                      (focus.current = { row: index, slot })
                    }
                    onChange={(change) => update(index, change)}
                    onInsert={(token) =>
                      edit(index, (text, start, end) =>
                        insertText(text, start, end, token)
                      )
                    }
                    onFormat={(format) =>
                      edit(index, (text, start, end) =>
                        wrapSelection(text, start, end, format)
                      )
                    }
                  />
                )}
                {row.kind === 'name_id' && (
                  <NameRow
                    row={row}
                    index={index}
                    disabled={disabled}
                    onChange={(change) => update(index, change)}
                  />
                )}
                {row.kind === 'line' && (
                  <p className="text-xs text-muted-foreground">
                    A line across the page.
                  </p>
                )}
                {row.kind === 'space' && (
                  <div className="flex items-center gap-2">
                    <Label
                      htmlFor={`${group}-space-${index}`}
                      className="text-xs"
                    >
                      Height (points)
                    </Label>
                    <Input
                      id={`${group}-space-${index}`}
                      type="number"
                      min={1}
                      max={200}
                      disabled={disabled}
                      className="w-20"
                      value={row.size}
                      onChange={(event) =>
                        update(index, { size: Number(event.target.value) || 1 })
                      }
                    />
                  </div>
                )}
              </SortableRow>
            ))}
          </ul>
        </DragDropProvider>
        <fieldset
          className="flex flex-wrap items-center gap-2"
          disabled={disabled || full}
        >
          <legend className="sr-only">Add row</legend>
          <span aria-hidden="true" className="text-xs text-muted-foreground">
            Add row
          </span>
          <AddButton label="Text" onClick={() => add({ ...baseRow })} />
          <AddButton
            label="Line"
            onClick={() => add({ ...baseRow, kind: 'line' })}
          />
          <AddButton
            label="Space"
            onClick={() => add({ ...baseRow, kind: 'space', size: 12 })}
          />
          {!hasName && (
            <AddButton
              label="Name and ID"
              onClick={() => add({ ...baseRow, kind: 'name_id' })}
            />
          )}
          {full && (
            <span className="text-xs text-muted-foreground">
              A header can have at most {MAX_HEADER_ROWS} rows.
            </span>
          )}
        </fieldset>
      </div>

      <div className="grid gap-2">
        <Label htmlFor={`${group}-font`} className="text-sm font-medium">
          Font
        </Label>
        <select
          id={`${group}-font`}
          className={cn(selectClass, 'max-w-xs')}
          disabled={disabled}
          value={font}
          onChange={(event) => onFontChange(event.target.value as FontFamily)}
        >
          {FONT_OPTIONS.map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
      </div>

      <FooterControls
        id={group}
        footer={value.footer}
        disabled={disabled}
        onChange={(footer) => onChange({ ...value, footer })}
      />
    </div>
  );
}

function AddButton({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <Button type="button" variant="outline" size="sm" onClick={onClick}>
      <Plus aria-hidden="true" />
      {label}
    </Button>
  );
}

function SortableRow({
  index,
  group,
  count,
  disabled,
  title,
  onMove,
  onRemove,
  children,
}: {
  index: number;
  group: string;
  count: number;
  disabled: boolean;
  title: string;
  onMove: (to: number) => void;
  onRemove: () => void;
  children: ReactNode;
}) {
  const { ref, handleRef, isDragging } = useSortable({
    id: index,
    index,
    group,
    type: group,
    accept: group,
    disabled: disabled || count < 2,
  });
  return (
    <li
      ref={ref}
      className={cn(
        'grid gap-2 border bg-background p-3',
        isDragging && 'opacity-50'
      )}
    >
      <div className="flex items-center gap-1">
        <Button
          ref={handleRef}
          type="button"
          variant="ghost"
          size="icon-sm"
          className="cursor-grab touch-none"
          disabled={disabled || count < 2}
          aria-label={`Drag row ${index + 1}, ${title}`}
          title="Drag to reorder"
        >
          <GripVertical aria-hidden="true" />
        </Button>
        <span className="me-auto text-sm font-medium">
          {index + 1}. {title}
        </span>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          disabled={disabled || index === 0}
          aria-label={`Move row ${index + 1} up`}
          title="Move up"
          onClick={() => onMove(index - 1)}
        >
          <ArrowUp aria-hidden="true" />
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          disabled={disabled || index === count - 1}
          aria-label={`Move row ${index + 1} down`}
          title="Move down"
          onClick={() => onMove(index + 1)}
        >
          <ArrowDown aria-hidden="true" />
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          disabled={disabled}
          aria-label={`Remove row ${index + 1}`}
          title="Remove"
          onClick={onRemove}
        >
          <Trash2 aria-hidden="true" />
        </Button>
      </div>
      {children}
    </li>
  );
}

function TextRow({
  row,
  index,
  disabled,
  onFocusSlot,
  onChange,
  onInsert,
  onFormat,
}: {
  row: HeaderRow;
  index: number;
  disabled: boolean;
  onFocusSlot: (slot: Slot) => void;
  onChange: (change: Partial<HeaderRow>) => void;
  onInsert: (token: string) => void;
  onFormat: (format: Format) => void;
}) {
  const keepFocus = (event: React.MouseEvent) => event.preventDefault();
  return (
    <div className="grid gap-2">
      <div className="grid gap-2 sm:grid-cols-3">
        {SLOTS.map(({ key, label }) => (
          <div key={key} className="grid gap-1">
            <Label htmlFor={`row-${index}-${key}`} className="text-xs">
              {label}
              <span className="sr-only"> text of row {index + 1}</span>
            </Label>
            <Input
              id={`row-${index}-${key}`}
              data-slot-input={`${index}-${key}`}
              disabled={disabled}
              value={row[key]}
              onFocus={() => onFocusSlot(key)}
              onChange={(event) => onChange({ [key]: event.target.value })}
            />
          </div>
        ))}
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <div role="group" aria-label="Format" className="flex gap-1">
          <FormatButton
            label="Bold"
            disabled={disabled}
            onMouseDown={keepFocus}
            onClick={() => onFormat('bold')}
          >
            <b>B</b>
          </FormatButton>
          <FormatButton
            label="Italic"
            disabled={disabled}
            onMouseDown={keepFocus}
            onClick={() => onFormat('italic')}
          >
            <i>I</i>
          </FormatButton>
          <FormatButton
            label="Underline"
            disabled={disabled}
            onMouseDown={keepFocus}
            onClick={() => onFormat('underline')}
          >
            <u>U</u>
          </FormatButton>
        </div>
        <select
          aria-label={`Color for row ${index + 1}`}
          className={selectClass}
          disabled={disabled}
          value=""
          onChange={(event) => {
            if (event.target.value) onFormat(`color:${event.target.value}`);
          }}
        >
          <option value="">Color…</option>
          {HEADER_COLORS.map((color) => (
            <option key={color} value={color}>
              {color[0].toUpperCase() + color.slice(1)}
            </option>
          ))}
        </select>
        <select
          aria-label={`Insert detail in row ${index + 1}`}
          className={selectClass}
          disabled={disabled}
          value=""
          onChange={(event) => {
            if (event.target.value) onInsert(event.target.value);
          }}
        >
          <option value="">Insert detail…</option>
          {HEADER_TOKENS.map((item) => (
            <option key={item.token} value={item.token}>
              {item.label}
            </option>
          ))}
        </select>
        <select
          aria-label={`Size of row ${index + 1}`}
          className={selectClass}
          disabled={disabled}
          value={row.size}
          onChange={(event) => onChange({ size: Number(event.target.value) })}
        >
          {[...new Set([...HEADER_SIZES, row.size])]
            .sort((a, b) => a - b)
            .map((size) => (
              <option key={size} value={size}>
                {size} pt
              </option>
            ))}
        </select>
      </div>
    </div>
  );
}

function FormatButton({
  label,
  children,
  ...props
}: {
  label: string;
  children: ReactNode;
  disabled: boolean;
  onMouseDown: (event: React.MouseEvent) => void;
  onClick: () => void;
}) {
  return (
    <Button
      type="button"
      variant="outline"
      size="icon-sm"
      aria-label={label}
      title={label}
      {...props}
    >
      {children}
    </Button>
  );
}

function NameRow({
  row,
  index,
  disabled,
  onChange,
}: {
  row: HeaderRow;
  index: number;
  disabled: boolean;
  onChange: (change: Partial<HeaderRow>) => void;
}) {
  const id = `row-${index}`;
  return (
    <div className="grid gap-3 sm:grid-cols-2">
      <div className="grid gap-1">
        <Label htmlFor={`${id}-layout`} className="text-xs">
          Layout
        </Label>
        <select
          id={`${id}-layout`}
          className={selectClass}
          disabled={disabled}
          value={row.layout}
          onChange={(event) =>
            onChange({ layout: event.target.value as HeaderRow['layout'] })
          }
        >
          <option value="stacked">Stacked</option>
          <option value="side_by_side">Side by side</option>
        </select>
      </div>
      <div className="grid gap-1">
        <Label htmlFor={`${id}-name`} className="text-xs">
          Name label
        </Label>
        <Input
          id={`${id}-name`}
          disabled={disabled}
          value={row.name_label}
          onChange={(event) => onChange({ name_label: event.target.value })}
        />
      </div>
      <div className="flex items-center gap-2">
        <Switch
          id={`${id}-student-id`}
          aria-label="Student ID"
          disabled={disabled}
          checked={row.student_id}
          onCheckedChange={(checked) => onChange({ student_id: checked })}
        />
        <Label htmlFor={`${id}-student-id`} className="text-xs">
          Ask for a student ID
        </Label>
      </div>
      {row.student_id && (
        <div className="grid gap-1">
          <Label htmlFor={`${id}-id`} className="text-xs">
            ID label
          </Label>
          <Input
            id={`${id}-id`}
            disabled={disabled}
            value={row.id_label}
            onChange={(event) => onChange({ id_label: event.target.value })}
          />
        </div>
      )}
    </div>
  );
}

function FooterControls({
  id,
  footer,
  disabled,
  onChange,
}: {
  id: string;
  footer: PageFooter;
  disabled: boolean;
  onChange: (footer: PageFooter) => void;
}) {
  return (
    <fieldset className="grid gap-3" disabled={disabled}>
      <legend className="mb-1 text-sm font-medium">Page footer</legend>
      <p className="text-xs text-muted-foreground">
        Page numbers are always printed. GraderCraft reads them to put scanned
        pages in order.
      </p>
      <div className="grid gap-3 sm:grid-cols-2">
        <div className="grid gap-1">
          <Label htmlFor={`${id}-numbers`} className="text-xs">
            Page number format
          </Label>
          <select
            id={`${id}-numbers`}
            className={selectClass}
            value={footer.numbers}
            onChange={(event) =>
              onChange({
                ...footer,
                numbers: event.target.value as PageFooter['numbers'],
              })
            }
          >
            {NUMBER_OPTIONS.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </div>
        <div className="grid gap-1">
          <Label htmlFor={`${id}-position`} className="text-xs">
            Position
          </Label>
          <select
            id={`${id}-position`}
            className={selectClass}
            value={footer.position}
            onChange={(event) =>
              onChange({
                ...footer,
                position: event.target.value as PageFooter['position'],
              })
            }
          >
            {POSITION_OPTIONS.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </div>
      </div>
      <div className="grid gap-1">
        <Label htmlFor={`${id}-text`} className="text-xs">
          Footer text (optional, no digits)
        </Label>
        <Input
          id={`${id}-text`}
          maxLength={60}
          value={footer.text}
          onChange={(event) =>
            onChange({ ...footer, text: event.target.value })
          }
        />
      </div>
    </fieldset>
  );
}
