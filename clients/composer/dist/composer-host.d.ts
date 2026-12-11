// GENERATED FILE; do not edit. Built from clients/composer/src/composer_host.ts by
// "cd clients/composer && bun run build", and checked by "bun run check" like editor.html.
export type FontSize = number;
export type Heading = "H1" | "H2" | "H3" | "H4" | "H5" | "H6";
export type Align = "Center" | "Right" | "Justify";
export type ListKind = "Bullet" | "Ordered";
export type QuoteStyle = "Indented" | "LineAndHeader";
export type HexColor = string;
export interface TextRun {
    text: string;
    bold: boolean;
    italic: boolean;
    underline: boolean;
    font_size?: FontSize;
    font?: string;
    color?: HexColor;
    highlight?: HexColor;
    link?: string;
}
export interface InlineImage {
    attachment_id: string;
    alt_text: string;
    width_px?: number | null;
}
export type InlineContent = {
    Text: TextRun;
} | {
    Image: InlineImage;
};
export interface ListItem {
    content: InlineContent[];
    child: ListValue | null;
}
export interface ListValue {
    kind: ListKind;
    items: ListItem[];
    start?: number;
}
export interface TableCell {
    content: InlineContent[];
}
export interface TableRow {
    cells: TableCell[];
}
export interface TableValue {
    rows: TableRow[];
}
export interface QuoteHeader {
    label: string;
    value: string;
}
export interface QuoteAttribution {
    line: string;
    headers: QuoteHeader[];
}
export interface QuoteValue {
    style: QuoteStyle;
    attribution: QuoteAttribution;
    body_html: string;
    body_plain: string;
}
export interface SignatureValue {
    body_html: string;
    body_plain: string;
}
export interface ParagraphValue {
    content: InlineContent[];
    spaced?: boolean;
    heading?: Heading;
    align?: Align;
    indent_px?: number;
}
export type Block = {
    Paragraph: ParagraphValue;
} | {
    Rule: Record<string, never>;
} | {
    List: ListValue;
} | {
    Table: TableValue;
} | {
    Quote: QuoteValue;
} | {
    Signature: SignatureValue;
};
export type AttachmentDisposition = "Attachment" | {
    Inline: {
        cid: string;
    };
};
export interface DraftAttachment {
    id: string;
    blob?: string;
    file_name: string;
    media_type: string;
    size: number | null;
    disposition: AttachmentDisposition;
    data_url?: string;
}
export interface ComposerDocument {
    blocks: Block[];
    attachments: DraftAttachment[];
}
export interface Marks {
    bold: boolean;
    italic: boolean;
    underline: boolean;
    size: FontSize | null;
    font: string | null;
    color: HexColor | null;
    highlight: HexColor | null;
    link: string | null;
}
export declare function emptyMarks(): Marks;
export declare const PRESET_SIZES: {
    readonly Small: 13;
    readonly Normal: 15;
    readonly Large: 18;
    readonly Huge: 24;
};
export declare const MIN_SIZE_PX = 6;
export declare const MAX_SIZE_PX = 96;
export declare function fontSizeOf(px: number): FontSize | null;
export declare const MAX_INDENT_PX = 400;
export declare const INDENT_STEP_PX = 40;
export declare const HEADINGS: readonly Heading[];

export interface AttachmentMeta {
    id: string;
    blob: string;
    file_name: string;
    media_type: string;
    size?: number | null;
}
export interface InlineImageMeta extends AttachmentMeta {
    cid: string;
    alt_text?: string;
    width_px?: number | null;
    preview_url?: string;
}
export interface CapturedImage {
    data_url: string;
    file_name?: string;
    media_type?: string;
    alt_text?: string;
    width_px?: number | null;
}
export interface SignatureImage {
    data_url: string;
    alt_text?: string;
    width_px?: number | null;
}
export interface QuoteSeed extends Partial<QuoteValue> {
    initial_text?: string;
}
export interface BodySeed {
    html?: string;
    text?: string;
}
export interface DraftSeed {
    serial: number;
    text: string;
    gaps: string[];
    insert: boolean;
}
export type Scheme = "light" | "dark";
export type PageScheme = "light" | "dark";
export interface PageColours {
    background: string;
    text: string;
    link: string;
    quote_rule: string;
    header_rule: string;
    table_rule: string;
}
export interface ComposerPage {
    scheme: PageScheme;
    colours: PageColours;
}
export type HistoryStep = "undo" | "redo";
export declare const HOST_CHANNEL_KINDS: readonly ["link", "history", "caret", "scroll", "reply_draft", "colours", "background"];
export type HostChannelKind = (typeof HOST_CHANNEL_KINDS)[number];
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
export interface EditorCommands {
    addComposerAttachment(meta: AttachmentMeta): void;
    addComposerInlineImage(meta: InlineImageMeta): void;
    insertComposerImage(image: string | CapturedImage): void;
    pasteComposerHtml(html: string): boolean;
    setComposerQuote(quote: string | QuoteSeed): void;
    setComposerQuoteStyle(style: QuoteValue["style"]): void;
    completeComposerQuoteAttribution(attribution: string | Partial<QuoteAttribution>): void;
    setComposerSignature(signature: string | SignatureValue | null): void;
    setSignatureBody(html: string, placeholder?: string): void;
    signatureBody(): string;
    insertSignatureImage(image: string | SignatureImage): void;
    focusComposerBody(): void;
    setPlainText(text: string): void;
    setComposerBody(seed: string | BodySeed): void;
    setComposerDocument(document: string | ComposerDocument): void;
    setComposerDraftText(seed: string | DraftSeed): boolean;
    useNativeComposerChrome(): void;
    useFramedComposer(): void;
    holdComposerWheelDown(hold: boolean): void;
    setComposerTopInset(cssPx: number): void;
    setComposerLabels(labels: string | Partial<Labels>): void;
    setComposerScheme(scheme: Scheme | null): void;
    setComposerPage(page: string | ComposerPage): void;
    setComposerPicturesAllowed(allowed: boolean): void;
    setComposerPlainText(on: boolean): void;
    composerPlainText(): string;
    setComposerHostRequests(kinds: readonly HostChannelKind[]): void;
    answerComposerRequest(id: number, answer: unknown): void;
    composerDocument(): string;
    composerRevision(): number;
    composerHistorySteps(): string;
    stepComposerHistory(step: HistoryStep): boolean;
}
export type EditorCommand = keyof EditorCommands;
export declare const EMBED_PROTOCOL = "allodia-composer";
export declare const EMBED_VERSION = 1;
export interface EmbedSignal {
    protocol: typeof EMBED_PROTOCOL;
    version: number;
    type: "ready" | "probe" | "connect";
    load?: string;
}
export interface EmbedCall {
    id: number;
    call: EditorCommand;
    args: unknown[];
}
export type EmbedReply = {
    reply: number;
    value: unknown;
} | {
    reply: number;
    error: string;
};
export interface EmbedHostMessage {
    host: string;
}
export declare function isEmbedSignal(value: unknown, type: EmbedSignal["type"]): value is EmbedSignal;
export declare function embedSignal(type: EmbedSignal["type"], load?: string): EmbedSignal;

export interface ComposerFrameOptions {
    onHostMessage?: (message: string) => void;
    onReconnect?: () => void;
    onError?: (error: ComposerFrameError) => void;
    timeoutMs?: number;
    signal?: AbortSignal;
}
export declare class ComposerFrameError extends Error {
    name: string;
}
type Result<C extends EditorCommand> = ReturnType<EditorCommands[C]>;
export declare class ComposerFrame {
    private readonly page;
    private readonly editor;
    private readonly options;
    private connected;
    private port;
    private load;
    private readonly pending;
    private nextId;
    private closed;
    private readonly listener;
    private constructor();
    static connect(frame: HTMLIFrameElement, options?: ComposerFrameOptions): Promise<ComposerFrame>;
    call<C extends EditorCommand>(command: C, ...args: Parameters<EditorCommands[C]>): Promise<Result<C>>;
    close(): void;
    private fail;
    private detach;
    private signalled;
    private received;
}
