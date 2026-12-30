import { doubt } from './beforeSending';
import { emptyDraft } from './compose';
import { strings } from './strings';

const text = strings.beforeSending;
const mail = { ...emptyDraft(), subject: 'Hello' };
const asks = (html: string, part = {}) => doubt({ ...mail, ...part }, html)?.title ?? null;

test('a_file_that_is_named_and_missing', () => {
  for (const said of ['See the attached plan.', 'Two attachments:', 'Se vedlagte faktura', 'Jeg legger ved planen', 'Fatura ekte.', 'EKTEKİ dosyada', 'Rapor ilişiktedir']) {
    expect([said, asks(`<p>${said}</p>`)]).toEqual([said, text.noFileTitle]);
  }
  for (const other of ['Ekteler toplandı', 'I am detached', 'Ekonomi iyi', 'Se her']) expect([other, asks(`<p>${other}</p>`)]).toEqual([other, null]);
  const file = { name: 'a.pdf', mime: 'application/pdf', size: 1, blob: 'b', contentId: null };
  expect(asks('<p>Attached.</p>', { attachments: [file] })).toBeNull();
});

test('words_of_the_other_one_do_not_count', () => {
  expect(asks('<p>Thanks!</p><blockquote><p>The file is attached.</p></blockquote>')).toBeNull();
  expect(asks('<p>Thanks!</p>', { subject: 'Re: plan attached', kind: 'reply' })).toBeNull();
  expect(asks('<p>Here</p>', { subject: 'Plan attached' })).toBe(text.noFileTitle);
});

test('no_subject', () => {
  expect(asks('<p>Hi</p>', { subject: ' ' })).toBe(text.noSubjectTitle);
});
