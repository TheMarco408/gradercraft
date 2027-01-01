import {
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import { Code, ImagePlus, LoaderCircle, Trash2 } from 'lucide-react';
import {
  questionImageUrl,
  uploadQuestionImage,
  type QAImage,
} from '@/api/question-images';
import type { QuestionEdit } from '@/api/queries';
import { errorMessage } from '@/lib/error-message';
import { imageFiles } from '@/lib/picture-markdown';
import {
  DEFAULT_IMAGE_WIDTH,
  IMAGE_ACCEPT,
  IMAGE_SIZES,
  MAX_IMAGE_WIDTH,
  MIN_IMAGE_WIDTH,
  clampImageWidth,
  defaultImageAlt,
  imageSize,
} from '@/lib/image-sizes';
import { Button } from './ui/button';
import { Checkbox } from './ui/checkbox';
import { Input } from './ui/input';
import { Label } from './ui/label';
import { Textarea } from './ui/textarea';

/**
 * A question's (or part's) code and pictures. They print under the
 * question's text, before the space students write in, on every assignment
 * made from this answer key.
 *
 * With `answer`, the same editor sets the answer's picture and code instead:
 * graders see them, and they are never printed for students.
 */
export function QuestionMediaEditor({
  edit,
  disabled,
  answer = false,
  onChange,
  children,
}: {
  edit: QuestionEdit;
  disabled: boolean;
  /** Edit the answer's picture and code, not the question's. */
  answer?: boolean;
  onChange: (change: Partial<QuestionEdit>) => void;
  /** The question's text field: pictures pasted there are added too. */
  children?: ReactNode;
}) {
  const imagesKey = answer ? 'answer_images' : 'images';
  const codeKey = answer ? 'answer_code' : 'code';
  const noun = answer ? 'answer ' : '';
  const images = edit[imagesKey] ?? [];
  const code = edit[codeKey] ?? null;
  // Removed code stays in the edit, empty, so the save removes it too.
  const [codeOpen, setCodeOpen] = useState(!!code?.text);
  const [uploading, setUploading] = useState(0);
  const [error, setError] = useState('');
  const fileInput = useRef<HTMLInputElement>(null);
  const latest = useRef(images);
  useLayoutEffect(() => {
    latest.current = edit[imagesKey] ?? [];
  }, [edit, imagesKey]);

  async function add(files: File[]) {
    if (!files.length) return;
    setError('');
    setUploading((count) => count + files.length);
    for (const file of files) {
      try {
        const uploaded = await uploadQuestionImage(file);
        const image: QAImage = {
          src: uploaded.src,
          alt: defaultImageAlt(file.name),
          width: DEFAULT_IMAGE_WIDTH,
          draw: false,
        };
        latest.current = [...latest.current, image];
        onChange({ [imagesKey]: latest.current });
      } catch (cause) {
        setError(
          errorMessage(cause, `Could not add ${file.name || 'the picture'}.`)
        );
      } finally {
        setUploading((count) => count - 1);
      }
    }
  }

  function update(index: number, change: Partial<QAImage>) {
    onChange({
      [imagesKey]: images.map((image, i) =>
        i === index ? { ...image, ...change } : image
      ),
    });
  }

  return (
    <div
      data-picture-drop
      className="space-y-4"
      onDragOver={(event) => {
        if (!disabled && event.dataTransfer.types.includes('Files'))
          event.preventDefault();
      }}
      onDrop={(event) => {
        const files = imageFiles(event.dataTransfer);
        if (disabled || !files.length) return;
        event.preventDefault();
        void add(files);
      }}
      onPaste={(event) => {
        const files = imageFiles(event.clipboardData);
        if (disabled || !files.length) return;
        event.preventDefault();
        void add(files);
      }}
    >
      {children}
      {codeOpen && code && (
        <CodeField
          code={code}
          title={answer ? 'Answer code' : 'Code'}
          disabled={disabled}
          onChange={(next) => onChange({ [codeKey]: next })}
          onRemove={() => {
            setCodeOpen(false);
            onChange({ [codeKey]: { text: '', language: '' } });
          }}
        />
      )}
      {!!images.length && (
        <ul
          className="gc-pictures space-y-3"
          aria-label={answer ? 'Answer pictures' : 'Pictures'}
        >
          {images.map((image, index) => (
            <ImageRow
              key={`${image.src}-${index}`}
              image={image}
              index={index}
              disabled={disabled}
              drawable={!answer}
              onChange={(change) => update(index, change)}
              onRemove={() =>
                onChange({ [imagesKey]: images.filter((_, i) => i !== index) })
              }
            />
          ))}
        </ul>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <input
          ref={fileInput}
          type="file"
          accept={IMAGE_ACCEPT}
          multiple
          hidden
          onChange={(event) => {
            const files = Array.from(event.target.files ?? []);
            event.target.value = '';
            void add(files);
          }}
        />
        <Button
          type="button"
          variant="ghost"
          size="sm"
          data-tone="violet"
          disabled={disabled || uploading > 0}
          onClick={() => fileInput.current?.click()}
        >
          {uploading ? (
            <LoaderCircle
              aria-hidden="true"
              className="motion-safe:animate-spin"
            />
          ) : (
            <ImagePlus aria-hidden="true" />
          )}
          {uploading
            ? `Adding ${noun}picture…`
            : answer
              ? 'Add answer picture'
              : 'Add picture'}
        </Button>
        {!codeOpen && (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            data-tone="violet"
            disabled={disabled}
            onClick={() => {
              setCodeOpen(true);
              onChange({
                [codeKey]: {
                  text: code?.text ?? '',
                  language: code?.language ?? '',
                },
              });
            }}
          >
            <Code aria-hidden="true" />
            {answer ? 'Add answer code' : 'Add code'}
          </Button>
        )}
        <span className="text-xs text-muted-foreground">
          Or paste or drop a picture here.
        </span>
        {answer && (
          <span className="basis-full text-xs text-muted-foreground">
            Graders see this; it isn&apos;t printed for students.
          </span>
        )}
      </div>
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
    </div>
  );
}

/**
 * One picture: a preview, its description, its printed size and, for a
 * question's picture (`drawable`), whether students draw on it. A picture
 * students draw on goes inside the answer box cut from each paper, so their
 * drawing reaches the grader; other pictures are left out of the box.
 */
function ImageRow({
  image,
  index,
  disabled,
  drawable,
  onChange,
  onRemove,
}: {
  image: QAImage;
  index: number;
  disabled: boolean;
  /** Printed for students, so they may draw on it: not an answer picture. */
  drawable: boolean;
  onChange: (change: Partial<QAImage>) => void;
  onRemove: () => void;
}) {
  const id = useId();
  const url = questionImageUrl(image.src);
  const width = image.width ?? DEFAULT_IMAGE_WIDTH;
  const size = imageSize(width);
  const [custom, setCustom] = useState(size === 'custom');
  const label = `Picture ${index + 1}`;
  return (
    <li className="grid gap-3 border p-3 sm:grid-cols-[10rem_minmax(0,1fr)]">
      <div className="flex min-h-20 items-start justify-center bg-muted/40">
        {url ? (
          <img
            src={url}
            alt={image.alt || label}
            className="max-h-32 border bg-white object-contain"
            style={{ width: `${width}%` }}
          />
        ) : (
          <p className="p-2 text-xs text-muted-foreground">
            {image.src} isn&apos;t in this course. Remove it and add it again.
          </p>
        )}
      </div>
      <div className="min-w-0 space-y-3">
        <div className="flex items-end gap-2">
          <Label className="block min-w-0 flex-1 space-y-1 text-sm leading-normal">
            <span>Description</span>
            <Input
              value={image.alt ?? ''}
              disabled={disabled}
              maxLength={200}
              placeholder="What the picture shows, for screen readers"
              onChange={(event) => onChange({ alt: event.target.value })}
            />
          </Label>
          <Button
            type="button"
            variant="ghost"
            size="icon"
            data-tone="red"
            disabled={disabled}
            aria-label={`Remove ${label.toLowerCase()}`}
            title="Remove picture"
            onClick={onRemove}
          >
            <Trash2 aria-hidden="true" />
          </Button>
        </div>
        <fieldset className="space-y-2" disabled={disabled}>
          <legend className="text-sm">Printed size</legend>
          <div
            role="group"
            aria-label={`${label} size`}
            className="flex w-fit flex-wrap border border-border"
          >
            {IMAGE_SIZES.map((option) => (
              <Button
                key={option.key}
                type="button"
                size="sm"
                variant={!custom && size === option.key ? 'secondary' : 'ghost'}
                aria-pressed={!custom && size === option.key}
                onClick={() => {
                  setCustom(false);
                  onChange({ width: option.width });
                }}
              >
                {option.label}
              </Button>
            ))}
            <Button
              type="button"
              size="sm"
              variant={custom || size === 'custom' ? 'secondary' : 'ghost'}
              aria-pressed={custom || size === 'custom'}
              onClick={() => setCustom(true)}
            >
              Custom
            </Button>
          </div>
          {(custom || size === 'custom') && (
            <div className="flex items-center gap-3">
              <input
                id={`${id}-range`}
                type="range"
                min={MIN_IMAGE_WIDTH}
                max={MAX_IMAGE_WIDTH}
                step={5}
                value={width}
                aria-label={`${label} width, percent of the question's width`}
                className="w-48 accent-primary"
                onChange={(event) =>
                  onChange({
                    width: clampImageWidth(Number(event.target.value)),
                  })
                }
              />
              <Label className="flex items-center gap-1 text-sm leading-normal">
                <span className="sr-only">Width in percent</span>
                <Input
                  type="number"
                  min={MIN_IMAGE_WIDTH}
                  max={MAX_IMAGE_WIDTH}
                  className="w-20 text-end tabular-nums"
                  value={width}
                  onChange={(event) => {
                    const value = Number(event.target.value);
                    if (event.target.value.trim() && Number.isFinite(value))
                      onChange({ width: clampImageWidth(value) });
                  }}
                />
                <span aria-hidden="true">%</span>
              </Label>
            </div>
          )}
          <p className="text-xs text-muted-foreground">
            Share of the question&apos;s width. Tall pictures are made smaller
            to fit the page.
          </p>
        </fieldset>
        {drawable && (
          <div className="space-y-1">
            <div className="flex items-center gap-2">
              <Checkbox
                id={`${id}-draw`}
                checked={!!image.draw}
                disabled={disabled}
                onCheckedChange={(checked) => onChange({ draw: checked })}
              />
              <Label htmlFor={`${id}-draw`} className="text-sm">
                Students draw on this
              </Label>
            </div>
            <p className="text-xs text-muted-foreground">
              For blank axes or a diagram to label: the picture is cut out with
              the answer, so graders see the drawing. Takes effect the next time
              the assignment is printed.
            </p>
          </div>
        )}
      </div>
    </li>
  );
}

function CodeField({
  code,
  title,
  disabled,
  onChange,
  onRemove,
}: {
  code: NonNullable<QuestionEdit['code']>;
  title: string;
  disabled: boolean;
  onChange: (code: NonNullable<QuestionEdit['code']>) => void;
  onRemove: () => void;
}) {
  const id = useId();
  return (
    <section aria-labelledby={id} className="space-y-2">
      <div className="flex flex-wrap items-end gap-2">
        <h4
          id={id}
          data-kind="code"
          className="gc-section-title me-auto font-medium"
        >
          {title}
        </h4>
        <Label className="flex items-center gap-2 text-sm leading-normal">
          <span>Language</span>
          <Input
            value={code.language ?? ''}
            disabled={disabled}
            maxLength={30}
            placeholder="python"
            className="w-32"
            onChange={(event) =>
              onChange({
                ...code,
                language: event.target.value.replace(/[^\w#+.-]/g, ''),
              })
            }
          />
        </Label>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          data-tone="red"
          disabled={disabled}
          onClick={onRemove}
        >
          <Trash2 aria-hidden="true" />
          Remove {title.toLowerCase()}
        </Button>
      </div>
      <Textarea
        aria-labelledby={id}
        value={code.text}
        disabled={disabled}
        spellCheck={false}
        placeholder={
          title === 'Code'
            ? 'Code printed with the question, exactly as typed'
            : 'The answer code, exactly as typed'
        }
        className="min-h-32 font-mono text-sm"
        onChange={(event) => onChange({ ...code, text: event.target.value })}
      />
      {!code.text.trim() && (
        <p className="text-xs text-muted-foreground">
          Empty code isn&apos;t printed.
        </p>
      )}
    </section>
  );
}
