// The editor's entry point: resolves the singletons, wires the events, and installs its commands
// (`wire.ts`) on both transports: the `window.*` seams the four native hosts drive the composer
// through (`bindings.ts`), and the port a web page that frames it connects (`embedding.ts`).
//
// This is the only module that touches the `document`/`window` globals. Everything else takes the
// editor element and derives what it needs from it, which is what lets the commands be tested
// against an isolated DOM.

import { Attachments, insertAtCaret, safePreviewUrl } from "./attachments";
import { autoformatBulletList } from "./autoformat";
import { installWindowSeams, nativeChannel } from "./bindings";
import { documentBlocks, referencedAttachmentIds } from "./document";
import { ancestorOf, focusEditor, rangeWithin, saveSelection } from "./dom";
import { type Embedding, installEmbedding } from "./embedding";
import { applyMark } from "./format";
import { installFramed } from "./framed";
import { installNativeChrome } from "./host";
import { HostRequests } from "./host_requests";
import { historyChord, installHistory } from "./history";
import { insertCapturedImage, insertImageFiles } from "./images";
import { DEFAULT_LABELS, mergeLabels } from "./labels";
import { editLinkThroughHost } from "./link_menu";
import { autolinkBeforeCaret } from "./links";
import { indentSelection } from "./lists";
import { pastedHtml, pasteContent } from "./paste";
import { composerPlainText, installPlainMode, plainChord, plainPaste } from "./plain_mode";
import { installReplyDraft } from "./reply_draft";
import {
  completeComposerQuoteAttribution,
  setComposerQuote,
  setComposerQuoteStyle,
} from "./quote";
import { asWritten, installPage } from "./page";
import { installPageToggle } from "./page_toggle";
import { installImageResize } from "./resize";
import { splitRegionLine } from "./region_lines";
import { installRevisionCounter } from "./revision";
import { setScheme } from "./scheme";
import { focusComposerBody, setComposerBody, setComposerDocument, setPlainText } from "./seeds";
import {
  openLineAboveSignature,
  routeClickBelowSignature,
  setComposerSignature,
  setSignatureBody,
  signatureBody,
} from "./signature";
import { moveToAdjacentCell } from "./tables";
import { installToolbar } from "./toolbar";
import type { ComposerDocument, QuoteAttribution, SignatureValue } from "./types";
import type {
  BodySeed,
  CapturedImage,
  EditorCommands,
  Labels,
  QuoteSeed,
  SignatureImage,
} from "./wire";

const doc = document;
const editor = doc.getElementById("editor") as HTMLElement;
const toolbarRoot = doc.querySelector(".toolbar") as HTMLElement;
const attachments = new Attachments();

// A native host's channel when its WebView offers one; else the port of a page that frames the
// editor, once it has connected.
let embedding: Embedding | null = null;
const hostRequests = new HostRequests(() => nativeChannel(window) ?? embedding?.channel() ?? null);
const history = installHistory(editor);
/// Whether this is an Apple host, whose chords are ⌘ rather than Ctrl. iPadOS reports a Mac.
const apple = /Mac|iPhone|iPad|iPod/.test(navigator.platform);

let labels: Labels = DEFAULT_LABELS;
const toolbar = installToolbar(editor, toolbarRoot, () => labels, () => {
  if (!hostRequests.answers("link")) return false;
  void editLinkThroughHost(editor, hostRequests);
  return true;
});
const chrome = installNativeChrome(editor, toolbarRoot, () => toolbar.closePopovers());
const framed = installFramed(editor, {
  caret: (top, bottom) => hostRequests.tell("caret", { top, bottom }),
  scroll: (px, end) => hostRequests.tell("scroll", { px, end }),
});
installImageResize(editor);
const revision = installRevisionCounter(editor);
// Whether this editor takes pictures (`setComposerPicturesAllowed`).
let picturesAllowedByHost = true;
const plain = installPlainMode(editor, toolbarRoot);
/// A plain-text field takes no picture whatever the host said.
const pictures = () => picturesAllowedByHost && !plain.on();
const replyDraft = installReplyDraft(editor, history, (report) => hostRequests.tell("reply_draft", report));
// After the history and the revision counter, so an edit reaches both before the page answers it.
const page = installPage(
  editor,
  (scheme, pieces) => hostRequests.request("colours", { scheme, pieces }),
  (change) => history.unseen(() => revision.quietly(change)),
  () => pageToggle.update(),
);
history.around((change) => page.asWritten(change));
const pageToggle = installPageToggle(
  toolbarRoot,
  () => page.scheme(),
  () => doc.documentElement.dataset.scheme === "dark",
  () => hostRequests.hears("background"),
  () => labels,
  (scheme) => hostRequests.tell("background", { scheme }),
  () => toolbar.fit(),
);
// The app's scheme and the page a host handed this document before it ran
// (`composer_page_preload_script`). The head's script has drawn both already (`preset.ts`); naming
// them again here is what installs the page.
const preset = window as Window & { composerScheme?: unknown; composerPage?: unknown };
if (preset.composerScheme !== undefined) setScheme(doc.documentElement, preset.composerScheme);
if (preset.composerPage !== undefined) page.set(preset.composerPage);

// Paste. Formatted text keeps what the document can hold of its formatting (`paste.ts`), and wins
// over a picture beside it, which is a rendering of that text (`pasteContent`). A picture on its
// own goes into the body where the caret is, as an inline image the core turns into a `cid:` part
// on send: what Outlook does with a pasted screenshot, and what the user means by pasting one into
// a message. Anything else arrives as plain text. A paste that asks for plain text (Paste and Match
// Style) carries no `text/html`, so it stays plain.
//
// The picture is read asynchronously, so the caret is captured first: without it a slow read would
// drop the image wherever the selection had moved to by the time the bytes arrived.
editor.addEventListener("paste", (event) => {
  event.preventDefault();
  if (plain.on()) {
    plainPaste(event, (text) => execCommand("insertText", text));
    return;
  }
  const content = pasteContent(doc, event.clipboardData, caretHoldsInlineOnly(), attachments, pictures());
  if ("images" in content) {
    void insertImageFiles(editor, attachments, content.images, saveSelection(editor));
    return;
  }
  if ("html" in content && insertHtml(content.html)) return;
  execCommand("insertText", event.clipboardData?.getData("text/plain") ?? "");
});

/// Whether the caret is in a list item or a table cell, which hold inline content only.
function caretHoldsInlineOnly(): boolean {
  const caret = rangeWithin(editor)?.startContainer ?? null;
  return ancestorOf(caret, editor, "li", "td", "th") !== null;
}

function insertHtml(html: string): boolean {
  return execCommand("insertHTML", html);
}

function execCommand(command: string, value: string): boolean {
  const exec = (doc as Document & { execCommand?: (c: string, ui: boolean, v: string) => boolean })
    .execCommand;
  return asWritten(doc, () => exec?.call(doc, command, false, value) ?? false);
}

// A drop is refused HERE and handled by the host, which is what lets a dropped file become a real
// attachment: the page sees a `File` with no path, while the host gets the path Rust reads the
// bytes from and the row the user removes it by. A dropped picture comes back through
// `insertComposerImage` when the user chooses to show it in the message (Gate 13).
editor.addEventListener("dragover", (event) => event.preventDefault());
editor.addEventListener("drop", (event) => event.preventDefault());

// Keyboard shortcuts. Handled in the bundle so they work identically on every host
// (WKWebView/WebView/WebView2/WebKitGTK) regardless of native menu wiring, and so Tab stays inside
// the editor instead of escaping to the surrounding native form fields.
editor.addEventListener("keydown", (event) => {
  // Mid-composition an IME uses the space bar to commit a candidate; treating that as a marker
  // would swallow the space and mangle the word being typed.
  if (event.isComposing) return;
  if (plain.on()) {
    plainKeydown(event);
    return;
  }
  // Undo and redo are the bundle's own history (`history.ts`), never the engine's: the engine's
  // stack holds only the edits it made itself, and on Linux nothing binds the chord at all.
  const step = historyChord(event, apple);
  if (step) {
    event.preventDefault();
    if (step === "undo") history.undo();
    else history.redo();
    return;
  }
  // `- ` at the start of a line becomes a bullet, and the space that triggered it is swallowed
  // along with the marker (Outlook's behaviour). `autoformatBulletList` returns false for every
  // other space, which is every space but one.
  if (event.key === " " && !event.metaKey && !event.ctrlKey && !event.altKey) {
    if (autoformatBulletList(editor)) {
      event.preventDefault();
      history.typed(" ");
      return;
    }
    // An address the user has just typed becomes a link when the word ends, as in Outlook. The
    // space is inserted after the link rather than left to the engine, which would extend it.
    if (autolinkBeforeCaret(editor, " ")) {
      event.preventDefault();
      history.typed(" ");
      return;
    }
  }
  // Enter ends the word too; its default (a new line) then runs as usual.
  if (event.key === "Enter" && !event.metaKey && !event.ctrlKey) {
    autolinkBeforeCaret(editor, null);
  }
  if ((event.metaKey || event.ctrlKey) && !event.altKey && event.key.toLowerCase() === "k") {
    event.preventDefault();
    toolbar.openLink();
    return;
  }
  if ((event.metaKey || event.ctrlKey) && !event.altKey) {
    const command = { b: "bold", i: "italic", u: "underline" }[event.key.toLowerCase()];
    if (command === "bold" || command === "italic" || command === "underline") {
      event.preventDefault();
      applyMark(editor, command);
    }
    return;
  }
  if (event.key !== "Tab") return;
  event.preventDefault();
  // In a list Tab changes the level, which is what every mail client and word processor does and
  // what a table cell's next-cell walk must not pre-empt (a list inside a cell is still a list).
  // Outside both, forward Tab is a literal tab and Shift+Tab does nothing.
  if (indentSelection(editor, event.shiftKey)) return;
  if (moveToAdjacentCell(editor, event.shiftKey)) return;
  if (!event.shiftKey) execCommand("insertText", "\t");
});

/// A key in a plain-text field: formatting chords do nothing, Tab is a literal tab, and undo and
/// redo are the history's as ever. Autoformat and autolinking never run.
function plainKeydown(event: KeyboardEvent): void {
  const chord = plainChord(event, apple);
  if (chord === "undo") history.undo();
  else if (chord === "redo") history.redo();
  else if (chord === "tab") execCommand("insertText", "\t");
}

// Read off `beforeinput` rather than the key, so a new line asked for any other way (a soft
// keyboard's return, dictation) is placed the same.
editor.addEventListener("beforeinput", (event) => {
  if (event.inputType !== "insertParagraph") return;
  if (openLineAboveSignature(editor) || splitRegionLine(editor)) event.preventDefault();
});

editor.addEventListener("mousedown", (event) => {
  if (routeClickBelowSignature(editor, event.target)) event.preventDefault();
});

function parsed<T>(value: string | T): T {
  return typeof value === "string" ? (JSON.parse(value) as T) : value;
}

const commands: EditorCommands = {
  addComposerAttachment: (meta) => attachments.add(meta),
  addComposerInlineImage: (meta) => {
    if (pictures()) attachments.addInlineImage(editor, meta);
  },
  /// Shows a picture the HOST read in the message body: the "show it in the message" answer to a
  /// dropped image. The same path a paste takes, so the two cannot behave differently; the host
  /// supplies the bytes because only it can resolve a dropped file to something readable.
  insertComposerImage: (image) => {
    if (pictures()) insertCapturedImage(editor, attachments, parsed<CapturedImage>(image));
  },
  /// Pastes formatted text the HOST read off the clipboard, answering whether any went in. A host calls
  /// it where its WebView will not hand the page the clipboard as it is: Linux, whose WebView hides the
  /// pictures and holds one back until this says the HTML beside it carried nothing (`pasteContent`),
  /// and iPhone and iPad, whose WebView rewrites another app's HTML and loses Word's lists.
  pasteComposerHtml: (html) => {
    // A paste into the link panel's fields is the field's own: answering false hands it back to the
    // host, which runs WebKit's paste there.
    if (!rangeWithin(editor) || plain.on()) return false;
    const kept = pictures() ? attachments : null;
    const markup = pastedHtml(doc, typeof html === "string" ? html : "", caretHoldsInlineOnly(), kept);
    return markup !== null && insertHtml(markup);
  },
  // Each seed that loads the body (the quote, the signature, a body or a document, plain text) tells
  // the host where the reply stands once it has run (`docs/ai.md` rule 22).
  setComposerQuote: (quote) =>
    replyDraft.loaded(() => history.restart(() => setComposerQuote(editor, parsed<QuoteSeed>(quote)))),
  setComposerQuoteStyle: (style) => history.outside(() => setComposerQuoteStyle(editor, style)),
  completeComposerQuoteAttribution: (attribution) =>
    history.outside(() =>
      completeComposerQuoteAttribution(editor, parsed<Partial<QuoteAttribution>>(attribution) ?? {}),
    ),
  setComposerSignature: (signature) =>
    replyDraft.loaded(() =>
      history.outside(() =>
        setComposerSignature(editor, signature == null ? null : parsed<SignatureValue>(signature)),
      ),
    ),
  setSignatureBody: (html, placeholder) => {
    // The whole editor is the signature, kept as written.
    page.setWhole(true);
    history.restart(() => setSignatureBody(editor, html, placeholder));
  },
  signatureBody: () => JSON.stringify(signatureBody(editor)),
  // The HOST decides where the caret opens, never this document. A composer opens in the body or in
  // its empty To field (docs/contacts.md §4), and only the host knows which; so the bundle focuses
  // nothing on load and waits to be asked. Focusing here as well was invisible on iOS, where DOM
  // focus alone neither raises the keyboard nor makes the web view first responder, and stole the
  // caret out of To on macOS the moment the bundle finished parsing.
  focusComposerBody: () => focusComposerBody(editor),
  setPlainText: (text) => replyDraft.loaded(() => history.restart(() => setPlainText(editor, text))),
  setComposerBody: (seed) =>
    replyDraft.loaded(() =>
      history.restart(() => setComposerBody(editor, attachments, parsed<BodySeed>(seed) ?? {})),
    ),
  setComposerDocument: (document) =>
    replyDraft.loaded(() =>
      history.restart(() => setComposerDocument(editor, attachments, parsed<ComposerDocument>(document) ?? {})),
    ),
  /// An assistant's draft, from the script the core builds (`docs/ai.md` rule 21): above the
  /// signature and the quote, as one step of the history. Answers whether it was taken.
  setComposerDraftText: (seed) => replyDraft.setDraft(seed),
  /// The body's history for a host whose right-click menu carries Undo and Redo (Windows): the
  /// WebView's own items would read the engine's stack, which this editor never uses
  /// (`docs/undo.md` rule 3), so the host draws them and asks here.
  composerHistorySteps: () => JSON.stringify(history.steps()),
  stepComposerHistory: (step) =>
    step === "undo" ? history.undo() : step === "redo" ? history.redo() : false,
  useNativeComposerChrome: () => {
    chrome.useNativeComposerChrome();
    // A touch screen's row scrolls sideways, so every control goes back into it.
    toolbar.fit();
  },
  useFramedComposer: () => framed.useFramedComposer(),
  /// For a host whose web view scrolls the page by a wheel step before the host sees it: while the
  /// host's column takes a step down (`composer_scroller`), the page lets it pass unscrolled.
  holdComposerWheelDown: (hold) => framed.holdWheelDown(hold === true),
  setComposerTopInset: (cssPx) => chrome.setComposerTopInset(cssPx),

  /// The requests this host answers with its own UI, and the notices it keeps (`host_requests.ts`);
  /// and its answers.
  setComposerHostRequests: (kinds) => {
    hostRequests.setAnswered(kinds);
    history.watch((steps) => hostRequests.tell("history", steps));
    framed.resend();
    replyDraft.resend();
    pageToggle.update();
  },
  answerComposerRequest: (id, answer) => hostRequests.answer(id, answer),

  setComposerLabels: (incoming) => {
    labels = mergeLabels(labels, incoming);
    toolbar.applyLabels(labels);
    pageToggle.update();
  },

  /// The app's light or dark, which the chrome follows (`scheme.ts`).
  setComposerScheme: (scheme) => {
    setScheme(doc.documentElement, scheme);
    pageToggle.update();
  },

  /// Whether this editor takes pictures; allowed until a host says otherwise, so the composer and
  /// the signature editor need not ask. Told `false`, a pasted picture is dropped (one inside pasted
  /// markup, and one on its own, which gives way to the clipboard's text), and a host's
  /// `insertComposerImage`, `addComposerInlineImage` and `insertSignatureImage` do nothing. A drop is
  /// the host's already, and so is whether it offers a file picker.
  setComposerPicturesAllowed: (allowed) => {
    picturesAllowedByHost = allowed !== false;
  },

  /// Makes the editor a plain-text field, or back: no toolbar, no formatting chord or autoformat, a
  /// paste of its `text/plain` only, and no picture. Off until a host says otherwise.
  setComposerPlainText: (on) => plain.set(on === true),
  /// The body's text, one `\n` per line as shown, blank lines kept.
  composerPlainText: () => composerPlainText(editor),

  /// The page the message is written on, as the core builds it (`page.ts`).
  setComposerPage: (value) => page.set(value),

  /// Inserts an image at the caret as a self-contained `data:` URI: which is what a signature stores
  /// (one file, no side-car blobs to lose) and NOT what the composer's `addComposerInlineImage` does
  /// (that mints an attachment id backed by a host blob handle, which a stored signature has no way to
  /// keep). On the way out the core rewrites this to a `cid:` part, because Outlook's reader blocks
  /// `data:` images.
  ///
  /// The `data:image/` check is the same one `safePreviewUrl` makes: a `data:text/html` here would be
  /// an executable document, and the alt text is set as a property so it cannot carry markup into the
  /// attribute. A media type is matched without regard to case, as the core's picture rule matches
  /// it, and stored lower case.
  insertSignatureImage: (image) => {
    if (!pictures()) return;
    const data: Partial<Record<keyof SignatureImage, unknown>> = (image ? parsed(image) : {}) ?? {};
    const given = String(data.data_url ?? "");
    const head = given.indexOf(",");
    const url = head < 0 ? given : given.slice(0, head).toLowerCase() + given.slice(head);
    if (!url.startsWith("data:image/") || safePreviewUrl(url) === "") return;
    const node = doc.createElement("img");
    node.src = url;
    node.alt = String(data.alt_text ?? "");
    if (data.width_px) node.width = Number(data.width_px);
    focusEditor(editor);
    insertAtCaret(editor, node);
  },

  composerRevision: () => revision(),

  composerDocument: () => {
    const blocks = documentBlocks(editor);
    return JSON.stringify({
      blocks,
      attachments: attachments.list(referencedAttachmentIds(blocks)),
    });
  },
};

installWindowSeams(window, commands);
embedding = installEmbedding(window, commands);
