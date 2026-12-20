import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
} from 'react';
import {
  getDocument,
  type PDFDocumentLoadingTask,
  type PDFPageProxy,
  type RenderTask,
} from '@/lib/pdfjs';
import { cn } from 'cn';
import type { StyleBox } from '@/api/assignment-styles';
import {
  STYLE_AREAS,
  type StyleArea,
  type StyleAreas,
} from '@/lib/assignment-style-areas';
import { ErrorAlert } from './error-alert';
import { PaneLoading } from './loading';

const MIN_SIDE = 0.01;
const STEP = 0.005;

function clamp(box: StyleBox): StyleBox {
  const width = Math.min(1, Math.max(MIN_SIDE, box.width));
  const height = Math.min(1, Math.max(MIN_SIDE, box.height));
  return {
    x: Math.min(1 - width, Math.max(0, box.x)),
    y: Math.min(1 - height, Math.max(0, box.y)),
    width,
    height,
  };
}

/** Page 1 of a blank assignment, on which the teacher draws each style area. */
export function AssignmentStyleMarker({
  url,
  areas,
  active,
  disabled = false,
  onChange,
}: {
  url: string;
  areas: StyleAreas;
  active: StyleArea;
  disabled?: boolean;
  onChange: (area: StyleArea, box: StyleBox) => void;
}) {
  const [page, setPage] = useState<PDFPageProxy>();
  const [ratio, setRatio] = useState(11 / 8.5);
  const [error, setError] = useState('');
  const [drag, setDrag] = useState<{
    start: [number, number];
    box: StyleBox;
  } | null>(null);
  const surface = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let alive = true;
    let loading: PDFDocumentLoadingTask | undefined;
    void (async () => {
      const response = await fetch(url);
      if (!response.ok) throw new Error('Could not open the blank assignment.');
      loading = getDocument({
        data: new Uint8Array(await response.arrayBuffer()),
      });
      const document = await loading.promise;
      const first = await document.getPage(1);
      if (!alive) return;
      const viewport = first.getViewport({ scale: 1 });
      setRatio(viewport.height / viewport.width);
      setPage(first);
    })().catch((cause: unknown) => {
      if (alive)
        setError(
          cause instanceof Error
            ? cause.message
            : 'Could not open the blank assignment.'
        );
    });
    return () => {
      alive = false;
      void loading?.destroy();
    };
  }, [url]);

  function point(event: PointerEvent): [number, number] {
    const rect = surface.current!.getBoundingClientRect();
    return [
      Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width)),
      Math.min(1, Math.max(0, (event.clientY - rect.top) / rect.height)),
    ];
  }

  function spanning([x0, y0]: [number, number], [x1, y1]: [number, number]) {
    return {
      x: Math.min(x0, x1),
      y: Math.min(y0, y1),
      width: Math.abs(x1 - x0),
      height: Math.abs(y1 - y0),
    };
  }

  function down(event: PointerEvent<HTMLDivElement>) {
    if (disabled || event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    const start = point(event);
    setDrag({ start, box: spanning(start, start) });
  }

  function move(event: PointerEvent<HTMLDivElement>) {
    if (drag) setDrag({ ...drag, box: spanning(drag.start, point(event)) });
  }

  function up() {
    if (!drag) return;
    setDrag(null);
    if (drag.box.width >= MIN_SIDE && drag.box.height >= MIN_SIDE)
      onChange(active, drag.box);
  }

  function key(event: KeyboardEvent<HTMLDivElement>) {
    const box = areas[active];
    const delta = {
      ArrowLeft: [-STEP, 0],
      ArrowRight: [STEP, 0],
      ArrowUp: [0, -STEP],
      ArrowDown: [0, STEP],
    }[event.key];
    if (!box || !delta || disabled) return;
    event.preventDefault();
    const [dx, dy] = delta;
    onChange(
      active,
      clamp(
        event.shiftKey
          ? { ...box, width: box.width + dx, height: box.height + dy }
          : { ...box, x: box.x + dx, y: box.y + dy }
      )
    );
  }

  if (error) return <ErrorAlert error={error} />;
  if (!page) return <PaneLoading label="Opening the blank assignment…" />;

  const activeArea = STYLE_AREAS.find((area) => area.key === active)!;
  return (
    <div
      ref={surface}
      role="application"
      tabIndex={0}
      aria-label={`Page 1 of the blank assignment. Drag to draw the ${activeArea.label.toLowerCase()} area. Arrow keys move it; Shift with arrow keys resizes it.`}
      className={cn(
        'relative w-full touch-none overflow-hidden border bg-white shadow-sm outline-none select-none focus-visible:ring-2 focus-visible:ring-ring',
        disabled ? 'cursor-default' : 'cursor-crosshair'
      )}
      style={{ aspectRatio: `1 / ${ratio}` }}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={() => setDrag(null)}
      onKeyDown={key}
    >
      <PageCanvas page={page} />
      {STYLE_AREAS.map(({ key: area, label, tone }) => {
        const box = drag && area === active ? drag.box : areas[area];
        if (!box) return null;
        return (
          <div
            key={area}
            className={cn(
              'pointer-events-none absolute border-2',
              tone,
              area === active ? 'border-solid' : 'border-dashed opacity-80'
            )}
            style={{
              left: `${box.x * 100}%`,
              top: `${box.y * 100}%`,
              width: `${box.width * 100}%`,
              height: `${box.height * 100}%`,
            }}
          >
            <span className="absolute -top-0.5 left-0 -translate-y-full bg-background px-1 text-[11px] leading-4 font-medium">
              {label}
            </span>
          </div>
        );
      })}
    </div>
  );
}

function PageCanvas({ page }: { page: PDFPageProxy }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [width, setWidth] = useState(0);

  useEffect(() => {
    const element = canvas.current?.parentElement;
    if (!element) return;
    let timer: number | undefined;
    const observer = new ResizeObserver(([entry]) => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setWidth(entry.contentRect.width), 120);
    });
    observer.observe(element);
    setWidth(element.getBoundingClientRect().width);
    return () => {
      window.clearTimeout(timer);
      observer.disconnect();
    };
  }, []);

  useEffect(() => {
    const element = canvas.current;
    if (!element || width <= 0) return;
    let alive = true;
    let task: RenderTask | undefined;
    void (async () => {
      const natural = page.getViewport({ scale: 1 });
      const density = Math.min(window.devicePixelRatio || 1, 2);
      const viewport = page.getViewport({ scale: width / natural.width });
      const next = document.createElement('canvas');
      next.width = Math.ceil(viewport.width * density);
      next.height = Math.ceil(viewport.height * density);
      task = page.render({
        canvas: next,
        viewport,
        transform: [density, 0, 0, density, 0, 0],
      });
      await task.promise;
      if (!alive) return;
      element.width = next.width;
      element.height = next.height;
      element.getContext('2d')?.drawImage(next, 0, 0);
    })().catch(() => undefined);
    return () => {
      alive = false;
      task?.cancel();
    };
  }, [page, width]);

  return (
    <canvas
      ref={canvas}
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 size-full"
    />
  );
}
