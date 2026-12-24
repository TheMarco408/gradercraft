/**
 * A border between two parts of the Grade page that can be dragged, or moved
 * with the arrow keys, to resize them.
 *
 * It sits inside the CSS grid it resizes and only changes CSS variables on
 * it. The parts themselves are never rebuilt, so typed feedback and the
 * picture's zoom survive, and dragging stays quick on a long rubric.
 */
import { useRef, useState, type PointerEvent } from 'react';
import { cn } from 'cn';

export type PaneBounds = { min: number; max: number; default: number };

export function PaneDivider({
  label,
  orientation,
  unit,
  value,
  bounds,
  variables,
  onChange,
  className,
}: {
  label: string;
  /** Which way the line runs: a `vertical` one is dragged left and right. */
  orientation: 'vertical' | 'horizontal';
  /** `percent`: the share of the grid before the line. `pixels`: the size of
   * the part after it. */
  unit: 'percent' | 'pixels';
  value: number;
  bounds: PaneBounds;
  /** The grid's CSS variables for a value. */
  variables: (value: number) => Record<string, string>;
  /** Called once a new size is settled, not on every move. */
  onChange: (value: number) => void;
  /** Places the line in the grid. */
  className?: string;
}) {
  const vertical = orientation === 'vertical';
  // `grip` is how far from the middle of the line the pointer took hold of it.
  const drag = useRef<{ grip: number; value: number } | null>(null);
  const [dragging, setDragging] = useState(false);

  const clamp = (next: number) =>
    Math.round(Math.min(bounds.max, Math.max(bounds.min, next)));

  /** Show a size without saving it. */
  function preview(line: HTMLElement, next: number) {
    for (const [name, size] of Object.entries(variables(next)))
      line.parentElement?.style.setProperty(name, size);
  }

  function settle(line: HTMLElement, next: number) {
    preview(line, next);
    onChange(next);
  }

  /** Where the pointer is along the direction the line moves in. */
  const position = (event: PointerEvent) =>
    vertical ? event.clientX : event.clientY;

  function finish(line: HTMLElement, cancel = false) {
    const current = drag.current;
    if (!current) return;
    drag.current = null;
    setDragging(false);
    if (cancel) preview(line, value);
    // A click that moved nothing must not save a size.
    else if (current.value !== value) settle(line, current.value);
  }

  return (
    <div
      role="separator"
      tabIndex={0}
      aria-label={label}
      aria-description="Use arrow keys to resize and Home to reset."
      aria-orientation={orientation}
      aria-valuemin={bounds.min}
      aria-valuemax={bounds.max}
      aria-valuenow={value}
      aria-valuetext={`${value} ${unit}`}
      title="Drag to resize. Double-click to reset."
      data-dragging={dragging}
      className={cn(
        // A single-column page (below `lg`) has nothing to resize.
        'group/divider absolute z-20 hidden touch-none items-center justify-center outline-none select-none lg:flex',
        vertical ? 'cursor-col-resize' : 'cursor-row-resize',
        className
      )}
      onPointerDown={(event) => {
        if (event.button !== 0 || !event.isPrimary) return;
        event.preventDefault();
        const line = event.currentTarget;
        line.focus();
        line.setPointerCapture(event.pointerId);
        const box = line.getBoundingClientRect();
        const middle = vertical
          ? box.left + box.width / 2
          : box.top + box.height / 2;
        drag.current = { grip: position(event) - middle, value };
        setDragging(true);
      }}
      onPointerMove={(event) => {
        const current = drag.current;
        const grid = event.currentTarget.parentElement;
        if (!current || !grid) return;
        const box = grid.getBoundingClientRect();
        const [start, size] = vertical
          ? [box.left, box.width]
          : [box.top, box.height];
        const at = position(event) - current.grip - start;
        current.value = clamp(
          unit === 'percent' ? (at / size) * 100 : size - at
        );
        preview(event.currentTarget, current.value);
      }}
      onPointerUp={(event) => finish(event.currentTarget)}
      onPointerCancel={(event) => finish(event.currentTarget, true)}
      onLostPointerCapture={(event) => finish(event.currentTarget)}
      onDoubleClick={(event) => settle(event.currentTarget, bounds.default)}
      onKeyDown={(event) => {
        const line = event.currentTarget;
        const step = (unit === 'percent' ? 2 : 16) * (event.shiftKey ? 3 : 1);
        // Moving the line forward shrinks the part after it.
        const forward = unit === 'percent' ? step : -step;
        if (event.key === (vertical ? 'ArrowRight' : 'ArrowDown'))
          settle(line, clamp(value + forward));
        else if (event.key === (vertical ? 'ArrowLeft' : 'ArrowUp'))
          settle(line, clamp(value - forward));
        else if (event.key === 'Home') settle(line, bounds.default);
        else if (event.key === 'Escape' && drag.current) finish(line, true);
        else return;
        // The grading shortcuts skip a handled key: the arrows would also
        // move to another submission.
        event.preventDefault();
      }}
    >
      {/* The grip, so the border is seen to be movable. */}
      <span
        aria-hidden="true"
        className={cn(
          'rounded-full bg-foreground/25 transition-colors group-hover/divider:bg-foreground/60 group-focus-visible/divider:bg-ring group-data-[dragging=true]/divider:bg-ring',
          vertical ? 'h-10 w-1' : 'h-1 w-10'
        )}
      />
    </div>
  );
}
