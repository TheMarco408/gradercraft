/**
 * The two cards at the bottom of the start-up page: a random tip, and what is
 * new in the running version. Nothing here asks the internet for anything.
 */
import { useState, type ReactNode } from 'react';
import { Lightbulb, Shuffle, Sparkles } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Kbd } from '@/components/ui/kbd';
import { appTips, randomTip } from '@/lib/app-tips';
import { notesFor } from '@/lib/release-notes';
import { usePreferences } from '@/stores/preferences';

/** A titled card with an icon, and a control or label on the right. */
function Card({
  id,
  title,
  icon,
  aside,
  children,
}: {
  id: string;
  title: string;
  icon: ReactNode;
  aside?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section
      aria-labelledby={id}
      className="flex min-w-0 flex-col gap-3 rounded-xl border bg-card p-5"
    >
      <div className="flex min-h-8 items-center gap-2">
        <span
          aria-hidden="true"
          className="grid size-8 shrink-0 place-items-center rounded-lg bg-primary/10 text-primary [&_svg]:size-4"
        >
          {icon}
        </span>
        <h2 id={id} className="min-w-0 flex-1 text-sm font-semibold">
          {title}
        </h2>
        {aside}
      </div>
      {children}
    </section>
  );
}

/** One tip, different at each start, with a button for another. */
export function TipCard() {
  const bindings = usePreferences((state) => state.gradingBindings);
  const shortcuts = usePreferences((state) => state.gradingShortcuts);
  const tips = appTips(bindings, shortcuts);
  const [tip, setTip] = useState(() => randomTip(tips));
  return (
    <Card
      id="start-tip"
      title="Tip"
      icon={<Lightbulb />}
      aside={
        <Button
          variant="ghost"
          size="sm"
          onClick={() => setTip(randomTip(tips, tip.id))}
        >
          <Shuffle aria-hidden="true" />
          Another tip
        </Button>
      }
    >
      {/* Announced to screen readers when the button changes it. */}
      <div aria-live="polite" className="grid gap-1.5">
        <p className="flex flex-wrap items-center gap-2 text-base font-medium">
          {tip.title}
          {tip.keyLabel && (
            <Kbd className="h-6 rounded-md border px-2 text-foreground">
              {tip.keyLabel}
            </Kbd>
          )}
        </p>
        <p className="text-muted-foreground">{tip.text}</p>
        {tip.where && (
          <p className="text-xs text-muted-foreground">
            Find it in: {tip.where}
          </p>
        )}
      </div>
    </Card>
  );
}

/** The recent changes of the running version (undefined while unknown). */
export function WhatsNewCard({ version }: { version: string | undefined }) {
  const notes = notesFor(version);
  return (
    <Card
      id="start-news"
      title={`What's new in version ${notes.version}`}
      icon={<Sparkles />}
    >
      <ul className="grid gap-x-6 gap-y-3 sm:grid-cols-2">
        {notes.changes.map((change) => (
          <li key={change.title}>
            <p className="font-medium">{change.title}</p>
            <p className="text-muted-foreground">{change.text}</p>
          </li>
        ))}
      </ul>
    </Card>
  );
}
