import { Editor } from '@tiptap/core';
import Image from '@tiptap/extension-image';
import { TableKit, TableRow } from '@tiptap/extension-table';
import StarterKit from '@tiptap/starter-kit';
import { tableStyle } from './compose';

/**
 * Pasted HTML without Office and web page styling: comments, `o:` tags,
 * `class`, `style` and `id` go; the structure stays. Tables that only lay out
 * the page go too, and leave what is in them.
 */
export function cleanPastedHtml(html: string): string {
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, 'text/html');
  const walk = (el: Element) => {
    for (const child of [...el.children]) {
      if (child.tagName.includes(':')) {
        child.remove();
        continue;
      }
      for (const attr of ['class', 'style', 'id', 'lang']) child.removeAttribute(attr);
      walk(child);
    }
  };
  const it = doc.createNodeIterator(doc.body, NodeFilter.SHOW_COMMENT);
  const comments: Node[] = [];
  for (let n = it.nextNode(); n; n = it.nextNode()) comments.push(n);
  comments.forEach((c) => c.parentNode?.removeChild(c));
  walk(doc.body);
  // The inner ones first.
  for (const table of [...doc.querySelectorAll('table')].reverse()) if (isLayout(table)) unwrap(table);
  return doc.body.innerHTML;
}

/** Holds another table, or has one column or one row only. */
function isLayout(table: HTMLTableElement): boolean {
  const rows = [...table.rows];
  return !!table.querySelector('table') || rows.length < 2 || rows.every((r) => r.cells.length < 2);
}

function unwrap(table: HTMLTableElement) {
  const cells = [...table.rows].flatMap((r) => [...r.cells]);
  table.replaceWith(
    ...cells.map((cell) => {
      const div = document.createElement('div');
      div.append(...cell.childNodes);
      return div;
    }),
  );
}

/** The HTML of the editor as it goes out. A mail has no style sheet, so a table brings its lines along. */
function outgoing(html: string): string {
  if (!html.includes('<table')) return html;
  const body = new DOMParser().parseFromString(html, 'text/html').body;
  for (const table of body.querySelectorAll('table')) {
    table.querySelector('colgroup')?.remove();
    table.removeAttribute('style');
    for (const [name, value] of Object.entries(tableStyle.table)) table.setAttribute(name, value);
    for (const cell of table.querySelectorAll('td, th')) {
      for (const span of ['colspan', 'rowspan']) if (cell.getAttribute(span) === '1') cell.removeAttribute(span);
      for (const p of cell.querySelectorAll('p')) {
        p.setAttribute('style', tableStyle.text);
        // Elsewhere an empty paragraph has no height.
        if (!p.hasChildNodes()) p.append(document.createElement('br'));
      }
    }
  }
  return body.innerHTML;
}

/** Takes back what `outgoing` put into empty cells: the editor would show two lines. */
function incoming(html: string): string {
  if (!html.includes('<table')) return html;
  const body = new DOMParser().parseFromString(html, 'text/html').body;
  for (const br of body.querySelectorAll('td p > br:only-child, th p > br:only-child')) {
    if (br.parentNode!.childNodes.length === 1) br.remove();
  }
  return body.innerHTML;
}

/** How the editor deals with pictures. In the HTML they are always `cid:` links. */
export interface ImageHooks {
  /** Address the window can load for a Content-ID; `null` if this draft has no such picture. */
  url: (contentId: string) => string | null;
  /** Pictures were pasted. */
  paste: (files: File[]) => void;
}

const cidOf = (src: unknown) => (typeof src === 'string' && src.startsWith('cid:') ? src.slice(4) : null);

/** Pictures on the clipboard, if they are what was copied and not text that has some. */
function pastedImages(data: DataTransfer | null): File[] {
  const files = [...(data?.files ?? [])].filter((f) => f.type.startsWith('image/'));
  if (files.length === 0 || !data) return [];
  const html = new DOMParser().parseFromString(data.getData('text/html'), 'text/html');
  const text = data.getData('text/plain').trim() || html.body.textContent?.trim();
  return text ? [] : files;
}

/** Pasted pictures from web pages or other drafts have no file in this one. */
function dropForeignImages(html: string, images: ImageHooks): string {
  const doc = new DOMParser().parseFromString(html, 'text/html');
  for (const img of doc.querySelectorAll('img')) {
    const cid = cidOf(img.getAttribute('src'));
    if (cid === null || images.url(cid) === null) img.remove();
  }
  return doc.body.innerHTML;
}

/** The compose editor: StarterKit (bold, italic, lists, quote, link), tables and inline pictures. */
export function createEditor(
  el: HTMLElement,
  html: string,
  onChange: (html: string, text: string) => void,
  images: ImageHooks,
  label = 'Message',
): Editor {
  return new Editor({
    element: el,
    content: incoming(html),
    extensions: [
      StarterKit.configure({
        heading: false,
        codeBlock: false,
        link: { openOnClick: false, autolink: true, defaultProtocol: 'https' },
        // It would change a draft that ends in a list by only opening it.
        trailingNode: false,
      }),
      TableKit.configure({ tableRow: false }),
      // In the plain text a row is one line.
      TableRow.extend({
        renderText: ({ node }) => node.children.map((cell) => cell.textBetween(0, cell.content.size, ' ')).join(' | '),
      }),
      Image.extend({
        parseHTML: () => [{ tag: 'img[src^="cid:"]' }],
        addNodeView: () => ({ node }) => {
          const dom = document.createElement('img');
          dom.alt = node.attrs.alt ?? '';
          for (const side of ['width', 'height']) {
            if (node.attrs[side]) dom.setAttribute(side, node.attrs[side]);
          }
          const url = images.url(cidOf(node.attrs.src) ?? '');
          if (url !== null) dom.src = url;
          return { dom };
        },
      }).configure({ inline: true }),
    ],
    editorProps: {
      transformPastedHTML: (html) => dropForeignImages(cleanPastedHtml(html), images),
      handlePaste: (_view, event) => {
        const files = pastedImages(event.clipboardData);
        if (files.length > 0) images.paste(files);
        return files.length > 0;
      },
      attributes: { class: 'editor-body', 'aria-label': label },
    },
    onUpdate: ({ editor }) => onChange(outgoing(editor.getHTML()), editor.getText()),
  });
}
