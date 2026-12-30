/** Longest side of a picture pasted into a mail, in pixels. A mail shows it at about half of that. */
export const MAX_SIDE = 1600;
/** A picture this small goes out as it is. */
export const SMALL_BYTES = 300 * 1024;
const JPEG_QUALITY = 0.85;

/** Width and height that fit in `MAX_SIDE`, never larger than they are. */
export function fit(width: number, height: number): [number, number] {
  const by = Math.min(1, MAX_SIDE / Math.max(width, height));
  return [Math.max(1, Math.round(width * by)), Math.max(1, Math.round(height * by))];
}

const encode = (canvas: HTMLCanvasElement, type: string) =>
  new Promise<Blob | null>((done) => canvas.toBlob(done, type, JPEG_QUALITY));

function seeThrough(ctx: CanvasRenderingContext2D, width: number, height: number): boolean {
  const { data } = ctx.getImageData(0, 0, width, height);
  for (let i = 3; i < data.length; i += 4) if (data[i] < 255) return true;
  return false;
}

/** Sharp letters are better off as PNG, so JPEG has to save a lot there. It has no transparency. */
async function pick(type: string, canvas: HTMLCanvasElement, ctx: CanvasRenderingContext2D): Promise<Blob | null> {
  if (type === 'image/jpeg') return encode(canvas, 'image/jpeg');
  const png = await encode(canvas, 'image/png');
  if (!png || png.size <= SMALL_BYTES || seeThrough(ctx, canvas.width, canvas.height)) return png;
  const jpeg = await encode(canvas, 'image/jpeg');
  return jpeg && jpeg.size < png.size / 2 ? jpeg : png;
}

/**
 * A pasted picture with fewer bytes, or the same one if that is small already,
 * would hardly get smaller or cannot be read. An attached file is never changed.
 */
export async function smallerImage(file: Blob): Promise<Blob> {
  // A GIF may move, and only its first frame would be left.
  if (file.size <= SMALL_BYTES || !['image/png', 'image/jpeg', 'image/webp'].includes(file.type)) return file;
  try {
    const bitmap = await createImageBitmap(file);
    const [width, height] = fit(bitmap.width, bitmap.height);
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext('2d');
    if (!ctx) return file;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(bitmap, 0, 0, width, height);
    bitmap.close();
    const made = await pick(file.type, canvas, ctx);
    // Fewer pixels for a few bytes less are no gain.
    return made && made.size < file.size * 0.75 ? made : file;
  } catch {
    return file;
  }
}
