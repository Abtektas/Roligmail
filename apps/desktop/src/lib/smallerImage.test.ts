import { vi } from 'vitest';
import { fit, MAX_SIDE, smallerImage, SMALL_BYTES } from './smallerImage';

const picture = (type: string, bytes: number) => new Blob([new Uint8Array(bytes)], { type });
const big = 5 * SMALL_BYTES;

/** jsdom draws nothing: `sizes` says how many bytes each format takes. */
function drawing(sizes: Record<string, number>, alpha = 255) {
  vi.stubGlobal('createImageBitmap', vi.fn(async () => ({ width: 3200, height: 1000, close: () => {} })));
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    drawImage: () => {},
    getImageData: () => ({ data: [0, 0, 0, 255, 0, 0, 0, alpha] }),
  } as never);
  vi.spyOn(HTMLCanvasElement.prototype, 'toBlob').mockImplementation((done, type) => done(picture(type!, sizes[type!])));
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

test('a_picture_fits_and_never_grows', () => {
  expect(fit(3200, 1000)).toEqual([MAX_SIDE, 500]);
  expect(fit(1000, 3200)).toEqual([500, MAX_SIDE]);
  expect(fit(640, 480)).toEqual([640, 480]);
  expect(fit(20_000, 1)).toEqual([MAX_SIDE, 1]);
});

test('small_moving_and_unreadable_pictures_stay_as_they_are', async () => {
  drawing({ 'image/png': 1, 'image/jpeg': 1 });
  for (const file of [picture('image/png', SMALL_BYTES), picture('image/gif', big)]) expect(await smallerImage(file)).toBe(file);
  expect(createImageBitmap).not.toHaveBeenCalled();
  vi.mocked(createImageBitmap).mockRejectedValue(new Error('broken'));
  const broken = picture('image/png', big);
  expect(await smallerImage(broken)).toBe(broken);
});

test.each([
  ['a screenshot stays sharp', 'image/png', { 'image/png': 2 * SMALL_BYTES, 'image/jpeg': 1.5 * SMALL_BYTES }, 255, 'image/png'],
  ['a photo saved as PNG', 'image/png', { 'image/png': 3 * SMALL_BYTES, 'image/jpeg': SMALL_BYTES }, 255, 'image/jpeg'],
  ['a transparent one', 'image/png', { 'image/png': 2.5 * SMALL_BYTES, 'image/jpeg': SMALL_BYTES }, 0, 'image/png'],
  ['a photo', 'image/jpeg', { 'image/png': 9 * SMALL_BYTES, 'image/jpeg': SMALL_BYTES }, 255, 'image/jpeg'],
])('%s', async (_name, type, sizes, alpha, expected) => {
  drawing(sizes, alpha);
  const made = await smallerImage(picture(type, big));
  expect([made.type, made.size]).toEqual([expected, sizes[expected as keyof typeof sizes]]);
});

test('one_that_would_grow_stays', async () => {
  drawing({ 'image/png': 2 * big, 'image/jpeg': 2 * big });
  const file = picture('image/jpeg', big);
  expect(await smallerImage(file)).toBe(file);
});
