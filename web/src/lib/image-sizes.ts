/** Printed picture sizes (kept in step with `qa/media.rs` in `gradercraft-core`). */
export const IMAGE_SIZES = [
  { key: 'small', label: 'Small', width: 35 },
  { key: 'medium', label: 'Medium', width: 60 },
  { key: 'full', label: 'Full width', width: 100 },
] as const;

export const MIN_IMAGE_WIDTH = 10;
export const MAX_IMAGE_WIDTH = 100;
export const DEFAULT_IMAGE_WIDTH = 60;

/** The named size a width matches, or 'custom'. */
export function imageSize(width: number) {
  return IMAGE_SIZES.find((size) => size.width === width)?.key ?? 'custom';
}

export function clampImageWidth(width: number) {
  return Math.min(
    MAX_IMAGE_WIDTH,
    Math.max(MIN_IMAGE_WIDTH, Math.round(width))
  );
}

/** What a picture is called before the teacher describes it. */
export function defaultImageAlt(fileName: string) {
  const stem = fileName
    .replace(/\.[^.]+$/, '')
    .replace(/[_-]+/g, ' ')
    .trim();
  return !stem || /^(image|pasted|screenshot)\b/i.test(stem) ? '' : stem;
}

export const IMAGE_ACCEPT =
  'image/png,image/jpeg,image/heic,image/heif,image/gif,image/webp,image/svg+xml,application/pdf,.heic,.heif,.svg,.pdf';
