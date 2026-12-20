import { DEFAULT_IMAGE_WIDTH, defaultImageAlt } from './image-sizes';

/** Pictures (and PDFs) pasted or dropped on a question's picture area. */
export function imageFiles(data: DataTransfer | null) {
  return Array.from(data?.files ?? []).filter(
    (file) =>
      file.type.startsWith('image/') ||
      file.type === 'application/pdf' ||
      /\.(heic|heif|svg|pdf)$/i.test(file.name)
  );
}

/** Files that are pictures, not answer keys: what a drop or paste on the
 * Markdown editor adds to a question rather than imports. */
export function pictureFiles(data: DataTransfer | null) {
  return Array.from(data?.files ?? []).filter(
    (file) =>
      file.type.startsWith('image/') ||
      /\.(png|jpe?g|gif|webp|heic|heif|svg)$/i.test(file.name)
  );
}

/**
 * The Markdown for an uploaded picture, placed for `line` (the line the
 * picture was dropped on). On a question's or part's bullet it becomes an
 * **Image** section under it; anywhere else it is just the picture.
 */
export function pictureInsertion(line: string, src: string, fileName: string) {
  const picture = `![${defaultImageAlt(fileName).replace(/[\]\n]/g, '')}](${src}){width=${DEFAULT_IMAGE_WIDTH}%}`;
  const bullet = /^(\s*)- /.exec(line);
  if (!bullet || /^\s*- \*\*/.test(line)) return { picture, atLineEnd: false };
  const indent = ' '.repeat(bullet[1].length + 2);
  return {
    picture: `\n${indent}- **Image**\n${indent}  - ${picture}`,
    atLineEnd: true,
  };
}
