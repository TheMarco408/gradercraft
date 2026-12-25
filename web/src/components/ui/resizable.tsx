/**
 * Panels a person can resize by dragging the line between them, styled for this
 * app on top of the `react-resizable-panels` library, which also provides the
 * arrow keys and the double-click that resets a size.
 */
import { cn } from 'cn';
import * as ResizablePrimitive from 'react-resizable-panels';

function ResizablePanelGroup({
  className,
  ...props
}: ResizablePrimitive.GroupProps) {
  return (
    <ResizablePrimitive.Group
      data-slot="resizable-panel-group"
      className={cn(
        'flex h-full w-full aria-[orientation=vertical]:flex-col',
        className
      )}
      {...props}
    />
  );
}

function ResizablePanel({ ...props }: ResizablePrimitive.PanelProps) {
  return <ResizablePrimitive.Panel data-slot="resizable-panel" {...props} />;
}

/**
 * The line between two panels. `withHandle` adds a small mark to it. `grip`
 * makes it a wide, clearly draggable bar with a hover and keyboard-focus look.
 */
function ResizableHandle({
  withHandle,
  grip,
  className,
  ...props
}: ResizablePrimitive.SeparatorProps & {
  withHandle?: boolean;
  grip?: boolean;
}) {
  return (
    <ResizablePrimitive.Separator
      data-slot="resizable-handle"
      className={cn(
        'relative flex w-px items-center justify-center bg-border ring-offset-background after:absolute after:inset-y-0 after:left-1/2 after:w-1 after:-translate-x-1/2 focus-visible:ring-1 focus-visible:ring-ring focus-visible:outline-hidden aria-[orientation=horizontal]:h-px aria-[orientation=horizontal]:w-full aria-[orientation=horizontal]:after:left-0 aria-[orientation=horizontal]:after:h-1 aria-[orientation=horizontal]:after:w-full aria-[orientation=horizontal]:after:translate-x-0 aria-[orientation=horizontal]:after:-translate-y-1/2 [&[aria-orientation=horizontal]>div]:rotate-90',
        // 8 px across, so it is easy to see and to grab.
        grip &&
          'group/handle w-2 shrink-0 border-x bg-muted transition-colors after:hidden hover:bg-accent focus-visible:bg-accent focus-visible:ring-2 aria-[orientation=horizontal]:h-2 aria-[orientation=horizontal]:border-x-0 aria-[orientation=horizontal]:border-y data-[separator=active]:bg-accent',
        className
      )}
      {...props}
    >
      {grip && (
        <div
          aria-hidden="true"
          className="z-10 h-10 w-1 shrink-0 rounded-full bg-foreground/35 transition-colors group-hover/handle:bg-foreground/70 group-focus-visible/handle:bg-ring group-data-[separator=active]/handle:bg-ring"
        />
      )}
      {withHandle && (
        <div className="z-10 flex h-6 w-1 shrink-0 rounded-none bg-border" />
      )}
    </ResizablePrimitive.Separator>
  );
}

export { ResizableHandle, ResizablePanel, ResizablePanelGroup };
