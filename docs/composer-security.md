# Rich composer security: cross-platform contract

**Scope.** How every Allodia Mail & Calendar client hosts the rich HTML composer. Unlike the
reading view, the composer must run editor JavaScript for selection, IME, undo, paste, table editing,
and image handling. That makes its boundary different: the editor document is trusted product code,
but pasted/imported HTML, file names, image metadata, and draft body text are still hostile input.

**Principle.** The composer may use platform WebViews, but the sendable body contract is shared Rust:
`mailcal-composer` validates the editor document and emits canonical HTML, `text/plain`, inline CID
parts, and regular attachment manifests. Native clients never invent their own send HTML.

## The layers

### Layer 1: Local editor bundle

The editor runtime is bundled with the app and loaded from app assets:

- No CDN scripts, stylesheets, fonts, images, or extension packages.
- No runtime package downloads.
- No network access from the composer document.
- The editor schema is the product schema: bold, italic, underline, a font size in pixels (clamped
  to 6–96px), a **typeface**, **text and highlight colour**, **links** (Gate 16), lines and
  paragraphs, headings, alignment, an indent in pixels, horizontal rules, bullets **nested to any depth**, tables, inline
  images, and regular attachments. Unsupported pasted constructs are dropped or normalised before they enter the shared
  document.
- **Colour is `#rrggbb` and nothing else.** The editor normalises what the DOM hands it (engines
  disagree: `#rgb`, `rgb()`, a legacy `<font color>`) and `mailcal_composer::TextColor` re-validates
  on submit, because the value is placed straight into a `style="…"` attribute. A value that fails is
  dropped, not rejected: the run renders in the inherited colour rather than the message refusing to
  send.
- **A typeface is a list of font names and nothing else.** Each name may hold letters, digits,
  spaces, `-`, `_` and `.`, which is every font name in use and leaves no quote, colon, semicolon
  or bracket to end a declaration or the `style` attribute it is written into. The editor
  normalises to that spelling (`canonicalFamily`) and `mailcal_composer::FontFamily` re-validates on
  submit, dropping a list it refuses as a colour is dropped.

**The bundle is built, not hand-written.** Sources are TypeScript ESM modules under
[`clients/composer/src/`](../clients/composer/src); `bun run build` inlines them into the single
self-contained `clients/composer/dist/editor.html` every host loads. That artifact is committed (see its
header for why), and `bun run check`, wired into [`cargo xtask gate`](../xtask/src/gate.rs), fails
when it does not match its sources, so a client cannot ship a bundle nobody rebuilt. Every client's
`build-and-run` script rebuilds it first ([`composer-bundle.sh`](../scripts/dev/composer-bundle.sh)),
so a source edit reaches the app you launch rather than the one you last built.

### Layer 2: Shared Rust output contract · `crates/mailcal-composer`

Every client sends the editor document to Rust before mail submission:

- Rust validates attachment ids, inline-image references, rectangular tables, and required metadata.
- Rust emits a deterministic, self-contained HTML document (`<!DOCTYPE html>` with a charset/viewport
  head and inline styles, since mail clients strip `<head>`/`<style>`) plus deterministic plain text.
- Inline images are `cid:` references only; remote image URLs are not composer body content.
- Attachment-only images/files stay in the attachment manifest and are not rendered into the body.
- The output is a MIME-ready manifest, not byte content. A host-staged file stays behind its blob
  handle until the host saves it with resolved bytes. Regular native file attachments go through
  `submit_composition` and the file-carrying saves: hosts pass selected file paths/metadata and
  Rust reads the bytes locally while preparing the MIME draft, so file content does not cross FFI.
- **One exception, and it is bounded: a picture the editor captured itself** (a paste, or the
  "show it in the message" answer to a dropped image) has no staged file to hand a handle for, so
  its bytes ride in the document as a base64 `data:` URI and Rust decodes them on submit. Gate 13
  holds that shape to an inline `data:image/…` and nothing else, so this cannot become a way to put
  arbitrary bytes in a message.

### Layer 3: Native WebView host gates

Every platform implements these gates for the composer WebView.

**Where the composer is mounted is not a gate.** macOS and Windows render it *inline in the reading
pane* (it replaces the reading view in the detail column); iPhone, iPad, and Android host it
full-screen/modal. That is a layout choice, and it moves none of the rules below: the composer
WebView is configured identically wherever it is mounted, and the gates travel with the view, not
with the window that held it. Two consequences worth stating, because they are easy to lose in a
port:

- The composer WebView is still a **separate** WebView from the reading view's (gate 1). Hosting
  them in the same slot does not merge them: the desktop clients tear the composer's editor down on
  Send/Cancel rather than reusing it across drafts, and unload the reading body while the composer
  has the column, so no message document sits loaded (or remote-content-enabled) behind a composer
  the user cannot see it through.
- Draft body text stays unlogged (gate 8) whichever host it is in. The "has the user written
  anything?" check behind the **discard prompt** compares the editor document against the seed
  it opened with **inside the client** and reports a single boolean; it never logs, stores, or ships
  the document. The prompt itself is not a security gate but a data-loss one, and what makes it
  *reachable* differs per host: on macOS, Windows and Linux the composer is an inline pane, so a
  click on another message could drop the draft; on **Android** the composer is full-screen, but the
  system **back button and back gesture** could (an edge swipe being easier to hit by accident than
  any click). iPhone and iPad have neither, which is why they alone still short-circuit it. Wherever
  it is raised the rule is identical: header fields compared against what the composer *opened*
  with (a pre-filled reply is not a draft), body compared against the seed captured after the quote
  and signature were injected and **before** the caret was moved into it.

1. **JavaScript enabled only for the local composer document.** It is never reused for untrusted mail
   rendering.
2. **No general host bridge.** Expose only explicit commands: get/set document JSON, pick file, commit
   blob handle, render/validate via Rust, and report editor state. The one channel from the editor
   to its host, `composerHost`, carries only the requests `mailcal_composer::HostRequestKind`
   names (today `link`, the link dialog of Gate 16; `history`, a notice of whether the body's
   undo history has a step to take back and one to put back, which nothing answers and which
   carries no content ([`undo.md`](undo.md), rule 3); framed mode's `caret` and `scroll`,
   notices of the caret's position and how far the message is scrolled in whole pixels, which
   carry no content either ([`composer-layout.md`](composer-layout.md), rules 2 and 6); and
   `reply_draft`, a notice of whether the text above the signature and the quote is empty, a
   drafted reply untouched or written, whether the draft is in, and which of its gaps are left by
   their place in its list, which carries no content and which a client hands to the core unread,
   through `composer_reply_draft_report` ([`ai.md`](ai.md), rules 21 to 23); `colours`, the
   colour values, style attributes and style sheets of the message, answered by the core through
   `composer_colours_answer_script` with the value each is shown as and nothing else, which a
   client runs unread; and `background`, the page the toolbar's sun or moon asked for, which a
   client hands to `composer_background_choice` ([`reading-dark-mode.md`](reading-dark-mode.md),
   rules 10 to 14)). A colours request may weigh up to `MAX_COLOURS_REQUEST_LEN`, since a
   forwarded newsletter's sheets alone pass the general limit; every other request keeps it. The
   answer is written into the editor's own stylesheet only when it is a colour, and into the
   message only where the value as written stood. The core parses every message
   (`parse_composer_host_request`) and refuses anything outside that vocabulary, an unknown field
   included, before a client acts on it, and the host answers through the script the core builds.
   A host turns the channel on only where it answers (`setComposerHostRequests`); everywhere else
   the editor asks for nothing and draws its own UI. A new request is a variant there, a handler
   in every host that announces it, and a row in the matrix below. The commands a host gives the
   editor are one table, `EditorCommands` (`clients/composer/src/wire.ts`), installed on both of
   its transports: the `window` functions a native host runs as script, and the port a web page
   connects (Layer 4). A command exists on both or on neither.
3. **No network egress.** Block `http(s)` and protocol-relative sub-resources. The composer cannot
   fetch remote images, fonts, CSS, scripts, or uploads directly.
4. **All top-level navigation blocked.** Link clicks and attempted redirects are cancelled.
5. **No new windows / popups.**
6. **No arbitrary file/content access from web code.** File picking is native; web code receives only
   the resulting attachment id/blob handle/metadata.
7. **Pasted HTML is sanitised before insertion.** The client/editor strips scripts, event handlers,
   frames, forms, remote resources, and unsupported CSS; Rust validation is the final authority.
   The shared bundle (`paste.ts`) never inserts the clipboard's markup: it parses it into an inert
   document, reads text and a closed set of marks out of it, and builds new markup in the editor's
   own shapes. What survives is what the schema holds: paragraphs, line breaks, bold, italic,
   underline, links (only the schemes Gate 16 allows), lists, tables and inline pictures. Bold,
   italic and underline are read from a style sheet's class rules as well as from tags and inline
   styles, because Excel marks every cell that way; the sheet is parsed into a stylesheet that is
   never applied, and nothing else in it is read. Fonts, sizes and colours from outside are dropped,
   because a word processor stamps one on every run and a page in dark mode stamps a light one; the
   editor's own `data-*` colour, highlight and size stamps survive, so text moved within a draft
   keeps them. A paste that asks for plain text carries no HTML and stays plain, so every platform
   must offer one: WebKitGTK binds nothing to Ctrl+Shift+V, so the Linux host gives that chord
   WebKit's `PasteAsPlainText` command itself.
   - **Word's lists are lists** (`paste_word.ts`). Word, and Outlook, which edits mail with Word,
     write a list as paragraphs that name their list and level in their style (`mso-list`) and draw
     the bullet or number as text; those paragraphs become nested `<ul>`/`<ol>`, ordered when the
     marker numbers its item, and the marker itself is dropped. A list is the one Word names
     (`l0 … lfo1`): two of Word's lists side by side stay two, and a list a paragraph interrupted
     carries on from the number its marker shows (`<ol start>`, the document's `List.start`), so
     what the sender numbered 3 is still 3. A heading Word numbers is not a list item. A host that
     reads the clipboard's HTML itself decodes it through the core (`composer_clipboard_html`),
     because apps write it as UTF-8, as UTF-16 or in whatever their `<meta>` names; decoded as
     UTF-8 regardless, Word's "·" comes out as U+FFFD. ⚠️ Two WebKits rewrite HTML from another
     app before the page sees it, and neither rewrite keeps `mso-list`: iOS rebuilds it through an
     attributed string, and WebKitGTK re-serialises it with computed styles. So on iPhone, iPad and
     Linux the host reads the clipboard's HTML itself on Paste (⌘V, Ctrl+V and the menu's Paste)
     and hands it to the bundle's `pasteComposerHtml` as written; WebKit's own paste runs only when
     there is no HTML or the bundle kept nothing of it, which is when a picture beside it is what
     was meant (Gate 13).
   - **A merged table cell keeps every other cell in its column**, whether it spans columns
     (`colspan`, padded after it) or rows (`rowspan`, an empty cell in each row it reaches), so a
     pasted table is a rectangle with nothing shifted, which is also what Rust requires of one.
   - **A picture the markup carries inline is kept; one it names by URL is not.** A `data:` picture
     of a format Gate 13 allows, within its cap, is what a picture copied from inside a draft looks
     like on the clipboard, and it becomes a new inline attachment of this draft (an attachment id
     the markup carries is never reused). A picture named by URL, on the web or on disk (Word names
     its pictures `file:///…/clip_image001.png`), is dropped: the composer fetches nothing (Gate 3)
     and reads no file the user did not pick (Gate 6). A picture copied on its own is a file on the
     clipboard and pastes inline (Gate 13).
   - **A keyboard's clipboard strip types, it does not paste.** An Android keyboard offering recent
     clips (Samsung Keyboard, measured) commits the clip through the input method as text, so the
     page sees no paste event and no HTML, and nothing in the app can tell that typing from any
     other. Formatting arrives through a paste: the WebView's own Paste from a long press, or a
     hardware keyboard's Ctrl+V.
8. **Draft body text is sensitive.** Do not log editor JSON, rendered HTML, plain text, or pasted
   content. Logs may include lengths, counts, ids, and validation error categories.
9. **External dispatches stay gated.** If a future feature fetches a remote image, uploads to a cloud
   attachment provider, or calls AI drafting, it passes the `JurisdictionGate` before data leaves.
10. **Raw-HTML body blocks are sanitised in the core: quoted originals *and* signatures.** Two blocks
    carry HTML the composer emits verbatim rather than building from nodes, and both are hostile input
    the editor round-trips:
    - A reply/forward may embed the original message's HTML as a quoted block (`mailcal-composer`'s
      `Block::Quote`). It is sanitised when the core seeds the quote **and re-sanitised on submit**.
    - A message may carry the sender's signature as a `Block::Signature`. It is sanitised **when the
      core stores it** (a client assigns it into the editor with `innerHTML`, and `signatures.toml` is
      a plain file anything with disk access can edit) **and re-sanitised on submit**.

    `rich_draft` runs the reading-view sanitiser's allowlist over every quote body and every signature
    body before the document is rendered into the outgoing message, a draft's save included. The
    editor is never trusted to keep either inert. The reading view's linkifying is left out: it adds
    links rather than removing anything, and adding them on every save would make a region the user
    never touched differ from the copy it replaces. Because this runs in the shared use-case layer, it holds on every platform regardless of
    what a client's editor emits, so the gate cannot be missed by a new client. See
    [`signatures.md`](signatures.md).

    Settings → Automatic replies hosts the same bundle as the signature editor does, for a reply's
    message: the core sanitises the reply's HTML, media taken out
    (`engine_api::sanitize_inert_without_media`), before an editor is given it (a server holds it,
    and anything can write it there) and what the editor sends back before it is kept or written
    ([`automatic-replies.md`](automatic-replies.md) rule 8). That editor takes no pictures: its
    host calls `setComposerPicturesAllowed(false)`, after which a pasted picture is dropped (inside
    pasted markup, or on its own, which gives way to the clipboard's text) and the bundle's picture
    seams (`insertComposerImage`, `addComposerInlineImage`, `insertSignatureImage`) do nothing.
    Pictures are allowed until a host says otherwise.
11. **The quote seed's `initial_text` is text, never markup.** `setComposerQuote` accepts an optional
    `initial_text` that pre-fills the lead paragraph above the quote (the showcase/screenshot mode is
    its only caller; see `docs/debugging.md`). The editor assigns it via `textContent`, so it is never
    parsed as HTML and opens no injection path the empty lead paragraph didn't already have. A client
    may pass only plain text here; anything richer must go through the sanitised quote body (Gate 10).
12. **A `mailto:` link pre-fills a composer; it never composes one.** The OS hands a client an opaque
    URI that came from a web page, a document, or any other app: hostile input by definition. It is
    decoded **in the shared core** (`mailcal_composer::mailto`, over the FFI as `parse_mailto_uri`), so
    every platform inherits one implementation of these rules rather than re-deriving them:
    - **Only `to`, `cc`, `bcc`, `subject`, and `body` are honoured.** RFC 6068 §6.1 warns that a URI may
      name *any* header; everything else is dropped silently. `from` is the one that matters most
      (a link must never dictate who a message appears to come from), followed by `reply-to` (redirects the
      answer), the threading headers (grafts the message onto someone else's conversation), and
      `content-type` (decides how the body is interpreted).
    - **Nothing is ever sent.** The result only pre-fills an editable composer that the user must still
      send themselves. There is no `mailto:` code path that puts mail on the wire, and no client may add
      one.
    - **A pre-filled `Cc`/`Bcc` must be visible.** `bcc` *is* one of the honoured fields, so a link can
      add a recipient, and every client collapses the Cc/Bcc row by default. Any client that pre-fills
      either opens that row, because a recipient the user cannot see is one they cannot remove. The rule
      is not the mail link's alone: a reply-all fills `Cc` and an assistant's draft may fill either, so
      each client decides it once, from the seeded strings, in a pure function its own suite drives
      (`RecipientTokens.RevealsCcBcc`, `revealsCcBcc`, `reveals_cc_bcc`).
    - **Header injection is closed at the parse.** The query is split into fields *before*
      percent-decoding (so an encoded `&` cannot introduce a `bcc` the user never saw), control
      characters are stripped from the subject, and an address containing CR/LF/angle brackets/quotes is
      discarded rather than repaired.
    - **The body is seeded as text.** It reaches the editor through `setPlainText`, which assigns one
      paragraph per line via `textContent`: the Gate 11 rule, applied to the other seeding path.
    - **The URI is never logged.** It is message content end to end (recipients, subject, body), so a
      client records only that a mail link arrived (Gate 8 again, and `docs/logging.md`).
13. **A picture may enter the body; a file may not enter it by itself.** Two things now put content
    into a draft besides typing: a **paste** of an image, and a **drop** of files onto the composer.
    They are answered differently, and deliberately.

    - **Paste** is handled entirely in the shared bundle. An image on the clipboard becomes an
      inline image at the caret, carrying its bytes in the document as a base64 `data:image/…` URI
      (`mailcal_composer::DraftAttachment::data_url`); the core decodes it into the `cid:`
      `multipart/related` part the sent body points at, the same destination a signature's logo
      reaches. Formatted text is mapped onto the schema (Gate 7). One implementation, so a pasted
      screenshot behaves identically on all four hosts.

      **Formatted text beats a picture beside it.** A spreadsheet, a word processor or a
      presentation puts a rendering of the selection on the clipboard next to its HTML (ONLYOFFICE
      offers a PNG of the copied cells), so a picture offered with HTML that holds text is a
      picture *of* that text, and the HTML is what is pasted. So is HTML that carries a picture
      inline (Gate 7), which is that picture already. A browser's Copy Image offers HTML too, but
      only an `<img>` naming the picture by URL, which keeps nothing, so the clipboard's picture
      arrives there (`pasteContent`).

      ⚠️ **Except where the WebView tells the page nothing.** WebKitGTK's paste `DataTransfer`
      answers `getData` for the text flavours and nothing else: `types`, `items` and `files` are
      empty whatever is on the clipboard, and `getData("image/png")` is the empty string. The
      bundle therefore cannot see a picture there, and the page cannot recover one afterwards
      either, because letting WebKit's own paste run yields `<img src="blob:…">` and this
      document's `connect-src 'none'` blocks `fetch` and `XMLHttpRequest` on that blob. So on
      **Linux only** the host reads the clipboard itself and feeds the picture to the same
      `insertComposerImage` seam a dropped one arrives by, its bytes sniffed by the core's
      `composer_image_data_url_from_bytes`: the byte-shaped twin of the call a dropped file makes,
      same cap, same closed raster set, because a picture with no path on it is not a picture with
      fewer rules. It takes a paste only when the clipboard holds a picture, files or HTML, so plain
      text is still the page's, and so is the plain-text paste Ctrl+Shift+V asks for (Gate 7). HTML
      is handed to the bundle's `pasteComposerHtml` first, which applies the rule above and answers
      whether it pasted anything; the picture beside it is read only when it did not. A host whose WebView *does* deliver files must not do
      this: it would paste the picture twice.

      **A clipboard carries a picture two ways, and both are ordinary.** A screenshot tool or a
      browser's Copy Image puts the *pixels* there. A file manager's Copy puts a *reference to the
      file* instead, as `text/uri-list` and the desktop portal's own transfer types, with no
      `image/*` among them at all. Both must work, and the second is read as the same `GdkFileList`
      a drop carries, so the portal's types are GDK's problem rather than a second parser here.

      ⚠️ **A pasted picture goes straight into the message; a dropped one is asked about.** The two
      gestures differ in what they have already said. A drop lands on the composer as a whole, so
      *show it* and *attach it* are both live and the client asks. A paste lands at the **caret**:
      the user put the caret in the message and asked for the picture there, and a question at that
      point argues with what they just did. Anything that is not a picture is attached either way.

      **The Settings signature editor is the same bundle, so it meets the same gap and gets the
      same answer**, through `insertSignatureImage` rather than the composer's manifest. What it
      does **not** share is the rule: a signature's picture is capped far lower
      ([`signatures.md`](signatures.md)), because it rides in every message the account sends. So
      the host reads the clipboard once, in one place, and hands each editor the **bytes**; the rule
      that turns those into something insertable is the editor's own. There is no attachment list
      behind a signature, so a file it cannot take is refused in words rather than attached.
    - **Drop is refused by the page and handled by the host.** The editor cancels `dragover`/`drop`,
      because web code only ever receives a `File` with no path: it could neither hand the bytes to
      Rust for a streamed send nor put a removable row in the client's attachment list. The host
      resolves the drop to a real path and files it as a regular attachment, exactly as its native
      picker does. A dropped **picture** is the one case with two sensible answers, so the client
      asks: *show it in the message* (which reads the file through the core and hands it to the
      editor as a captured picture, the paste path again) or *send it as a file* (the ordinary
      attachment path). A picture the core cannot read as one is attached rather than dropped.
    - **The in-document form is narrow, and Rust holds it.** `data_url` is accepted only on an
      **inline** attachment and only as a base64 `data:` URI of the same closed raster set a
      dropped file is sniffed against (PNG, JPEG, GIF, WebP; **never SVG**, which is
      script-capable); a document naming both a blob handle and a `data:` URI, or neither, is
      rejected. The bundle refuses the same set on the clipboard, where nothing can sniff bytes, so
      a paste and a drop admit exactly the same formats. Host-read pictures go through
      `composer_image_data_url`, which **sniffs the bytes** (PNG/JPEG/GIF/WebP by magic number,
      never the file name, never SVG) and holds one size cap for every client. So a document can
      never smuggle arbitrary bytes past the host, and a mislabelled file cannot become the part an
      `<img>` points at.
    - **The manifest is pruned to what the body references.** `composerDocument()` emits only the
      inline attachments the blocks actually name, so a picture the user pasted and then deleted,
      or one that ended up inside a quoted original (which travels as HTML, not as document nodes),
      cannot leave a dangling part that fails the send.
    - **A picture in the body is resized by dragging a corner, in the shared bundle.** One
      implementation, so the gesture is the same with a mouse, a trackpad, a pen and a finger:
      Pointer Events are what every host's WebView reports for all four, and a host that added a
      touch path of its own would be a second answer to a question already settled here. The grips
      are drawn from **outside** the editor element, because `composerDocument()` and
      `signatureBody()` read the editor's own tree and chrome inside it would be sent as part of
      the message. What travels is a **width**, clamped to what the picture's own column can show,
      so the composer never carries a size it is not displaying; the height follows the ratio. A
      picture inside a quoted original or a signature is resizable too (both are editable, and
      `width`/`height` survive the sanitiser), and its own `height` is scaled with the width rather
      than left to squash it in the reader's client.

14. **The composer's right-click menu is the editing actions and nothing else.** Every host's
    WebView ships a default menu built for browsing, and the composer must not offer what is on it:
    opening a link (navigation is blocked, so the item would silently do nothing), downloading one,
    reloading the document, and the web inspector. Each host therefore **filters its own menu** down
    to the editing actions: **Cut, Copy, Paste**, **Copy link** when the click landed on one,
    **Select All** where the platform's own menu carries it (Windows and Linux; macOS and the iOS
    edit menu do not), and **Undo and Redo** where the platform's own text fields carry them in
    this menu (Windows; [`undo.md`](undo.md) rule 2).

    Filtering rather than drawing our own is deliberate: each surviving item keeps the platform's
    label, keyboard equivalent and behaviour, so it is already in the user's language and does what
    that platform's users expect. The bundle draws no menu of its own, and a page-level menu could
    not reach the clipboard anyway.

    ⚠️ **Undo and Redo are the host's, on Windows only.** WebView2's own items read the engine's
    undo stack, which the editor never uses ([`undo.md`](undo.md) rule 3): its Redo is never
    enabled and its Undo is enabled with nothing to take back. Each is replaced in its own place by
    an item under the stock item's label, enabled from `composerHistorySteps()` and running
    `stepComposerHistory`, so it reaches the same history as the chords. A custom item cannot carry
    WebView2's shortcut text, so these two show none.

    ⚠️ **One item is not the platform's, on Linux only: Paste.** Gate 13 has the host read the
    clipboard there, which means knowing the user chose Paste, and the stock item cannot say so:
    its action is a `WebKitContextMenuGAction`, neither a `GSimpleAction` nor the carrier of an
    `activate` signal, so nothing can be connected to it. Reusing its label is no way out either,
    since `webkit_context_menu_item_get_title` arrived in WebKitGTK 2.52, far above the client's
    floor. So that one item carries the app's own `action_paste` label, in the app's own language,
    and falls straight back to the stock paste for anything that is not a picture. A unit test
    asserts the stock action is still unobservable, so the day that changes the item goes back to
    being WebKit's. Every other item in the menu is untouched.

    **Copy link is the item that has to be there.** A link inside a quoted original cannot be
    clicked open in the composer, so without it the address is text the user can see and cannot
    use. It never opens anything: the link is copied, and nothing is handed to a browser.

    ⚠️ **The desktop hosts and Android meet that; iPhone and iPad do not yet.** The rule stands as
    written, and those two columns fall short of it rather than being excused from it, which is why
    the row is 🚧 there and the shortfall is under "Known gaps".

15. **A share pre-fills a composer with files the core has named and typed.** Another application
    hands us files and text and asks for a mail client; both are hostile input, chosen by that app
    rather than by us or by the user. The decode is **in the shared core**
    (`mailcal_composer::share`, over the FFI as `prefill_from_share`), and the product half of the
    contract, which OS entry point each client registers and how it asks to become the default mail
    app, is [`os-integration.md`](os-integration.md). The security half:
    - **Attachments never come from a URI.** `mailto:?attach=` is not RFC 6068 and is never
      honoured: a handler cannot tell a URI that came from `xdg-email` from one that came from a web
      page, so honouring it would let a page attach any local file it can name. Files reach a
      composer only from a channel that is itself a user action (a share sheet, an "Open With", an
      explicit `--attach`).
    - **A share may not address a message.** It can suggest a subject and body text and nothing
      else. The only route to `To`/`Cc`/`Bcc` is shared *text* that is itself a mail link, decoded
      by Gate 12's allowlist, so there is no second parser with its own idea of what a link may say.
    - **Names and media types are normalised in the core**, by the same
      `mailcal_composer::{safe_file_name, safe_media_type}` the composer's own file picker uses. A
      name keeps only its final path component, loses control characters (a CR or LF would end the
      `Content-Disposition` line) and bidirectional overrides (`holiday<U+202E>gpj.exe` renders as
      `holidayexe.jpg`), and is capped through its stem so the extension survives. A declared media
      type is used only when well formed; `*/*` is not one.
    - **Bytes are staged by the host and read by Rust.** A client holding an OS handle copies it
      into its own private storage and passes a path; the core reads it at submit
      (`submit_composition`), so file content still does not cross FFI, exactly as for a
      picked file.
    - **Nothing is ever sent**, and nothing is dropped silently: a file the core refuses comes back
      with a reason, because one the user watched disappear from a share sheet is one they will
      assume was attached.
    - **Neither the files nor the text is logged.** Names are the user's own; counts only (Gate 8).
16. **A link in the body points only where a link in a read message may.** A run's `link` is one
    of `engine_html::link::LINK_SCHEMES` (`http`, `https`, `mailto`, `tel`), the list the reading
    view's sanitiser and `should_open_external_link` use, so nothing can be sent that our own
    reader would refuse to open. It is made in the shared bundle and nowhere else:
    - **The link editor** (the toolbar's Link button, or Ctrl/Cmd+K) takes the words and the
      address in a dialog the host draws over its window, asked for through Gate 2's channel. A
      panel inside the WebView is bounded by the WebView's own frame, which a small window shrinks
      until the panel cannot be used. An address without a scheme becomes `https://`, an email
      address `mailto:`, and any other scheme is refused in the field: the rule is
      `mailcal_composer::link_address`, which each dialog asks as the user types, so Apply is
      enabled exactly when the link can be made. A `tel:` address is kept as typed less its spaces,
      which a written number has and a `tel:` URI may not (RFC 3966 §5.1.1); it is the one way a
      message dials a number, and a bare number is refused rather than completed into one: a guess
      that is wrong dials a stranger. A host that draws no dialog leaves the bundle's
      own popover to ask, under the same rule. The selection is saved before anything takes focus
      and restored before anything is applied.
    - **An address typed into the body** becomes a link when the word ends with Space or Enter:
      only the word ending at the caret, only `http://`, `https://`, `mailto:` or a `www.` host,
      the prefixes the reading view's linkifier recognises, with the sentence's punctuation left
      outside. A `tel:` address typed this way stays text, for the same reason the dialog never
      completes one.
    - **Rust holds it on submit.** `LinkUrl` re-checks every target (scheme, a `tel:` number by
      [`rendering-security.md`](rendering-security.md) gate 4a's rule, no whitespace or control
      character, 2048 bytes at most) and escapes it into the `href`. A target it refuses is
      dropped and the words are sent as text, the same leniency a colour gets. The plain-text part
      carries a link as `words <address>`, written once when the words are the address.
    - **The composer never opens a link.** Gate 4 is unchanged: a click in the editor places the
      caret, and a link is edited through the link editor or copied through the menu (Gate 14).
17. **A reopened message's HTML reaches the editor sanitised, and the editor keeps only its schema.**
    A draft resumed from Drafts, or a message moved back out of the Outbox, opens through
    `setComposerBody` with the message's own HTML ([`drafts.md`](drafts.md)). That HTML is mail the
    server handed back, so it is hostile input like any other:
    - **The core sanitises it before any host sees it** (`ComposeOpening::body_html`), with the
      reading view's allowlist, which keeps the markup another client's draft is read by and that
      can neither load nor run anything: `<font>` with its `color`, `face` and `size`, `type` on a
      `<blockquote>`, and `name` on an `<a>` (`read_regions.ts`, [`drafts.md`](drafts.md)). It
      turns each `cid:` picture into the `data:` URI of its part,
      noting the part's `Content-ID` beside it as `data-cid` for the editor to keep. A host passes it
      on as data: one JSON string the editor parses, never spliced into a script.
    - **The editor parses it into a document of its own with no window** (`DOMParser`), so nothing
      in it runs, loads or lays out, and none of it is attached to the editor. Only the blocks read
      off it are, rebuilt node by node from the schema (`blocks_dom.ts`): what the editor shows is
      what the document holds, which is what Rust validates and sends. A picture survives only as
      an inline `data:image/…` of a showable type (Gate 13's rule); one on the web is dropped.
    - **The two raw-HTML regions stay what they always were.** A quoted original and a signature
      keep their markup, and both are re-sanitised on submit (Gate 10).

### Layer 4: Framed by a web page

A web page shows the same `editor.html` in an `<iframe>` and drives it through
`clients/composer/dist/composer-host.js` (`ComposerFrame`), built from the same commit and checked
by `bun run check` like the editor. Each gate holds there as follows; a page that cannot meet one
does not ship the composer.

1. **The frame is sandboxed with `allow-scripts` alone** (Gates 1, 4, 5 and 6). Without
   `allow-same-origin` the editor runs in an opaque origin: it reads none of the page's cookies
   or storage and calls none of its endpoints, and the page cannot reach into it. Without
   `allow-top-navigation`, `allow-popups` and `allow-forms` it navigates nothing and opens
   nothing, whatever the editor's own guards do. The page shows no message body in the same
   frame. `ComposerFrame.connect` refuses a frame sandboxed any other way.
2. **One port at a time** (Gate 2). Window messages carry the handshake alone (`ready`, `probe`,
   `connect`) and no content. The editor takes a port only from its parent and only in a
   `connect` naming its own document, and a later one replaces it; it ignores every other window.
   The page hears only its frame's window, which is the editor only while the frame holds it: the
   page sets the frame's address and nothing else does (item 1). On the port the page calls
   `EditorCommands`, and the editor sends back the same `composerHost` JSON a native host
   receives. The page hands that to the core's parser unread and answers through
   `answerComposerRequest` with what the core builds, as a native host runs the script it builds.
   A page that has no core to parse with announces no requests, and the editor draws its own UI.
3. **The editor document is served with its own policy** (Gate 3). The editor accepts any
   parent, and a `<meta>` policy cannot say who may frame a document, so this is the server's to
   hold. The response carries a `Content-Security-Policy` header at least as strict as the
   document's own `<meta>` (`default-src 'none'`, `connect-src 'none'`, scripts and styles only
   inline), plus `frame-ancestors` naming the page's origin, so no other site can frame it, and
   `sandbox allow-scripts`, so the document is sandboxed however it is opened. The page's own
   policy allows the frame by `frame-src`.
4. **Files come from the page** (Gate 6). A dropped file is refused inside the frame as on every
   host; the page stages a file the user picked and hands its handle to `addComposerAttachment`.
5. **The scheme is named in the URL's fragment** (`editor.html#scheme=dark`), since a page
   cannot run script in the frame before it paints, and by `setComposerScheme` afterwards.
6. **A frame loaded again is connected afresh** and holds nothing; calls in flight are refused,
   and the page seeds it again (`onReconnect`).

## Per-platform implementation matrix

Every row is mandatory on every column. A new platform may not ship the rich composer until every
cell is filled.

The "editor chrome localised" row is the one whose failure is invisible: the bundle ships English
defaults, so a host that sends nothing, sends a key the bundle does not know, or omits one it does,
just shows English for that control. `cargo xtask check-composer-labels` holds it: every client
must send exactly the keys `Labels` declares (`clients/composer/src/wire.ts`), and must actually
call the hook. Add a toolbar control and the label goes in all four clients in the same change.

| Gate | Apple · `WKWebView` | Android · `WebView` | Windows · `WebView2` | Linux · `WebKitGTK` |
|---|---|---|---|---|
| Host (layout only, not a gate) | macOS: inline in the detail column, in place of the reading pane. iPhone: full-screen cover; iPad: page sheet | full-screen composer screen | inline in the reading-pane slot, behind the list\|reading splitter | inline in the detail column, in place of the reading pane |
| Editor torn down per draft | SwiftUI drops the composer view (and its `WKWebView`) when `compose` clears | composer screen is popped | `ComposerView` is built per request and its `WebView2` closed on Send/Cancel | `ComposerPane` builds a fresh `SecureWebView` per request and removes it on Send/Cancel |
| Reading body not left loaded behind the composer | the reading view is out of the view tree while composing | composer is a separate screen | `ReadingView.SuspendBody()` unloads the message document; it re-renders on return | `ReadingPane::suspend` replaces the message with an empty filtered document; it re-renders on return |
| Local editor assets only | load packaged bundle with an app-owned base URL | load packaged `android_asset` bundle | load packaged app asset / virtual host mapping | shared `clients/composer/dist/editor.html` is compiled with `include_str!` and loaded in memory |
| JS only for composer | separate composer `WKWebView`; never used by reading view | separate composer `WebView`; reading view keeps JS off | separate composer `WebView2`; reading view keeps JS off | separate composer `WebView` has JS on; dedicated reading `WebView` keeps it off |
| Narrow bridge (Gate 2) | one named `WKScriptMessageHandler`, `composerHost` (`ComposerHostChannel`), on the composer's, the signature editor's and the automatic reply editor's views; every message parsed by the core; the only host announcing `history`, which `EditorUndoManager` answers the Edit menu and UIKit's undo from; `colours` and `background` handed to the core unread | one injected object, `composerHost`, with a single `@JavascriptInterface` method (`ComposerHostChannel`) that hands each parsed request to the main thread, and `colours` and `background` to the core unread | no host objects; `WebMessageReceived` is on for the composer, the signature editor and the automatic reply editor, and every message is parsed by the core; the signature editor and the automatic reply editor, which no link dialog can open over, announce only `colours` and `background` (`composer_page_requests_script`) and keep the editor's own link panel; both handed to the core unread | fresh `UserContentManager` with one script-message handler, `composerHost` (`composer_host::install`), and no host objects; every message parsed by the core; `colours` and `background` handed to the core unread |
| No network egress | `WKContentRuleList` blocks remote loads | `shouldInterceptRequest` blocks remote loads | `WebResourceRequested` returns 403 for remote loads | native `UserContentFilter` blocks every `http(s)` request |
| Navigation blocked | navigation delegate cancels every non-initial navigation | `shouldOverrideUrlLoading` returns true | `NavigationStarting` cancels non-initial navigation | `decide-policy` permits only the expected initial `about:blank` load |
| New windows blocked | no popup-opening `WKUIDelegate` path | no popup path; navigation cancelled | `NewWindowRequested.Handled = true` | `create → None`; `NewWindowAction` is ignored |
| No inspector in a release build ([`rendering-security.md`](rendering-security.md) gate 2a) | (as the reading view) | (as the reading view) | `EditorWebView` turns `AreDevToolsEnabled` off outside `DEBUG`; the variables are removed for the whole process | (as the reading view) |
| No arbitrary file/content access | file picking via native panel/picker only; no web file URLs; Rust reads selected paths on submit | `allowFileAccess = false`, `allowContentAccess = false`; native picker stages content to app cache; Rust reads staged paths on submit | no arbitrary file access; native picker only; Rust reads selected paths on submit | file/universal access disabled; native `GtkFileDialog` paths are passed to Rust only on submit |
| Paste/import sanitisation | editor paste rules plus Rust validation; on iPhone/iPad `EditorWebView` reads the clipboard's HTML on Paste and hands it to `pasteComposerHtml` as written, because WebKit would rewrite it (Gate 7) | editor paste rules plus Rust validation | editor paste rules plus Rust validation | shared editor paste rules plus Rust validation; `editor_paste` reads the clipboard's HTML on Ctrl+V and the menu's Paste and hands it to `pasteComposerHtml` as written, because WebKitGTK would rewrite it (Gate 7) |
| Plain-text paste carries no HTML (Gate 7) | Paste and Match Style, WebKit's own | the selection menu's Paste as plain text, Chromium's own | Ctrl+Shift+V, Chromium's own | Ctrl+Shift+V, which WebKitGTK leaves unbound, given `PasteAsPlainText` by the host (`editor_paste`) |
| Pasted picture → inline `cid:`, unless HTML with text or an inline picture is beside it | shared bundle (`pasteContent` + `insertCapturedImage`) | (same: shared bundle) | (same: shared bundle) | shared bundle **plus a host clipboard read**: this WebView hands the page no files at all, so `editor_paste` takes the chord and the context menu's Paste, offers any HTML to `pasteComposerHtml` first, then sniffs the picture's bytes through the core and feeds the same seam a drop does |
| Link editor drawn by the host, over its window (Gate 16) | `LinkDialog` in a sheet: a labelled form on macOS, a medium-height sheet on iPhone/iPad | Material `AlertDialog` inside the composer's own `Dialog` | `ContentDialog` in the composer; the signature editor keeps the bundle's popover (see "Known gaps") | `AdwAlertDialog` with two entry rows |
| Links made in the bundle, target re-checked in Rust (Gate 16) | shared bundle (`links.ts`, `link_menu.ts`) plus `mailcal_composer::LinkUrl` on submit | (same: shared bundle and core) | (same: shared bundle and core) | (same: shared bundle and core) |
| Picture resized by dragging a corner | shared bundle (`installImageResize`), Pointer Events for mouse, trackpad, pen and finger alike | (same: shared bundle) | (same: shared bundle) | (same: shared bundle) |
| Dropped file → native attachment | `ComposerDropModifier` for the chrome **plus** a drop target on `EditorWebView` for the editor itself, both calling one handler: SwiftUI hit-tests its own tree, so a representable's rectangle is a hole in it and the chrome alone would take drops. `NSDraggingDestination` on macOS; `UIDropInteraction` on iPhone/iPad, which also **stages** each item to a file, a drop there carrying an `NSItemProvider` and never a path | Compose `dragAndDropTarget` + `requestDragAndDropPermissions`, staged to the app cache | `AllowDrop` on the composer grid, `StorageItems` from the data package | `GtkDropTarget` on the composer content, **capture** phase (the WebView installs one of its own) |
| Dropped picture asks show-or-attach | `confirmationDialog` | Material `AlertDialog` | `ContentDialog` (three answers) | `AdwAlertDialog`; a **pasted** picture is not asked about, because a paste is aimed at the caret and has already answered (Gate 13) |
| Right-click menu filtered to the editing actions | macOS: `EditorWebView.willOpenMenu` keeps the four `WKMenuItemIdentifier`s and `validRequestor` answers `nil` to keep Services off (AppKit's AutoFill survives both: see "Known gaps"); iPhone/iPad get the system edit menu, which carries the editing actions but **no link item at all** (see "Known gaps") | selection bar for Cut/Copy/Paste; `installEditorLinkMenu` adds Copy link on a long press | `ContextMenuRequested` keeps `cut`/`copy`/`paste`/`selectAll`/`copyLinkLocation` and replaces `undo`/`redo` with items over the bundle's history (`EditorMenu`) | `connect_context_menu` rebuilds it from the stock `ContextMenuAction`s, **except Paste**, which is the app's own so the host can read a picture off the clipboard (Gate 13) |
| Editor chrome localised | shared catalog via `setComposerLabels` (`ComposerLabels.swift`), in the composer, the signature editor **and** the automatic reply editor | shared catalog via `setComposerLabels` | shared catalog via `setComposerLabels` (`ComposerLabels.cs`), in the composer, the signature editor **and** the automatic reply editor | shared catalog via `setComposerLabels` |
| Rust canonical output | send through `submit_composition`, regular file attachments included; use `render_composer_document_json` for preview when needed | send through `submit_composition`, regular file attachments included; use `render_composer_document_json` for preview when needed | send through `submit_composition`, regular file attachments included; use `render_composer_document_json` for preview when needed | sends through `submit_composition`; selected files are native metadata, never WebKit uploads |
| No body-content logging | lengths/counts only | lengths/counts only | lengths/counts only | no composer body is logged |
| Quoted-original sanitisation | shared core re-sanitises every quote body on submit (`rich_draft`); the host editor is never trusted | (same: shared core) | (same: shared core) | same shared-core `rich_draft` re-sanitisation |
| Signature sanitisation + `data:`→`cid:` | shared core sanitises on store **and** on submit, then rewrites inline `data:` images to `cid:` parts | (same: shared core) | (same: shared core) | (same: shared core) |
| `initial_text` is plain text | host passes only `showcase_reply(locale).text`; the shared editor assigns it as `textContent` | (same: shared editor) | (same: shared editor) | (same: shared editor) |
| `mailto:` link decoded by the core, never the client | `CFBundleURLTypes` scheme `mailto` → the shell's `onOpenURL` → `parseMailtoUri`. No scheme gate is needed: the OAuth redirects are captured inside their own `ASWebAuthenticationSession` and never reach it. **macOS only in practice**: iOS routes a mail link to the *default* mail app alone, which needs an Apple-granted entitlement ([`os-integration.md`](os-integration.md)) | `ACTION_VIEW` + `ACTION_SENDTO` on scheme `mailto` → `parseMailtoUri` (`MailtoLaunch` gates action + scheme so an OAuth redirect is never mistaken for a link) | MSIX `windows.protocol` `mailto` → `ParseMailtoUri` (`MailLink` gates the scheme, for the same reason; the URI reaches the core as `OriginalString`, still percent-encoded) | desktop `MimeType=x-scheme-handler/mailto` + raw GApplication command-line activation → `parse_mailto_uri`; cold and redirected warm activations share one broker path |
| `Cc`/`Bcc` collapsed by default, revealed when pre-filled | `revealsCcBcc(cc:bcc:)` seeds `showsCcBcc`; held by `RecipientTokenTests`, and on a mail link's own shape by `MailLinkTests` | `revealsCcBcc(cc, bcc)` opens the row; held by a JVM test | `RecipientTokens.RevealsCcBcc` sets the chevron's `IsChecked`; the rule is held by `Mailcal.Tests` and the collapse itself by a UI test that asks the running window for the fields, plus the mail-link suite that reads the pre-filled pills off it | `reveals_cc_bcc` sets the chevron; held by the crate's GTK test, which reads the row's visibility off the widget |
| Reopened message seeded from sanitised HTML (Gate 17) | `ComposeOpening.bodyHtml` → `RichComposerEditor.openingSeedScript` → the shared editor's `setComposerBody` | `ComposeOpening.bodyHtml` → `composerPageFinishedScripts` → `setComposerBody` | `ComposeOpening.BodyHtml` → `ComposerBodySeed.Script` → `setComposerBody` | `ComposeOpening::body_html` → `body_seed_script` → `setComposerBody` |
| `mailto:` body seeded as text | `initialBody` → the shared editor's `setPlainText`, as `textContent` | `window.setPlainText` (shared editor) assigns one paragraph per line via `textContent` | (same: shared editor, the same call the assistant-draft path uses) | (same: shared editor; the body is JSON-encoded data, never script) |
| Shared files named and typed by the core (Gate 15) | a Share Extension (`com.apple.share-services`) stages the shared bytes into a drop box and asks for the app, which calls `prefillFromShare`; the extension holds no core and never sends, and the box is an App Group container where a profile grants one and a narrowly granted directory under the user's home otherwise | `ACTION_SEND` / `ACTION_SEND_MULTIPLE` on `*/*` → `prefillFromShare`; `ShareLaunch` gates the action, the bytes are copied out of the sender's provider into app cache first | MSIX `windows.shareTarget` (any file type, plus Text and WebLink) → `PrefillFromShare`; the shared bytes are staged out of the `ShareOperation` before it reports complete, since its access ends there | desktop `MimeType=` + `%U` and `--attach` → `prefill_from_share`; the composer opens holding the share's files on top of `ComposeOpening::attachments` |
| A forward's own files, staged by the core | `openComposer` (a `Forward` origin) into the app's temporary directory, seeded through `ComposeOpening.attachments` | (same call) into the app cache, seeded through `ComposeOpening.attachments` | (same call) into the temp directory, seeded through `ComposeOpening.Attachments` | (same call) into the app cache (owner-only), seeded through `ComposeOpening::attachments` |

## Known gaps / follow-ups

- **Windows' signature editor uses the bundle's link popover, not a dialog.** It sits
  in a page of the Settings window, where questions are asked in place, so a link dialog there
  could only be drawn inline. It leaves `HostRequested` unset, which keeps web
  messages off; the popover is pinned inside the editor's frame, which a very short editor can
  still clip.

- **The single-scroll editor chrome is Android-only.** `useNativeComposerChrome`
  switches the bundle to page-scroll with the address header scrolling away (a drag on the header
  scrolls the page too) and the toolbar pinned to the bottom as one row that scrolls sideways,
  drawn only while the message has focus. It is designed for a phone, where the keyboard takes half
  the screen. A resizable
  desktop window has room to keep the header pinned, so macOS, Windows and Linux deliberately keep
  the flex/inner-scroll layout. Revisit only if a desktop composer starts feeling cramped; porting
  it is host work (a header overlay synced to the WebView scroll), not a bundle change.
- **A pasted picture over the bundle's cap is dropped silently.** The editor carries a captured
  picture at up to 20 MB, because base64 inflates it by a third and the whole document crosses the
  FFI as one string; over that, the paste does nothing and there is nowhere in the editor chrome to
  say so. A file that large is still attachable, which is the answer for one that big. The dropped
  path has somewhere to report it and does, through the client's own prepare-error line.
- **A picture pasted inside the quoted original ships as a `data:` URI, not a `cid:` part.** A
  quote travels as raw HTML rather than as document nodes, so its `<img>` is never emitted as an
  inline image and its manifest entry is pruned (which is what keeps the send working). The bytes
  then stay in the body, and the readers that refuse `data:` images show a gap. Pasting into the
  message itself, which is where a reply is written, is unaffected.
- **macOS keeps AppKit's AutoFill item in the composer's right-click menu.** The filter removes
  everything WebKit builds, and `validRequestor` answers `nil` so Services is gone, but AutoFill
  (Contact, Passwords, Credit Card) is drawn by AppKit while the menu is displayed and is in no
  `NSMenu.items` array to remove: filtering at `willOpenMenu`, on the next run-loop turn, and in
  `eventTracking` mode all leave it untouched. So the menu is the editing actions plus that one
  submenu, and gate 14's "and nothing else" is not literally true on this host. What it offers is
  typing a stored credential into a message body, which is a footgun rather than a way out of the
  gates: it inserts into the document the same sanitiser and validator still see on submit, and
  reaches no network. Removing it looks like private WebKit or AppKit API, which is why it stands.
- **A link's address cannot be copied in the composer on iPhone or iPad.** The body is
  `contenteditable`, and WebKit treats a long press on a link in editable content as placing the
  caret: what comes up is the ordinary text menu (Paste, Select, Select All, AutoFill, Format) with
  no link item on it, and there is no link menu anywhere to filter or extend. So the address of a
  link inside a quoted original is unreachable on those hosts, which is the situation gate 14 exists
  to prevent: navigation is blocked, so it cannot be opened either.

  Closing it is not a filter change. It needs the page asked what the caret is on, so a query in the
  shared bundle and a **new request** on Gate 2's channel, which widens the vocabulary that gate
  keeps closed and is worth its own review rather than an addition here. Observed on both hosts, which agree item for
  item, as the cause predicts: this is WebKit's behaviour for editable content, not a device's.
- **A dropped picture is read on the main thread everywhere except Android.** Android stages and
  reads off it; Apple, Windows and Linux read inline from the dialog's answer, which is a stall of
  tens of milliseconds for a file within the cap and has not been worth a thread yet.
- **A picture inside a link is sent without it.** The document gives a picture no link, so a
  picture selected along with words and linked sends the words as the link and the picture alone.
- **A pasted address becomes a link only when a space or Enter follows it.** Pasting over a
  selection does not turn the selection into a link, as some mail clients do.
- **Colour cannot be cleared from a partial selection.** "Automatic" / "No highlight" clears the mark
  from every element the selection touches, so selecting half a coloured run clears all of it.
  Removing a mark from part of a run means splitting it, which is what `execCommand` exists to do and
  which has no command for *removing* one mark.

- **iOS/iPadOS composer newly ported (Apple multiplatform migration).** It hosts the **same**
  hardened editor `WKWebView` as macOS (JS for the composer only, navigation + new windows blocked, Rust
  canonical output via `submit_composition`, no body-content logging); only native file picking differs:
  `UIDocumentPicker` in place of `NSOpenPanel`. **Build-green and real-account verified on the
  iPhone/iPad simulators;** background delivery remains the coordinated iOS/Android follow-up before
  iOS/iPadOS ship to users.
- Apple, Android, and Windows host the shared local editor bundle for new message, **reply, and
  forward** body formatting; all three open the **same** hardened editor host (no new surface) and
  send with `submit_composition`; the Rust use-case layer derives the reply recipients, the `Re:` and
  `Fwd:` subjects and the threading when the composer opens (`open_composer`).
- **Auto-quoting the original** into the reply/forward body now ships on **all three clients** (the
  reading-view reply/forward seeds a `Block::Quote` with the original's already-sanitised body and
  either an indented one-line attribution or a line-and-header block, chosen by a persisted default
  and, when the user opts into it in Settings, overridable per message via a composer toggle).
  The quote body is sanitised at seed and re-sanitised on submit (Gate 10): the
  re-sanitisation runs in the shared core, so it is enforced identically on Apple, Windows, and
  Android. macOS is runtime-confirmed; iOS/iPadOS, Windows, and Android are code-complete pending a
  runtime smoke test. A quoted original's inline `cid:` images now render: the reading-view body the
  quote seeds from already has its `cid:` references resolved to inline `data:` URIs
  ([`docs/rendering-security.md`](rendering-security.md) Layer 1), and the submit-time re-sanitiser
  (Gate 10) preserves `data:` images. On submit the shared core then turns each quoted `data:` image
  back into a `cid:` reference to a re-attached `multipart/related` part, **preserving the original
  inbound `Content-ID`** (`engine_html::restore_cid_images` + `reattach_quote_cids`, keyed on the engine's
  inbound `InlinePart`s via `Engine::message_inline_parts`). This matches what Outlook/Thunderbird
  emit and what an Outlook reader renders (its reader blocks `data:` images but renders `cid:`), and
  keeping the original ids lets long-thread spam filters reuse a part's known hash instead of
  re-scanning it. The rewrite is shared-core, so it holds identically on Apple, Windows, and Android.
- **Signatures** ([`signatures.md`](signatures.md)) add a second raw-HTML block, `Block::Signature`,
  under Gate 10. It is sanitised **on store as well as on submit**: a client seeds it into the
  editor with `innerHTML`, and the editor page's CSP permits inline handlers, so the library must
  only ever hold inert HTML. On send the core rewrites the signature's inline `data:` images to
  `cid:` `multipart/related` parts with Content-IDs made from their bytes (the quote path preserves
  the sender's original ids instead, since those bytes were already MIME parts). The Settings signature
  editor hosts the **same** bundle with the **same** WebView gates (authoring a signature is
  authoring mail content) and adds three body-only seams (`setSignatureBody` / `signatureBody` /
  `insertSignatureImage`). The composer's seam is `setComposerSignature`, which replaces only **this message's**
  `.allodia-signature` region, the one that is a direct child of the editor, never a quoted
  original's (see `signatures.md`). Both gates are shared-core, so they hold on every platform; the
  authoring surface ships on Apple (macOS + iOS/iPadOS), Android and Windows today (see that doc's
  Known gaps). Android hosts it, and the automatic reply's message, in one window
  (`BodyEditorWindow.kt`) through the same `applyEditorSecuritySettings` + `EditorWebViewClient`
  the composer uses, and Windows through the same `EditorWebViewHost`
  (`Services/EditorWebView.cs`), one definition per client, so the two hosts cannot drift. On
  Windows that was a deliberate refactor: the gates had been inlined in `ComposerView.xaml.cs`, and
  a second host would have meant a second copy of them.
- Native regular-file pickers and byte wiring now ship on Apple, Android, and Windows:
  `submit_composition` validates the document, appends the selected files as regular MIME
  attachments, and reads bytes in Rust from host-selected/staged paths. Inline images now reach the
  body two ways (Gate 13): a paste, handled in the shared bundle, and the "show it in the message"
  answer to a dropped picture. Neither is a *picker*: a toolbar button that browses for a picture
  to insert is still outstanding, and would reuse the same `insertComposerImage` seam.
- **Resizing a picture is a pointer gesture, deliberately: there is no keyboard route and none is
  planned.** The grips are hidden from assistive technology (they are chrome, and the picture's alt
  text is what carries it), so someone working from the keyboard alone inserts a picture and sends
  it at the size it came in. That is where the desktop mail clients people arrive from stand too,
  and a size is never required to send: the picture goes out either way, and the reader's client
  fits it to their own window. Recorded here because it is a real limit rather than an oversight; if
  it is ever answered, the shape is a size in the toolbar or the overflow menu acting on the picture
  at the caret, which is the seam a picture *picker* would need as well.
- **`mailto:` handling ships on macOS, Windows, Android and Linux (Gate 12); iOS/iPadOS is
  registered but gated.** Linux registers
  `MimeType=x-scheme-handler/mailto` in its generated desktop entry and handles both a cold launch
  and a URI forwarded to the existing GApplication instance. A link received before the first
  account is kept through setup; a link arriving over Settings, Calendar or Contacts brings the
  mail composer to the front. Apple registers `CFBundleURLTypes` and takes the link at the
  shell's `onOpenURL`, holding one that arrives before the first account until there is somewhere
  to send it from. That path is live on macOS and inert on iOS/iPadOS, which hands `mailto:` to the
  *default* mail app and nothing else: until Apple grants
  `com.apple.developer.mail-client`, the app cannot be that, so `onOpenURL` never fires there. The
  declaration is the prerequisite, kept so the entitlement is the only thing left to add. Being
  *offered* as a handler is not being chosen as one either: what each platform can do about that is
  [`os-integration.md`](os-integration.md).
- **A link arriving over an open draft is answered differently across the shipped platforms, and Android's
  answer is the one to revisit.** Windows asks: the same "Discard draft? / Keep editing" prompt an
  assistant's draft raises, which is the identical situation: an unprompted request to open a
  prefilled composer. Linux asks through the same guard as message navigation. Android drops the
  link and leaves the draft alone. That divergence is a
  leftover, not a decision: Android's drop was chosen when it had no discard prompt to hang the
  question on, and it has had one since the composer's back-button guard landed. Neither behaviour
  can lose written work, which is why this is a follow-up rather than a defect, but a click that
  silently does nothing is the weaker of the two, so Android should adopt the prompt.
- **Sharing *into* the app (Gate 15) ships on every platform.** `prefill_from_share` decodes a
  share, names and types its files and reports what it refused, with suites in `mailcal-composer`,
  `mailcal-bindings`, the Linux crate, the Android JVM suite, `Mailcal.Tests` and `MailcalKitTests`.
  Only the Apple clients put the refusals on screen, though; the other three count them into the
  log and stop, which [`os-integration.md`](os-integration.md) records under its own known gaps.
- Linux hosts the same editor inline in its detail column for new mail, reply, reply-all,
  and forward, with native attachment picking and the shared Rust submission methods. The
  optional per-message quote-style picker is still outstanding; until then Linux seeds the style
  chosen in Settings → Composing.

## Enforcement

This contract is binding via [`../AGENTS.md`](../AGENTS.md) ("Cross-platform security parity"). When
you add or raise a composer gate:

1. Update this document (the rule **and** the matrix) in the same change.
2. Apply it to **every** existing platform in that change.
3. Log any unavoidable shortfall under "Known gaps" with a clear follow-up.
