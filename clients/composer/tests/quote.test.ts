// The quoted original a reply or forward is seeded with, and what survives the round trip back out
// of the editor as a `Quote` block.

import { describe, expect, test } from "bun:test";

import { documentBlocks } from "../src/document";
import { completeComposerQuoteAttribution, setComposerQuote, setComposerQuoteStyle } from "../src/quote";
import type { Block, QuoteValue } from "../src/types";
import { harness } from "./support";

/// The original in the bug this file exists for: a sender's client wrote the thread in plain text,
/// so every line break, blank line and `>` level is carried by the text itself.
const PLAIN_ORIGINAL = ["Hi Alice,", "", "Thanks for getting back to me.", "", "> Earlier line"].join(
  "\n",
);

function quoteOf(editor: HTMLElement): QuoteValue {
  const blocks: Block[] = documentBlocks(editor);
  const quote = blocks.find((block): block is { Quote: QuoteValue } => "Quote" in block);
  if (!quote) throw new Error("no Quote block");
  return quote.Quote;
}

describe("a plain-text original", () => {
  test("rides out with its line breaks in the markup, not in the editor's stylesheet", () => {
    // The regression: the body used to be one `textContent` assignment whose line breaks were laid
    // out by `.aq-plain { white-space: pre-wrap }`. That rule lives in the editor's own stylesheet
    // and goes nowhere near the recipient, so the message the core rendered collapsed the whole
    // quoted thread onto one line. Whatever holds the breaks has to be in the HTML itself.
    const { editor } = harness("");
    setComposerQuote(editor, { style: "Indented", body_html: "", body_plain: PLAIN_ORIGINAL });

    const { body_html } = quoteOf(editor);
    expect(body_html).toContain("white-space: pre-wrap");
    expect(body_html).toContain("Hi Alice,\n\nThanks for getting back to me.");
  });

  test("is inserted as text, so a `<` in the original cannot become an element", () => {
    const { editor } = harness("");
    setComposerQuote(editor, {
      style: "Indented",
      body_html: "",
      body_plain: "On Sat <sender@remote.test> wrote:\n> <img src=x onerror=alert(1)>",
    });

    expect(editor.querySelector("img")).toBeNull();
    expect(quoteOf(editor).body_html).toContain("&lt;img src=x onerror=alert(1)&gt;");
  });

  test("carries no carriage return out, whatever line endings its MIME part was written in", () => {
    // A stored message's text keeps CRLF. A line split on `\n` alone keeps its `\r`, which the text
    // part then carries as a bare CR, not a line ending.
    const { editor } = harness("");
    setComposerQuote(editor, {
      style: "Indented",
      body_html: "",
      body_plain: "Hi Alice,\r\n\r\nThanks.\r\n",
    });

    const { body_plain, body_html } = quoteOf(editor);
    expect(body_plain).toBe("Hi Alice,\n\nThanks.");
    expect(body_html).not.toContain("\r");
  });

  test("keeps the original in `body_plain` for the outgoing text part", () => {
    const { editor } = harness("");
    setComposerQuote(editor, { style: "Indented", body_html: "", body_plain: PLAIN_ORIGINAL });

    expect(quoteOf(editor).body_plain).toBe(PLAIN_ORIGINAL);
  });
});

describe("an HTML original", () => {
  test("is emitted verbatim, with no plain-text wrapper around it", () => {
    const { editor } = harness("");
    setComposerQuote(editor, {
      style: "Indented",
      body_html: "<p>Already sanitised</p>",
      body_plain: "Already sanitised",
    });

    expect(quoteOf(editor).body_html).toBe("<p>Already sanitised</p>");
  });
});

describe("a reopened quote's attribution", () => {
  test("is completed in the half it does not carry, and the half it carries is left as written", () => {
    const { editor } = harness(
      '<p>reply</p><div class="allodia-quote" data-quote-style="Indented" data-quote-line="Op maandag schreef Bob:" data-quote-headers="[]">' +
        '<div class="aq-attr" contenteditable="false">Op maandag schreef Bob:</div><div class="aq-body"><p>original</p></div></div>',
    );

    completeComposerQuoteAttribution(editor, {
      line: "On Monday, Bob wrote:",
      headers: [{ label: "From", value: "Bob" }],
    });

    const quote = editor.querySelector<HTMLElement>(".allodia-quote")!;
    expect(quote.dataset.quoteLine).toBe("Op maandag schreef Bob:");
    expect(JSON.parse(quote.dataset.quoteHeaders!)).toEqual([{ label: "From", value: "Bob" }]);
    setComposerQuoteStyle(editor, "LineAndHeader");
    expect(quote.querySelector(".aq-attr")!.textContent).toBe("From: Bob");
  });

  test("is not added to another client's quote, which carries neither half", () => {
    const { editor } = harness(
      '<p>On Monday, Bob wrote:</p><div class="allodia-quote" data-quote-style="Indented" data-quote-line="" data-quote-headers="[]">' +
        '<div class="aq-attr" contenteditable="false"></div><div class="aq-body"><p>original</p></div></div>',
    );
    completeComposerQuoteAttribution(editor, {
      line: "On Monday, Bob wrote:",
      headers: [{ label: "From", value: "Bob" }],
    });
    const quote = editor.querySelector<HTMLElement>(".allodia-quote")!;
    expect(quote.dataset.quoteLine).toBe("");
    expect(quote.querySelector(".aq-attr")!.textContent).toBe("");
  });

  test("is not touched in a quote nested inside the quoted original", () => {
    const { editor } = harness(
      '<p>reply</p><div class="aq-holder"><div class="allodia-quote" data-quote-line="" data-quote-headers="[]"></div></div>',
    );
    completeComposerQuoteAttribution(editor, { line: "On Monday, Bob wrote:" });
    expect(editor.querySelector<HTMLElement>(".allodia-quote")!.dataset.quoteLine).toBe("");
  });
});

describe("seeding a quote", () => {
  test("places the caret above the quote without taking focus, which is the host's to give", () => {
    // A forward opens in To (`ComposeOpening.opens_in_body`): a seed that focused the message
    // would pull the caret out of the field the user has to start in.
    const { editor } = harness("");
    setComposerQuote(editor, { style: "Indented", body_html: "", body_plain: "original" });

    const doc = editor.ownerDocument;
    expect(doc.activeElement).not.toBe(editor);
    const range = doc.getSelection()!.getRangeAt(0);
    expect(range.startContainer).toBe(editor.firstElementChild!);
  });
});
