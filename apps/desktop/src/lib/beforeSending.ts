import type { DraftDto } from './api';
import { strings } from './strings';

/** Words for a file that comes with the mail, in the languages of the summaries: English, Norwegian and Turkish. */
const FILE_WORDS = [
  'attached',
  'attachments?',
  'attaching',
  'enclosed',
  'vedlegg\\p{L}*',
  'vedlagt\\p{L}*',
  'legger ved',
  'ekte',
  'ekteki\\p{L}*',
  'ektedir',
  'ekli',
  'ilişikte\\p{L}*',
];
const NAMES_FILE = new RegExp(`(?<!\\p{L})(${FILE_WORDS.join('|')})(?!\\p{L})`, 'iu');

/** The text of `html` without what is quoted in it. */
function ownText(html: string): string {
  const body = new DOMParser().parseFromString(html.replace(/<(br|\/p|\/li|\/td)\b/g, ' <$1'), 'text/html').body;
  for (const quote of body.querySelectorAll('blockquote')) quote.remove();
  return body.textContent ?? '';
}

/** What to ask before `d` goes out, or `null`. `typed` is its text as HTML, without the signature. */
export function doubt(d: DraftDto, typed: string): { title: string; body: string } | null {
  const text = strings.beforeSending;
  // The subject of an answer is of the other one.
  const subject = d.inReplyTo || d.kind !== 'new' ? '' : d.subject;
  if (d.attachments.length === 0 && NAMES_FILE.test(`${subject} ${ownText(typed)}`.normalize('NFC').replaceAll('İ', 'i'))) {
    return { title: text.noFileTitle, body: text.noFileBody };
  }
  return d.subject.trim() ? null : { title: text.noSubjectTitle, body: text.noSubjectBody };
}
