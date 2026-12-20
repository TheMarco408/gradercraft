import { useEffect, useId, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { ScanLine } from 'lucide-react';
import {
  scanSetupQuery,
  updateScanSetup,
  type CheckSplitsChoice,
  type ScanSetup,
} from '@/api/scan-setup';
import { useCourseChecks } from '@/hooks/use-course-checks';
import { errorMessage } from '@/lib/error-message';
import {
  MAX_PAGES_PER_STUDENT,
  checksText,
  pagesOverride,
  pagesSummary,
  pagesText,
} from '@/lib/scan-setup';
import { Button } from './ui/button';
import { Input } from './ui/input';
import { Label } from './ui/label';
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
} from './ui/sheet';

/**
 * One line on how this assignment's scans split: its pages per
 * student, whether a new scan splits on its own, and whether clean splits
 * are checked. Instructors open the settings from here.
 */
export function ScanSetupSummary({
  assignmentId,
  templates,
}: {
  assignmentId: string;
  /** Changes when a template or version changes, so the counts are read again. */
  templates?: string;
}) {
  const queryClient = useQueryClient();
  const query = useQuery(scanSetupQuery(assignmentId));
  useEffect(() => {
    void queryClient.invalidateQueries({
      queryKey: scanSetupQuery(assignmentId).queryKey,
    });
  }, [queryClient, assignmentId, templates]);
  const { admin } = useCourseChecks();
  const [open, setOpen] = useState(false);
  const setup = query.data;
  if (!setup) return null;
  const checks = setup.check_splits ?? setup.course_check_splits;
  const parts = [
    pagesSummary(setup),
    setup.split_automatically && !setup.reason
      ? 'New scans split on their own'
      : 'New scans wait for you to split them',
    checksText(checks),
  ];
  return (
    <div className="mb-4 flex flex-wrap items-center gap-x-3 gap-y-1 border-y py-2 text-sm">
      <ScanLine className="size-4 text-muted-foreground" aria-hidden="true" />
      <p className="min-w-0 flex-1" aria-label="How scans split">
        {parts.join(' · ')}
        {setup.split_automatically && setup.reason && (
          <span className="block text-muted-foreground">{setup.reason}</span>
        )}
      </p>
      {admin && (
        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={() => setOpen(true)}
        >
          Scanning settings
        </Button>
      )}
      {open && (
        <ScanSetupSheet
          assignmentId={assignmentId}
          setup={setup}
          onClose={() => setOpen(false)}
        />
      )}
    </div>
  );
}

function ScanSetupSheet({
  assignmentId,
  setup,
  onClose,
}: {
  assignmentId: string;
  setup: ScanSetup;
  onClose: () => void;
}) {
  const queryClient = useQueryClient();
  const id = useId();
  const [split, setSplit] = useState(setup.split_automatically);
  const [checks, setChecks] = useState<CheckSplitsChoice | 'course'>(
    setup.check_splits ?? 'course'
  );
  const [pages, setPages] = useState<Record<string, string>>(() =>
    Object.fromEntries(
      setup.versions.map((item) => [
        item.version,
        String(item.pages_per_student ?? item.template_pages ?? ''),
      ])
    )
  );
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const editable = setup.versions.filter(
    (item) => !item.generated && item.template_pages
  );

  async function save() {
    const overrides: Record<string, number | null> = {};
    for (const item of editable) {
      const value = pagesOverride(
        pages[item.version] ?? '',
        item.template_pages
      );
      if (value === 'invalid') {
        setError(`Enter 1 to ${MAX_PAGES_PER_STUDENT} pages per student.`);
        return;
      }
      overrides[item.version] = value;
    }
    setSaving(true);
    setError('');
    try {
      const saved = await updateScanSetup(assignmentId, {
        split_automatically: split,
        check_splits: checks === 'course' ? null : checks,
        ...(editable.length ? { pages_per_student: overrides } : {}),
      });
      queryClient.setQueryData(scanSetupQuery(assignmentId).queryKey, saved);
      onClose();
    } catch (cause) {
      setError(errorMessage(cause, 'Could not save these settings.'));
    } finally {
      setSaving(false);
    }
  }

  return (
    <Sheet
      open
      onOpenChange={(open) => {
        if (!open && !saving) onClose();
      }}
    >
      <SheetContent className="gap-0 overflow-y-auto text-sm data-[side=right]:w-full data-[side=right]:sm:max-w-lg">
        <SheetHeader>
          <SheetTitle className="text-base">Scanning settings</SheetTitle>
          <SheetDescription className="text-sm">
            How this assignment's scans are split into one submission per
            student. A split the check flags always stops for you to review.
          </SheetDescription>
        </SheetHeader>
        <form
          id={`${id}-form`}
          className="grid gap-6 px-4 pb-4"
          onSubmit={(event) => {
            event.preventDefault();
            void save();
          }}
        >
          <fieldset className="grid gap-2" disabled={saving}>
            <legend className="mb-2 font-medium">Pages per student</legend>
            {setup.versions.map((item) => {
              const label = item.version
                ? `Version ${item.version}`
                : 'Pages per student';
              if (!item.template_pages)
                return (
                  <p key={item.version} className="text-muted-foreground">
                    {item.version ? `Version ${item.version}: ` : ''}Add a
                    template on the Outline page first.
                  </p>
                );
              if (item.generated)
                return (
                  <p key={item.version}>
                    {item.version ? `Version ${item.version} prints` : 'Prints'}{' '}
                    on {pagesText(item.template_pages)} per student. GraderCraft
                    made this template, so the count is exact.
                  </p>
                );
              return (
                <div key={item.version} className="grid gap-1">
                  <Label htmlFor={`${id}-${item.version}`}>{label}</Label>
                  <Input
                    id={`${id}-${item.version}`}
                    type="number"
                    min="1"
                    max={MAX_PAGES_PER_STUDENT}
                    step="1"
                    className="w-24 tabular-nums"
                    value={pages[item.version] ?? ''}
                    onChange={(event) =>
                      setPages((current) => ({
                        ...current,
                        [item.version]: event.target.value,
                      }))
                    }
                  />
                  <p className="text-xs text-muted-foreground">
                    The template has {pagesText(item.template_pages)}. Change
                    this if each student hands in a different number, for
                    example with a cover sheet or blank backs.
                  </p>
                </div>
              );
            })}
          </fieldset>
          <label className="flex items-start gap-2">
            <input
              type="checkbox"
              className="mt-1"
              checked={split}
              disabled={saving}
              onChange={(event) => setSplit(event.target.checked)}
            />
            <span>
              Split new scans on their own
              <span className="block text-xs text-muted-foreground">
                A new paper starts at each page that looks like page 1 of the
                assignment, so a student missing a page moves no one else. If
                the pages are not recognised, the scan is split every pages per
                student when that fits; otherwise it waits for you.
              </span>
            </span>
          </label>
          <fieldset className="grid gap-2" disabled={saving}>
            <legend className="mb-2 font-medium">Checking each split</legend>
            {(
              [
                [
                  'course',
                  `Use the course setting (${checksText(setup.course_check_splits).toLowerCase()})`,
                ],
                ['always', checksText('always')],
                ['skip_when_clean', checksText('skip_when_clean')],
              ] as const
            ).map(([value, text]) => (
              <label key={value} className="flex items-center gap-2">
                <input
                  type="radio"
                  name={`${id}-checks`}
                  value={value}
                  checked={checks === value}
                  onChange={() => setChecks(value)}
                />
                {text}
              </label>
            ))}
          </fieldset>
          {error && (
            <p role="alert" className="text-destructive">
              {error}
            </p>
          )}
        </form>
        <SheetFooter className="flex-row justify-end">
          <Button
            type="button"
            variant="ghost"
            disabled={saving}
            onClick={onClose}
          >
            Cancel
          </Button>
          <Button type="submit" form={`${id}-form`} disabled={saving}>
            Save
          </Button>
        </SheetFooter>
      </SheetContent>
    </Sheet>
  );
}
