/**
 * Course settings → Start-up page: whether GraderCraft opens on it. The choice
 * belongs to this browser (or the desktop app), not to the course.
 */
import { setPreference, usePreferences } from '@/stores/preferences';

/** One checkbox, saved as soon as it is changed. Off by default. */
export function StartPageSettings() {
  const skip = usePreferences((state) => state.skipStartPage);
  return (
    <section className="mt-12 grid max-w-xl gap-4 border-t pt-6">
      <div>
        <h2 className="text-base font-semibold">Start-up page</h2>
        <p className="mt-1 text-sm text-muted-foreground">
          This applies to GraderCraft in this browser, not only to this course.
        </p>
      </div>
      <label className="flex items-start gap-2 text-sm">
        <input
          type="checkbox"
          className="mt-0.5 size-4 accent-primary"
          checked={skip}
          onChange={(event) =>
            setPreference('skipStartPage', event.target.checked)
          }
        />
        <span>
          Skip the start-up page
          <span className="block text-muted-foreground">
            Open GraderCraft straight on your courses.
          </span>
        </span>
      </label>
    </section>
  );
}
