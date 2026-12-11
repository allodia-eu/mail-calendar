// What a host may tell the editor, and how a web page reaches it: the one list of commands every
// transport carries (`docs/composer-security.md`, Gate 2).
//
// A native host calls each command as a function on the editor's `window` (`bindings.ts`); a web
// page that frames the editor calls it over a `MessagePort` (`embedding.ts`, and `composer_host.ts`
// on the page's side). Both are built from one table of these commands, so a command exists on
// every transport or on none. What the editor sends back is the same JSON on both: the
// `composerHost` messages `mailcal_composer::HostRequestKind` names, which the core parses.
//
// Every input is checked where it is used, whatever its type says here: a native host hands the
// editor JSON it built as a string, and nothing on the other side of a port is trusted.
//
// Imports types only, from `types.ts` alone, so the page's library carries none of the editor.

import type { ComposerDocument, QuoteAttribution, QuoteValue, SignatureValue } from "./types";

/// Metadata a host passes for a file it has staged behind a blob handle.
export interface AttachmentMeta {
  id: string;
  blob: string;
  file_name: string;
  media_type: string;
  size?: number | null;
}

/// An inline image adds the CID its `<img src="cid:…">` will reference, plus a local preview URL
/// the editor can actually display before the bytes ever become a MIME part.
export interface InlineImageMeta extends AttachmentMeta {
  cid: string;
  alt_text?: string;
  width_px?: number | null;
  preview_url?: string;
}

/// A picture the host read for the editor to show in the message: the "show it in the message"
/// answer to a dropped image.
export interface CapturedImage {
  data_url: string;
  file_name?: string;
  media_type?: string;
  alt_text?: string;
  width_px?: number | null;
}

/// A picture for the signature editor, stored in the signature as a `data:` URI.
export interface SignatureImage {
  data_url: string;
  alt_text?: string;
  width_px?: number | null;
}

/// The seed a host passes to `setComposerQuote`. `initial_text` pre-fills the lead paragraph and
/// is assigned as TEXT, never parsed as markup (`docs/composer-security.md`, Gate 11).
export interface QuoteSeed extends Partial<QuoteValue> {
  initial_text?: string;
}

/// A message that already exists, for `setComposerBody`: its HTML, else its text.
export interface BodySeed {
  html?: string;
  text?: string;
}

/// What a host hands over: `mailcal_app::ai::ReplyDraftScript`'s payload.
export interface DraftSeed {
  serial: number;
  text: string;
  gaps: string[];
  /// False for an editor opened later on the same composition, which only follows the draft
  /// already in its body.
  insert: boolean;
}

/// The scheme the editor's chrome is drawn in; anything else follows the system's.
export type Scheme = "light" | "dark";

export type PageScheme = "light" | "dark";

/// `mailcal_composer::ComposerPage`'s colours.
export interface PageColours {
  background: string;
  text: string;
  link: string;
  quote_rule: string;
  header_rule: string;
  table_rule: string;
}

/// `mailcal_composer::ComposerPage`: the page the message is written on, as the core builds it.
export interface ComposerPage {
  scheme: PageScheme;
  colours: PageColours;
}

/// A step through the body's own history.
export type HistoryStep = "undo" | "redo";

/// The kinds a host may name in `setComposerHostRequests`: the requests it answers and the notices
/// it keeps, `mailcal_composer::HostRequestKind`'s variants.
export const HOST_CHANNEL_KINDS = [
  "link",
  "history",
  "caret",
  "scroll",
  "reply_draft",
  "colours",
  "background",
] as const;

export type HostChannelKind = (typeof HOST_CHANNEL_KINDS)[number];

/// The editor chrome's strings (`labels.ts`). A host passes its translations from the catalog.
export interface Labels {
  placeholder: string;
  bold: string;
  italic: string;
  underline: string;
  fontSize: string;
  sizeNormal: string;
  sizeSmall: string;
  sizeLarge: string;
  sizeHuge: string;
  fontFamily: string;
  fontDefault: string;
  blockStyle: string;
  blockNormal: string;
  heading1: string;
  heading2: string;
  heading3: string;
  heading4: string;
  heading5: string;
  heading6: string;
  bulletedList: string;
  numberedList: string;
  indent: string;
  outdent: string;
  align: string;
  alignLeft: string;
  alignCentre: string;
  alignRight: string;
  alignJustify: string;
  horizontalRule: string;
  textColour: string;
  colourAutomatic: string;
  highlight: string;
  highlightNone: string;
  table: string;
  insertTable: string;
  insertRowAbove: string;
  insertRowBelow: string;
  insertColumnLeft: string;
  insertColumnRight: string;
  deleteRow: string;
  deleteColumn: string;
  deleteTable: string;
  link: string;
  linkText: string;
  linkAddress: string;
  linkApply: string;
  linkRemove: string;
  moreFormatting: string;
  lightBackground: string;
  darkBackground: string;
}

/// Every command a host may give the editor. A seed may also arrive as its JSON, as a native host
/// builds it.
export interface EditorCommands {
  addComposerAttachment(meta: AttachmentMeta): void;
  addComposerInlineImage(meta: InlineImageMeta): void;
  insertComposerImage(image: string | CapturedImage): void;
  /// Pastes formatted text the host read off the clipboard; answers whether any went in.
  pasteComposerHtml(html: string): boolean;
  setComposerQuote(quote: string | QuoteSeed): void;
  setComposerQuoteStyle(style: QuoteValue["style"]): void;
  completeComposerQuoteAttribution(attribution: string | Partial<QuoteAttribution>): void;
  setComposerSignature(signature: string | SignatureValue | null): void;
  setSignatureBody(html: string, placeholder?: string): void;
  /// The signature editor's content, as `SignatureValue` JSON.
  signatureBody(): string;
  insertSignatureImage(image: string | SignatureImage): void;
  focusComposerBody(): void;
  setPlainText(text: string): void;
  setComposerBody(seed: string | BodySeed): void;
  setComposerDocument(document: string | ComposerDocument): void;
  /// Answers whether the draft was taken.
  setComposerDraftText(seed: string | DraftSeed): boolean;
  useNativeComposerChrome(): void;
  useFramedComposer(): void;
  holdComposerWheelDown(hold: boolean): void;
  setComposerTopInset(cssPx: number): void;
  setComposerLabels(labels: string | Partial<Labels>): void;
  setComposerScheme(scheme: Scheme | null): void;
  setComposerPage(page: string | ComposerPage): void;
  setComposerPicturesAllowed(allowed: boolean): void;
  /// Makes the editor a plain-text field (no formatting, no pictures, text-only paste); off by default.
  setComposerPlainText(on: boolean): void;
  /// The body's text, one `\n` per line, blank lines kept.
  composerPlainText(): string;
  setComposerHostRequests(kinds: readonly HostChannelKind[]): void;
  /// The host's answer to the request with this id, as the core built it.
  answerComposerRequest(id: number, answer: unknown): void;
  /// The message, as `mailcal_composer::ComposerDocument` JSON.
  composerDocument(): string;
  /// A number that changes whenever the body does.
  composerRevision(): number;
  /// The body's history, as `mailcal_composer::HistorySteps` JSON.
  composerHistorySteps(): string;
  stepComposerHistory(step: HistoryStep): boolean;
}

export type EditorCommand = keyof EditorCommands;

/// The handshake between a web page and the editor it frames, and the messages on the port that
/// follows. Bumped on any change a page and an editor of different builds would read differently.
export const EMBED_PROTOCOL = "allodia-composer";
export const EMBED_VERSION = 1;

/// The window messages of the handshake, posted with `postMessage`. None carries content.
/// - `ready`: from the editor to its parent, once its commands are installed, and again in answer
///   to a `probe`, until it is connected. `load` names the document, so a page tells a repeat
///   from an editor loaded again.
/// - `probe`: from the parent, asking an editor that may have loaded already for its `ready`.
/// - `connect`: from the parent, transferring the port every later message travels on.
export interface EmbedSignal {
  protocol: typeof EMBED_PROTOCOL;
  version: number;
  type: "ready" | "probe" | "connect";
  load?: string;
}

/// From the page, on the port: one command and its arguments.
export interface EmbedCall {
  id: number;
  call: EditorCommand;
  args: unknown[];
}

/// From the editor, on the port: a command's result, or why it failed.
export type EmbedReply = { reply: number; value: unknown } | { reply: number; error: string };

/// From the editor, on the port: one `composerHost` message, the JSON a native host receives.
export interface EmbedHostMessage {
  host: string;
}

/// Whether `value` is a handshake message of this protocol and `type`, at any version: an editor
/// answers a page of another build's probe, so the page can say which versions met.
export function isEmbedSignal(value: unknown, type: EmbedSignal["type"]): value is EmbedSignal {
  const signal = value as Partial<EmbedSignal> | null;
  return (
    typeof signal === "object" &&
    signal !== null &&
    signal.protocol === EMBED_PROTOCOL &&
    typeof signal.version === "number" &&
    signal.type === type
  );
}

export function embedSignal(type: EmbedSignal["type"], load?: string): EmbedSignal {
  return load === undefined
    ? { protocol: EMBED_PROTOCOL, version: EMBED_VERSION, type }
    : { protocol: EMBED_PROTOCOL, version: EMBED_VERSION, type, load };
}
