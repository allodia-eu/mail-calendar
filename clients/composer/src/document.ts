// Reading the editor's DOM back out as a `ComposerDocument`: the JSON `composerDocument()`
// returns and Rust validates, renders and sends.

import { contextWithin, type LineContext, lineStyleOf, NO_CONTEXT, paragraph } from "./lines";
import { elementMarks } from "./marks";
import { quoteBlock } from "./quote";
import { signatureBlock } from "./signature";
import {
  type Block,
  type InlineContent,
  type ListItem,
  type ListValue,
  type Marks,
  type TextRun,
  emptyMarks,
} from "./types";

// contenteditable stores a typed space as U+00A0 wherever a plain one would collapse;
// the document model only ever wants the plain one.
function normalizeText(value: string): string {
  return value.replace(/\u00A0/g, " ");
}

/// A line with every pair of neighbouring runs that differ in nothing but being two made one.
///
/// The editor's DOM splits text wherever an edit left two text nodes side by side, and a document
/// read back from HTML has no way to know where those splits were. Emitting the line in this one
/// form is what lets a body that is saved and reopened read back as the document it was.
export function canonicalLine(content: InlineContent[]): InlineContent[] {
  const merged: InlineContent[] = [];
  for (const inline of content) {
    const last = merged[merged.length - 1];
    if (last && "Text" in last && "Text" in inline && sameMarks(last.Text, inline.Text)) {
      merged[merged.length - 1] = { Text: { ...last.Text, text: last.Text.text + inline.Text.text } };
    } else if (!("Text" in inline) || inline.Text.text !== "") {
      merged.push(inline);
    }
  }
  return merged;
}

export function sameMarks(a: TextRun, b: TextRun): boolean {
  return (
    a.bold === b.bold &&
    a.italic === b.italic &&
    a.underline === b.underline &&
    a.font_size === b.font_size &&
    a.font === b.font &&
    a.color === b.color &&
    a.highlight === b.highlight &&
    a.link === b.link
  );
}

function inlineText(text: string, marks: Marks): InlineContent {
  const run: TextRun = {
    text: normalizeText(text),
    bold: marks.bold,
    italic: marks.italic,
    underline: marks.underline,
  };
  // Omitted rather than sent as null: Rust defaults them, and the discard probe diffs this
  // document on every close, so absent keys keep an untouched draft byte-identical to its seed.
  if (marks.size) run.font_size = marks.size;
  if (marks.font) run.font = marks.font;
  if (marks.color) run.color = marks.color;
  if (marks.highlight) run.highlight = marks.highlight;
  if (marks.link) run.link = marks.link;
  return { Text: run };
}

function inlineImage(element: HTMLElement): InlineContent | null {
  const id = element.dataset.attachmentId;
  if (!id) return null;
  const width = Number.parseInt(element.getAttribute("width") || element.style.width, 10);
  return {
    Image: {
      attachment_id: id,
      alt_text: element.getAttribute("alt") || "",
      width_px: Number.isFinite(width) && width > 0 ? width : null,
    },
  };
}

function inlinesFrom(node: Node, marks: Marks): InlineContent[] {
  if (node.nodeType === 3) {
    return node.nodeValue ? [inlineText(node.nodeValue, marks)] : [];
  }
  if (node.nodeType !== 1) return [];
  const element = node as HTMLElement;
  if (element.tagName === "BR") {
    // A line break, not body text: `leafParagraphs` splits on these, so one reached here (nested
    // inside a span, say) contributes no inline content.
    return [];
  }
  if (element.tagName === "IMG") {
    const image = inlineImage(element);
    return image ? [image] : [];
  }
  const nextMarks = elementMarks(element, marks);
  return Array.from(element.childNodes).flatMap((child) => inlinesFrom(child, nextMarks));
}

function blockInlines(element: Element): InlineContent[] {
  return Array.from(element.childNodes).flatMap((child) => inlinesFrom(child, emptyMarks()));
}

function isBr(node: Node): boolean {
  return node.nodeType === 1 && (node as Element).tagName === "BR";
}

/// Emits a leaf line as one paragraph per `<br>`-separated run, so a soft break (Shift+Enter, or a
/// `<br>` in pasted text) becomes a real line break instead of gluing the two sides into one run.
/// A single trailing `<br>` is `contenteditable`'s placeholder for an empty or last line and is
/// dropped, so it adds no spurious paragraph. Each line takes the element's style in `context`,
/// except that only the last line of a paragraph is set apart from the next: a `<br>` inside one
/// breaks the line, not the paragraph.
function leafParagraphs(element: Element, blocks: Block[], marks: Marks, context: LineContext): void {
  const style = lineStyleOf(element, context);
  const { spaced: _, ...line } = style;
  const children = Array.from(element.childNodes);
  if (children.length > 0 && isBr(children[children.length - 1]!)) children.pop();
  let content: InlineContent[] = [];
  const flush = (last: boolean) => {
    blocks.push({ Paragraph: paragraph(canonicalLine(content), last ? style : line) });
    content = [];
  };
  for (const child of children) {
    if (isBr(child)) flush(false);
    else content.push(...inlinesFrom(child, marks));
  }
  flush(true);
}

/// A `<ul>`/`<ol>` as a `List`: its kind, plus one item per `<li>`. An `<li>` may carry inline
/// content AND a nested list, which becomes that item's `child` (recursively), so sub-lists stay
/// structured rather than flattened into their parent.
///
/// A list written directly inside this one, not inside one of its items, belongs to the item above
/// it, which is where a browser draws it. WebKit's own list editing writes that shape, as do
/// Thunderbird and Outlook; skipping it would send the message without the items the user saw.
export function listValue(element: Element): ListValue {
  const items: ListItem[] = [];
  for (const child of Array.from(element.children)) {
    if (child.tagName === "LI") {
      items.push(listItem(child));
    } else if (isList(child)) {
      let owner = items[items.length - 1];
      if (!owner) {
        owner = { content: [], child: null };
        items.push(owner);
      }
      owner.child = joinedLists(owner.child, listValue(child));
    }
  }
  const list: ListValue = { kind: element.tagName === "OL" ? "Ordered" : "Bullet", items };
  const start = listStart(element);
  if (start !== null) list.start = start;
  return list;
}

/// An `<ol>`'s first number when it is not 1. Anything that is not a whole number Rust's `u32` holds
/// is no number at all, so a hostile `start` cannot make the document unreadable to the core.
export function listStart(element: Element): number | null {
  if (element.tagName !== "OL") return null;
  const start = Number(element.getAttribute("start") ?? "");
  return Number.isInteger(start) && start > 1 && start <= 0xffffffff ? start : null;
}

/// An `<li>`'s words, and every list inside it as one sub-list. A list may sit inside a line the
/// editor wrapped in the item (`<li><div><ul>`), so a wrapper holding one is walked into rather
/// than read as words.
function listItem(li: Element): ListItem {
  const content: InlineContent[] = [];
  let child: ListValue | null = null;
  const walk = (nodes: Node[], marks: Marks) => {
    for (const node of nodes) {
      const element = node.nodeType === 1 ? (node as Element) : null;
      if (element && isList(element)) child = joinedLists(child, listValue(element));
      else if (element?.querySelector("ul, ol")) walk(Array.from(element.childNodes), elementMarks(element, marks));
      else content.push(...inlinesFrom(node, marks));
    }
  };
  walk(Array.from(li.childNodes), emptyMarks());
  return { content: canonicalLine(content), child };
}

function isList(element: Element): boolean {
  return element.tagName === "UL" || element.tagName === "OL";
}

/// Two sub-lists under one item, as the one sub-list an item can have: the second's items follow
/// the first's, in the first's kind.
function joinedLists(first: ListValue | null, second: ListValue): ListValue {
  return first ? { ...first, items: [...first.items, ...second.items] } : second;
}

/// This table's own rows only: direct `<tr>` children and those under a direct
/// `<tbody>`/`<thead>`/`<tfoot>`. A descendant query would hoist a nested table's rows (a table
/// inserted inside a cell) into this one and corrupt its shape.
export function tableRows(table: Element): Element[] {
  const rows: Element[] = [];
  for (const child of Array.from(table.children)) {
    if (child.tagName === "TR") {
      rows.push(child);
    } else if (child.tagName === "TBODY" || child.tagName === "THEAD" || child.tagName === "TFOOT") {
      for (const row of Array.from(child.children)) {
        if (row.tagName === "TR") rows.push(row);
      }
    }
  }
  return rows;
}

function tableBlock(element: Element): Block {
  return {
    Table: {
      rows: tableRows(element).map((row) => ({
        cells: Array.from(row.children)
          .filter((cell) => cell.tagName === "TD" || cell.tagName === "TH")
          .map((cell) => ({ content: canonicalLine(blockInlines(cell)) })),
      })),
    },
  };
}

/// Elements that hold lines rather than sit inside one. The editor's own DOM has only `<div>` and
/// `<p>`; the rest are what another client's markup brings when a stored body is reopened
/// (`read_html.ts`), and each is a line, or a run of lines, exactly as a `<div>` is.
const LINE_TAGS = new Set([
  "DIV",
  "P",
  "BLOCKQUOTE",
  "SECTION",
  "ARTICLE",
  "HEADER",
  "FOOTER",
  "MAIN",
  "NAV",
  "ASIDE",
  "CENTER",
  "ADDRESS",
  "FIGURE",
  "FIGCAPTION",
  "DL",
  "DT",
  "DD",
  "PRE",
  "H1",
  "H2",
  "H3",
  "H4",
  "H5",
  "H6",
]);

const BLOCK_TAGS = new Set([...LINE_TAGS, "UL", "OL", "TABLE", "HR"]);

function hasBlockChild(element: Element): boolean {
  return Array.from(element.children).some((child) => BLOCK_TAGS.has(child.tagName));
}

/// Walks a container's children into a flat list of paragraph/list/table blocks.
///
/// `contenteditable` wraps lines (and often lists and tables) in `<div>`s, so a list or table can
/// be nested rather than a direct editor child; recursing into block wrappers keeps them
/// structured instead of flattening them into one paragraph. Adjacent inline nodes (text, `<b>`,
/// `<img>`, …) accumulate into a single paragraph, laid out in the container's `context`.
function collectBlocks(
  container: Element,
  blocks: Block[],
  marks: Marks = emptyMarks(),
  context: LineContext = NO_CONTEXT,
  stored = false,
): void {
  let inlineRun: Node[] = [];
  const flush = () => {
    if (inlineRun.length === 0) return;
    const content = canonicalLine(inlineRun.flatMap((node) => inlinesFrom(node, marks)));
    if (content.length > 0) blocks.push({ Paragraph: paragraph(content, lineStyleOf(null, context)) });
    inlineRun = [];
  };

  for (const child of Array.from(container.childNodes)) {
    const element = child.nodeType === 1 ? (child as HTMLElement) : null;
    const tag = element?.tagName ?? null;

    // The line `setBlocks` puts above a leading quote or signature for the caret to land on is
    // not part of the message until something is written in it.
    if (element && isUnwrittenLead(element)) continue;

    // A quoted original is its own block: never recursed into as a generic `<div>`, which would
    // flatten the quoted body into loose paragraphs.
    if (element?.classList.contains("allodia-quote")) {
      flush();
      blocks.push(quoteBlock(element));
      continue;
    }
    // The signature likewise: its own block, emitted verbatim. Recursing would scatter it into
    // paragraphs and lose the `-- ` delimiter the text part needs.
    if (element?.classList.contains("allodia-signature")) {
      flush();
      blocks.push(signatureBlock(element));
      continue;
    }

    // Chromium's `insertHTML` leaves a `<p>` holding nothing at all (at most an empty text node)
    // after a pasted list or table. It takes no height, so it is no line anyone can see or delete;
    // a blank line the user made holds a `<br>`. Skipped here rather than removed from the page,
    // which would be a change of its own, for the user to meet in the undo history.
    if (!stored && tag === "P" && element!.childElementCount === 0 && element!.textContent === "") continue;

    if (tag === "UL" || tag === "OL") {
      flush();
      blocks.push({ List: listValue(element!) });
    } else if (tag === "TABLE") {
      flush();
      blocks.push(tableBlock(element!));
    } else if (tag && LINE_TAGS.has(tag)) {
      flush();
      // A line's own marks reach its words: another client's `<div style="color:…">` colours
      // everything inside it.
      const lineMarks = elementMarks(element!, marks);
      if (hasBlockChild(element!)) {
        collectBlocks(element!, blocks, lineMarks, contextWithin(element!, context), stored);
      }
      else leafParagraphs(element!, blocks, lineMarks, context);
    } else if (tag === "HR") {
      flush();
      blocks.push({ Rule: {} });
    } else if (tag === "BR") {
      // A top-level `<br>` ends the current line.
      flush();
    } else {
      inlineRun.push(child);
    }
  }
  flush();
}

/// The caret's line above a leading quote or signature, still blank. Asked of its place as well as
/// its mark, because Enter in it clones the mark onto the line it opens.
function isUnwrittenLead(element: Element): boolean {
  const next = element.nextElementSibling;
  return (
    element.hasAttribute("data-lead") &&
    element.parentElement?.firstElementChild === element &&
    !!next &&
    (next.classList.contains("allodia-quote") || next.classList.contains("allodia-signature")) &&
    (element.textContent ?? "") === "" &&
    !element.querySelector("img")
  );
}

/// The blocks `editor` holds. `stored` reads markup a client saved rather than the live editor
/// (`read_html.ts`): there an empty `<p>` is a blank line its sender saw, since Outlook writes one
/// as `<p><o:p>&nbsp;</o:p></p>` and it is emptied on the way here.
export function documentBlocks(editor: HTMLElement, stored = false): Block[] {
  const blocks: Block[] = [];
  collectBlocks(editor, blocks, emptyMarks(), NO_CONTEXT, stored);
  return blocks.length > 0 ? blocks : [{ Paragraph: { content: [] } }];
}

/// The attachment ids the emitted blocks actually reference, so the manifest can be pruned to
/// them (`Attachments.list`).
///
/// Read off the blocks rather than off the DOM: an `<img>` inside a quoted original or a
/// signature is emitted as part of that block's raw HTML, never as an `InlineContent::Image`, and
/// an inline attachment nothing references fails Rust's validation.
export function referencedAttachmentIds(blocks: Block[]): Set<string> {
  const ids = new Set<string>();
  const fromInlines = (content: InlineContent[]) => {
    for (const inline of content) {
      if ("Image" in inline) ids.add(inline.Image.attachment_id);
    }
  };
  const fromList = (list: ListValue) => {
    for (const item of list.items) {
      fromInlines(item.content);
      if (item.child) fromList(item.child);
    }
  };
  for (const block of blocks) {
    if ("Paragraph" in block) fromInlines(block.Paragraph.content);
    else if ("List" in block) fromList(block.List);
    else if ("Table" in block) {
      for (const row of block.Table.rows) for (const cell of row.cells) fromInlines(cell.content);
    }
  }
  return ids;
}
