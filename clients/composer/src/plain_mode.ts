// The editor as a plain-text field (`setComposerPlainText`): a host whose field stores text only
// (an event's notes) takes the editor with nothing that formats, so nothing is written that would be
// lost on save.

import { historyChord } from "./history";

/// Whether the editor is a plain-text field now, and the one place a formatting entry point asks.
export interface PlainMode {
  on(): boolean;
  set(on: boolean): void;
}

/// The input types an engine runs for its own formatting shortcuts and menus.
const FORMATTING = /^(format|insertOrderedList|insertUnorderedList|insertHorizontalRule|insertLink)/;

/// `toolbar` is hidden while the mode is on. `toolbar.css` paints `.toolbar` with a `display` the
/// `hidden` attribute alone does not beat, so the body also carries `plain-text`.
export function installPlainMode(editor: HTMLElement, toolbar: HTMLElement): PlainMode {
  let on = false;
  editor.addEventListener("beforeinput", (event) => {
    if (on && FORMATTING.test((event as InputEvent).inputType)) event.preventDefault();
  });
  return {
    on: () => on,
    set(next) {
      on = next;
      toolbar.hidden = next;
      editor.ownerDocument.body.classList.toggle("plain-text", next);
    },
  };
}

/// What a key does in a plain-text field. A chord that would format is cancelled and does nothing
/// (`"none"`); the history's chords and Tab are named for the caller to run; every other key is left
/// to the engine (`null`). Autoformat and autolinking never see a key here.
export function plainChord(
  event: KeyboardEvent,
  apple: boolean,
): "undo" | "redo" | "tab" | "none" | null {
  const step = historyChord(event, apple);
  if (step) {
    event.preventDefault();
    return step;
  }
  if ((event.metaKey || event.ctrlKey) && !event.altKey && "biuk".includes(event.key.toLowerCase())) {
    event.preventDefault();
    return "none";
  }
  if (event.key !== "Tab") return null;
  event.preventDefault();
  return event.shiftKey ? "none" : "tab";
}

/// A paste takes the clipboard's text and nothing else: never its markup, never a picture.
export function plainPaste(event: ClipboardEvent, insert: (text: string) => void): void {
  event.preventDefault();
  insert(event.clipboardData?.getData("text/plain") ?? "");
}

/// The body's text with its lines as the person sees them: one `\n` for every line, a blank line
/// for every empty one, and no trimming. (`plainText` lays markup out as a reader would and folds
/// blank lines, which is not what a person typing into a text field expects back.)
export function composerPlainText(editor: HTMLElement): string {
  const lines: string[] = [];
  let open = false;
  const walk = (node: Node) => {
    if (node.nodeType === 3) {
      const text = (node.nodeValue ?? "").replace(/ /g, " ").replace(/\r\n|\r|\n/g, " ");
      if (text === "") return;
      if (!open) {
        lines.push("");
        open = true;
      }
      lines[lines.length - 1] += text;
      return;
    }
    if (node.nodeType !== 1) return;
    const element = node as Element;
    if (element.tagName === "BR") {
      // A break ends the line it follows; one with no text before it is a blank line.
      if (!open) lines.push("");
      open = false;
      return;
    }
    const block = /^(P|DIV|LI|TR|H[1-6]|BLOCKQUOTE|PRE|UL|OL)$/.test(element.tagName);
    if (!block) {
      element.childNodes.forEach(walk);
      return;
    }
    open = false;
    const before = lines.length;
    element.childNodes.forEach(walk);
    if (lines.length === before) lines.push("");
    open = false;
  };
  editor.childNodes.forEach(walk);
  return lines.join("\n");
}
