import { useState } from 'react';
import { Link, useRouter } from '@tanstack/react-router';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, LoaderCircle } from 'lucide-react';
import { cn } from 'cn';
import {
  createAssignmentStyle,
  assignmentStylesQuery,
  starterHeaderQuery,
  stylePageUrl,
  updateAssignmentStyle,
  uploadStylePage,
  type AnswerBoxes,
  type AssignmentStyle,
  type BuiltHeader,
  type FontFamily,
  type StylePage,
} from '@/api/assignment-styles';
import { errorMessage } from '@/lib/error-message';
import { STANDARD_BOXES } from '@/lib/answer-box-options';
import {
  STYLE_AREAS,
  type StyleArea,
  type StyleAreas,
} from '@/lib/assignment-style-areas';
import { AnswerBoxSettings } from '@/components/answer-box-settings';
import { AssignmentStyleMarker } from '@/components/assignment-style-marker';
import { ErrorAlert } from '@/components/error-alert';
import { FileUpload } from '@/components/file-upload';
import { HeaderBuilder } from '@/components/header-builder';
import { StylePreview, useStylePreview } from '@/components/style-preview';
import { PaneLoading } from '@/components/loading';
import { PageHeading } from '@/components/page-heading';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { editAssignmentStyleRoute } from '@/router';

export function NewAssignmentStylePage() {
  return <StyleForm />;
}

export function EditAssignmentStylePage() {
  const { styleId } = editAssignmentStyleRoute.useParams();
  const styles = useQuery(assignmentStylesQuery);
  if (styles.isError) return <ErrorAlert error={styles.error} />;
  if (!styles.data) return <PaneLoading label="Opening the style…" />;
  const style = styles.data.find((item) => item.id === styleId);
  if (!style)
    return (
      <ErrorAlert error="This assignment style was deleted. Go back to Course settings." />
    );
  return <StyleForm key={style.id} existing={style} />;
}

type HeaderChoice = 'standard' | 'own' | 'built';

function StyleForm({ existing }: { existing?: AssignmentStyle }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const [name, setName] = useState(existing?.name ?? '');
  const [choice, setChoice] = useState<HeaderChoice>(
    existing?.built_header ? 'built' : existing?.header ? 'own' : 'standard'
  );
  const ownHeader = choice === 'own';
  const [edited, setEdited] = useState<BuiltHeader | null>(
    existing?.built_header ?? null
  );
  const [font, setFont] = useState<FontFamily>(existing?.font ?? 'serif');
  const starter = useQuery({
    ...starterHeaderQuery,
    enabled: choice === 'built' && !edited,
  });
  const builtHeader =
    choice === 'built' ? (edited ?? starter.data ?? null) : null;
  const [page, setPage] = useState<StylePage | null>(null);
  const [areas, setAreas] = useState<StyleAreas>({});
  const [active, setActive] = useState<StyleArea>('header');
  const [boxes, setBoxes] = useState<AnswerBoxes>(
    existing?.boxes ?? STANDARD_BOXES
  );
  const [percent, setPercent] = useState<number | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const preview = useStylePreview(
    builtHeader
      ? {
          name: name.trim() || 'Preview',
          boxes,
          font,
          built_header: builtHeader,
        }
      : null
  );

  async function choose(files: File[]) {
    const file = files[0];
    if (!file) return;
    if (!file.name.toLowerCase().endsWith('.pdf')) {
      setError('Choose a PDF file.');
      return;
    }
    setError('');
    setPercent(0);
    try {
      setPage(await uploadStylePage(file, setPercent));
      setAreas({});
      setActive('header');
      if (!name.trim()) setName(file.name.replace(/\.pdf$/i, ''));
    } catch (cause) {
      setError(
        errorMessage(cause, 'Could not upload the blank assignment. Try again.')
      );
    } finally {
      setPercent(null);
    }
  }

  function draw(area: StyleArea, box: StyleAreas[StyleArea]) {
    setAreas((previous) => ({ ...previous, [area]: box }));
    setError('');
    // Move on to the next area that still needs a box.
    const next = STYLE_AREAS.find(
      (item) => item.key !== area && !areas[item.key] && item.required
    );
    if (next) setActive(next.key);
  }

  async function submit() {
    if (!name.trim()) return setError('Enter a name for the style.');
    if (choice === 'built' && !builtHeader)
      return setError('The starter header is still loading. Try again.');
    if (existing)
      return updateAssignmentStyle(existing.id, {
        name: name.trim(),
        boxes,
        font,
        // An uploaded header stays as it is.
        ...(!existing.header && { built_header: builtHeader }),
      });
    if (choice === 'built')
      return createAssignmentStyle({
        name: name.trim(),
        boxes,
        font,
        built_header: builtHeader,
      });
    if (!ownHeader)
      return createAssignmentStyle({ name: name.trim(), boxes, font });
    if (!page)
      return setError(
        'Upload the blank assignment, or use the standard header.'
      );
    if (!areas.header) return setError('Draw the header first.');
    if (!areas.name_field)
      return setError('Draw where students write their name.');
    return createAssignmentStyle({
      name: name.trim(),
      page: page.page,
      header: areas.header,
      name_field: areas.name_field,
      title: areas.title ?? null,
      student_id_field: areas.student_id_field ?? null,
      boxes,
      font,
    });
  }

  async function save() {
    if (saving) return;
    setSaving(true);
    setError('');
    try {
      const saved = await submit();
      if (!saved) return setSaving(false);
      await queryClient.invalidateQueries({
        queryKey: assignmentStylesQuery.queryKey,
      });
      await router.navigate({ to: '/settings' });
    } catch (cause) {
      setError(errorMessage(cause, 'Could not save the style. Try again.'));
      setSaving(false);
    }
  }

  return (
    <div className="custom-scrollbar min-h-0 flex-1 overflow-y-auto pb-8">
      <PageHeading
        title={existing ? `Edit ${existing.name}` : 'New assignment style'}
        description="How assignments generated with this style look: the header at the top of page 1, and how each question's box is labeled and filled."
      />
      <div className="grid max-w-5xl gap-8">
        <div className="grid max-w-xl gap-2">
          <Label htmlFor="style-name" className="text-sm">
            Style name
          </Label>
          <Input
            id="style-name"
            maxLength={80}
            value={name}
            placeholder="Department midterm"
            className="h-10 text-sm md:text-sm"
            onChange={(event) => setName(event.target.value)}
          />
        </div>

        <section className="grid gap-4" aria-labelledby="style-header">
          <h2 id="style-header" className="text-base font-semibold">
            Header
          </h2>
          {existing?.header ? (
            <ExistingHeader style={existing} />
          ) : (
            <>
              <fieldset className="grid gap-2" disabled={saving}>
                <legend className="sr-only">Header</legend>
                <label className="flex items-center gap-2 text-sm">
                  <input
                    type="radio"
                    name="header"
                    value="standard"
                    checked={choice === 'standard'}
                    onChange={() => setChoice('standard')}
                  />
                  GraderCraft's standard header
                  <span className="text-muted-foreground">
                    Title, then Name and Student ID lines
                  </span>
                </label>
                {!existing && (
                  <label className="flex items-center gap-2 text-sm">
                    <input
                      type="radio"
                      name="header"
                      value="own"
                      checked={ownHeader}
                      onChange={() => setChoice('own')}
                    />
                    The header of an assignment I already use
                  </label>
                )}
                <label className="flex items-center gap-2 text-sm">
                  <input
                    type="radio"
                    name="header"
                    value="built"
                    checked={choice === 'built'}
                    onChange={() => setChoice('built')}
                  />
                  Build my own header
                  <span className="text-muted-foreground">
                    Course, title and your own lines, from a starter you can
                    change
                  </span>
                </label>
              </fieldset>
              {ownHeader && (
                <HeaderMarking
                  page={page}
                  areas={areas}
                  active={active}
                  percent={percent}
                  disabled={saving}
                  onChoose={(files) => void choose(files)}
                  onActivate={setActive}
                  onDraw={draw}
                  onRemove={(area) =>
                    setAreas(({ [area]: _removed, ...rest }) => rest)
                  }
                />
              )}
              {choice === 'built' && (
                <div className="grid gap-6 lg:grid-cols-2">
                  <div className="grid content-start gap-4">
                    {starter.isError && <ErrorAlert error={starter.error} />}
                    {preview.error && <ErrorAlert error={preview.error} />}
                    {builtHeader ? (
                      <HeaderBuilder
                        value={builtHeader}
                        font={font}
                        disabled={saving}
                        onChange={setEdited}
                        onFontChange={setFont}
                      />
                    ) : (
                      !starter.isError && (
                        <PaneLoading label="Loading the starter header…" />
                      )
                    )}
                  </div>
                  <div className="lg:sticky lg:top-0 lg:self-start">
                    <StylePreview pdf={preview.pdf} busy={preview.busy} />
                  </div>
                </div>
              )}
            </>
          )}
        </section>

        <section className="grid gap-4" aria-labelledby="style-boxes">
          <h2 id="style-boxes" className="text-base font-semibold">
            Answer boxes
          </h2>
          <AnswerBoxSettings
            value={boxes}
            disabled={saving}
            onChange={setBoxes}
          />
          {existing && (
            <p className="text-sm text-muted-foreground">
              Templates already generated keep their look. Use the generated PDF
              again on an assignment's Outline page to update it.
            </p>
          )}
        </section>

        {error && <ErrorAlert error={error} />}
        <div className="flex items-center gap-3">
          <Button
            type="button"
            disabled={saving || percent !== null}
            onClick={() => void save()}
          >
            {saving ? (
              <>
                <LoaderCircle
                  aria-hidden="true"
                  className="motion-safe:animate-spin"
                />
                Saving…
              </>
            ) : existing ? (
              'Save changes'
            ) : (
              'Save style'
            )}
          </Button>
          <Button variant="ghost" render={<Link to="/settings" />}>
            Cancel
          </Button>
        </div>
      </div>
    </div>
  );
}

function ExistingHeader({ style }: { style: AssignmentStyle }) {
  if (!style.header || !style.page_url)
    return (
      <p className="text-sm text-muted-foreground">
        GraderCraft's standard header. To use your own assignment's header, make
        a new style.
      </p>
    );
  const areas: StyleAreas = {
    header: style.header,
    ...(style.title && { title: style.title }),
    ...(style.name_field && { name_field: style.name_field }),
    ...(style.student_id_field && {
      student_id_field: style.student_id_field,
    }),
  };
  return (
    <div className="grid gap-2">
      <p className="text-sm text-muted-foreground">
        The header of the blank assignment this style was made from. To mark it
        differently, make a new style.
      </p>
      <div className="max-w-[34rem]">
        <AssignmentStyleMarker
          url={stylePageUrl(style.page_url)}
          areas={areas}
          active="header"
          disabled
          onChange={() => undefined}
        />
      </div>
    </div>
  );
}

function HeaderMarking({
  page,
  areas,
  active,
  percent,
  disabled,
  onChoose,
  onActivate,
  onDraw,
  onRemove,
}: {
  page: StylePage | null;
  areas: StyleAreas;
  active: StyleArea;
  percent: number | null;
  disabled: boolean;
  onChoose: (files: File[]) => void;
  onActivate: (area: StyleArea) => void;
  onDraw: (area: StyleArea, box: StyleAreas[StyleArea]) => void;
  onRemove: (area: StyleArea) => void;
}) {
  return (
    <>
      <FileUpload
        title="Blank assignment"
        description={
          page
            ? 'Only page 1 is kept. Choose another PDF to start over.'
            : 'Drop a blank assignment here. Only page 1 is used.'
        }
        buttonLabel={
          percent !== null
            ? `Uploading… ${percent}%`
            : page
              ? 'Choose a different PDF'
              : 'Select PDF'
        }
        inputLabel="Blank assignment PDF"
        accept=".pdf,application/pdf"
        disabled={percent !== null || disabled}
        onFiles={onChoose}
      />
      {page && (
        <div className="grid gap-6 lg:grid-cols-[16rem_minmax(0,1fr)]">
          <fieldset className="grid content-start gap-2">
            <legend className="mb-2 text-sm font-medium">
              Choose an area, then drag on the page
            </legend>
            {STYLE_AREAS.map((area) => (
              <div
                key={area.key}
                className={cn(
                  'grid rounded-md border text-sm',
                  active === area.key
                    ? 'border-primary ring-1 ring-primary'
                    : 'hover:bg-muted'
                )}
              >
                <button
                  type="button"
                  aria-pressed={active === area.key}
                  className="grid gap-0.5 p-3 text-left"
                  onClick={() => onActivate(area.key)}
                >
                  <span className="flex items-center gap-2 font-medium">
                    {areas[area.key] ? (
                      <Check
                        aria-label="Drawn"
                        className="size-4 text-emerald-600"
                      />
                    ) : (
                      <span className="size-4" aria-hidden="true" />
                    )}
                    {area.label}
                    {!area.required && (
                      <span className="font-normal text-muted-foreground">
                        (optional)
                      </span>
                    )}
                  </span>
                  <span className="text-muted-foreground">{area.hint}</span>
                </button>
                {!area.required && areas[area.key] && (
                  <Button
                    type="button"
                    variant="link"
                    size="sm"
                    className="justify-self-start px-3 pb-2"
                    onClick={() => onRemove(area.key)}
                  >
                    Remove {area.label.toLowerCase()} area
                  </Button>
                )}
              </div>
            ))}
          </fieldset>
          <div className="max-w-[46rem]">
            <AssignmentStyleMarker
              url={stylePageUrl(page.page_url)}
              areas={areas}
              active={active}
              disabled={disabled}
              onChange={onDraw}
            />
          </div>
        </div>
      )}
    </>
  );
}
