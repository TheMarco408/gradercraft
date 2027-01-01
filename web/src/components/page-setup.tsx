/**
 * "Page setup" in the question editor: what prints around the questions (date
 * and time limit, where the name goes, a cover page, a heading, a subtitle, the
 * footer, extra pages and a formula sheet). It starts closed, with one line saying what is set, and closes again
 * when the teacher moves on to something else.
 */
import {
  useEffect,
  useId,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from 'react';
import { useQuery } from '@tanstack/react-query';
import { ChevronRight, Eye, LoaderCircle } from 'lucide-react';
import { assignmentStylesQuery } from '@/api/assignment-styles';
import { uploadFormulaSheet, formulaSheetUrl } from '@/api/formula-sheets';
import type { DocumentEdit } from '@/api/queries';
import { useCloseWhenLeft } from '@/hooks/use-close-when-left';
import { errorMessage } from '@/lib/error-message';
import { Button } from './ui/button';
import { SetupPicture } from './setup-picture';
import { Input } from './ui/input';
import { Label } from './ui/label';
import { Switch } from './ui/switch';
import { Textarea } from './ui/textarea';

type PageNumbers = NonNullable<DocumentEdit['page_numbers']>;
type NamePosition = NonNullable<DocumentEdit['name_position']>;

/** The fields of an edit that this part of the editor changes. In it, an empty
 * `src` or text means "none", as the server reads it. */
export type PageSetupValues = {
  date: string;
  time_limit: string;
  show_date: boolean;
  show_time_limit: boolean;
  /** Where students write their name and ID; `center` is under the title. */
  name_position: NamePosition;
  /** Page 1 holds no questions: title, name and instructions only. */
  cover_page: boolean;
  heading: string;
  subtitle: string;
  /** How the pages are numbered; `number`, a bare "3", is the usual way. */
  page_numbers: PageNumbers;
  /** One line at the bottom of every page. */
  footer: string;
  heading_image: NonNullable<DocumentEdit['heading_image']>;
  instructions_image: NonNullable<DocumentEdit['instructions_image']>;
  blank_pages: number;
  formula_sheet: string;
};

const MAX_EXTRA_PAGES = 20;

/** The longest footer the server accepts: it has to fit on one line. */
const MAX_FOOTER = 120;

const pageNumberStyles: { value: PageNumbers; label: string }[] = [
  { value: 'number', label: '3' },
  { value: 'page', label: 'Page 3' },
  { value: 'page_of', label: 'Page 3 of 5' },
  { value: 'none', label: 'None' },
];

const namePositions: { value: NamePosition; label: string }[] = [
  { value: 'center', label: 'Under the title' },
  { value: 'left', label: 'Top left' },
  { value: 'right', label: 'Top right' },
];

/** What is set, in a few words, for the closed line. */
export function pageSetupSummary(values: PageSetupValues) {
  const shown = (name: string, value: string, show: boolean) =>
    value.trim() ? `${name}: ${value.trim()}${show ? '' : ' (hidden)'}` : '';
  return [
    shown('Date', values.date, values.show_date),
    shown('Time', values.time_limit, values.show_time_limit),
    values.name_position === 'center'
      ? ''
      : `Name: ${namePositions.find((place) => place.value === values.name_position)?.label.toLowerCase()}`,
    values.cover_page ? 'Cover page' : '',
    values.heading.trim() || values.heading_image.src ? 'Heading' : '',
    values.subtitle.trim() ? 'Subtitle' : '',
    values.page_numbers === 'number'
      ? ''
      : values.page_numbers === 'none'
        ? 'No page numbers'
        : `Numbers: ${pageNumberStyles.find((style) => style.value === values.page_numbers)?.label}`,
    values.footer.trim() ? 'Footer' : '',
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

/** Says that a style with the teacher's own header PDF keeps the name lines
 * printed on it, whatever is chosen here. Nothing for other styles. */
function OwnHeaderNote({ styleId }: { styleId: string }) {
  const style = useQuery(assignmentStylesQuery).data?.find(
    (item) => item.id === styleId
  );
  // A header built from rows can be moved; an uploaded one is a picture.
  if (!style?.header || style.built_header) return null;
  return (
    <p className="text-sm text-muted-foreground">
      The style “{style.name}” prints your own header, so it decides where the
      name goes.
    </p>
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
      data-tone="blue"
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
              data-tone="red"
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
  scrollElementRef,
  styleId,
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
  /** The box the editor scrolls in, adjusted when Page setup closes itself. */
  scrollElementRef?: RefObject<HTMLElement | null>;
  /** The style the assignment prints in, if it has one. */
  styleId?: string | null;
}) {
  const id = useId();
  const bodyId = `${id}-body`;
  const [pages, setPages] = useState(String(values.blank_pages || ''));
  const set = (patch: Partial<PageSetupValues>) => onChange(() => patch);
  const summary = pageSetupSummary(values);
  const sectionRef = useRef<HTMLElement>(null);
  const toggleRef = useRef<HTMLButtonElement>(null);
  useCloseWhenLeft({
    open,
    ref: sectionRef,
    scrollElementRef,
    onClose: () => onOpenChange(false),
  });
  return (
    <section
      ref={sectionRef}
      className="@container border"
      onKeyDown={(event) => {
        // A control that used Escape itself has marked the key as handled.
        if (!open || event.key !== 'Escape' || event.defaultPrevented) return;
        event.preventDefault();
        event.stopPropagation();
        onOpenChange(false);
        toggleRef.current?.focus();
      }}
    >
      <div className="flex items-center">
        <h3 className="min-w-0 flex-1">
          <button
            ref={toggleRef}
            type="button"
            aria-expanded={open}
            aria-controls={bodyId}
            onClick={() => onOpenChange(!open)}
            className="gc-setup-toggle flex min-h-11 w-full items-center gap-2 px-3 py-2 text-start focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
          >
            <ChevronRight
              aria-hidden="true"
              className={`size-4 shrink-0 text-muted-foreground ${open ? 'rotate-90' : ''}`}
            />
            <span className="shrink-0 font-semibold">Page setup</span>
            <span className="min-w-0 truncate text-sm font-normal text-muted-foreground">
              {summary || 'Date, heading, footer, extra pages, formula sheet'}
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
        <Row name="Name and ID">
          <div
            role="group"
            aria-label="Name and ID"
            className="flex w-fit flex-wrap border border-border"
          >
            {namePositions.map((place) => (
              <Button
                key={place.value}
                type="button"
                size="sm"
                variant={
                  values.name_position === place.value ? 'secondary' : 'ghost'
                }
                aria-pressed={values.name_position === place.value}
                disabled={disabled}
                onClick={() => set({ name_position: place.value })}
              >
                {place.label}
              </Button>
            ))}
          </div>
          {styleId && <OwnHeaderNote styleId={styleId} />}
        </Row>
        <Row name="Cover page">
          <div className="flex min-h-8 flex-wrap items-center gap-x-4 gap-y-2">
            <Switch
              checked={values.cover_page}
              disabled={disabled}
              aria-label="Cover page"
              onCheckedChange={(cover_page) => set({ cover_page })}
            />
            <span className="text-muted-foreground">
              Questions start on page 2.
            </span>
          </div>
        </Row>
        <Row name="Heading" htmlFor={`${id}-heading`}>
          <Textarea
            id={`${id}-heading`}
            value={values.heading}
            disabled={disabled}
            placeholder="Printed above the title, such as your school and course"
            className="min-h-16"
            onChange={(event) => set({ heading: event.target.value })}
          />
          <SetupPicture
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
        <Row name="Subtitle" htmlFor={`${id}-subtitle`}>
          <Textarea
            id={`${id}-subtitle`}
            value={values.subtitle}
            disabled={disabled}
            placeholder="Printed below the title, such as Chapters 1 to 3"
            className="min-h-16"
            onChange={(event) => set({ subtitle: event.target.value })}
          />
        </Row>
        <Row name="Footer">
          <div className="flex flex-wrap items-center gap-2">
            <span>Page numbers</span>
            <div
              role="group"
              aria-label="Page numbers"
              className="flex flex-wrap border border-border"
            >
              {pageNumberStyles.map((style) => (
                <Button
                  key={style.value}
                  type="button"
                  size="sm"
                  variant={
                    values.page_numbers === style.value ? 'secondary' : 'ghost'
                  }
                  aria-pressed={values.page_numbers === style.value}
                  disabled={disabled}
                  onClick={() => set({ page_numbers: style.value })}
                >
                  {style.label}
                </Button>
              ))}
            </div>
          </div>
          <Input
            aria-label="Footer text"
            value={values.footer}
            disabled={disabled}
            maxLength={MAX_FOOTER}
            placeholder="Course name or exam rules"
            onChange={(event) => set({ footer: event.target.value })}
          />
          {/* A centered number leaves the text only the room at its left. */}
          {values.footer.trim() && values.page_numbers !== 'none' && (
            <p className="text-sm text-muted-foreground">
              Beside a page number there is room for about 55 characters; longer
              text is cut. Choose None for more room.
            </p>
          )}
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
