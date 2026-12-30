import { vi } from 'vitest';
import type { DraftDto } from './api';
import {
  AUTOSAVE_MS,
  DraftSession,
  MAX_SEND_BYTES,
  emptyDraft,
  encodedSize,
  isAddress,
  losesFormatting,
  resigned,
  signed,
  splitQuote,
  validate,
} from './compose';
import { cleanPastedHtml, createEditor } from './editor';
import { strings } from './strings';

const draft = (over: Partial<DraftDto> = {}): DraftDto => ({ ...emptyDraft(), to: ['a@x.com'], ...over });

afterEach(() => vi.useRealTimers());

test('autosave_after_2s_when_dirty', async () => {
  vi.useFakeTimers();
  const save = vi.fn(async (d: DraftDto) => ({ ...d, id: '1' }));
  const s = new DraftSession(draft(), save);
  vi.advanceTimersByTime(5000);
  expect(save).not.toHaveBeenCalled(); // clean: nothing to save
  s.update({ subject: 'a' });
  s.update({ subject: 'ab' });
  vi.advanceTimersByTime(AUTOSAVE_MS - 1);
  expect(save).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1);
  await vi.waitFor(() => expect(save).toHaveBeenCalledTimes(1));
  expect(save.mock.calls[0][0].subject).toBe('ab');
  await Promise.resolve();
  expect(s.draft.id).toBe('1');
  s.update({ subject: 'abc' });
  await s.close();
  expect(save).toHaveBeenCalledTimes(2);
  expect(save.mock.calls[1][0].id).toBe('1');
  vi.advanceTimersByTime(5000);
  expect(save).toHaveBeenCalledTimes(2); // close cancels the timer
});

test('close_without_changes_does_not_save', async () => {
  const save = vi.fn(async (d: DraftDto) => d);
  await new DraftSession(draft(), save).close();
  expect(save).not.toHaveBeenCalled();
});

test('send_blocked_without_recipient', () => {
  expect(validate(draft({ to: [] }))).toBe(strings.noRecipients);
  expect(validate(draft({ to: [], bcc: ['b@x.com'] }))).toBeNull();
  expect(validate(draft())).toBeNull();
});

test('bad_address_named', () => {
  expect(validate(draft({ cc: ['foo@'] }))).toBe(strings.badAddress('foo@'));
  expect(isAddress('Ali Veli <ali@x.com>')).toBe(true);
  expect(isAddress('ali@x')).toBe(false);
  expect(isAddress('a b@x.com')).toBe(false);
});

test('size_over_limit_blocks_send', () => {
  const big = { blob: 'b', name: 'big.bin', mime: 'application/octet-stream', size: MAX_SEND_BYTES };
  expect(validate(draft({ attachments: [big] }))).toBe(strings.tooLarge);
  const small = { ...big, size: 10 * 1024 * 1024 };
  expect(validate(draft({ attachments: [small] }))).toBeNull();
});

test('paste_is_sanitized', () => {
  expect(cleanPastedHtml('<p class="MsoNormal" style="mso-x">a</p>')).toBe('<p>a</p>');
  expect(cleanPastedHtml('<!-- x --><p><o:p></o:p><span style="color:red">b</span></p>')).toBe(
    '<p><span>b</span></p>',
  );
});

test('a_pasted_table_stays_unless_it_only_lays_out_the_page', () => {
  const data = '<table><tbody><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></tbody></table>';
  expect(cleanPastedHtml(data.replace('<table>', '<table class="x" style="width:9px">'))).toBe(data);
  expect(cleanPastedHtml(`<table><tr><td><p>Hello</p>${data}</td></tr></table>`)).toBe(`<div><p>Hello</p>${data}</div>`);
  expect(cleanPastedHtml('<table><tr><td>a</td></tr><tr><td>b</td></tr></table>')).toBe('<div>a</div><div>b</div>');
});

test('a_table_goes_out_with_its_lines_and_opens_again', () => {
  const changed = vi.fn();
  const images = { url: () => null, paste: () => {} };
  const editor = createEditor(document.createElement('div'), '<p>x</p>', changed, images);
  editor.chain().insertTable({ rows: 2, cols: 2, withHeaderRow: false }).insertContent('one').goToNextCell().insertContent('two').run();
  const [html, plain] = changed.mock.lastCall!;
  expect(html).toContain('<table border="1" cellspacing="0" cellpadding="6" style="border-collapse:collapse"><tbody><tr><td><p style="margin:0">one</p></td>');
  expect(plain).toContain('one | two');
  // An empty cell keeps its height elsewhere.
  expect(html).toContain('<tr><td><p style="margin:0"><br></p></td>');
  expect(losesFormatting(html)).toBe(false);

  const again = createEditor(document.createElement('div'), html, () => {}, images);
  expect(again.getHTML()).toBe(editor.getHTML());
  editor.destroy();
  again.destroy();
});

test('split_quote_at_mark', () => {
  expect(splitQuote('<p>a</p><!--rsmail-quote--><p>q</p>')).toEqual({
    typed: '<p>a</p>',
    quote: '<!--rsmail-quote--><p>q</p>',
  });
  expect(splitQuote('<p>a</p>')).toEqual({ typed: '<p>a</p>', quote: '' });
});

test('save_sends_the_revision_it_started_from', async () => {
  let rev = 0;
  const save = vi.fn(async (d: DraftDto) => ({ ...d, id: '1', rev: ++rev }));
  const split = vi.fn();
  const s = new DraftSession(draft(), save, split);
  s.update({ subject: 'a' });
  await s.save();
  s.update({ subject: 'b' });
  await s.save();
  expect(save.mock.calls.map(([d]) => d.rev)).toEqual([0, 1]);
  expect(split).not.toHaveBeenCalled();
});

test('new_id_from_a_save_means_both_versions_were_kept', async () => {
  const save = vi.fn(async (d: DraftDto) => ({ ...d, id: '2', rev: 1 }));
  const split = vi.fn();
  const s = new DraftSession(draft({ id: '1', rev: 3 }), save, split);
  s.update({ subject: 'a' });
  await s.save();
  expect(split).toHaveBeenCalledWith('1');
  s.update({ subject: 'b' });
  await s.save();
  expect(save.mock.calls[1][0]).toMatchObject({ id: '2', rev: 1 });
  expect(split).toHaveBeenCalledTimes(1);
});

test('unsupported_formatting_is_noticed', () => {
  for (const plain of [
    '<p>a <b>b</b></p>',
    '<div dir="ltr">Gmail text<br><div>line</div></div>',
    '<ul><li><p>x</p></li></ul><p><img src="cid:a@x"></p>',
  ]) {
    expect(losesFormatting(plain), plain).toBe(false);
  }
  for (const rich of [
    '<table><tbody><tr><td>x</td></tr></tbody></table>',
    '<table style="border-collapse:collapse"><tbody><tr><td bgcolor="red">x</td></tr></tbody></table>',
    '<p style="margin:0">x</p>',
    '<p style="color:red">x</p>',
    '<font size="4">x</font>',
    '<h1>x</h1>',
    '<img src="https://x.com/logo.png">',
  ]) {
    expect(losesFormatting(rich), rich).toBe(true);
  }
});

test('image_removed_from_the_text_does_not_count', () => {
  const img = { blob: 'b', name: 'image.png', mime: 'image/png', size: MAX_SEND_BYTES, contentId: 'a@x' };
  expect(encodedSize(draft({ attachments: [img], html: '<p></p>' }))).toBeLessThan(100);
  expect(encodedSize(draft({ attachments: [img], html: '<img src="cid:a@x">' }))).toBeGreaterThan(MAX_SEND_BYTES);
});

test('close_also_saves_what_was_typed_during_the_save', async () => {
  let rev = 0;
  const s: DraftSession = new DraftSession(draft(), async (d) => {
    if (d.subject === 'a') s.update({ subject: 'ab' });
    return { ...d, id: '1', rev: ++rev };
  });
  s.update({ subject: 'a' });
  await s.close();
  expect(s.clean).toBe(true);
  expect(s.draft).toMatchObject({ subject: 'ab', rev: 2 });
});

describe('signature', () => {
  const quote = '<!--rsmail-quote--><div class="gmail_quote">old</div>';
  test('goes_under_the_text_and_over_the_quote', () => {
    expect(signed('', '<p>Ada</p>')).toBe('<p></p><p></p><p>Ada</p>');
    expect(signed(`<p></p>${quote}`, '<p>Ada</p>')).toBe(`<p></p><p></p><p>Ada</p>${quote}`);
    expect(signed(`<p></p>${quote}`, '')).toBe(`<p></p>${quote}`);
  });

  test('changes_with_the_account_unless_the_user_changed_it', () => {
    const mail = signed(`<p>Hi</p>${quote}`, '<p>Ada</p>');
    expect(resigned(mail, '<p>Ada</p>', '<p>Bo</p>')).toBe(signed(`<p>Hi</p>${quote}`, '<p>Bo</p>'));
    expect(resigned(mail, '<p>Ada</p>', '')).toBe(`<p>Hi</p>${quote}`);
    expect(resigned('<p>Hi</p>', '', '<p>Bo</p>')).toBe('<p>Hi</p><p></p><p>Bo</p>');
    expect(resigned('<p>Hi</p>', '<p>Ada</p>', '<p>Bo</p>')).toBe('<p>Hi</p>');
    expect(resigned('', '', '')).toBe('');
  });
});
