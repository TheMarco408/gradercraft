/**
 * "Page setup" in the question editor: what prints around the questions (date
 * and time limit, a heading, pictures, extra pages and a formula sheet). It
 * starts closed, with one line saying what is set.
 */
import { useEffect, useId, useRef, useState, type ReactNode } from 'react';
import {
  ChevronRight,
  Eye,
  ImagePlus,
  LoaderCircle,
  Trash2,
} from 'lucide-react';
import { uploadFormulaSheet, formulaSheetUrl } from '@/api/formula-sheets';
import { questionImageUrl, uploadQuestionImage } from '@/api/question-images';
import type { DocumentEdit } from '@/api/queries';
import { errorMessage } from '@/lib/error-message';
import {
  DEFAULT_IMAGE_WIDTH,
  IMAGE_ACCEPT,
  IMAGE_SIZES,
  defaultImageAlt,
} from '@/lib/image-sizes';
import { Button } from './ui/button';
import { Input } from './ui/input';
import { Label } from './ui/label';
import { Switch } from './ui/switch';
import { Textarea } from './ui/textarea';

type Place = NonNullable<DocumentEdit['instructions_image']>['place'];

/** The fields of an edit that this part of the editor changes. In it, an empty
 * `src` or text means "none", as the server reads it. */
export type PageSetupValues = {
  date: string;
  time_limit: string;
  show_date: boolean;
  show_time_limit: boolean;
  heading: string;
  heading_image: NonNullable<DocumentEdit['heading_image']>;
  instructions_image: NonNullable<DocumentEdit['instructions_image']>;
  blank_pages: number;
  formula_sheet: string;
};

const MAX_EXTRA_PAGES = 20;

const places: { value: Place; label: string }[] = [
  { value: 'above', label: 'Above' },
  { value: 'below', label: 'Below' },
  { value: 'left', label: 'Left' },
  { value: 'right', label: 'Right' },
];

/** What is set, in a few words, for the closed line. */
export function pageSetupSummary(values: PageSetupValues) {
  const shown = (name: string, value: string, show: boolean) =>
    value.trim() ? `${name}: ${value.trim()}${show ? '' : ' (hidden)'}` : '';
  return [
    shown('Date', values.date, values.show_date),
    shown('Time', values.time_limit, values.show_time_limit),
    values.heading.trim() || values.heading_image.src ? 'Heading' : '',
    values.instructions_image.src ? 'Picture' : '',
    values.blank_pages
      ? `${values.blank_pages} extra ${values.blank_pages === 1 ? 'page' : 'pages'}`
      : '',
    values.formula_sheet ? 'Formula sheet' : '',
  ]
    .filter(Boolean)
    .join(' · ');
}

/** One setting: its name on the left, its controls on the right. */
function Row({
  name,
  htmlFor,
  children,
}: {
  name: string;
  /** The id of the one field the name belongs to. */
  htmlFor?: string;
  children: ReactNode;
}) {
  return (
    <div className="grid gap-2 py-3 @min-[34rem]:grid-cols-[9rem_minmax(0,1fr)]">
      {htmlFor ? (
        <Label htmlFor={htmlFor} className="h-8 self-start font-medium">
          {name}
        </Label>
      ) : (
        <p className="flex h-8 items-center font-medium">{name}</p>
      )}
      <div className="min-w-0 space-y-2">{children}</div>
    </div>
  );
}

/** A value with its switch for whether it is printed. */
function Printed({
  name,
  placeholder,
  value,
  show,
  disabled,
  onValue,
  onShow,
}: {
  name: string;
  placeholder: string;
  value: string;
  show: boolean;
  disabled: boolean;
  onValue: (value: string) => void;
  onShow: (show: boolean) => void;
}) {
  const id = useId();
  return (
    <Row name={name} htmlFor={id}>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <Input
          id={id}
          value={value}
          disabled={disabled}
          placeholder={placeholder}
          className="max-w-56"
          onChange={(event) => onValue(event.target.value)}
        />
        <Label className="flex items-center gap-2 text-sm">
          <Switch
            checked={show}
            disabled={disabled}
            aria-label={`Print the ${name.toLowerCase()}`}
            onCheckedChange={onShow}
          />
          {show ? 'Printed' : 'Not printed'}
        </Label>
      </div>
    </Row>
  );
}

/** A picture: a button to add one, or its preview, description, size and
 * removal. `children` are settings only this picture has. */
function Picture({
  noun,
  image,
  disabled,
  onChange,
  onRemove,
  children,
}: {
  noun: string;
  image: { src: string; alt?: string; width?: number };
  disabled: boolean;
  onChange: (change: { src?: string; alt?: string; width?: number }) => void;
  onRemove: () => void;
  children?: ReactNode;
}) {
  const input = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const url = image.src ? questionImageUrl(image.src) : null;

  async function add(file: File | undefined) {
    if (!file) return;
    setBusy(true);
    setError('');
    try {
      const uploaded = await uploadQuestionImage(file);
      onChange({
        src: uploaded.src,
        alt: defaultImageAlt(file.name),
        width: DEFAULT_IMAGE_WIDTH,
      });
    } catch (cause) {
      setError(errorMessage(cause, 'Could not add the picture.'));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <input
        ref={input}
        type="file"
        accept={IMAGE_ACCEPT}
        hidden
        aria-label={`Choose the ${noun}`}
        onChange={(event) => {
          void add(event.target.files?.[0]);
          event.target.value = '';
        }}
      />
      {!image.src ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={disabled || busy}
          onClick={() => input.current?.click()}
        >
          {busy ? (
            <LoaderCircle
              aria-hidden="true"
              className="motion-safe:animate-spin"
            />
          ) : (
            <ImagePlus aria-hidden="true" />
          )}
          Add {noun}
        </Button>
      ) : (
        <div className="flex flex-wrap items-start gap-3">
          {url && (
            <img
              src={url}
              alt={image.alt || noun}
              className="max-h-24 max-w-40 border bg-white object-contain"
            />
          )}
          <div className="min-w-48 flex-1 space-y-2">
            <div className="flex items-center gap-2">
              <Input
                aria-label={`Description of the ${noun}`}
                value={image.alt ?? ''}
                disabled={disabled}
                maxLength={200}
                placeholder="Describe it, for screen readers"
                onChange={(event) => onChange({ alt: event.target.value })}
              />
              <Button
                type="button"
                variant="ghost"
                size="icon"
                disabled={disabled}
                aria-label={`Remove the ${noun}`}
                title={`Remove the ${noun}`}
                onClick={onRemove}
              >
                <Trash2 aria-hidden="true" />
              </Button>
            </div>
            <div
              role="group"
              aria-label={`Size of the ${noun}`}
              className="flex w-fit flex-wrap border border-border"
            >
              {IMAGE_SIZES.map((size) => (
                <Button
                  key={size.key}
                  type="button"
                  size="sm"
                  variant={image.width === size.width ? 'secondary' : 'ghost'}
                  aria-pressed={image.width === size.width}
                  disabled={disabled}
                  onClick={() => onChange({ width: size.width })}
                >
                  {size.label}
                </Button>
              ))}
            </div>
            {children}
          </div>
        </div>
      )}
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
    </>
  );
}

/** How many pages a stored PDF has, or null while unknown. */
function usePageCount(src: string) {
  const [counted, setCounted] = useState<{ src: string; pages: number }>();
  useEffect(() => {
    if (!src) return;
    let active = true;
    // The PDF reader is loaded only when there is a sheet to count.
    void import('@/lib/pdfjs')
      .then(async ({ getDocument }) => {
        const task = getDocument({ url: formulaSheetUrl(src) });
        const pages = (await task.promise).numPages;
        await task.destroy();
        if (active) setCounted({ src, pages });
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [src]);
  return counted?.src === src ? counted.pages : null;
}

function FormulaSheet({
  src,
  name,
  disabled,
  onChange,
}: {
  src: string;
  /** The chosen file's name; unknown for a sheet added earlier. */
  name: string;
  disabled: boolean;
  onChange: (src: string, name: string) => void;
}) {
  const input = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const pages = usePageCount(src);

  async function add(file: File | undefined) {
    if (!file) return;
    setBusy(true);
    setError('');
    try {
      const uploaded = await uploadFormulaSheet(file);
      onChange(uploaded.src, file.name);
    } catch (cause) {
      setError(errorMessage(cause, 'Could not add the formula sheet.'));
    } finally {
      setBusy(false);
    }
  }

  const choose = (label: string) => (
    <Button
      type="button"
      variant="outline"
      size="sm"
      disabled={disabled || busy}
      onClick={() => input.current?.click()}
    >
      {busy && (
        <LoaderCircle aria-hidden="true" className="motion-safe:animate-spin" />
      )}
      {label}
    </Button>
  );

  return (
    <>
      <input
        ref={input}
        type="file"
        accept="application/pdf,.pdf"
        hidden
        aria-label="Choose the formula sheet"
        onChange={(event) => {
          void add(event.target.files?.[0]);
          event.target.value = '';
        }}
      />
      <div className="flex flex-wrap items-center gap-2">
        {src ? (
          <>
            <a
              href={formulaSheetUrl(src)}
              target="_blank"
              rel="noreferrer"
              className="max-w-full truncate underline underline-offset-4"
            >
              {name || 'Formula sheet'}
            </a>
            {pages !== null && (
              <span className="text-sm text-muted-foreground">
                {pages} {pages === 1 ? 'page' : 'pages'}
              </span>
            )}
            {choose('Replace…')}
            <Button
              type="button"
              variant="ghost"
              size="sm"
              disabled={disabled || busy}
              onClick={() => onChange('', '')}
            >
              Remove
            </Button>
          </>
        ) : (
          choose('Add a PDF…')
        )}
      </div>
      <p className="text-sm text-muted-foreground">Printed at the end.</p>
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
    </>
  );
}

export function PageSetup({
  values,
  disabled,
  open,
  onOpenChange,
  sheetName,
  onSheetName,
  onChange,
  onSeePages,
}: {
  values: PageSetupValues;
  disabled: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  sheetName: string;
  onSheetName: (name: string) => void;
  /** Given only what changed; it is added to the newest values. */
  onChange: (
    change: (values: PageSetupValues) => Partial<PageSetupValues>
  ) => void;
  /** Opens the printed pages; left out when the teacher uploaded the PDF. */
  onSeePages?: () => void;
}) {
  const id = useId();
  const bodyId = `${id}-body`;
  const [pages, setPages] = useState(String(values.blank_pages || ''));
  const set = (patch: Partial<PageSetupValues>) => onChange(() => patch);
  const summary = pageSetupSummary(values);
  return (
    <section className="@container border">
      <div className="flex items-center">
        <h3 className="min-w-0 flex-1">
          <button
            type="button"
            aria-expanded={open}
            aria-controls={bodyId}
            onClick={() => onOpenChange(!open)}
            className="flex min-h-11 w-full items-center gap-2 px-3 py-2 text-start focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
          >
            <ChevronRight
              aria-hidden="true"
              className={`size-4 shrink-0 text-muted-foreground ${open ? 'rotate-90' : ''}`}
            />
            <span className="shrink-0 font-semibold">Page setup</span>
            <span className="min-w-0 truncate text-sm font-normal text-muted-foreground">
              {summary || 'Date, heading, pictures, extra pages, formula sheet'}
            </span>
          </button>
        </h3>
        {/* Beside the title, so it is there while Page setup is closed. */}
        {onSeePages && (
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="me-2 shrink-0"
            onClick={onSeePages}
          >
            <Eye aria-hidden="true" />
            See printed pages
          </Button>
        )}
      </div>
      <div
        id={bodyId}
        hidden={!open}
        className="divide-y border-t px-3 text-sm"
      >
        <Printed
          name="Date"
          placeholder="March 3"
          value={values.date}
          show={values.show_date}
          disabled={disabled}
          onValue={(date) => set({ date })}
          onShow={(show_date) => set({ show_date })}
        />
        <Printed
          name="Time limit"
          placeholder="50 minutes"
          value={values.time_limit}
          show={values.show_time_limit}
          disabled={disabled}
          onValue={(time_limit) => set({ time_limit })}
          onShow={(show_time_limit) => set({ show_time_limit })}
        />
        <Row name="Heading" htmlFor={`${id}-heading`}>
          <Textarea
            id={`${id}-heading`}
            value={values.heading}
            disabled={disabled}
            placeholder="Printed above the title, such as your school and course"
            className="min-h-16"
            onChange={(event) => set({ heading: event.target.value })}
          />
          <Picture
            noun="heading picture"
            image={values.heading_image}
            disabled={disabled}
            onChange={(change) =>
              onChange((latest) => ({
                heading_image: { ...latest.heading_image, ...change },
              }))
            }
            onRemove={() =>
              onChange((latest) => ({
                heading_image: { ...latest.heading_image, src: '' },
              }))
            }
          />
        </Row>
        <Row name="Picture by the instructions">
          <Picture
            noun="picture"
            image={values.instructions_image}
            disabled={disabled}
            onChange={(change) =>
              onChange((latest) => ({
                instructions_image: { ...latest.instructions_image, ...change },
              }))
            }
            onRemove={() =>
              onChange((latest) => ({
                instructions_image: { ...latest.instructions_image, src: '' },
              }))
            }
          >
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-sm">Place</span>
              <div
                role="group"
                aria-label="Where the picture goes"
                className="flex border border-border"
              >
                {places.map((place) => (
                  <Button
                    key={place.value}
                    type="button"
                    size="sm"
                    variant={
                      values.instructions_image.place === place.value
                        ? 'secondary'
                        : 'ghost'
                    }
                    aria-pressed={
                      values.instructions_image.place === place.value
                    }
                    disabled={disabled}
                    onClick={() =>
                      onChange((latest) => ({
                        instructions_image: {
                          ...latest.instructions_image,
                          place: place.value,
                        },
                      }))
                    }
                  >
                    {place.label}
                  </Button>
                ))}
              </div>
            </div>
          </Picture>
        </Row>
        <Row name="Extra pages" htmlFor={`${id}-pages`}>
          <Input
            id={`${id}-pages`}
            type="number"
            min="0"
            max={MAX_EXTRA_PAGES}
            step="1"
            value={pages}
            placeholder="0"
            disabled={disabled}
            className="w-20 text-end tabular-nums"
            onChange={(event) => {
              const text = event.target.value;
              setPages(text);
              const count = Number(text || 0);
              if (
                Number.isInteger(count) &&
                count >= 0 &&
                count <= MAX_EXTRA_PAGES
              )
                set({ blank_pages: count });
            }}
            // A value out of range is not kept; show the one that is.
            onBlur={() => setPages(String(values.blank_pages || ''))}
          />
          <p className="text-sm text-muted-foreground">
            Up to {MAX_EXTRA_PAGES}. Students can use them for more room;
            GraderCraft recognises them in scans.
          </p>
        </Row>
        <Row name="Formula sheet">
          <FormulaSheet
            src={values.formula_sheet}
            name={sheetName}
            disabled={disabled}
            onChange={(formula_sheet, name) => {
              onSheetName(name);
              set({ formula_sheet });
            }}
          />
        </Row>
      </div>
    </section>
  );
}
