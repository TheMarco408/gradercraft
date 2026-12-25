import { questionImageUrl } from '@/api/question-images';
import { GradingText } from './grading-text';

type Picture = { src: string; alt?: string; width?: number };

/**
 * The pictures printed with a question, shown at their printed share of the
 * width. A picture that is not one of the course's is named
 * instead.
 */
export function QuestionPictures({
  images,
  sized = true,
  eager = false,
}: {
  images: readonly Picture[];
  /** Show each at its printed width; otherwise as large as fits. */
  sized?: boolean;
  /** Load at once: a picture that is only printed would never load otherwise. */
  eager?: boolean;
}) {
  if (!images.length) return null;
  return (
    <div className="space-y-3">
      {images.map((image, index) => {
        const url = questionImageUrl(image.src);
        const label = image.alt || `Picture ${index + 1}`;
        return (
          <figure key={`${image.src}-${index}`} className="space-y-1">
            {url ? (
              <a href={url} target="_blank" rel="noreferrer" className="block">
                <img
                  src={url}
                  alt={label}
                  loading={eager ? 'eager' : 'lazy'}
                  className="max-h-[32rem] border bg-white object-contain"
                  style={{
                    width: sized ? `${image.width ?? 60}%` : undefined,
                    maxWidth: '100%',
                  }}
                />
              </a>
            ) : (
              <p className="text-sm text-muted-foreground">
                Picture not in this course: {image.src}
              </p>
            )}
            {image.alt && (
              <figcaption className="text-sm text-muted-foreground">
                {image.alt}
              </figcaption>
            )}
          </figure>
        );
      })}
    </div>
  );
}

/** A question's code, as a Markdown code block. */
export function QuestionCode({
  code,
}: {
  code?: { text: string; language?: string } | null;
}) {
  if (!code?.text.trim()) return null;
  const longest = Math.max(
    2,
    ...(code.text.match(/`{3,}/g) ?? []).map((run) => run.length)
  );
  const fence = '`'.repeat(Math.max(3, longest + 1));
  return (
    <GradingText>{`${fence}${code.language ?? ''}\n${code.text}\n${fence}`}</GradingText>
  );
}
