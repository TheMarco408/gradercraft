/**
 * The pictures that print around the questions: the one in the heading (set in
 * Page setup) and the one by the instructions (set right below them).
 */
import { useRef, useState, type ReactNode } from 'react';
import { ImagePlus, LoaderCircle, Trash2 } from 'lucide-react';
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

type InstructionsImage = NonNullable<DocumentEdit['instructions_image']>;

const places: { value: InstructionsImage['place']; label: string }[] = [
  { value: 'above', label: 'Above' },
  { value: 'below', label: 'Below' },
  { value: 'left', label: 'Left' },
  { value: 'right', label: 'Right' },
];

/** A picture: a button to add one, or its preview, description, size and
 * removal. `children` are settings only this picture has. */
export function SetupPicture({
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

  /** Upload the chosen file, then give the picture its starting settings. */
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
          // Cleared so that choosing the same file again is noticed.
          event.target.value = '';
        }}
      />
      {!image.src ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          data-tone="violet"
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
                data-tone="red"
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

/** The picture by the instructions, which also has a place beside them. */
export function InstructionsPicture({
  image,
  disabled,
  onChange,
}: {
  image: InstructionsImage;
  disabled: boolean;
  /** Given only what changed; it is added to the newest picture. */
  onChange: (change: Partial<InstructionsImage>) => void;
}) {
  return (
    <SetupPicture
      noun="picture"
      image={image}
      disabled={disabled}
      onChange={onChange}
      // An empty `src` is how the server is told there is no picture.
      onRemove={() => onChange({ src: '' })}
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
              variant={image.place === place.value ? 'secondary' : 'ghost'}
              aria-pressed={image.place === place.value}
              disabled={disabled}
              onClick={() => onChange({ place: place.value })}
            >
              {place.label}
            </Button>
          ))}
        </div>
      </div>
    </SetupPicture>
  );
}
